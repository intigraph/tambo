//! Only a zero exit with the reviewed version on stdout detects st. A version
//! on stderr, or on the stdout of a failed probe, is not evidence.
//! Offline: PATH holds only a fake st.
#![cfg(unix)]

use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    process::{Command, Output},
};

use caboodle::{crew, model};

/// Selects the child role below; the value is unused.
const CHILD: &str = "CREW_PROBE_STREAMS_CHILD";
/// Printed by the fake st on stderr. It must never reach the user.
const DIAGNOSTIC: &str = "fixture-diagnostic";

/// Not a check by itself: `probe` runs it in a child process, so that PATH and
/// HOME can be private without changing them for parallel tests.
#[test]
fn child() {
    if env::var_os(CHILD).is_none() {
        return;
    }
    let selection = model::CrewSelection::for_mode(model::CrewMode::Shantytown);
    println!("\ncurrent={}", crew::check_updates(&selection));
    let mut state = model::State::default();
    match crew::verify(&selection, &crew::CrewEvidence::default(), &mut state) {
        Ok(()) => println!("verify=ok"),
        Err(error) => println!("verify=error: {error:#}"),
    }
    for (name, runtime) in &state.crew {
        println!(
            "recorded={name}, {}, verified={}",
            runtime.version, runtime.verified
        );
    }
}

/// Check for updates and verify against an st whose `--version` runs `body`.
fn probe(body: &str) -> String {
    let temp = tempfile::tempdir().unwrap();
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let st = bin.join("st");
    fs::write(
        &st,
        format!("#!/bin/sh\n[ \"$*\" = --version ] || exit 99\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(&st, fs::Permissions::from_mode(0o700)).unwrap();

    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture"])
        .current_dir(temp.path())
        .env_clear()
        .env("HOME", temp.path())
        .env("TMPDIR", temp.path())
        .env("PATH", &bin)
        .env(CHILD, "1")
        .output()
        .unwrap();
    let output = String::from_utf8(stdout).unwrap() + &String::from_utf8(stderr).unwrap();
    assert!(status.success(), "{output}");
    output
}

fn assert_shows(output: &str, expected: &[&str]) {
    for text in expected {
        assert!(output.contains(text), "missing {text:?} in:\n{output}");
    }
}

fn assert_undetected(output: &str) {
    assert_shows(output, &["current=false", "verify=error: "]);
    for text in ["software current", "verified software", "recorded="] {
        assert!(!output.contains(text), "found {text:?} in:\n{output}");
    }
}

#[test]
fn version_on_stderr_is_not_detected_or_shown() {
    let output = probe(&format!("echo 'st 0.4.0 {DIAGNOSTIC}' >&2"));
    assert_undetected(&output);
    assert_shows(
        &output,
        &[
            "present but its version is unreadable (st --version succeeded with empty output)",
            "verify=error: Shantytown version is incompatible",
        ],
    );
    assert!(!output.contains(DIAGNOSTIC), "{output}");
}

#[test]
fn reviewed_version_from_a_failed_probe_is_not_detected() {
    let output = probe("echo 'st 0.4.0'; exit 42");
    assert_undetected(&output);
    assert_shows(
        &output,
        &[
            "present but its version is unreadable (st failed (exit status: 42)",
            "verify=error: st failed (exit status: 42)",
        ],
    );
}

/// Control: the same version is accepted from a successful probe's stdout, and
/// a diagnostic beside it neither hides the version nor is shown.
#[test]
fn reviewed_version_on_stdout_is_detected() {
    for body in [
        "echo 'st 0.4.0'".to_owned(),
        format!("echo {DIAGNOSTIC} >&2; echo 'st 0.4.0'"),
    ] {
        let output = probe(&body);
        assert_shows(
            &output,
            &[
                "current=true",
                "shantytown: software current (st 0.4.0)",
                "shantytown: verified software only; session readiness unverified",
                "verify=ok",
                "recorded=shantytown, st 0.4.0, verified=true",
            ],
        );
        assert!(!output.contains(DIAGNOSTIC), "{output}");
    }
}
