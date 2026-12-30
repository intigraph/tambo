#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt};

use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn refuses_concurrent_edit_and_retries_with_updated_config() {
    check_concurrent_write(Some("# local preferences\n"));
}

#[test]
fn refuses_concurrent_creation_and_retries_with_new_config() {
    check_concurrent_write(None);
}

fn check_concurrent_write(original: Option<&str>) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    if let Some(text) = original {
        fs::write(&config, text).unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o640)).unwrap();
    }

    // Validation runs synchronously after inspection and before persistence.
    // Write to the real store while st is checking the scratch proposal.
    for (name, script) in [
        (
            "st",
            r#"if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -f "$2/shantytown.toml"
if [ -n "$EDIT" ]; then
    umask 027
    printf '%s' "$EDIT" >> store/shantytown.toml
fi"#,
        ),
        (
            "tmux",
            "test \"$1 $2 $3\" = '-L blue list-sessions'\necho demo",
        ),
    ] {
        let exe = root.join(name);
        fs::write(&exe, format!("#!/bin/sh -e\n{script}\n")).unwrap();
        fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let edit = "[startup]\nmode = 'lite'\n";
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tambo"));
    cmd.current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &root)
        .env("EDIT", edit)
        .args(["crew-socket", "--shanty-root"])
        .arg(&store)
        .args(["--tmux-socket", "blue"]);

    let assert_clean = || {
        assert_eq!(fs::read_dir(&store).unwrap().count(), 1);
        assert_eq!(
            config.metadata().unwrap().permissions().mode() & 0o777,
            0o640
        );
    };
    cmd.assert()
        .failure()
        .stderr(contains("Shantytown configuration changed during setup"));
    let competing = format!("{}{edit}", original.unwrap_or_default());
    assert_eq!(fs::read(&config).unwrap(), competing.as_bytes());
    assert_clean();

    cmd.env_remove("EDIT").assert().success();
    assert_clean();
    let saved = fs::read_to_string(config).unwrap();
    assert!(saved.contains(&competing));
    let expected = format!("{competing}\n[tmux]\nsocket = 'blue'\n");
    assert_eq!(
        toml::from_str::<toml::Table>(&saved).unwrap(),
        toml::from_str::<toml::Table>(&expected).unwrap()
    );
}
