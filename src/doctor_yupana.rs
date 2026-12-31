//! Yupana guard state, per tenant (aegis-47ca, a slice of aegis-r1s).
//!
//! "registered and connected" says the MCP server answers; it does not say the
//! capability guard is doing anything. On 2026-11-11 a host printed exactly
//! that while `yupana status` showed policy mode `off` from the compiled
//! default, unproven Quipu auth, and Codex with zero hook items. This check
//! reads `yupana status --json` and `yupana hooks status` and says, per tenant,
//! whether the host is guarding. Nothing here changes yupana's configuration.
//!
//! Output it cannot read is UNKNOWN (a `warn` line that says so), never healthy.

use std::cell::LazyCell;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::{Finding, Level};

/// Policy-mode source yupana reports when no config layer set the mode.
const COMPILED_DEFAULT: &str = "compiled default";

/// Tenants to inspect: `TAMBO_YUPANA_TENANTS` (comma-separated) when set,
/// else yupana's own default tenant.
pub(super) fn tenants_from_env(value: Option<&str>) -> Vec<Option<String>> {
    let named: Vec<Option<String>> = value
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|tenant| !tenant.is_empty())
        .map(|tenant| Some(tenant.to_owned()))
        .collect();
    if named.is_empty() {
        vec![None]
    } else {
        named
    }
}

/// One harness line of `yupana hooks status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HarnessHooks {
    pub harness: String,
    pub items: u64,
    pub expected: Option<u64>,
    /// `configured ok / live ok / firing ok`, when st reports them.
    pub counts: Option<(u64, u64, u64)>,
}

type Report = Result<Value, String>;

/// st's hook check, read at most once and only when a harness registers via st.
pub(super) struct HookCheck<'a>(LazyCell<Report, Box<dyn FnOnce() -> Report + 'a>>);

impl<'a> HookCheck<'a> {
    pub(super) fn new(read: impl FnOnce() -> anyhow::Result<Value> + 'a) -> Self {
        Self(LazyCell::new(Box::new(move || {
            read().map_err(|error| format!("{error:#}"))
        })))
    }
}

/// What the hook evidence says about one present harness.
pub(super) enum Coverage {
    /// Nothing is broken and at least one hook is live. The text separates
    /// hooks proven firing from hooks nobody checked.
    Covered(String),
    /// Configured, with no live hook because st proves the harness is not in use.
    Inactive(String),
    /// A named defect.
    Incomplete(String),
    /// The evidence cannot be read or does not add up.
    Unknown(String),
}

/// The one rule doctor and verify share for a present harness.
pub(super) fn coverage(hooks: &[HarnessHooks], name: &str, check: &HookCheck) -> Coverage {
    let Some(hook) = hooks.iter().find(|hook| hook.harness == name) else {
        return Coverage::Unknown("present harness missing from hook status".into());
    };
    let items = hook.items;
    if items == 0 {
        return Coverage::Incomplete(format!("{name} is present with 0 yupana hook items; it runs unguarded. Install them with `yupana hooks install --harness {name}`"));
    }
    match (hook.expected, hook.counts) {
        (Some(want), None) if items == want => Coverage::Covered(format!("{items} hook item(s)")),
        (Some(want), None) => Coverage::Incomplete(format!("{items} of {want} hook item(s)")),
        (None, Some((configured, ..))) => match &*check.0 {
            Ok(report) => st_coverage(report, name, items, configured),
            Err(error) => Coverage::Unknown(format!("st hook check is unreadable: {error}")),
        },
        _ => Coverage::Unknown("hook status has no usable counts".into()),
    }
}

