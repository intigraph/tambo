#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::UNIX_EPOCH,
};

use assert_cmd::Command;
use predicates::str::contains;

fn fixture(original: &str) -> (tempfile::TempDir, Command) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let path = store.join("shantytown.toml");
    fs::write(&path, original).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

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

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tambo"));
    cmd.current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &root)
        .args(["crew-socket", "--shanty-root"])
        .arg(store)
        .args(["--tmux-socket", "blue"]);
    (temp, cmd)
}

fn assert_unchanged(path: &Path, expected: &str, run: impl FnOnce()) {
    // Detect both replacement and in-place rewrites, even on coarse clocks.
    let file = fs::File::open(path).unwrap();
    file.set_modified(UNIX_EPOCH).unwrap();
    let before = file.metadata().unwrap();
    run();
    let after = path.metadata().unwrap();
    assert_eq!(fs::read(path).unwrap(), expected.as_bytes());
    assert_eq!(after.mode(), before.mode());
    assert_eq!(after.ino(), before.ino());
    assert_eq!(after.modified().unwrap(), before.modified().unwrap());
}

fn check_selection(tmux: &str) {
    let original = format!("# preferences\n{tmux} # keep this\n[startup]\nmode = 'lite'\n");
    let (temp, mut cmd) = fixture(&original);
    let path = temp.path().join("store/shantytown.toml");
    cmd.assert()
        .success()
        .stdout(contains("tmux sessions visible"));

    let saved = fs::read_to_string(&path).unwrap();
    let mut expected: toml::Table = toml::from_str(&original).unwrap();
    expected["tmux"]
        .as_table_mut()
        .unwrap()
        .insert("socket".into(), "blue".into());
    assert_eq!(toml::from_str::<toml::Table>(&saved).unwrap(), expected);
    assert!(saved.contains("# preferences"));
    assert!(saved.contains("# keep this"));
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o640);
    assert_unchanged(&path, &saved, || {
        cmd.assert().success();
    });
}

#[test]
fn selects_socket_once_in_inline_table() {
    check_selection("tmux = { history = 500, mouse = true }");
}

#[test]
fn selects_socket_once_with_dotted_keys() {
    check_selection("tmux.history = 500\ntmux.mouse = true");
}

