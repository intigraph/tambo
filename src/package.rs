// Compatibility: retained library imports, persisted paths, environment keys and
// explicit old-command/version probes remain readable during the product rename.
//! Package-manager receipts for stack tools (aegis-6f1).
//!
//! On a host whose stack is delivered by a package manager, that manager is
//! the only writer. On apt hosts that is the root unattended-upgrades lane;
//! automated Tambo runs never call apt or sudo. Tambo still has to judge
//! such a tool, so it reads the package receipt (the package that owns the
//! binary PATH runs, and its version) and compares the upstream version with
//! the reviewed pin: current, ahead (never downgraded) or behind (the package
//! lane will deliver it).

use std::{env, process::Command};

use crate::model::ToolName;

/// What the package manager says about a tool's binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub manager: &'static str,
    pub package: String,
    /// The upstream version, with any Debian epoch and revision removed.
    pub version: String,
}

/// `[epoch:]upstream[-revision]` -> `upstream`. The stack's packages use no
/// epoch and either no revision or a packaging-only one (quipu 0.13.0-2 adds
/// its qp link), so the upstream part is what the reviewed pin names.
#[must_use]
pub fn upstream_version(debian: &str) -> &str {
    let without_epoch = debian.split_once(':').map_or(debian, |(_, rest)| rest);
    without_epoch
        .rsplit_once('-')
        .map_or(without_epoch, |(upstream, _)| upstream)
}

/// The program whose owner decides who manages `tool`, if it has a binary.
#[must_use]
pub fn primary_program(tool: ToolName) -> Option<String> {
    match tool {
        ToolName::Quipu => Some("quipu".into()),
        ToolName::Bobbin => Some("bobbin".into()),
        ToolName::Yupana => Some("yupana".into()),
        ToolName::DesirePath => Some("dp".into()),
        ToolName::Camayoc => None,
        ToolName::Member(name) => {
            crate::members::get(name).and_then(|m| m.programs.first().map(|p| p.name.clone()))
        }
    }
}

/// The apt receipt for the `program` PATH runs, when dpkg owns it.
#[must_use]
pub fn apt_receipt(program: &str) -> Option<Receipt> {
    let path = crate::adapter::which_all(program, env::var_os("PATH").as_deref())
        .into_iter()
        .next()?;
    let package = crate::apt_owned::owner(&path)?;
    let query = env::var_os("CABOODLE_DPKG_QUERY").unwrap_or_else(|| "dpkg-query".into());
    let out = Command::new(query)
        .args(["-W", "-f", "${Version}", &package])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if raw.is_empty() {
        return None;
    }
    Some(Receipt {
        manager: "apt",
        version: upstream_version(&raw).to_owned(),
        package,
    })
}

/// The Homebrew tap that publishes the stack (aegis-em2). A formula installed
/// from any other tap is package-owned but never driven by Tambo.
pub const STACK_TAP: &str = "scbrown/tap";

/// The stack formula for a member tool. caboodle-self is NOT here: on the Mac
/// its installer lane owns it until the Tambo cutover (aegis-6f1 (a)).
#[must_use]
pub fn brew_formula(tool: ToolName) -> Option<&'static str> {
    match tool {
        ToolName::Bobbin => Some("bobbin"),
        ToolName::DesirePath => Some("desire-path"),
        ToolName::Quipu => Some("quipu"),
        ToolName::Yupana => Some("yupana"),
        ToolName::Member("seeds") => Some("seeds"),
        // Chaski needs Python >= 3.11; its formula owns a python@3.12, which a
        // release-fallback wheel on macOS's /usr/bin/python3 (3.9) cannot (aegis-o7n).
        ToolName::Member("chaski") => Some("chaski"),
        _ => None,
    }
}

/// The brew executable, only where Tambo may drive it: macOS by default,
/// or any host that names one explicitly in CABOODLE_BREW (tests use a fake).
#[must_use]
pub fn brew_program() -> Option<std::ffi::OsString> {
    if let Some(explicit) = env::var_os("CABOODLE_BREW") {
        return Some(explicit);
    }
    cfg!(target_os = "macos").then(|| "brew".into())
}