/// Judge every Yupana item of one harness in a `st.hook-check/1` report.
///
/// `items` and `configured` come from Yupana's own line and must match. Its live
/// and firing counts are not compared: the two reads happen at different moments.
fn st_coverage(report: &Value, name: &str, items: u64, configured: u64) -> Coverage {
    if report["schema"] != "st.hook-check/1"
        || report.get("store_error") != Some(&Value::Null)
        || !report["registry_errors"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        return Coverage::Unknown(
            "st hook check has a wrong schema, a store error or a registry error".into(),
        );
    }
    let Some(entries) = report["items"].as_array() else {
        return Coverage::Unknown("st hook check has no item list".into());
    };
    let harness: Vec<_> = entries.iter().filter(|i| i["harness"] == name).collect();
    let (mut total, mut configured_ok, mut live_ok, mut proven) = (0u64, 0u64, 0u64, 0u64);
    let (mut unchecked, mut capture_off, mut unconfigured) = (0u64, 0u64, 0u64);
    let (mut stale, mut silent, mut idle, mut unknown) = (0u64, 0u64, 0u64, 0u64);
    for item in harness.iter().filter(|i| i["bundle"] == "yupana") {
        let state = |key: &str| item[key].as_str().unwrap_or_default();
        let (live, firing) = (state("live"), state("firing"));
        total += 1;
        let configured_known = match state("configured") {
            "ok" => {
                configured_ok += 1;
                true
            }
            "missing" | "unsupported" | "duplicate" | "unreadable" => {
                unconfigured += 1;
                true
            }
            _ => false,
        };
        live_ok += u64::from(live == "ok");
        stale += u64::from(live == "stale");
        silent += u64::from(firing == "silent");
        let states_known = match (live, firing) {
            ("ok", "ok") => {
                proven += 1;
                true
            }
            ("ok", "capture-off") => {
                capture_off += 1;
                true
            }
            ("ok" | "not-checked", "not-checked") => {
                unchecked += 1;
                true
            }
            ("not-in-use", "not-in-use") => {
                idle += 1;
                true
            }
            // Counted above.
            ("ok", "silent") | ("stale", "not-checked" | "not-in-use") => true,
            // "unknown", a word this code does not know, or a combination st
            // does not define: firing is only judged for a live hook.
            _ => false,
        };
        unknown += u64::from(!(configured_known && states_known));
    }
    if total != items {
        return Coverage::Unknown(format!(
            "yupana reports {items} hook item(s) and st reports {total}"
        ));
    }
    let counts = format!(
        "{items} hook item(s) (configured {configured_ok}, live {live_ok}, firing {proven})"
    );
    if unconfigured + stale + silent > 0 {
        let advice = match stale {
            0 => "",
            _ => "; for the stale ones, relaunch the sessions that were started before the hook change",
        };
        return Coverage::Incomplete(format!(
            "{counts}: {unconfigured} not configured, {stale} stale, {silent} silent, {unknown} unknown{advice}"
        ));
    }
    if unknown > 0 {
        return Coverage::Unknown(format!(
            "{counts}: {unknown} item(s) in an unknown or unrecognised state"
        ));
    }
    if configured != configured_ok {
        return Coverage::Unknown(format!(
            "{counts}, but yupana reports {configured} configured"
        ));
    }
    if live_ok > 0 && idle > 0 {
        return Coverage::Unknown(format!(
            "{counts}: st reports {name} both live and not in use"
        ));
    }
    if live_ok > 0 {
        let off = match capture_off {
            0 => String::new(),
            n => format!(", {n} capture off (runs but stores nothing)"),
        };
        return Coverage::Covered(format!(
            "{counts}: {proven} proven firing, {unchecked} not checked{off}"
        ));
    }
    // Only st's explicit harness-wide verdict proves inactivity. A file with no
    // observed carriers ("not-checked") can also mean unreadable session data.
    if harness.iter().all(|i| i["live"] == "not-in-use") {
        Coverage::Inactive(format!(
            "{counts}: no live hooks; st reports {name} is not in use on this host"
        ))
    } else {
        Coverage::Incomplete(format!(
            "{counts}: no live hooks and st did not prove inactivity"
        ))
    }
}

