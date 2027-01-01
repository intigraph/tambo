//! Bounded Homebrew steps (aegis-f0ne).
//!
//! Measured on the Mac on 2026-11-27: every `/usr/bin/mdfind` started from a
//! launchd agent hangs. Brew runs one for every stack formula it installs. The
//! formulas have no bottle, so `FormulaInstaller#install` runs the
//! build-from-source checks, which ask Spotlight for Xcode.app when only the
//! Command Line Tools are present. By then `brew upgrade` has already unlinked
//! the previous keg, so the tool vanished from PATH for as long as the hang
//! lasted. The consumer's own deadline then killed everything and left the keg
//! unlinked.
//!
//! Every brew step therefore runs under a bound. On timeout Tambo kills brew's
//! whole descendant tree, found through `ps`, because brew's `mdfind` runs in
//! a process group of its own and survived a group kill as an orphan. Brew
//! itself stays in Tambo's process group, so a supervisor that group-kills
//! Tambo also kills brew. The caller then restores the keg's link and names the
//! member.
//!
//! Two bounds apply. Each step gets at most `TAMBO_BREW_STEP_TIMEOUT_SECS`
//! (240s). All ordinary steps of one Tambo process share
//! `TAMBO_BREW_BUDGET_SECS` (600s), which stays under the Mac consumer's 900s
//! member budget. Link repair after a failure is not charged to that budget.
//! Each repair step gets 30s, so a spent budget still leaves the keg linked.

use std::{
    ffi::OsStr,
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

/// Default bound for one brew step. A normal upgrade of a stack formula takes
/// seconds; the Mac consumer gives the whole member update 900s.
pub const DEFAULT_STEP_TIMEOUT: Duration = Duration::from_secs(240);

/// Default total for all ordinary brew steps of one Tambo process.
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(600);

/// Bound for each link-repair step after a failure.
pub const REPAIR_TIMEOUT: Duration = Duration::from_secs(30);

/// How often a running step is checked for its exit.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// How often a running step's descendants are recorded.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

/// Most process listings one kill takes, so the kill itself stays bounded.
const MAX_KILL_LISTINGS: usize = 20;

fn seconds(name: &str, default: Duration) -> Duration {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map_or(default, Duration::from_secs)
}

/// The per-step bound, overridable for tests and slow hosts.
#[must_use]
pub fn step_timeout() -> Duration {
    seconds("TAMBO_BREW_STEP_TIMEOUT_SECS", DEFAULT_STEP_TIMEOUT)
}

/// The shared budget for this process's ordinary brew steps.
fn budget() -> Duration {
    seconds("TAMBO_BREW_BUDGET_SECS", DEFAULT_BUDGET)
}

/// When this process's brew budget ends. The clock starts at the first brew step.
fn budget_end() -> Instant {
    static END: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *END.get_or_init(|| Instant::now() + budget())
}

/// Which bound a step runs under.
#[derive(Clone, Copy)]
pub enum Bound {
    /// An ordinary step: the step bound, capped by what is left of the budget.
    Step,
    /// Link repair after a failure: a fixed short bound outside the budget.
    Repair,
}

impl Bound {
    fn timeout(self) -> Duration {
        match self {
            Bound::Step => {
                step_timeout().min(budget_end().saturating_duration_since(Instant::now()))
            }
            Bound::Repair => REPAIR_TIMEOUT,
        }
    }
}

/// A brew step that did not finish within its bound, or never started
/// because the shared budget was already spent.
#[derive(Debug)]
pub struct TimedOut {
    pub elapsed: Duration,
    /// Processes killed, the brew process included.
    pub killed: usize,
    /// The step was not started: the budget had run out (eph-review-07aef5).
    pub budget_spent: bool,
}

impl std::fmt::Display for TimedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.budget_spent {
            // Keeps the `timed out after <N>s ` shape the Mac consumer parses.
            return write!(
                f,
                "timed out after {}s (the shared brew budget TAMBO_BREW_BUDGET_SECS \
                 was spent before this step started; nothing was run)",
                self.elapsed.as_secs()
            );
        }
        write!(
            f,
            "timed out after {}s (killed {} process{})",
            self.elapsed.as_secs(),
            self.killed,
            if self.killed == 1 { "" } else { "es" }
        )
    }
}