/// `brew info --json=v2 <tap>/<formula>`: the installed version, and only when
/// the formula really comes from the stack tap.
///
/// NOT `--installed` (aegis-fv4, measured on the Mac 2026-10-16): with that
/// flag brew ignores the formula argument and lists EVERY installed formula, so
/// the first entry was an unrelated `homebrew/core` package and no stack member
/// could ever produce a receipt ("brew receipt after install" on every run).
fn brew_info(brew: &std::ffi::OsStr, formula: &str) -> Option<String> {
    let out = Command::new(brew)
        .args(["info", "--json=v2", &format!("{STACK_TAP}/{formula}")])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    installed_version(&out.stdout, formula)
}

/// The installed version of exactly `<STACK_TAP>/<formula>` in brew's v2 JSON.
/// Selects the entry by full name rather than position, so extra or reordered
/// entries can never stand in for the member.
fn installed_version(json: &[u8], formula: &str) -> Option<String> {
    let info: serde_json::Value = serde_json::from_slice(json).ok()?;
    let wanted = format!("{STACK_TAP}/{formula}");
    let entry =
        info.get("formulae")?.as_array()?.iter().find(|entry| {
            entry.get("full_name").and_then(|v| v.as_str()) == Some(wanted.as_str())
        })?;
    if entry.get("tap")?.as_str()? != STACK_TAP {
        return None;
    }
    let version = active_keg(entry)?;
    // Homebrew marks rebuilds as `<version>_<n>`; the pin names the upstream.
    Some(version.split('_').next()?.to_owned())
}

/// The version, with any `_<n>` rebuild suffix, of the keg that stands for this
/// formula entry: the linked one, which is what PATH runs, even when a newer
/// keg is installed. Without a usable `linked_keg` it is the highest installed
/// version. Brew lists kegs oldest first and keeps old ones until cleanup, so
/// position never decides. `None` when nothing is installed or a receipt has
/// no version.
fn active_keg(entry: &serde_json::Value) -> Option<&str> {
    let kegs = entry
        .get("installed")?
        .as_array()?
        .iter()
        .map(|receipt| receipt.get("version")?.as_str().filter(|v| !v.is_empty()))
        .collect::<Option<Vec<_>>>()?;
    let linked = entry.get("linked_keg").and_then(serde_json::Value::as_str);
    kegs.iter()
        .copied()
        .find(|keg| Some(*keg) == linked)
        .or_else(|| kegs.into_iter().max_by_key(|keg| keg_order(keg)))
}

/// Sort key for a keg version: numeric parts, then the rebuild number. A
/// version that is not dotted numbers (`HEAD-<sha>`) sorts below every release.
fn keg_order(keg: &str) -> (Option<Vec<u64>>, u64) {
    let (upstream, rebuild) = keg.split_once('_').unwrap_or((keg, "0"));
    let parts = upstream.split('.').map(|part| part.parse().ok()).collect();
    (parts, rebuild.parse().unwrap_or(0))
}

/// The brew receipt for a member tool installed from the stack tap.
#[must_use]
pub fn brew_receipt(tool: ToolName) -> Option<Receipt> {
    let formula = brew_formula(tool)?;
    let version = brew_info(&brew_program()?, formula)?;
    Some(Receipt {
        manager: "brew",
        package: format!("{STACK_TAP}/{formula}"),
        version,
    })
}

/// The tap's current stable version for a member, when brew can read it.
#[must_use]
pub fn brew_available(tool: ToolName) -> Option<String> {
    let formula = brew_formula(tool)?;
    let out = Command::new(brew_program()?)
        .args(["info", "--json=v2", &format!("{STACK_TAP}/{formula}")])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let entry = info.get("formulae")?.as_array()?.first()?;
    if entry.get("tap")?.as_str()? != STACK_TAP {
        return None;
    }
    Some(entry.get("versions")?.get("stable")?.as_str()?.to_owned())
}

/// Current stable channel and pin selected by Homebrew for one stack formula.
#[derive(Debug, PartialEq, Eq)]
pub struct BrewChannel {
    pub installed: Option<String>,
    pub stable: String,
    pub pinned: bool,
    /// Brew reported `linked_keg: null` for an installed keg: it is off PATH.
    /// A missing key (older brew, fixtures) is not read as unlinked.
    pub unlinked: bool,
}