fn count(value: &str) -> Option<u64> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Parse `yupana hooks status`. Two shapes exist (yupana 0.19):
/// `claude: 198 hook item(s) via st; configured ok 198, live ok 30, firing ok 20, silent 0`
/// and, without st, `codex: 0/2 yupana hook(s) in ~/.codex/config.toml`.
/// `None` when any non-blank line matches neither: a partial read is UNKNOWN.
pub(super) fn parse_hooks_status(text: &str) -> Option<Vec<HarnessHooks>> {
    let mut harnesses = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (harness, rest) = line.split_once(": ")?;
        if harness.is_empty()
            || harness.contains(char::is_whitespace)
            || harnesses
                .iter()
                .any(|h: &HarnessHooks| h.harness == harness)
        {
            return None;
        }
        let entry = if let Some((total, details)) = rest.split_once(" hook item(s) via st;") {
            let items = count(total)?;
            let mut fields = details.split(',').map(str::trim);
            let configured = count(fields.next()?.strip_prefix("configured ok ")?)?;
            let live = count(fields.next()?.strip_prefix("live ok ")?)?;
            let firing = count(fields.next()?.strip_prefix("firing ok ")?)?;
            let silent = match fields.next() {
                Some(silent) => count(silent.strip_prefix("silent ")?)?,
                None => 0,
            };
            // Firing and silent are mutually exclusive states of live hooks.
            if fields.next().is_some()
                || configured > items
                || live > items
                || firing.checked_add(silent)? > live
            {
                return None;
            }
            HarnessHooks {
                harness: harness.to_owned(),
                items,
                expected: None,
                counts: Some((configured, live, firing)),
            }
        } else if let Some((fraction, _)) = rest.split_once(" yupana hook(s)") {
            let (have, want) = fraction.split_once('/')?;
            HarnessHooks {
                harness: harness.to_owned(),
                items: count(have)?,
                expected: Some(count(want)?),
                counts: None,
            }
        } else {
            return None;
        };
        harnesses.push(entry);
    }
    (!harnesses.is_empty()).then_some(harnesses)
}

fn text<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

/// Turn one tenant's status JSON and hooks text into findings. `present`
/// says whether a harness's CLI is on this host; zero hooks there is a warning.
pub(super) fn guard_findings(
    tenant: Option<&str>,
    status: &str,
    hooks: Option<&str>,
    present: &dyn Fn(&str) -> bool,
    check: &HookCheck,
) -> Vec<Finding> {
    let label = |name: &str| match name {
        "" => "yupana guard".to_owned(),
        name => format!("yupana guard [{name}]"),
    };
    let Ok(json) = serde_json::from_str::<Value>(status) else {
        return vec![unknown(
            &label(tenant.unwrap_or_default()),
            "`yupana status --json` output is not JSON",
        )];
    };
    let tenant = text(&json, "/tenant")
        .or(tenant)
        .unwrap_or_default()
        .to_owned();
    let subject = label(&tenant);
    let mode =
        text(&json, "/policy_mode_provenance/effective").or_else(|| text(&json, "/policy/mode"));
    let source = text(&json, "/policy_mode_provenance/source");
    let auth = text(&json, "/quipu/auth/state");
    let (Some(mode), Some(auth)) = (mode, auth) else {
        return vec![unknown(
            &subject,
            "`yupana status --json` has no policy mode or quipu auth state",
        )];
    };
    let source = source.unwrap_or("unreported");
    let scope = match json.pointer("/policy/scope") {
        Some(Value::String(scope)) => scope.clone(),
        Some(Value::Null) | None => "none".to_owned(),
        Some(other) => other.to_string(),
    };
    let rules = match (
        json.pointer("/rule_set/projected").and_then(Value::as_u64),
        text(&json, "/rule_set/digest"),
    ) {
        (Some(count), Some(digest)) => format!("{count} projected rule(s), digest {digest}"),
        (Some(count), None) => format!("{count} projected rule(s), no digest"),
        _ => "projected rules unreported".to_owned(),
    };
    let signed = match json
        .pointer("/signed_rule_set/loaded")
        .and_then(Value::as_bool)
    {
        Some(true) => "signed resident cache present",
        Some(false) => "signed resident cache absent",
        None => "signed resident cache unreported",
    };

    let mut findings = Vec::new();
    let summary = format!(
        "policy mode {mode} (source: {source}), scope {scope}, {rules}, quipu auth {auth}, {signed}"
    );
    findings.push(match mode {
        "off" if source == COMPILED_DEFAULT => Finding::new(
            Level::Warn,
            subject.clone(),
            format!("NOT GUARDING: {summary}. Mode is off only because nothing set it; record a mode in the bobbin config (`[yupana.policy] mode = ...`) or record off explicitly"),
        ),
        "off" => Finding::new(
            Level::Warn,
            subject.clone(),
            format!("off by explicit choice recorded in {source}: {summary}"),
        ),
        _ => Finding::new(Level::Ok, subject.clone(), summary),
    });
    if json
        .pointer("/policy/enforcing_without_scope")
        .and_then(Value::as_bool)
        == Some(true)
    {
        findings.push(Finding::new(
            Level::Warn,
            format!("{subject} scope"),
            "enforcing with no scope configured; the guard has nothing to enforce against",
        ));
    }
    if auth != "accepted" {
        findings.push(Finding::new(
            Level::Warn,
            format!("{subject} quipu auth"),
            format!("{auth}: yupana has not proven Quipu accepts its credential, so guard verdicts may not reach the graph"),
        ));
    }
    if mode != "off" {
        if let Some(state) = text(&json, "/rule_set/state").filter(|state| *state != "loaded") {
            findings.push(Finding::new(
                Level::Warn,
                format!("{subject} rules"),
                format!("rule set is {state} while policy mode is {mode}"),
            ));
        }
    }

    if json.pointer("/signed_rule_set/loaded") != Some(&Value::Bool(true)) {
        findings.push(Finding::new(
            Level::Warn,
            format!("{subject} signed cache"),
            signed,
        ));
    }
    match hooks.map(parse_hooks_status) {
        None => findings.push(unknown(
            &format!("{subject} hooks"),
            "`yupana hooks status` did not run",
        )),
        Some(None) => findings.push(unknown(
            &format!("{subject} hooks"),
            "`yupana hooks status` output not understood",
        )),
        Some(Some(harnesses)) => {
            let mut names = vec!["claude", "codex"];
            for hook in &harnesses {
                if !names.contains(&hook.harness.as_str()) {
                    names.push(&hook.harness);
                }
            }
            for name in names {
                let subject = format!("{subject} hooks {name}");
                if present(name) {
                    findings.push(match coverage(&harnesses, name, check) {
                        Coverage::Covered(detail) => Finding::new(Level::Ok, subject, detail),
                        Coverage::Inactive(detail) | Coverage::Incomplete(detail) => Finding::new(
                            Level::Warn,
                            subject,
                            format!("incomplete hook coverage: {detail}"),
                        ),
                        Coverage::Unknown(why) => unknown(&subject, &why),
                    });
                } else if let Some(hook) = harnesses.iter().find(|h| h.harness == name) {
                    let counts = hook.counts.map_or(String::new(), |(c, l, f)| {
                        format!(" (configured {c}, live {l}, firing {f})")
                    });
                    findings.push(Finding::new(
                        Level::Ok,
                        subject,
                        format!("{} hook item(s){counts}; {name} is not on PATH", hook.items),
                    ));
                }
            }
        }
    }
    findings
}

