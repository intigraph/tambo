use std::{
    collections::HashSet,
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::{
    adapter::{checked, download_https},
    model::{CrewMode, CrewRuntimeState, CrewSelection, State},
};

#[cfg(unix)]
mod socket;

#[cfg(not(unix))]
mod socket {
    use crate::model::ShantytownSetup;
    use anyhow::{bail, Result};

    pub fn configure_socket(_: &ShantytownSetup) -> Result<()> {
        bail!("named tmux setup requires Unix file permissions")
    }
    pub(super) fn preflight(setup: &ShantytownSetup, _: bool) -> Result<()> {
        configure_socket(setup)
    }
    pub(super) use configure_socket as install;
    pub(super) use configure_socket as verify;
}

pub use socket::configure_socket;

pub(crate) fn preflight(plan: &crate::model::Plan) -> Result<()> {
    if let Some(setup) = plan.crew.as_ref().and_then(|c| c.shantytown.as_ref()) {
        let observed = shantytown_installed();
        match shantytown_convergence(&observed) {
            Convergence::Decline => {
                bail!("socket setup unsupported: {}", decline_reason(&observed))
            }
            Convergence::Install => socket::preflight(setup, false)?,
            Convergence::Current => socket::preflight(setup, true)?,
        }
    }
    Ok(())
}

const SHANTYTOWN_VERSION: &str = "0.4.0";
const SHANTYTOWN_WHEEL_SHA256: &str =
    "afd52cb5e2b8c67eef8fa7e3aa4e8c725419d0f1f3e84184d6a01b52134ca8ac";
const CREEL_REVISION: &str = "0003aee9b1eec512e59d13b64a6c5a4d3b8b55d6";
const CREEL_ARCHIVE_SHA256: &str =
    "951809b5ce49f3180872c5a634c7e34bf57e7be0195da70e1dfe32c50101801c";

#[derive(Debug, Default)]
pub struct CrewEvidence {
    pub creel_doctor: Option<PathBuf>,
    pub creel_admission: Option<PathBuf>,
}

pub fn apply(selection: &CrewSelection, state: &mut State, skip_install: bool) -> Result<()> {
    if selects_shantytown(selection.mode) {
        let observed = shantytown_installed();
        match shantytown_convergence(&observed) {
            Convergence::Current => {}
            Convergence::Decline => {
                // Never install the older reviewed pin over a newer, unknown or
                // unreadable st (aegis-fv4): that is a downgrade on a guess.
                println!("shantytown: {}; not installed", decline_reason(&observed));
                if selection.shantytown.is_some() {
                    bail!("socket setup unsupported by this st version");
                }
                return apply_creel(selection, state, skip_install);
            }
            Convergence::Install => {
                if skip_install {
                    bail!("Shantytown is not installed and --skip-install was selected");
                }
                install_shantytown()?;
            }
        }
        record(state, "shantytown", shantytown_version()?, false);
        if let Some(setup) = &selection.shantytown {
            socket::install(setup)?;
        } else {
            println!("shantytown: applied software only; session readiness unverified");
        }
    }
    apply_creel(selection, state, skip_install)
}

fn apply_creel(selection: &CrewSelection, state: &mut State, skip_install: bool) -> Result<()> {
    if selects_creel(selection.mode) {
        if skip_install && !creel_root()?.join("REVISION").is_file() {
            bail!("Creel is not installed and --skip-install was selected");
        }
        install_creel()?;
        record(state, "creel", format!("creel {CREEL_REVISION}"), false);
        println!("creel: applied");
    }
    Ok(())
}

pub fn verify(selection: &CrewSelection, evidence: &CrewEvidence, state: &mut State) -> Result<()> {
    if selects_shantytown(selection.mode) {
        let version = shantytown_version()?;
        if let Some(setup) = &selection.shantytown {
            socket::verify(setup)?;
        } else {
            println!("shantytown: verified software only; session readiness unverified");
        }
        record(state, "shantytown", version, true);
    }
    if selects_creel(selection.mode) {
        verify_creel_bundle()?;
        let doctor = evidence.creel_doctor.as_deref().context(
            "Creel verification requires --creel-doctor from the browser capability preflight",
        )?;
        let admission = evidence.creel_admission.as_deref().context(
            "Creel verification requires --creel-admission from the provider-window governor",
        )?;
        validate_doctor(doctor)?;
        validate_admission(admission)?;
        record(state, "creel", format!("creel {CREEL_REVISION}"), true);
        println!("creel: verified");
    }
    Ok(())
}

pub fn check_updates(selection: &CrewSelection) -> bool {
    let mut current = true;
    if selects_shantytown(selection.mode) {
        match (shantytown_version(), shantytown_installed()) {
            (Ok(version), _) => {
                println!("shantytown: software current ({version})");
                if let Some(setup) = &selection.shantytown {
                    if let Err(error) = socket::verify(setup) {
                        println!("shantytown: socket configuration needs attention ({error:#})");
                        current = false;
                    }
                }
            }
            (Err(error), Observed::Absent) => {
                current = false;
                println!(
                    "shantytown: missing or drifted ({error:#}); reviewed: st {SHANTYTOWN_VERSION}"
                );
            }
            (Err(_), observed) => {
                current = false;
                println!("shantytown: {}", decline_reason(&observed));
            }
        }
    }
    if selects_creel(selection.mode) {
        match verify_creel_bundle() {
            Ok(()) => println!("creel: current (creel {CREEL_REVISION})"),
            Err(error) => {
                current = false;
                println!("creel: missing or drifted ({error:#}); reviewed: creel {CREEL_REVISION}");
            }
        }
    }
    current
}

fn selects_shantytown(mode: CrewMode) -> bool {
    matches!(mode, CrewMode::Shantytown | CrewMode::Both)
}

fn selects_creel(mode: CrewMode) -> bool {
    matches!(mode, CrewMode::Creel | CrewMode::Both)
}

fn record(state: &mut State, name: &str, version: String, verified: bool) {
    let remains_verified = state
        .crew
        .get(name)
        .is_some_and(|old| old.version == version && old.verified);
    state.crew.insert(
        name.to_owned(),
        CrewRuntimeState {
            version,
            applied: true,
            verified: verified || remains_verified,
        },
    );
}

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is required to install crew runtimes")
}

