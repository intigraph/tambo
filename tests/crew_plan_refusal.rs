#![cfg(unix)]

use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use assert_cmd::{assert::Assert, Command};
use caboodle::model::{CrewMode, Plan, ShantytownSetup};

const SOCKET: &str = "_Blue-2.test";
const STATE: &str = r#"{"schema_version":1,"tools":{}}"#;
const BAD_ROOT: &str = "select an absolute Shantytown store directory without ..";
const BAD_SOCKET: &str = "expected a named tmux socket";

// Every stub logs its call. Only st succeeds, so no other tool can converge.
const STUB: &str = r#"#!/bin/sh
echo "${0##*/} $*" >> "$HOME/tools.log"
[ "${0##*/}" = st ] || exit 1
if [ "$1" = --version ]; then echo 'st 0.4.0'; fi
"#;

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    saved: Plan,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for name in ["store", "bin"] {
            let dir = root.join(name);
            fs::create_dir(&dir).unwrap();
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for tool in ["st", "tmux", "quipu", "cy", "bobbin", "yupana", "dp"] {
            let path = root.join("bin").join(tool);
            fs::write(&path, STUB).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(root.join("state.json"), STATE).unwrap();

        let mut saved = Plan::for_crew(CrewMode::Shantytown);
        saved.crew.as_mut().unwrap().shantytown = Some(ShantytownSetup {
            root: root.join("store"),
            socket: SOCKET.into(),
        });
        saved.write(&root.join("plan.toml")).unwrap();
        Self {
            _temp: temp,
            root,
            saved,
        }
    }

    fn plan(&self) -> PathBuf {
        self.root.join("plan.toml")
    }

    /// Edit one `key = "value"` line of the saved plan, as a hand edit would.
    fn replace(&self, from: &str, to: &str) {
        let text = fs::read_to_string(self.plan()).unwrap();
        assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
        fs::write(self.plan(), text.replace(from, to)).unwrap();
    }

    // Only the stubs are on PATH, so nothing here can reach an installed tool.
    fn apply(&self) -> Assert {
        Command::new(env!("CARGO_BIN_EXE_tambo"))
            .current_dir(&self.root)
            .env_clear()
            .env("HOME", &self.root)
            .env("TMPDIR", &self.root)
            .env("PATH", self.root.join("bin"))
            .args(["apply", "--skip-install", "--plan", "plan.toml"])
            .args(["--state", "state.json"])
            .assert()
    }
}

fn files(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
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

fn check_refused(edit: impl Fn(&Fixture), reason: &str) {
    let fixture = Fixture::new();
    edit(&fixture);
    let error = format!("{:#}", Plan::read(&fixture.plan()).unwrap_err());
    assert!(error.contains(reason), "{error}");

    let before = files(&fixture.root);
    fixture
        .apply()
        .failure()
        .stderr(predicates::str::contains(reason));
    // An unchanged tree also means that no stub wrote tools.log.
    assert_eq!(files(&fixture.root), before);
}

#[test]
fn accepts_absolute_store_and_mixed_punctuation_socket() {
    let fixture = Fixture::new();
    assert_eq!(Plan::read(&fixture.plan()).unwrap(), fixture.saved);

    // The stubbed tools cannot converge, but the plan itself gets that far.
    fixture.apply().failure();
    let log = fs::read_to_string(fixture.root.join("tools.log")).unwrap();
    assert!(log.starts_with("st --version\n"), "{log}");
    let state = fs::read_to_string(fixture.root.join("state.json")).unwrap();
    assert_ne!(state, STATE);
}

#[test]
fn refuses_unsafe_store_paths() {
    for bad in ["/", "{store}/..", "{store}/../store"] {
        check_refused(
            |fixture| {
                let store = fixture.root.join("store").display().to_string();
                let bad = bad.replace("{store}", &store);
                fixture.replace(&format!("root = {store:?}"), &format!("root = {bad:?}"));
            },
            BAD_ROOT,
        );
    }
}

#[test]
fn refuses_malformed_sockets() {
    for bad in [".blue", "..", "-blue", "-L", "blue/green", "blue:0"] {
        check_refused(
            |fixture| {
                fixture.replace(
                    &format!("socket = {SOCKET:?}"),
                    &format!("socket = {bad:?}"),
                )
            },
            BAD_SOCKET,
        );
    }
}

#[test]
fn refuses_unknown_setup_field() {
    check_refused(
        |fixture| {
            let socket = format!("socket = {SOCKET:?}");
            fixture.replace(&socket, &format!("{socket}\npane = \"main\""));
        },
        "unknown field `pane`",
    );
}
