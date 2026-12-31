#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use assert_cmd::Command;
use predicates::str::contains;

const ST: &str = r#"#!/bin/sh -e
if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
[ "$1 $3 $4 $5 $6" = '--root --registry files roles --check' ]
"#;
// Logs its own path, each argument in brackets, and the server it inherits.
const TMUX: &str = r#"#!/bin/sh
{
    printf '<%s>' "$0" "$@"
    echo " TMUX=${TMUX-unset}"
} >> "$HOME/tmux.log"
echo demo
"#;

fn private_dir(path: PathBuf) -> PathBuf {
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn stub(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

/// Select `socket` twice with both tools in a directory with spaces, then
/// check every tmux call.
fn check_argv(socket: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = private_dir(root.join("store"));
    let bin = private_dir(root.join("private fake tools"));
    let tmux = bin.join("tmux");
    stub(&bin.join("st"), ST);
    stub(&tmux, TMUX);

    // The first run saves the socket and the second reads it back. Only the
    // stubs are on PATH, so neither run can reach a live server.
    for _ in 0..2 {
        Command::new(env!("CARGO_BIN_EXE_tambo"))
            .current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .env("PATH", &bin)
            .env("TMUX", root.join("default,1,0"))
            .args(["crew-socket", "--shanty-root"])
            .arg(&store)
            .args(["--tmux-socket", socket])
            .assert()
            .success()
            .stdout(contains("tmux sessions visible"));
    }

    // The whole log must match, so a call without -L, which would go to the
    // default or inherited server, fails here too.
    let call = format!(
        "<{}><-L><{socket}><list-sessions><-F><#{{session_name}}> TMUX=unset\n",
        tmux.display()
    );
    assert_eq!(
        fs::read_to_string(root.join("tmux.log")).unwrap(),
        call.repeat(2)
    );
}

#[test]
fn passes_every_supported_character_in_one_argument() {
    check_argv("Team_2.blue-green");
}

#[test]
fn passes_a_socket_named_like_a_tmux_command() {
    check_argv("list-sessions");
}