fn install_shantytown() -> Result<()> {
    if shantytown_version().is_ok() {
        return Ok(());
    }
    let download = tempfile::tempdir().context("create Shantytown download directory")?;
    let wheel = download
        .path()
        .join(format!("shantytown-{SHANTYTOWN_VERSION}-py3-none-any.whl"));
    download_https(
        &format!(
            "https://github.com/scbrown/shantytown/releases/download/v{SHANTYTOWN_VERSION}/shantytown-{SHANTYTOWN_VERSION}-py3-none-any.whl"
        ),
        &wheel,
    )?;
    verify_fixed_checksum(&wheel, SHANTYTOWN_WHEEL_SHA256, "Shantytown wheel")?;
    let root = home()?
        .join(".local/share/caboodle/shantytown")
        .join(format!("v{SHANTYTOWN_VERSION}"));
    if !root.join("bin/python").exists() {
        fs::create_dir_all(root.parent().context("Shantytown root has no parent")?)?;
        checked(
            "python3",
            [OsStr::new("-m"), OsStr::new("venv"), root.as_os_str()],
            None,
        )?;
        checked(
            root.join("bin/pip")
                .to_str()
                .context("Shantytown pip path is not UTF-8")?,
            [
                OsStr::new("install"),
                OsStr::new("--no-deps"),
                wheel.as_os_str(),
            ],
            None,
        )?;
    }
    link_binary(&root.join("bin/st"), "st")
}

#[derive(Debug, PartialEq, Eq)]
enum Convergence {
    Current,
    Install,
    Decline,
}

/// Absent -> install; exactly the reviewed pin -> current; strictly older ->
/// converge upward; newer or not comparable -> decline (aegis-fv4).
fn shantytown_convergence(observed: &Observed) -> Convergence {
    let installed = match observed {
        Observed::Absent => return Convergence::Install,
        Observed::Unreadable(_) => return Convergence::Decline,
        Observed::Version(version) => version,
    };
    if reviewed_version(installed) {
        return Convergence::Current;
    }
    match crate::release_update::behind_reviewed(installed, &format!("st {SHANTYTOWN_VERSION}")) {
        Some(true) => Convergence::Install,
        Some(false) | None => Convergence::Decline,
    }
}

/// What is on this host. Only a CONFIRMED absence may install: an st that is
/// present but cannot report its version is unknown, not missing.
#[derive(Debug, PartialEq, Eq)]
enum Observed {
    Absent,
    Unreadable(String),
    Version(String),
}