fn channel_from_json(bytes: &[u8], formula: &str) -> anyhow::Result<Option<BrewChannel>> {
    use anyhow::Context;
    let info: serde_json::Value = serde_json::from_slice(bytes).context("brew channel JSON")?;
    let wanted = format!("{STACK_TAP}/{formula}");
    let entries = info
        .get("formulae")
        .and_then(serde_json::Value::as_array)
        .context("brew channel formula list")?;
    let Some(entry) = entries.iter().find(|entry| {
        entry.get("full_name").and_then(serde_json::Value::as_str) == Some(wanted.as_str())
            && entry.get("tap").and_then(serde_json::Value::as_str) == Some(STACK_TAP)
    }) else {
        return Ok(None);
    };
    let stable = entry
        .get("versions")
        .and_then(|v| v.get("stable"))
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.is_empty())
        .context("brew stable channel version")?
        .to_owned();
    let pinned = entry
        .get("pinned")
        .and_then(serde_json::Value::as_bool)
        .context("brew formula pin status")?;
    let receipts = entry
        .get("installed")
        .and_then(serde_json::Value::as_array)
        .context("brew installed receipt list")?;
    let installed = if receipts.is_empty() {
        None
    } else {
        let keg = active_keg(entry).context("brew installed version")?;
        Some(keg.split('_').next().unwrap_or(keg).to_owned())
    };
    let unlinked = installed.is_some()
        && entry
            .get("linked_keg")
            .is_some_and(serde_json::Value::is_null);
    Ok(Some(BrewChannel {
        installed,
        stable,
        pinned,
        unlinked,
    }))
}

/// Refresh once per selected update, before judging installed versions. An
/// unreadable/stale channel must not be silently reported as converged.
pub fn brew_refresh() -> anyhow::Result<()> {
    let brew = brew_program().ok_or_else(|| anyhow::anyhow!("brew is not available"))?;
    match crate::brew_bound::run(
        &brew,
        ["update", "--quiet"],
        crate::brew_bound::Output::Inherit,
        crate::brew_bound::Bound::Step,
    )? {
        Ok(done) if done.status.success() => Ok(()),
        Ok(done) => anyhow::bail!("brew update failed ({})", done.status),
        Err(timed_out) => anyhow::bail!("brew update {timed_out}"),
    }
}

pub fn brew_channel(tool: ToolName) -> anyhow::Result<Option<BrewChannel>> {
    let Some(formula) = brew_formula(tool) else {
        return Ok(None);
    };
    let brew = brew_program().ok_or_else(|| anyhow::anyhow!("brew is not available"))?;
    let out = match crate::brew_bound::run(
        &brew,
        ["info", "--json=v2", &format!("{STACK_TAP}/{formula}")],
        crate::brew_bound::Output::Capture,
        crate::brew_bound::Bound::Step,
    )? {
        Ok(done) => done,
        Err(timed_out) => anyhow::bail!("brew channel read for {formula} {timed_out}"),
    };
    if !out.status.success() {
        anyhow::bail!("brew channel read failed for {formula} ({})", out.status);
    }
    channel_from_json(&out.stdout, formula)
}

/// Install or upgrade a member from the stack tap. Brew runs as the user (no
/// root), so Tambo drives it directly (aegis-6f1 ruling).
///
/// The step is bounded (aegis-f0ne). When it fails or times out, the keg brew
/// had already unlinked is linked again, so the previous version stays on PATH,
/// and the error names the member. Its first line is
/// `<tool> brew delivery timed out after <N>s ...`, which the Mac consumer
/// reports as a member timeout.
pub fn brew_converge(tool: ToolName, upgrade: bool) -> anyhow::Result<()> {
    let formula = brew_formula(tool).ok_or_else(|| anyhow::anyhow!("no stack formula"))?;
    let brew = brew_program().ok_or_else(|| anyhow::anyhow!("brew is not available"))?;
    let verb = if upgrade { "upgrade" } else { "install" };
    let full = format!("{STACK_TAP}/{formula}");
    match crate::brew_bound::run(
        &brew,
        [verb, full.as_str()],
        crate::brew_bound::Output::Inherit,
        crate::brew_bound::Bound::Step,
    )? {
        Ok(done) if done.status.success() => Ok(()),
        Ok(done) => {
            let link = restore_link(&brew, formula);
            anyhow::bail!("brew {verb} {full} failed ({}); {link}", done.status)
        }
        Err(timed_out) => {
            let link = restore_link(&brew, formula);
            anyhow::bail!(
                "{} brew delivery {timed_out} during `brew {verb} {full}`; {link}",
                tool.as_str()
            )
        }
    }
}

