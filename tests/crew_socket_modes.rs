#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

use assert_cmd::Command;

fn check_mode(original_mode: Option<u32>) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    if let Some(mode) = original_mode {
        fs::write(&config, "[tmux]\nhistory = 500\n").unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(mode)).unwrap();
    }

    let st = root.join("st");
    fs::write(
        &st,
        r#"#!/bin/sh -e
if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -f "$2/shantytown.toml"
"#,
    )
    .unwrap();
    fs::set_permissions(st, fs::Permissions::from_mode(0o700)).unwrap();

    // Only the child changes its umask. Even with no bits masked, creation
    // must request owner-only access.
    let mut cmd = Command::new("/bin/sh");
    cmd.current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &root)
        .args(["-c", r#"umask 000 && exec "$@""#, "sh"])
        .arg(env!("CARGO_BIN_EXE_tambo"))
        .args(["crew-socket", "--shanty-root"])
        .arg(&store)
        .args(["--tmux-socket", "blue"]);

    let mut configure = || {
        cmd.assert().success();
        let mode = config.metadata().unwrap().mode() & 0o7777;
        assert_eq!(mode, original_mode.unwrap_or(0o600), "mode {mode:o}");
        let entries: Vec<_> = fs::read_dir(&store)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries.as_slice(), std::slice::from_ref(&config));
        fs::read_to_string(&config).unwrap()
    };

    let saved = configure();
    let doc: toml::Table = toml::from_str(&saved).unwrap();
    assert_eq!(doc["tmux"]["socket"].as_str(), Some("blue"));
    if original_mode.is_some() {
        assert_eq!(doc["tmux"]["history"].as_integer(), Some(500));
    }
    assert_eq!(configure(), saved);
}

#[test]
fn preserves_existing_modes_on_write_and_repeat() {
    // Group reads are allowed, but group and other writes are rejected.
    for mode in [0o400, 0o440, 0o600] {
        check_mode(Some(mode));
    }
}

#[test]
fn creates_private_config_under_permissive_umask() {
    check_mode(None);
}