fn decline_reason(observed: &Observed) -> String {
    let reviewed = format!("st {SHANTYTOWN_VERSION}");
    match observed {
        Observed::Version(installed) => format!(
            "{} (installed: {installed}); reviewed: {reviewed}",
            crate::engine::reviewed_drift_status(installed, &reviewed)
        ),
        Observed::Unreadable(error) => format!(
            "present but its version is unreadable ({error}); reviewed: {reviewed}; refusing to replace it"
        ),
        Observed::Absent => format!("missing; reviewed: {reviewed}"),
    }
}

fn shantytown_installed() -> Observed {
    if crate::adapter::which_all("st", env::var_os("PATH").as_deref()).is_empty() {
        return Observed::Absent;
    }
    match checked("st", ["--version"], None) {
        Ok(output) => reported_version(&String::from_utf8_lossy(&output.stdout)),
        Err(error) => Observed::Unreadable(format!("{error:#}")),
    }
}

/// A zero exit proves nothing by itself. The version comparison ignores the
/// program name, so output that does not name st must never reach it: another
/// program's lower number would read as an old st to replace.
fn reported_version(stdout: &str) -> Observed {
    let reported = stdout.trim();
    match reported.split_whitespace().next() {
        Some("st") => Observed::Version(reported.to_owned()),
        Some(_) => Observed::Unreadable(format!(
            "st --version succeeded with unrelated output {:?}",
            reported.lines().next().unwrap_or_default()
        )),
        None => Observed::Unreadable("st --version succeeded with empty output".into()),
    }
}

fn reviewed_version(version: &str) -> bool {
    version
        .split_whitespace()
        .take(2)
        .eq(["st", SHANTYTOWN_VERSION])
}

fn shantytown_version() -> Result<String> {
    let output = checked("st", ["--version"], None)?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !reviewed_version(&version) {
        bail!("Shantytown version is incompatible: {version}");
    }
    Ok(version)
}

fn install_creel() -> Result<()> {
    let root = creel_root()?;
    if root.join("REVISION").exists() {
        return Ok(());
    }
    let download = tempfile::tempdir().context("create Creel download directory")?;
    let archive = download.path().join("creel.tar.gz");
    download_https(
        &format!("https://github.com/scbrown/creel/archive/{CREEL_REVISION}.tar.gz"),
        &archive,
    )?;
    verify_fixed_checksum(&archive, CREEL_ARCHIVE_SHA256, "Creel archive")?;
    fs::create_dir_all(&root)?;
    checked(
        "tar",
        [
            OsStr::new("-xzf"),
            archive.as_os_str(),
            OsStr::new("--strip-components=1"),
            OsStr::new("-C"),
            root.as_os_str(),
        ],
        None,
    )?;
    fs::write(root.join("REVISION"), format!("{CREEL_REVISION}\n"))?;
    Ok(())
}

fn creel_root() -> Result<PathBuf> {
    if let Some(path) = env::var_os("CABOODLE_CREEL_ROOT") {
        return Ok(PathBuf::from(path));
    }
    Ok(home()?
        .join(".local/share/caboodle/creel")
        .join(CREEL_REVISION))
}

fn verify_creel_bundle() -> Result<()> {
    let root = creel_root()?;
    let revision = fs::read_to_string(root.join("REVISION")).context("read Creel revision")?;
    if revision.trim() != CREEL_REVISION {
        bail!("installed Creel revision does not match the reviewed bundle");
    }
    for path in [
        "app/index.html",
        "app/sw.js",
        "app/wasm/pkg/creel_quipu_provider_bg.wasm",
    ] {
        if !root.join(path).is_file() {
            bail!("installed Creel bundle is missing {path}");
        }
    }
    Ok(())
}

fn verify_fixed_checksum(path: &Path, expected: &str, label: &str) -> Result<()> {
    if crate::embedding::sha256_file(path)? != expected {
        bail!("{label} checksum mismatch");
    }
    Ok(())
}