/// Link the installed keg again if an interrupted brew step left it unlinked.
/// Returns what it found and did, for the error message.
fn restore_link(brew: &std::ffi::OsStr, formula: &str) -> String {
    match restore_link_with(brew, formula) {
        Ok(text) | Err(text) => text,
    }
}

/// Link `tool`'s installed keg when brew reports it unlinked (aegis-f0ne):
/// an earlier interrupted step leaves the keg installed but off PATH, and a
/// later `brew upgrade` preserves that state. `Ok` says what was done; `Err`
/// says why the keg is still not linked, so the caller can fail the member
/// with that text rather than reach an opaque verify error (eph-review-07aef5).
pub fn brew_relink(tool: ToolName) -> Result<String, String> {
    match (brew_formula(tool), brew_program()) {
        (Some(formula), Some(brew)) => restore_link_with(&brew, formula),
        _ => Err("no stack formula or brew".into()),
    }
}

fn restore_link_with(brew: &std::ffi::OsStr, formula: &str) -> Result<String, String> {
    let full = format!("{STACK_TAP}/{formula}");
    let read = || -> Option<(Option<String>, Option<String>)> {
        let done = crate::brew_bound::run(
            brew,
            ["info", "--json=v2", full.as_str()],
            crate::brew_bound::Output::Capture,
            crate::brew_bound::Bound::Repair,
        )
        .ok()?
        .ok()?;
        done.status.success().then_some(())?;
        link_state(&done.stdout, formula)
    };
    let Some((installed, linked)) = read() else {
        return Err(format!(
            "keg link state for {full} is UNKNOWN (brew info unreadable)"
        ));
    };
    let Some(installed) = installed else {
        return Err(format!("no {full} keg is installed"));
    };
    if let Some(linked) = linked {
        return Ok(format!("keg {linked} is still linked"));
    }
    match crate::brew_bound::run(
        brew,
        ["link", full.as_str()],
        crate::brew_bound::Output::Inherit,
        crate::brew_bound::Bound::Repair,
    ) {
        Ok(Ok(done)) if done.status.success() => match read() {
            Some((_, Some(linked))) => Ok(format!("relinked keg {linked}")),
            _ => Err(format!(
                "`brew link {full}` ran but keg {installed} is still NOT linked"
            )),
        },
        Ok(Ok(done)) => Err(format!(
            "keg {installed} is NOT linked; `brew link {full}` failed ({})",
            done.status
        )),
        Ok(Err(timed_out)) => Err(format!(
            "keg {installed} is NOT linked; `brew link {full}` {timed_out}"
        )),
        Err(error) => Err(format!(
            "keg {installed} is NOT linked; `brew link {full}`: {error}"
        )),
    }
}

/// The installed and linked versions of exactly `<STACK_TAP>/<formula>`.
fn link_state(json: &[u8], formula: &str) -> Option<(Option<String>, Option<String>)> {
    let info: serde_json::Value = serde_json::from_slice(json).ok()?;
    let wanted = format!("{STACK_TAP}/{formula}");
    let entry = info.get("formulae")?.as_array()?.iter().find(|entry| {
        entry.get("full_name").and_then(serde_json::Value::as_str) == Some(wanted.as_str())
    })?;
    entry.get("installed")?.as_array()?;
    let installed = active_keg(entry).map(str::to_owned);
    let linked = entry
        .get("linked_keg")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Some((installed, linked))
}

