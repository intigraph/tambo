#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::UNIX_EPOCH,
};

use assert_cmd::Command;
use predicates::str::contains;

fn unchanged(path: &Path) -> impl Fn() + '_ {
    let file = fs::File::open(path).unwrap();
    file.set_modified(UNIX_EPOCH).unwrap();
    let before = file.metadata().unwrap();
    let contents = fs::read(path).unwrap();
    move || {
        let after = path.symlink_metadata().unwrap();
        assert_eq!(after.ino(), before.ino());
        assert_eq!(after.mode(), before.mode());
        assert_eq!(after.modified().unwrap(), before.modified().unwrap());
        assert_eq!(fs::read(path).unwrap(), contents);
    }
}

fn check_legacy_selector(original: Option<&str>) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    if let Some(text) = original {
        fs::write(&config, text).unwrap();
    }
    let settings = store.join("settings");
    fs::create_dir(&settings).unwrap();
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o700)).unwrap();
    let legacy = settings.join("tmux-socket");
    fs::write(&legacy, "red\n").unwrap();
    let validated = root.join("validated");

    for (name, script) in [
        (
            "st",
            r#"if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
: > "$HOME/validated"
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
        let exe = root.join(name);
        fs::write(&exe, format!("#!/bin/sh -e\n{script}\n")).unwrap();
        fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tambo"));
    cmd.current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &root)
        .args(["crew-socket", "--shanty-root"])
        .arg(&store)
        .args(["--tmux-socket", "blue"]);

    let check_config = original.map(|_| unchanged(&config));
    let check_conflict = unchanged(&legacy);
    cmd.assert()
        .failure()
        .stderr(contains("conflicting settings/tmux-socket"));
    assert!(!validated.try_exists().unwrap());
    check_conflict();
    if let Some(check) = &check_config {
        check();
    } else {
        assert!(!config.try_exists().unwrap());
    }

    fs::write(&legacy, "blue\n").unwrap();
    let check_legacy = unchanged(&legacy);
    cmd.assert()
        .success()
        .stdout(contains("tmux sessions visible"));
    assert!(validated.is_file());
    check_legacy();
    if let Some(check) = check_config {
        check();
    }
    let saved: toml::Table = toml::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(saved["tmux"]["socket"].as_str(), Some("blue"));

    let check_saved = unchanged(&config);
    cmd.assert().success();
    check_saved();
    check_legacy();
}

#[test]
fn matching_toml_does_not_mask_conflicting_legacy_socket() {
    check_legacy_selector(Some("# keep preferences\n[tmux]\nsocket = 'blue'\n"));
}

#[test]
fn conflicting_legacy_socket_prevents_toml_creation() {
    check_legacy_selector(None);
}
