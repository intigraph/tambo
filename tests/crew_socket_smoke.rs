#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
};

use assert_cmd::{assert::Assert, Command};
use predicates::str::contains;

// Stands in for the reviewed st, using shell builtins only because the smoke
// test clears the environment. It resolves the saved socket like st does.
const ST: &str = r#"#!/bin/sh -e
if [ "$1" = --version ]; then echo 'st 0.4.0 (fixture)'; exit; fi
[ "$1" = --root ]
if [ "$3" = --registry ]; then [ -f "$2/shantytown.toml" ]; exit; fi
[ "$#" = 5 ] && [ "$3 $4 $5" = 'attach --no-start demo' ]
case "$2" in
    *' '*) [ -f "$2/crew/demo.json" ] ;;
    *) echo 'store path has no space' >&2; exit 1 ;;
esac
socket=
if [ -f "$2/shantytown.toml" ]; then
    while read -r key _ value; do
        if [ "$key" = socket ]; then socket=${value#?}; socket=${socket%?}; fi
    done < "$2/shantytown.toml"
fi
if [ -z "$socket" ]; then tmux list-panes; exit 1; fi
tmux -L "$socket" list-panes
exec tmux -L "$socket" attach-session -t demo-pane
"#;

fn smoke(st: &str) -> Assert {
    let temp = tempfile::tempdir().unwrap();
    // A spaced TMPDIR also covers the sandbox, its HOME and its PATH. Reach it
    // through a symlink, as macOS does for its default temporary directory.
    let physical = temp.path().join("physical tmp");
    fs::create_dir(&physical).unwrap();
    let tmpdir = temp.path().join("spaced tmp");
    symlink(&physical, &tmpdir).unwrap();
    let exe = temp.path().join("st");
    fs::write(&exe, st).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();

    let result = Command::new("sh")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/test-crew-socket.sh"
        ))
        .arg(env!("CARGO_BIN_EXE_tambo"))
        .arg(&exe)
        .env("TMPDIR", &tmpdir)
        .assert();
    assert_eq!(fs::read_dir(&tmpdir).unwrap().count(), 0, "sandbox remains");
    result
}

#[test]
fn reconnects_with_spaced_store_path() {
    smoke(ST).success().stdout(contains(
        "Attached once: <-L><example-pool><attach-session><-t><demo-pane>",
    ));
}

const ATTACH: &str = r#"exec tmux -L "$socket" attach-session -t demo-pane"#;

/// Run the smoke test against an st with one line replaced.
fn assert_fault(from: &str, to: &str, message: &str) {
    assert_eq!(ST.matches(from).count(), 1, "stale fault: {from}");
    smoke(&ST.replace(from, to))
        .failure()
        .stderr(contains(message));
}

#[test]
fn rejects_wrong_attach_arguments() {
    for attach in [
        r#"exec tmux -L "$socket" attach-session '-t demo-pane'"#,
        r#"exec tmux -L "$socket" attach-session -t demo"#,
        r#"exec tmux -L "$socket" attach-session -t demo-pane -r"#,
        // An st that hides the refusal must not hide the extra argument.
        r#"tmux -L "$socket" attach-session -t demo-pane '' || :"#,
        // No attachment at all.
        ":",
    ] {
        assert_fault(ATTACH, attach, "did not attach exactly once");
    }
}

#[test]
fn rejects_repeated_attach() {
    let twice = format!("{}\n{ATTACH}", ATTACH.trim_start_matches("exec "));
    assert_fault(ATTACH, &twice, "did not attach exactly once");
}

#[test]
fn rejects_other_tmux_servers() {
    for (from, to) in [
        (
            ATTACH,
            "exec tmux -L other-pool attach-session -t demo-pane",
        ),
        (ATTACH, "exec tmux attach-session -t demo-pane"),
        (r#"tmux -L "$socket" list-panes"#, "tmux list-panes || :"),
    ] {
        assert_fault(from, to, "used another tmux server");
    }
}

#[test]
fn rejects_attach_before_configuration() {
    for attach in [
        "tmux -L example-pool attach-session -t demo-pane; exit 1",
        "tmux attach-session -t demo-pane; exit 1",
    ] {
        assert_fault("tmux list-panes; exit 1", attach, "before the socket");
    }
}

#[test]
fn rejects_failed_exit_after_attach() {
    let attach = format!("{}\nexit 3", ATTACH.trim_start_matches("exec "));
    assert_fault(ATTACH, &attach, "exited with status 3");
}