#[test]
fn selects_root_socket_once_despite_multiline_literal_example() {
    check_selection(
        "example = '''
[tmux]
socket = 'red'
'''
[tmux]
history = 500",
    );
}

const NESTED_SOCKET: &str = "# tmux.socket = 'disabled'\n[profiles.dev]\ntmux.socket = 'green'\n";

#[test]
fn selects_root_socket_once_despite_nested_and_commented_keys() {
    let (temp, mut cmd) = fixture(NESTED_SOCKET);
    let path = temp.path().join("store/shantytown.toml");
    cmd.assert()
        .success()
        .stdout(contains("tmux sessions visible"));

    let saved = fs::read_to_string(&path).unwrap();
    let parsed: toml::Table = toml::from_str(&saved).unwrap();
    assert_eq!(parsed["tmux"]["socket"].as_str(), Some("blue"));
    assert_eq!(
        parsed["profiles"]["dev"]["tmux"]["socket"].as_str(),
        Some("green")
    );
    assert_eq!(saved.matches(NESTED_SOCKET).count(), 1);
    assert_unchanged(&path, &saved, || {
        cmd.assert().success();
    });
}

#[test]
fn refuses_root_conflict_alongside_nested_and_commented_keys_without_writing() {
    let original = format!("tmux.socket = 'red'\n{NESTED_SOCKET}");
    let (temp, mut cmd) = fixture(&original);
    let path = temp.path().join("store/shantytown.toml");
    assert_unchanged(&path, &original, || {
        cmd.assert()
            .failure()
            .stderr(contains("conflicting [tmux] socket"));
    });
}

#[test]
fn refuses_conflicting_sockets_and_non_tables_without_writing() {
    for (input, error) in [
        (
            "tmux = { socket = 'red', mouse = true }",
            "conflicting [tmux] socket",
        ),
        ("tmux.socket = 'red'", "conflicting [tmux] socket"),
        ("tmux = false", "expected a [tmux] table"),
    ] {
        let original = format!("# preferences\n{input} # keep this\n");
        let (temp, mut cmd) = fixture(&original);
        let path = temp.path().join("store/shantytown.toml");
        assert_unchanged(&path, &original, || {
            cmd.assert().failure().stderr(contains(error));
        });
    }
}

fn check_parse_refusal_and_retry(tmux: &str) {
    let preferences = "[startup]\nmode = 'lite'\n";
    let original = format!("{preferences}{tmux}\nhistory = 500\n");
    let (temp, mut cmd) = fixture(&original);
    let store = temp.path().join("store");
    let path = store.join("shantytown.toml");
    let entries = |dir: &Path| {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let before = (entries(temp.path()), entries(&store));

    assert_unchanged(&path, &original, || {
        cmd.assert()
            .failure()
            .stderr(contains("invalid Shantytown TOML"));
    });
    assert_eq!((entries(temp.path()), entries(&store)), before);

    // Fix the table by hand and leave socket selection to the retry.
    fs::write(&path, format!("{preferences}[tmux]\nhistory = 500\n")).unwrap();
    cmd.assert()
        .success()
        .stdout(contains("tmux sessions visible"));
    let saved: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["tmux"]["socket"].as_str(), Some("blue"));
    assert_eq!(saved["tmux"]["history"].as_integer(), Some(500));
    assert_eq!(saved["startup"]["mode"].as_str(), Some("lite"));
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o640);
    assert_eq!((entries(temp.path()), entries(&store)), before);
}

#[test]
fn refuses_truncated_table_until_corrected() {
    check_parse_refusal_and_retry("[tmux");
}

#[test]
fn refuses_duplicate_socket_keys_until_corrected() {
    check_parse_refusal_and_retry("[tmux]\nsocket = 'blue'\nsocket = 'blue'");
}

const ESCAPED_SOCKET: &str = r#""sock\u0065t""#;

fn quoted_socket(key: &str, value: &str) -> String {
    format!(
        r#"# preferences
["tmux"]
{key} = '{value}' # keep this
history = 500
[startup]
mode = 'lite'
"#
    )
}

#[test]
fn preserves_matching_quoted_socket_on_both_selections() {
    for key in [r#""socket""#, ESCAPED_SOCKET] {
        let original = quoted_socket(key, "blue");
        let (temp, mut cmd) = fixture(&original);
        let path = temp.path().join("store/shantytown.toml");
        for _ in 0..2 {
            assert_unchanged(&path, &original, || {
                cmd.assert()
                    .success()
                    .stdout(contains("tmux sessions visible"));
            });
        }
    }
}

#[test]
fn refuses_conflicting_escaped_socket_until_corrected() {
    let original = quoted_socket(ESCAPED_SOCKET, "red");
    let (temp, mut cmd) = fixture(&original);
    let path = temp.path().join("store/shantytown.toml");
    assert_unchanged(&path, &original, || {
        cmd.assert()
            .failure()
            .stderr(contains("conflicting [tmux] socket"));
    });

    let corrected = quoted_socket(ESCAPED_SOCKET, "blue");
    fs::write(&path, &corrected).unwrap();
    assert_unchanged(&path, &corrected, || {
        cmd.assert()
            .success()
            .stdout(contains("tmux sessions visible"));
    });
}

#[test]
fn refuses_equivalent_socket_spellings_as_duplicate_keys() {
    check_parse_refusal_and_retry(&format!(
        "[\"tmux\"]\nsocket = 'blue'\n{ESCAPED_SOCKET} = 'blue'"
    ));
}
