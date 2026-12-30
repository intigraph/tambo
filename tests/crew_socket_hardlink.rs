#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn refuses_hard_linked_settings_then_selects_socket_after_unlink() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    let alias = store.join("second.toml");
    let original = "[tmux]\nhistory = 500\n[startup]\nmode = 'lite'\n";
    fs::write(&config, original).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o640)).unwrap();
    fs::hard_link(&config, &alias).unwrap();
    let before = config.metadata().unwrap();
    assert_eq!(before.nlink(), 2);

    for (name, script) in [
        (
            "st",
            r#"if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -f "$2/shantytown.toml"
: > "$HOME/validated""#,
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

    cmd.assert()
        .failure()
        .stderr(contains("hard links on shantytown.toml"));
    assert!(!root.join("validated").exists());
    for path in [&config, &alias] {
        let after = path.symlink_metadata().unwrap();
        assert_eq!((after.dev(), after.ino()), (before.dev(), before.ino()));
        assert_eq!(after.nlink(), 2);
        assert_eq!(after.mode(), before.mode());
        assert_eq!(fs::read(path).unwrap(), original.as_bytes());
    }

    fs::remove_file(&alias).unwrap();
    cmd.assert()
        .success()
        .stdout(contains("tmux sessions visible"));
    assert!(root.join("validated").is_file());
    let saved: toml::Table = toml::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(saved["tmux"]["socket"].as_str(), Some("blue"));
    assert_eq!(saved["tmux"]["history"].as_integer(), Some(500));
    assert_eq!(saved["startup"]["mode"].as_str(), Some("lite"));
}