/// How a package-owned tool stands against its reviewed pin.
#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    Current,
    Ahead,
    Behind,
    /// One of the versions has no comparable semantic version.
    Unknown,
}

#[must_use]
pub fn standing(receipt_version: &str, desired: &str) -> Standing {
    let installed = format!("pkg {receipt_version}");
    match (
        crate::release_update::behind_reviewed(&installed, desired),
        crate::release_update::behind_reviewed(desired, &installed),
    ) {
        (Some(true), _) => Standing::Behind,
        (Some(false), Some(true)) => Standing::Ahead,
        (Some(false), Some(false)) => Standing::Current,
        _ => Standing::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::installed_version;

    fn entry(full_name: &str, tap: &str, installed: &[&str]) -> serde_json::Value {
        serde_json::json!({
            "full_name": full_name,
            "tap": tap,
            "installed": installed.iter().map(|v| serde_json::json!({"version": v})).collect::<Vec<_>>(),
        })
    }

    fn info(entries: Vec<serde_json::Value>) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"formulae": entries, "casks": []})).unwrap()
    }

    #[test]
    fn receipt_reads_the_named_member_not_the_first_installed_formula() {
        // aegis-fv4: `--installed` made brew list every formula; abseil came first.
        let listing = info(vec![
            entry("abseil", "homebrew/core", &["20250814.1"]),
            entry("scbrown/tap/quipu", "scbrown/tap", &["0.14.1"]),
        ]);
        assert_eq!(
            installed_version(&listing, "quipu").as_deref(),
            Some("0.14.1")
        );
        assert_eq!(installed_version(&listing, "bobbin"), None);
    }

    #[test]
    fn receipt_refuses_uninstalled_foreign_tap_and_malformed_answers() {
        assert_eq!(
            installed_version(
                &info(vec![entry("scbrown/tap/bobbin", "scbrown/tap", &[])]),
                "bobbin"
            ),
            None
        );
        assert_eq!(
            installed_version(
                &info(vec![entry("scbrown/tap/bobbin", "other/tap", &["1.0.0"])]),
                "bobbin"
            ),
            None
        );
        assert_eq!(installed_version(b"not json", "bobbin"), None);
        assert_eq!(
            installed_version(
                &info(vec![entry(
                    "scbrown/tap/yupana",
                    "scbrown/tap",
                    &["0.13.0_1"]
                )]),
                "yupana"
            )
            .as_deref(),
            Some("0.13.0")
        );
    }

    use super::*;

    /// One stack formula with several kegs. `linked` is the raw `linked_keg`
    /// value; `None` leaves the key out, as an older brew does.
    fn kegs(installed: &[&str], linked: Option<serde_json::Value>) -> Vec<u8> {
        let mut formula = entry("scbrown/tap/seeds", "scbrown/tap", installed);
        formula["pinned"] = false.into();
        formula["versions"] = serde_json::json!({"stable": "0.44.3"});
        if let Some(linked) = linked {
            formula["linked_keg"] = linked;
        }
        info(vec![formula])
    }

    #[test]
    fn several_kegs_read_the_linked_one_else_the_highest() {
        let null = || Some(serde_json::Value::Null);
        for (case, installed, linked, expected) in [
            (
                "linked newer",
                &["0.30.2", "0.44.3"][..],
                Some("0.44.3".into()),
                "0.44.3",
            ),
            (
                "linked older",
                &["0.30.2", "0.44.3"],
                Some("0.30.2".into()),
                "0.30.2",
            ),
            ("unlinked", &["0.30.2", "0.44.3"], null(), "0.44.3"),
            ("no linked_keg key", &["0.30.2", "0.44.3"], None, "0.44.3"),
            ("newest listed first", &["0.44.3", "0.30.2"], None, "0.44.3"),
            ("numeric, not text", &["0.9.0", "0.10.0"], null(), "0.10.0"),
            (
                "HEAD is not a release",
                &["0.44.3", "HEAD-1a2b3c4"],
                null(),
                "0.44.3",
            ),
            (
                "linked keg has no receipt",
                &["0.30.2", "0.44.3"],
                Some("0.50.0".into()),
                "0.44.3",
            ),
        ] {
            let json = kegs(installed, linked);
            assert_eq!(
                installed_version(&json, "seeds").as_deref(),
                Some(expected),
                "receipt: {case}"
            );
            let channel = channel_from_json(&json, "seeds").unwrap().unwrap();
            assert_eq!(
                channel.installed.as_deref(),
                Some(expected),
                "channel: {case}"
            );
            let (keg, _) = link_state(&json, "seeds").unwrap();
            assert_eq!(keg.as_deref(), Some(expected), "link state: {case}");
        }
    }

    #[test]
    fn rebuilt_kegs_order_by_rebuild_and_match_the_linked_keg() {
        let json = kegs(&["0.44.3_2", "0.44.3_10"], Some(serde_json::Value::Null));
        let (keg, linked) = link_state(&json, "seeds").unwrap();
        assert_eq!((keg.as_deref(), linked), (Some("0.44.3_10"), None));
        assert_eq!(installed_version(&json, "seeds").as_deref(), Some("0.44.3"));

        let json = kegs(&["0.30.2_1", "0.44.3"], Some("0.30.2_1".into()));
        assert_eq!(installed_version(&json, "seeds").as_deref(), Some("0.30.2"));
    }

    #[test]
    fn debian_revision_and_epoch_are_not_part_of_the_pinned_version() {
        assert_eq!(upstream_version("0.13.0"), "0.13.0");
        assert_eq!(upstream_version("0.13.0-2"), "0.13.0");
        assert_eq!(upstream_version("1:0.13.0-2"), "0.13.0");
        assert_eq!(upstream_version("0.12.1-3"), "0.12.1");
    }

    #[test]
    fn caboodle_self_and_untapped_tools_have_no_stack_formula() {
        assert_eq!(brew_formula(ToolName::Bobbin), Some("bobbin"));
        assert_eq!(brew_formula(ToolName::DesirePath), Some("desire-path"));
        assert_eq!(brew_formula(ToolName::Member("seeds")), Some("seeds"));
        assert_eq!(brew_formula(ToolName::Member("chaski")), Some("chaski"));
        assert_eq!(brew_formula(ToolName::Camayoc), None);
        assert_eq!(brew_formula(ToolName::Member("shuttle")), None);
    }

    #[test]
    fn package_standing_never_reads_ahead_as_an_update() {
        assert_eq!(standing("0.13.0", "quipu 0.13.0"), Standing::Current);
        assert_eq!(standing("0.12.1", "quipu 0.13.0"), Standing::Behind);
        assert_eq!(standing("0.28.0", "bobbin 0.27.3"), Standing::Ahead);
        assert_eq!(standing("dev", "bobbin 0.27.3"), Standing::Unknown);
        assert_eq!(standing("0.7.1", "dp v0.3.2 (1f457ec)"), Standing::Ahead);
    }
}

