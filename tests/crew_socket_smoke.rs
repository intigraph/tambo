#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt};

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
    // A spaced TMPDIR also covers the sandbox, its HOME and its PATH.
    let tmpdir = temp.path().join("spaced tmp");
    fs::create_dir(&tmpdir).unwrap();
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

/// Replace one line of the fixture so that a changed fixture cannot make a
/// fault silently disappear.
fn faulty(from: &str, to: &str) -> String {
    assert_eq!(ST.matches(from).count(), 1);
    ST.replace(from, to)
}

#[test]
fn reconnects_with_spaced_store_path() {
    smoke(ST).success().stdout(contains(
        "<-L><example-pool><attach-session><-t><demo-pane>",
    ));
}

#[test]
fn rejects_joined_target_argument() {
    smoke(&faulty("-t demo-pane", "'-t demo-pane'")).failure();
}
