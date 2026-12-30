#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

use assert_cmd::Command;
use predicates::str::contains;

const ORIGINAL: &str = "# local preferences\n[startup]\nmode = 'lite'\n";

fn private_dir(path: &Path) {
    fs::create_dir(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

/// Creates `parent/store/shantytown.toml` with the original settings.
fn tree(parent: &Path) {
    private_dir(parent);
    private_dir(&parent.join("store"));
    let config = parent.join("store/shantytown.toml");
    fs::write(&config, ORIGINAL).unwrap();
    fs::set_permissions(config, fs::Permissions::from_mode(0o640)).unwrap();
}

/// Identity and mode of the parent, store and config.
fn identity(parent: &Path) -> Vec<(u64, u64, u32)> {
    ["", "store", "store/shantytown.toml"]
        .iter()
        .map(|name| {
            let meta = parent.join(name).symlink_metadata().unwrap();
            (meta.dev(), meta.ino(), meta.mode())
        })
        .collect()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn assert_original(parent: &Path, expected: &[(u64, u64, u32)]) {
    assert_eq!(identity(parent), expected);
    assert_eq!(names(parent), ["store"]);
    assert_eq!(names(&parent.join("store")), ["shantytown.toml"]);
    assert_eq!(
        fs::read_to_string(parent.join("store/shantytown.toml")).unwrap(),
        ORIGINAL
    );
}

#[test]
fn refuses_replaced_parent_with_identical_config_until_restored() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let [bin, scratch, parent, moved, replacement] =
        ["bin", "scratch", "parent", "moved", "replacement"].map(|name| root.join(name));
    private_dir(&bin);
    private_dir(&scratch);
    tree(&parent);
    tree(&replacement);
    let original_id = identity(&parent);
    let replacement_id = identity(&replacement);
    for (a, b) in original_id.iter().zip(&replacement_id) {
        assert_ne!(a, b, "the two trees must be distinct");
    }

    // Validation runs synchronously between inspection and publication, so the
    // swap always lands after the store has been opened and read.
    for (name, script) in [
        (
            "st",
            r#"if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
echo check >> calls
command -p cp "$2/shantytown.toml" proposal
if [ -n "$SWAP" ]; then
    command -p mv parent moved
    command -p mv replacement parent
fi"#,
        ),
        (
            "tmux",
            "test \"$1 $2 $3\" = '-L blue list-sessions'\necho tmux >> calls\necho demo",
        ),
    ] {
        let exe = bin.join(name);
        fs::write(&exe, format!("#!/bin/sh -e\n{script}\n")).unwrap();
        fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tambo"));
    cmd.current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &scratch)
        .env("PATH", &bin)
        .env("SWAP", "1")
        .args(["crew-socket", "--shanty-root"])
        .arg(parent.join("store"))
        .args(["--tmux-socket", "blue"]);
    cmd.assert()
        .failure()
        .stderr(contains("Shantytown store changed during setup"));

    // The proposal passed its only check, but reached neither tree.
    let calls = root.join("calls");
    let proposal = root.join("proposal");
    assert_eq!(fs::read_to_string(&calls).unwrap(), "check\n");
    let expected = format!("{ORIGINAL}\n[tmux]\nsocket = 'blue'\n");
    let expected = toml::from_str::<toml::Table>(&expected).unwrap();
    let parse =
        |path: &Path| toml::from_str::<toml::Table>(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(parse(&proposal), expected);
    assert_original(&moved, &original_id);
    assert_original(&parent, &replacement_id);
    assert!(names(&scratch).is_empty());

    fs::rename(&parent, &replacement).unwrap();
    fs::rename(&moved, &parent).unwrap();
    fs::remove_file(&calls).unwrap();
    cmd.env_remove("SWAP").assert().success();

    // One check precedes publication; verification repeats it afterwards.
    assert_eq!(fs::read_to_string(&calls).unwrap(), "check\ncheck\ntmux\n");
    let config = parent.join("store/shantytown.toml");
    assert_eq!(parse(&config), expected);
    assert!(fs::read_to_string(&config).unwrap().starts_with(ORIGINAL));
    // Publishing replaces only the config inode and keeps its mode.
    let restored_id = identity(&parent);
    assert_eq!(restored_id[..2], original_id[..2]);
    assert_eq!(restored_id[2].2, original_id[2].2);
    assert_eq!(names(&parent.join("store")), ["shantytown.toml"]);
    assert_original(&replacement, &replacement_id);
    assert!(names(&scratch).is_empty());
}