#[cfg(test)]
mod channel_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_channel_selects_exact_stack_formula_and_retains_pin() {
        let bytes=serde_json::to_vec(&json!({"formulae":[
            {"full_name":"other/bobbin","tap":"other","versions":{"stable":"99.0.0"},"installed":[{"version":"99.0.0"}],"pinned":false},
            {"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","versions":{"stable":"0.29.0"},"installed":[{"version":"0.28.0_2"}],"pinned":true}
        ]})).unwrap();
        assert_eq!(
            channel_from_json(&bytes, "bobbin").unwrap(),
            Some(BrewChannel {
                installed: Some("0.28.0".into()),
                stable: "0.29.0".into(),
                pinned: true,
                unlinked: false
            })
        );
        assert_eq!(channel_from_json(&bytes, "quipu").unwrap(), None);
    }

    #[test]
    fn malformed_channel_cannot_stand_in_for_a_receipt() {
        for raw in [
            r#"{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","versions":{"stable":"0.29.0"},"installed":[] }]}"#,
            r#"{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"installed":[] }]}"#,
            r#"{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"versions":{"stable":"0.29.0"},"installed":[{}]}]}"#,
            r#"{"formulae":null}"#,
            "not JSON",
        ] {
            assert!(
                channel_from_json(raw.as_bytes(), "bobbin").is_err(),
                "{raw}"
            );
        }
    }
}
