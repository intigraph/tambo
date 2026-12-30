#![cfg(unix)]

use caboodle::{crew::configure_socket, model::ShantytownSetup};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const SHELL: [(&str, &str); 3] = [
    ("TMUX", "/unrelated/socket,123,0"),
    ("SHANTY_ROOT", "/unrelated/store"),
    ("SHANTY_TMUX_SOCKET", "unrelated"),
];
const ORIGINAL: &str = "# preserve this line\n[tmux]\n";
const PROPOSED: &str = "# preserve this line\n[tmux]\nsocket = \"demo\"\n";

const ST: &str = r#"#!/bin/sh
set -eu
if [ "$1" = --version ]; then
    echo "st $REVIEWED_VERSION"
    exit 0
fi
test "$#" -eq 6
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -d "$2/crew"
test -z "${TMUX+x}${SHANTY_ROOT+x}${SHANTY_TMUX_SOCKET+x}"
phase=proposal
if [ -f proposal.toml ]; then phase=readback; fi
/bin/cat "$2/shantytown.toml" > "$phase.toml"
/bin/cat store/shantytown.toml > "$phase.live"
printf '%s\n' "$2" >> roots
exit "$TAMBO_TEST_SOCKET_VALIDATOR_STATUS"
"#;

// Run the library in a child so we can inspect the validator's parent
// environment before and after configure_socket without changing the runner's.
#[test]
fn socket_environment() {
    if let Ok(status) = env::var("TAMBO_TEST_SOCKET_VALIDATOR_STATUS") {
        let setup = ShantytownSetup {
            root: env::current_dir().unwrap().join("store"),
            socket: "demo".into(),
        };
        for (key, value) in SHELL {
            assert_eq!(env::var(key).unwrap(), value);
        }
        let result = configure_socket(&setup);
        for (key, value) in SHELL {
            assert_eq!(env::var(key).unwrap(), value);
        }
        if status == "0" {
            result.unwrap();
        } else {
            assert!(result.unwrap_err().to_string().contains("st rejected"));
        }
        return;
    }

    check_validation("0");
    check_validation("17");
}

fn check_validation(status: &str) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    let store = dir.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    fs::write(&config, ORIGINAL).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
    let st = dir.join("st");
    fs::write(&st, ST).unwrap();
    fs::set_permissions(&st, fs::Permissions::from_mode(0o700)).unwrap();

    // Follow the private release pin without duplicating its value.
    let version = include_str!("../src/crew.rs")
        .lines()
        .find_map(|line| line.strip_prefix("const SHANTYTOWN_VERSION: &str = \""))
        .unwrap()
        .strip_suffix("\";")
        .unwrap();
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "socket_environment"])
        .current_dir(&dir)
        .env_clear()
        .envs(SHELL)
        .env("PATH", &dir)
        .env("TMPDIR", &dir)
        .env("REVIEWED_VERSION", version)
        .env("TAMBO_TEST_SOCKET_VALIDATOR_STATUS", status)
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");

    let read = |name| fs::read(dir.join(name)).unwrap();
    assert_eq!(read("proposal.toml"), PROPOSED.as_bytes());
    assert_eq!(read("proposal.live"), ORIGINAL.as_bytes());
    let roots = fs::read_to_string(dir.join("roots")).unwrap();
    assert_eq!(roots.lines().count(), if status == "0" { 2 } else { 1 });
    for root in roots.lines().map(Path::new) {
        assert_eq!(root.parent(), Some(dir.as_path()));
        assert_ne!(root, store);
        assert!(!root.try_exists().unwrap(), "scratch root leaked: {root:?}");
    }
    if status == "0" {
        assert_eq!(read("readback.toml"), PROPOSED.as_bytes());
        assert_eq!(read("readback.live"), PROPOSED.as_bytes());
        assert_eq!(fs::read(config).unwrap(), PROPOSED.as_bytes());
    } else {
        assert_eq!(fs::read(config).unwrap(), ORIGINAL.as_bytes());
    }
}