fn unknown(subject: &str, why: &str) -> Finding {
    Finding::new(
        Level::Warn,
        subject,
        format!("UNKNOWN (not healthy): {why}; guard state cannot be confirmed"),
    )
}

fn run(args: &[&str], tenant: Option<&str>, accepted: &[i32]) -> Option<String> {
    let mut command = Command::new("yupana");
    command
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    if let Some(tenant) = tenant {
        command.args(["--tenant", tenant]);
    }
    let out = command.output().ok()?;
    accepted
        .contains(&out.status.code()?)
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Live check: run yupana for each tenant.
pub(super) fn check(path: Option<&std::ffi::OsStr>) -> Vec<Finding> {
    if crate::adapter::which_all("yupana", path).is_empty() {
        return vec![unknown("yupana guard", "yupana is not on PATH")];
    }
    let present = |harness: &str| !crate::adapter::which_all(harness, path).is_empty();
    let check = HookCheck::new(super::read_hook_check);
    tenants_from_env(std::env::var("TAMBO_YUPANA_TENANTS").ok().as_deref())
        .into_iter()
        .flat_map(|tenant| {
            let tenant = tenant.as_deref();
            match run(&["status", "--json"], tenant, &[0]) {
                None => vec![unknown(
                    &format!(
                        "yupana guard{}",
                        tenant.map_or(String::new(), |t| format!(" [{t}]"))
                    ),
                    "`yupana status --json` failed",
                )],
                Some(status) => {
                    // Exit 1 is how yupana reports zero or unconfigured items;
                    // its lines still carry the counts.
                    let hooks = run(&["hooks", "status"], tenant, &[0, 1]);
                    guard_findings(tenant, &status, hooks.as_deref(), &present, &check)
                }
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "doctor_yupana_tests.rs"]
mod tests;
