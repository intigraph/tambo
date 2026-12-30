#![cfg(unix)]

use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use assert_cmd::{assert::Assert, Command};

/// Every path under a directory, with the contents of each file.
type Files = BTreeMap<PathBuf, Option<Vec<u8>>>;

const SOCKET: &str = "_Blue-2.test";
const STATE: &str = r#"{"schema_version":1,"tools":{}}"#;
const BAD_ROOT: &str = "select an absolute Shantytown store directory without ..";
const BAD_SOCKET: &str = "expected a named tmux socket";

// `setup` is the body of the [crew.shantytown] table.
fn plan(setup: &str) -> String {
    format!(
        r#"schema_version = 1
profile = "crew"
tools = ["quipu", "camayoc", "bobbin"]

[crew]
mode = "shantytown"
durable_owner = "shantytown"
routing = "single-owner"

[crew.shantytown]
{setup}

[crew.policy]
identity_source = "quipu"
tools = ["quipu", "camayoc", "bobbin"]
"#
    )
}

// Every stub logs its call. Only st succeeds, so no other tool can converge.
// The config that st is asked to check is logged too.
const STUB: &str = r#"#!/bin/sh
echo "${0##*/} $1" >> "$HOME/tools.log"
[ "${0##*/}" = st ] || exit 1
if [ "$1" = --version ]; then echo 'st 0.4.0'; exit; fi
while read -r line; do echo "$line"; done < "$2/shantytown.toml" >> "$HOME/tools.log"
"#;

fn files(dir: &Path) -> Files {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
            found.insert(path, None);
        } else {
            let body = fs::read(&path).unwrap();
            found.insert(path, Some(body));
        }
    }
    found
}

/// Save a plan with this setup table, where `{store}` is an existing store,
/// then apply it. `check` gets the result, the directory and its old contents.
fn apply(setup: &str, check: impl Fn(Assert, &Path, Files)) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    let bin = root.join("bin");
    for dir in [&store, &bin] {
        fs::create_dir(dir).unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let config = store.join("shantytown.toml");
    fs::write(&config, "# keep\n").unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
    for tool in ["st", "tmux", "quipu", "cy", "bobbin"] {
        let path = bin.join(tool);
        fs::write(&path, STUB).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::write(root.join("state.json"), STATE).unwrap();
    let setup = setup.replace("{store}", store.to_str().unwrap());
    fs::write(root.join("plan.toml"), plan(&setup)).unwrap();

    let before = files(&root);
    // Only the stubs are on PATH, so nothing here can reach an installed tool.
    let result = Command::new(env!("CARGO_BIN_EXE_tambo"))
        .current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("PATH", &bin)
        .args(["apply", "--skip-install", "--plan", "plan.toml"])
        .args(["--state", "state.json"])
        .assert();
    check(result, &root, before);
}

fn check_refused(setup: &str, reason: &str) {
    apply(setup, |result, root, before| {
        result.failure().stderr(predicates::str::contains(reason));
        // An unchanged tree also means that no stub wrote tools.log.
        assert_eq!(files(root), before, "{setup}");
    });
}

#[test]
fn accepts_absolute_store_and_mixed_punctuation_socket() {
    let setup = format!("root = \"{{store}}\"\nsocket = \"{SOCKET}\"");
    apply(&setup, |result, root, _| {
        // The stubbed tools cannot converge, but the plan itself gets that far.
        result
            .failure()
            .stderr(predicates::str::contains("tool(s) failed to apply"));
        let log = fs::read_to_string(root.join("tools.log")).unwrap();
        assert!(log.starts_with("st --version\nst --root\n"), "{log}");
        // The checked config combines the saved store's file and the socket.
        assert!(log.contains("# keep\n"), "{log}");
        assert!(log.contains(&format!("socket = \"{SOCKET}\"\n")), "{log}");
        let state = fs::read_to_string(root.join("state.json")).unwrap();
        assert_ne!(state, STATE);
    });
}

#[test]
fn refuses_unsafe_store_paths() {
    for bad in ["/", "{store}/..", "{store}/../store"] {
        check_refused(
            &format!("root = \"{bad}\"\nsocket = \"{SOCKET}\""),
            BAD_ROOT,
        );
    }
}

#[test]
fn refuses_malformed_sockets() {
    for bad in [".blue", "..", "-blue", "-L", "blue/green", "blue:0"] {
        check_refused(
            &format!("root = \"{{store}}\"\nsocket = \"{bad}\""),
            BAD_SOCKET,
        );
    }
}

#[test]
fn refuses_unknown_setup_field() {
    check_refused(
        &format!("root = \"{{store}}\"\nsocket = \"{SOCKET}\"\npane = \"main\""),
        "unknown field `pane`",
    );
}