impl std::error::Error for TimedOut {}

/// What a bounded step produced.
#[derive(Debug)]
pub struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
}

/// How a bounded step treats its standard output.
#[derive(Clone, Copy)]
pub enum Output {
    /// Passed through to Tambo's own output (install/upgrade progress).
    Inherit,
    /// Captured and returned (JSON reads).
    Capture,
}

/// Run `program args` with `HOMEBREW_NO_AUTO_UPDATE=1` under `bound`.
pub fn run<I, S>(
    program: &OsStr,
    args: I,
    output: Output,
    bound: Bound,
) -> anyhow::Result<Result<Finished, TimedOut>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let timeout = bound.timeout();
    if timeout.is_zero() {
        return Ok(Err(TimedOut {
            elapsed: budget(),
            killed: 0,
            budget_spent: true,
        }));
    }
    run_for(program, args, output, timeout)
}

fn run_for<I, S>(
    program: &OsStr,
    args: I,
    output: Output,
    timeout: Duration,
) -> anyhow::Result<Result<Finished, TimedOut>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_with(
        program,
        args,
        output,
        timeout,
        &mut process_table,
        &std::thread::sleep,
    )
}

/// `run_for` with its process listing and its pause between polls passed in,
/// so a test can make either one slow or unreliable.
fn run_with<I, S>(
    program: &OsStr,
    args: I,
    output: Output,
    timeout: Duration,
    list: &mut dyn FnMut() -> Option<Vec<Row>>,
    pause: &dyn Fn(Duration),
) -> anyhow::Result<Result<Finished, TimedOut>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    use std::io::{Read, Seek};
    let mut command = Command::new(program);
    command
        .args(args)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        // Brew stays in Tambo's process group (eph-review-1d484a): a
        // supervisor that group-kills Tambo must take brew with it.
        .stdin(Stdio::null());
    // A file, not a pipe: a full pipe would block brew and look like a hang.
    let mut captured = match output {
        Output::Capture => {
            let file = tempfile::tempfile()?;
            command.stdout(file.try_clone()?);
            Some(file)
        }
        Output::Inherit => None,
    };
    let start = Instant::now();
    let mut child = command.spawn()?;
    // Descendants seen while the step runs, with their groups, so a process
    // whose parent exits before a timeout is still found (eph-review-07aef5).
    let mut known: Vec<Known> = Vec::new();
    let mut sampled = start;
    loop {
        if let Some(status) = child.try_wait()? {
            let mut stdout = Vec::new();
            if let Some(file) = captured.as_mut() {
                file.rewind()?;
                file.read_to_end(&mut stdout)?;
            }
            return Ok(Ok(Finished { status, stdout }));
        }
        if start.elapsed() >= timeout {
            let killed = kill_tree(child.id(), &known, list, &mut signal);
            let _ = child.wait();
            return Ok(Err(TimedOut {
                elapsed: start.elapsed(),
                killed,
                budget_spent: false,
            }));
        }
        // By the clock, not by counting polls: on a loaded host each pause
        // overruns, and a counted interval stretched past a short-lived
        // parent, whose child was then never seen.
        if sampled.elapsed() >= SAMPLE_INTERVAL {
            sampled = Instant::now();
            // A failed listing says nothing about what exited, so it must not
            // prune what is already known.
            if let Some(table) = list() {
                remember_descendants(child.id(), &table, &mut known);
            }
        }
        pause(POLL_INTERVAL);
    }
}

/// One process seen as a descendant of a brew step. Pid, group AND start
/// time identify it, so a pid the kernel reuses for an unrelated process
/// never matches (eph-review-fc24ee).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    pid: u32,
    pgid: u32,
    start: String,
}

impl Known {
    fn of(row: &Row) -> Self {
        Self {
            pid: row.pid,
            pgid: row.pgid,
            start: row.start.clone(),
        }
    }

    fn is(&self, row: &Row) -> bool {
        self.pid == row.pid && self.pgid == row.pgid && self.start == row.start
    }
}