fn link_binary(target: &Path, name: &str) -> Result<()> {
    let bin_dir = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or(home()?.join(".cargo"))
        .join("bin");
    fs::create_dir_all(&bin_dir)?;
    let link = bin_dir.join(name);
    if link.exists() || link.symlink_metadata().is_ok() {
        bail!("refusing to replace existing {}", link.display());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, &link)
        .with_context(|| format!("link {name} into {}", bin_dir.display()))?;
    #[cfg(not(unix))]
    bail!("crew runtime installation currently requires a Unix host");
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DoctorContract {
    schema_version: u32,
    overall: CheckStatus,
    checks: Vec<DoctorCheck>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DoctorCheck {
    id: String,
    status: CheckStatus,
    severity: Severity,
    evidence: String,
    remediation: String,
    redacted: bool,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum CheckStatus {
    Pass,
    Fail,
    Unknown,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Severity {
    Required,
    Advisory,
}

fn validate_doctor(path: &Path) -> Result<()> {
    let contract: DoctorContract = read_json(path, "Creel doctor")?;
    if contract.schema_version != 1 {
        bail!(
            "unsupported Creel doctor schema {}",
            contract.schema_version
        );
    }
    if contract.checks.is_empty() {
        bail!("Creel doctor returned no checks");
    }
    let mut ids = HashSet::new();
    for check in &contract.checks {
        if check.id.trim().is_empty() || !ids.insert(&check.id) {
            bail!("Creel doctor check IDs must be non-empty and unique");
        }
        if !check.redacted
            || check.evidence.trim().is_empty()
            || check.remediation.trim().is_empty()
        {
            bail!(
                "Creel doctor check {} lacks redacted evidence/remediation",
                check.id
            );
        }
        if check.severity == Severity::Required && check.status != CheckStatus::Pass {
            bail!("Creel required doctor check {} did not pass", check.id);
        }
    }
    if contract.overall != CheckStatus::Pass {
        bail!("Creel doctor aggregate is not pass");
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdmissionContract {
    schema_version: u32,
    verdict: AdmissionVerdict,
    provider_window: AdmissionSignal,
    device_tab_cap: AdmissionSignal,
    signal_freshness: AdmissionSignal,
    reason: String,
    redacted: bool,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum AdmissionVerdict {
    Admit,
    Refuse,
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdmissionSignal {
    status: CheckStatus,
    evidence: String,
}

fn validate_admission(path: &Path) -> Result<()> {
    let contract: AdmissionContract = read_json(path, "Creel admission")?;
    if contract.schema_version != 1 {
        bail!(
            "unsupported Creel admission schema {}",
            contract.schema_version
        );
    }
    if !contract.redacted || contract.reason.trim().is_empty() {
        bail!("Creel admission reason must be present and redacted");
    }
    for (name, signal) in [
        ("provider_window", &contract.provider_window),
        ("device_tab_cap", &contract.device_tab_cap),
        ("signal_freshness", &contract.signal_freshness),
    ] {
        if signal.status != CheckStatus::Pass || signal.evidence.trim().is_empty() {
            bail!("Creel admission signal {name} is not a measured pass");
        }
    }
    if contract.verdict != AdmissionVerdict::Admit {
        bail!("Creel governor did not admit this launch");
    }
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path, label: &str) -> Result<T> {
    let body = fs::read_to_string(path).with_context(|| format!("read {label} contract"))?;
    serde_json::from_str(&body).with_context(|| format!("parse {label} contract"))
}

#[cfg(test)]
mod convergence_tests {
    use super::{reported_version, shantytown_convergence, Convergence, Observed};

    #[test]
    fn shantytown_never_converges_downward_or_on_a_guess() {
        let v = |s: &str| Observed::Version(s.to_owned());
        assert_eq!(
            shantytown_convergence(&Observed::Absent),
            Convergence::Install
        );
        assert_eq!(
            shantytown_convergence(&Observed::Unreadable("exit status 42".into())),
            Convergence::Decline
        );
        assert_eq!(shantytown_convergence(&v("st 0.4.0")), Convergence::Current);
        assert_eq!(shantytown_convergence(&v("st 0.3.9")), Convergence::Install);
        for ahead_or_unknown in ["st 0.7.0 (a9a0136-dirty)", "st 0.5.0", "st dev", "st"] {
            assert_eq!(
                shantytown_convergence(&v(ahead_or_unknown)),
                Convergence::Decline,
                "{ahead_or_unknown}"
            );
        }
    }

    #[test]
    fn only_output_naming_st_is_a_version() {
        for (stdout, expected) in [
            ("st 0.4.0\n", Convergence::Current),
            ("st 0.3.9\n", Convergence::Install),
            ("", Convergence::Decline),
            ("\n", Convergence::Decline),
            ("other 0.3.9\n", Convergence::Decline),
            ("0.3.9 0.3.9\n", Convergence::Decline),
        ] {
            let observed = reported_version(stdout);
            assert_eq!(shantytown_convergence(&observed), expected, "{stdout:?}");
            assert_eq!(
                matches!(observed, Observed::Version(_)),
                stdout.starts_with("st "),
                "{stdout:?}"
            );
        }
    }
}
