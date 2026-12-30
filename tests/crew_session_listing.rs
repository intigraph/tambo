#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use assert_cmd::Command;

// Both stubs log their arguments, so any start or attach would be recorded.
const ST: &str = r#"#!/bin/sh -e
echo "$1 $3 $4 $5 $6" >> "$HOME/st.log"
if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
[ "$1 $3 $4 $5 $6" = '--root --registry files roles --check' ]
"#;
const TMUX: &str = r#"#!/bin/sh
{
    printf '<%s>' "$@"
    echo " TMUX=${TMUX-unset} TMUX_PANE=${TMUX_PANE-unset}"
} >> "$HOME/tmux.log"
"#;
const LISTED: &str = "<-L><blue><list-sessions><-F><#{session_name}> TMUX=unset TMUX_PANE=unset\n";

const VISIBLE: &str = "shantytown: tmux sessions visible; confirm the intended pane with st --root <store> attach --no-start <agent>";
const UNVERIFIED: &str =
    "shantytown: session readiness unverified; check tmux -L blue list-sessions";

fn stub(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

/// Select a socket from inside another tmux server, then check the reported
/// readiness. `listing` ends the tmux stub; `None` leaves tmux uninstalled.
fn check_status(listing: Option<&str>, readiness: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    let bin = root.join("bin");
    for dir in [&store, &bin] {
        fs::create_dir(dir).unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    stub(&bin.join("st"), ST);
    if let Some(listing) = listing {
        stub(&bin.join("tmux"), &format!("{TMUX}{listing}\n"));
    }

    // Only the stubs are on PATH, so a missing tmux cannot reach a live one.
    let result = Command::new(env!("CARGO_BIN_EXE_tambo"))
        .current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &bin)
        .env("TMUX", "/other,1,2")
        .env("TMUX_PANE", "%7")
        .env("SHANTY_TMUX_SOCKET", "other")
        .args(["crew-socket", "--shanty-root"])
        .arg(&store)
        .args(["--tmux-socket", "blue"])
        .assert()
        .success();

    // The saved socket is verified whether or not any session is visible.
    let config = store.join("shantytown.toml");
    let stdout = String::from_utf8(result.get_output().stdout.clone()).unwrap();
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            &format!("shantytown: verified socket blue in {}", config.display()),
            readiness,
        ]
    );
    let saved: toml::Table = toml::from_str(&fs::read_to_string(config).unwrap()).unwrap();
    assert_eq!(saved["tmux"]["socket"].as_str(), Some("blue"));

    let calls = fs::read_to_string(root.join("tmux.log")).ok();
    assert_eq!(calls.as_deref(), listing.map(|_| LISTED));
    for call in fs::read_to_string(root.join("st.log")).unwrap().lines() {
        assert!(
            call.starts_with("--version") || call.ends_with("roles --check"),
            "unexpected st call: {call}"
        );
    }
}

#[test]
fn healthy_listing_reports_visible_sessions() {
    check_status(Some("echo demo"), VISIBLE);
}

#[test]
fn successful_empty_listing_reports_no_sessions() {
    check_status(
        Some("exit 0"),
        "shantytown: session readiness unverified; tmux listed no sessions on socket blue",
    );
}

#[test]
fn missing_tmux_leaves_readiness_unverified() {
    check_status(None, UNVERIFIED);
}

#[test]
fn failed_listing_leaves_readiness_unverified() {
    check_status(Some("echo 'no server running' >&2; exit 1"), UNVERIFIED);
    // Names printed before a failure do not count as a healthy listing.
    check_status(Some("echo demo; exit 1"), UNVERIFIED);
}