/// Prune exited entries from `known`, then add `root`'s current descendants.
/// An entry stays only while the same process (pid, group and start time)
/// is still in the table.
fn remember_descendants(root: u32, table: &[Row], known: &mut Vec<Known>) {
    known.retain(|entry| table.iter().any(|row| entry.is(row)));
    let mut frontier = children_of(table, root);
    while let Some(pid) = frontier.pop() {
        if let Some(row) = table.iter().find(|row| row.pid == pid) {
            if !known.iter().any(|entry| entry.is(row)) {
                known.push(Known::of(row));
            }
        }
        frontier.extend(children_of(table, pid));
    }
}

/// Earlier descendants that are now reparented to init: the very process
/// seen before (pid, group and start time all still equal), parent 1.
fn reparented(table: &[Row], known: &[Known]) -> Vec<u32> {
    table
        .iter()
        .filter(|row| row.ppid == 1 && known.iter().any(|entry| entry.is(row)))
        .map(|row| row.pid)
        .collect()
}

/// SIGKILL `root` and every descendant, in any process group. Never signals
/// a process group: brew shares Tambo's. Returns how many processes were
/// signalled.
///
/// A descendant whose parent already exited has been reparented to init and
/// is no longer anyone's child (eph-review-07aef5). Two rules still find it:
/// it was seen as a descendant earlier (`known`, matched on pid, group and
/// start time at kill time, so a reused pid is not killed) and now has
/// parent 1, or it shares the
/// process group of a live descendant, other than Tambo's own group.
///
/// The tree is frozen before the kill. A process can still fork after a
/// listing and before its own stop, so the listing is repeated until one taken
/// after every stop shows nothing new.
fn kill_tree(
    root: u32,
    known: &[Known],
    list: &mut dyn FnMut() -> Option<Vec<Row>>,
    send: &mut dyn FnMut(u32, libc::c_int),
) -> usize {
    // SAFETY: getpgrp only reads this process's group id.
    let ours = u32::try_from(unsafe { libc::getpgrp() }).unwrap_or(0);
    send(root, libc::SIGSTOP);
    let mut seen = vec![root];
    for _ in 0..MAX_KILL_LISTINGS {
        // A failed listing is not an empty one: list again.
        let Some(table) = list() else { continue };
        let found = unseen(&table, &seen, known, ours);
        if found.is_empty() {
            break;
        }
        for pid in found {
            send(pid, libc::SIGSTOP);
            seen.push(pid);
        }
    }
    for pid in &seen {
        send(*pid, libc::SIGKILL);
    }
    seen.len()
}

/// Everything in `table` that belongs to the tree of `seen` and is not in it
/// yet: descendants, known processes now reparented to init, and members of a
/// descendant's own group.
fn unseen(table: &[Row], seen: &[u32], known: &[Known], ours: u32) -> Vec<u32> {
    let mut tree = seen.to_vec();
    let mut frontier = seen.to_vec();
    frontier.extend(reparented(table, known));
    loop {
        while let Some(pid) = frontier.pop() {
            if !tree.contains(&pid) {
                tree.push(pid);
            }
            frontier.extend(
                children_of(table, pid)
                    .into_iter()
                    .filter(|child| !tree.contains(child)),
            );
        }
        let groups: Vec<u32> = table
            .iter()
            .filter(|row| tree.contains(&row.pid) && row.pgid != ours)
            .map(|row| row.pgid)
            .collect();
        frontier.extend(
            table
                .iter()
                .filter(|row| groups.contains(&row.pgid) && !tree.contains(&row.pid))
                .map(|row| row.pid),
        );
        if frontier.is_empty() {
            return tree.split_off(seen.len());
        }
    }
}

fn signal(pid: u32, sig: libc::c_int) {
    if let Ok(pid) = libc::pid_t::try_from(pid) {
        // SAFETY: kill only sends a signal; a vanished pid is ESRCH.
        unsafe {
            libc::kill(pid, sig);
        }
    }
}

struct Row {
    pid: u32,
    ppid: u32,
    pgid: u32,
    /// `ps` lstart, e.g. `Fri Nov 27 17:05:53 2026`.
    start: String,
}

/// Every process with its parent and group, from `ps` (portable across macOS
/// and Linux; `/proc` is absent on the Mac). `None` when `ps` did not run,
/// failed or listed nothing: that is no observation, not an empty host.
fn process_table() -> Option<Vec<Row>> {
    let out = Command::new("/bin/ps")
        .args(["-A", "-o", "pid=,ppid=,pgid=,lstart="])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let table = parse_table(&String::from_utf8_lossy(&out.stdout));
    (!table.is_empty()).then_some(table)
}

