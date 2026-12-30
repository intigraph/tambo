#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt};

use assert_cmd::Command;
use predicates::str::contains;

/// Selects `blue` twice. The saved file must be `original` plus `added`.
fn check_selection(original: &str, added: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    fs::write(&config, original).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();

    for (tool, script) in [
        (
            "st",
            r#"if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -f "$2/shantytown.toml""#,
        ),
        (
            "tmux",
            r#"test "$1 $2 $3" = "-L blue list-sessions"
echo demo"#,
        ),
    ] {
        let exe = root.join(tool);
        fs::write(&exe, format!("#!/bin/sh -e\n{script}\n")).unwrap();
        fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let mut expected: toml::Table = toml::from_str(original).unwrap();
    expected
        .entry("tmux")
        .or_insert_with(|| toml::Table::new().into())
        .as_table_mut()
        .unwrap()
        .insert("socket".into(), "blue".into());

    let mut select = || {
        Command::new(env!("CARGO_BIN_EXE_tambo"))
            .current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .env("PATH", &root)
            .args(["crew-socket", "--shanty-root"])
            .arg(&store)
            .args(["--tmux-socket", "blue"])
            .assert()
            .success()
            .stdout(contains("tmux sessions visible"));
        fs::read_to_string(&config).unwrap()
    };

    let saved = select();
    assert_eq!(toml::from_str::<toml::Table>(&saved).unwrap(), expected);
    assert_eq!(saved.matches(added).count(), 1, "{saved}");
    assert_eq!(saved.replacen(added, "", 1), original);
    assert_eq!(select(), saved);
}

#[test]
fn selects_socket_in_real_table_among_commented_headers() {
    check_selection(
        "# [tmux]
# socket = 'red'
[startup] # [tmux]
mode = 'lite' # tmux.socket = 'red'
label = '# [tmux]' # socket = 'blue'

  # [tmux] # disabled
[tmux] # socket = 'red'
history = 500 # socket = 'blue'
# [tmux.socket]
[profiles.dev] # [tmux]
socket = 'green' # [tmux] socket = 'red'
",
        "socket = \"blue\"\n",
    );
}

#[test]
fn adds_table_when_every_tmux_header_is_commented() {
    check_selection(
        "# [tmux]
# socket = 'blue'
[startup] # [tmux]
mode = 'lite' # socket = 'red'
#[tmux]
[profiles.dev] # tmux.socket = 'red'
socket = 'green' # [tmux]
",
        "\n[tmux]\nsocket = \"blue\"\n",
    );
}