fn parse_table(listing: &str) -> Vec<Row> {
    listing
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            let pgid = fields.next()?.parse().ok()?;
            let start = fields.collect::<Vec<_>>().join(" ");
            (!start.is_empty()).then_some(Row {
                pid,
                ppid,
                pgid,
                start,
            })
        })
        .collect()
}

fn children_of(table: &[Row], parent: u32) -> Vec<u32> {
    table
        .iter()
        .filter(|row| row.ppid == parent)
        .map(|row| row.pid)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_are_read_from_a_ps_listing() {
        let t = "Fri Nov 27 17:05:53 2026";
        let listing = format!(
            "  1     0  1 {t}\n 10     1 10 {t}\n 11    10 10 {t}\n 12    10 12 {t}\n garbage\n 13 10 10 {t}\n 14 10 10\n"
        );
        let listing = listing.as_str();
        let table = parse_table(listing);
        assert_eq!(children_of(&table, 10), vec![11, 12, 13]);
        assert!(children_of(&table, 99).is_empty());
        assert_eq!(table.iter().find(|r| r.pid == 12).unwrap().pgid, 12);
        assert_eq!(table.iter().find(|r| r.pid == 12).unwrap().start, t);
        // A row without a start time is not trusted.
        assert!(table.iter().all(|r| r.pid != 14));
    }

    #[test]
    fn a_reused_pid_is_never_killed_as_a_known_descendant() {
        // eph-review-fc24ee: pid 50 was brew's descendant in group 50 and
        // exited; the kernel reused 50 for an unrelated process that happens
        // to have parent 1 and group 50. Only the start time tells them apart.
        let row = |pid, ppid, pgid, start: &str| Row {
            pid,
            ppid,
            pgid,
            start: start.into(),
        };
        let seen_then = row(50, 40, 50, "Fri Nov 27 17:00:00 2026");
        let mut known = Vec::new();
        remember_descendants(40, &[row(40, 9, 9, "x"), seen_then], &mut known);
        assert_eq!(known.len(), 1);
        let reused = [row(50, 1, 50, "Fri Nov 27 17:04:00 2026")];
        assert!(reparented(&reused, &known).is_empty());
        // The very process, reparented, is still found.
        let same = [row(50, 1, 50, "Fri Nov 27 17:00:00 2026")];
        assert_eq!(reparented(&same, &known), vec![50]);
        // A sample without it prunes it, so a later reuse cannot match.
        remember_descendants(40, &reused, &mut known);
        assert!(known.is_empty());
    }

    /// Run a step whose middle process starts its own group, forks a sleeper
    /// into it, records it and exits after `parent_secs`; the outer shell then
    /// hangs until the timeout. Returns the sleeper, now an orphan, and the
    /// timeout. `list` also gets the sleeper's pid once it is recorded.
    fn time_out_with_an_orphan(
        parent_secs: u32,
        timeout: Duration,
        list: &mut dyn FnMut(Option<u32>) -> Option<Vec<Row>>,
        pause: &dyn Fn(Duration),
    ) -> (u32, TimedOut) {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("orphan.pid");
        let recorded = || {
            std::fs::read_to_string(&pidfile)
                .ok()
                .and_then(|pid| pid.trim().parse::<u32>().ok())
        };
        let script = format!(
            "perl -e 'setpgrp(0,0); my $p = fork(); if ($p == 0) {{ exec \"sleep\", \"300\" }} \
             open(F, \">\", \"{}\"); print F $p; close F; sleep {parent_secs}; exit 0'; sleep 300",
            pidfile.display()
        );
        let timed_out = run_with(
            OsStr::new("/bin/sh"),
            ["-c", &script],
            Output::Inherit,
            timeout,
            &mut || list(recorded()),
            pause,
        )
        .unwrap()
        .unwrap_err();
        (recorded().unwrap(), timed_out)
    }

    fn assert_gone(orphan: u32, timed_out: &TimedOut) {
        let pid = libc::pid_t::try_from(orphan).unwrap();
        let mut alive = true;
        for _ in 0..40 {
            // SAFETY: signal 0 only probes for existence.
            alive = unsafe { libc::kill(pid, 0) } == 0;
            if !alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // Parent and group tell a missed process from one that was signalled
        // and is only waiting to be reaped.
        let row = process_table()
            .unwrap_or_default()
            .into_iter()
            .find(|row| row.pid == orphan)
            .map(|row| format!("ppid {} pgid {} start {}", row.ppid, row.pgid, row.start));
        if alive {
            // A failure must not leave the fixture's own sleeper behind.
            signal(orphan, libc::SIGKILL);
        }
        assert!(
            !alive,
            "reparented orphan {orphan} survived: {timed_out}; now {row:?}"
        );
    }

    #[test]
    fn a_reparented_descendant_in_a_child_group_is_killed() {
        // eph-review-07aef5: the parent of an own-group process exits first,
        // so the process is reparented to init and is nobody's child.
        let (orphan, timed_out) = time_out_with_an_orphan(
            1,
            Duration::from_secs(3),
            &mut |_| process_table(),
            &std::thread::sleep,
        );
        assert_gone(orphan, &timed_out);
    }

    #[test]
    fn a_reparented_descendant_is_killed_when_every_pause_overruns() {
        // A loaded host: each 50ms pause takes 250ms, so ten of them outlast
        // the 2s parent.
        let (orphan, timed_out) = time_out_with_an_orphan(
            2,
            Duration::from_secs(4),
            &mut |_| process_table(),
            &|pause| std::thread::sleep(pause * 5),
        );
        assert_gone(orphan, &timed_out);
    }

    #[test]
    fn a_reparented_descendant_is_killed_after_failed_listings() {
        // Two listings fail once the orphan is reparented: too late to see it
        // again as a descendant, so it must not be forgotten.
        let mut failures = 0;
        let (orphan, timed_out) = time_out_with_an_orphan(
            1,
            Duration::from_secs(4),
            &mut |orphan| {
                let table = process_table()?;
                let reparented = table
                    .iter()
                    .any(|row| Some(row.pid) == orphan && row.ppid == 1);
                if reparented && failures < 2 {
                    failures += 1;
                    return None;
                }
                Some(table)
            },
            &std::thread::sleep,
        );
        assert_eq!(failures, 2);
        assert_gone(orphan, &timed_out);
    }

    #[test]
    fn a_process_outside_the_step_survives_its_timeout() {
        // Negative control: same parent, own group, not the step's descendant.
        use std::os::unix::process::CommandExt;
        let mut bystander = Command::new("sleep")
            .arg("300")
            .process_group(0)
            .spawn()
            .unwrap();
        let (orphan, timed_out) = time_out_with_an_orphan(
            1,
            Duration::from_secs(3),
            &mut |_| process_table(),
            &std::thread::sleep,
        );
        let exited = bystander.try_wait().unwrap();
        bystander.kill().unwrap();
        bystander.wait().unwrap();
        assert!(exited.is_none(), "an unrelated process was killed");
        assert_gone(orphan, &timed_out);
    }

    /// A process listing as (pid, ppid, pgid); `None` is a failed one.
    type Listing<'a> = Option<&'a [(u32, u32, u32)]>;

    /// Kill the tree of pid 10 as the given listings show it, without touching
    /// any real process. Returns the signals sent and the listings taken.
    fn kill_listed(listings: &[Listing], known: &[Known]) -> (Vec<(u32, libc::c_int)>, usize) {
        let mut sent = Vec::new();
        let mut taken = 0;
        let killed = kill_tree(
            10,
            known,
            &mut || {
                let listing = listings[taken.min(listings.len() - 1)];
                taken += 1;
                listing.map(|rows| {
                    rows.iter()
                        .map(|&(pid, ppid, pgid)| Row {
                            pid,
                            ppid,
                            pgid,
                            start: "x".into(),
                        })
                        .collect()
                })
            },
            &mut |pid, sig| sent.push((pid, sig)),
        );
        assert_eq!(sent.len(), killed * 2, "{sent:?}");
        // Nothing dies before the whole tree is frozen.
        assert!(sent[..killed].iter().all(|(_, sig)| *sig == libc::SIGSTOP));
        assert!(sent[killed..].iter().all(|(_, sig)| *sig == libc::SIGKILL));
        sent.truncate(killed);
        (sent, taken)
    }

    fn stopped(pids: &[u32]) -> Vec<(u32, libc::c_int)> {
        pids.iter().map(|pid| (*pid, libc::SIGSTOP)).collect()
    }

    #[test]
    fn a_child_forked_just_before_its_parent_is_stopped_is_killed() {
        // SAFETY: getpgrp only reads this process's group id.
        let ours = u32::try_from(unsafe { libc::getpgrp() }).unwrap();
        // 90 and 91 never belong to the step: another group under init, and a
        // process of Tambo's own group. 91 appears only in the second listing.
        let before = [(10, 9, ours), (11, 10, 11), (90, 1, 90)];
        let after = [
            (10, 9, ours),
            (11, 10, 11),
            (12, 11, 11),
            (90, 1, 90),
            (91, 1, ours),
        ];
        let (sent, taken) = kill_listed(&[Some(&before), Some(&after)], &[]);
        assert_eq!(sent, stopped(&[10, 11, 12]));
        assert_eq!(taken, 3);
    }

    #[test]
    fn a_failed_listing_during_the_kill_is_taken_again() {
        let known = [Known {
            pid: 12,
            pgid: 11,
            start: "x".into(),
        }];
        let table = [(10, 9, 9), (12, 1, 11), (90, 1, 90)];
        let (sent, _) = kill_listed(&[None, Some(&table)], &known);
        assert_eq!(sent, stopped(&[10, 12]));
        // Listings that never succeed still end, and still kill the step.
        let (sent, taken) = kill_listed(&[None], &known);
        assert_eq!(sent, stopped(&[10]));
        assert_eq!(taken, MAX_KILL_LISTINGS);
    }

    #[test]
    fn a_spent_budget_is_reported_as_such() {
        let text = TimedOut {
            elapsed: Duration::from_secs(600),
            killed: 0,
            budget_spent: true,
        }
        .to_string();
        assert!(text.starts_with("timed out after 600s ("), "{text}");
        assert!(text.contains("budget"), "{text}");
        assert!(!text.contains("killed"), "{text}");
    }

    #[test]
    fn brew_stays_in_tambos_process_group() {
        // eph-review-1d484a: a supervisor that group-kills Tambo must take
        // brew with it, so a step must not start a process group of its own.
        let done = run_for(
            OsStr::new("/bin/sh"),
            ["-c", "ps -o pgid= -p $$"],
            Output::Capture,
            Duration::from_secs(10),
        )
        .unwrap()
        .unwrap();
        // SAFETY: getpgrp only reads this process's group id.
        let ours = unsafe { libc::getpgrp() };
        assert_eq!(
            String::from_utf8_lossy(&done.stdout).trim(),
            ours.to_string()
        );
    }

    #[test]
    fn a_finished_step_returns_its_captured_output() {
        let done = run_for(
            OsStr::new("/bin/sh"),
            ["-c", "echo hello; exit 3"],
            Output::Capture,
            Duration::from_secs(10),
        )
        .unwrap()
        .unwrap();
        assert_eq!(done.status.code(), Some(3));
        assert_eq!(done.stdout, b"hello\n");
    }

    #[test]
    fn a_hung_step_and_a_child_in_its_own_group_are_both_killed() {
        // The mdfind shape: a grandchild that leaves brew's process group.
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("orphan.pid");
        let script = format!(
            "perl -e 'setpgrp(0,0); exec \"sleep\", \"300\"' & echo $! > {}; wait",
            pidfile.display()
        );
        let timed_out = run_for(
            OsStr::new("/bin/sh"),
            ["-c", &script],
            Output::Inherit,
            Duration::from_millis(800),
        )
        .unwrap()
        .unwrap_err();
        assert!(timed_out.killed >= 2, "{timed_out}");
        let orphan: libc::pid_t = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut alive = true;
        for _ in 0..40 {
            // SAFETY: signal 0 only probes for existence.
            alive = unsafe { libc::kill(orphan, 0) } == 0;
            if !alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive, "the own-group grandchild survived the timeout");
        let text = timed_out.to_string();
        assert!(
            text.starts_with("timed out after ") && text.contains("s (killed "),
            "{text}"
        );
    }
}
