//! A present st whose version probe succeeds without naming st is unknown, not
//! absent or old. Managed setup must stop there, before any installer runs.
//! Offline: PATH holds only fixtures, and every installer is a sentinel.
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use assert_cmd::{assert::Assert, Command};
use caboodle::model::{CrewMode, Plan, ShantytownSetup};
use predicates::str::contains;

const SETTINGS: &str = "# keep\n[startup]\nmode = 'lite'\n";

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

struct Host {
    temp: tempfile::TempDir,
}

impl Host {
    /// An existing store and plan, an st with this version probe, and sentinels
    /// that log each installer call and fail.
    fn new(probe: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (bin, store) = (root.join("bin"), root.join("store"));
        fs::create_dir(&bin).unwrap();
        fs::create_dir(&store).unwrap();
        fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
        for tool in ["curl", "python3", "pip", "pip3", "uv", "cargo", "tar"] {
            script(
                &bin.join(tool),
                &format!("echo \"{tool} $*\" >> \"$HOME/calls\"; exit 22"),
            );
        }
        script(
            &bin.join("st"),
            &format!(
                "echo \"st $*\" >> \"$HOME/calls\"\n\
                 if [ \"$1\" = --version ]; then {probe}; exit; fi"
            ),
        );
        let config = store.join("shantytown.toml");
        fs::write(&config, SETTINGS).unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
        // A fixed old timestamp exposes same-content rewrites.
        fs::File::options()
            .write(true)
            .open(&config)
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        let host = Self { temp };
        host.plan();
        host
    }

    fn root(&self) -> PathBuf {
        self.temp.path().canonicalize().unwrap()
    }

    fn tambo(&self, args: &[&str]) -> Assert {
        let root = self.root();
        Command::new(env!("CARGO_BIN_EXE_tambo"))
            .current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .env("PATH", root.join("bin"))
            .args(args)
            .assert()
    }

    fn plan(&self) {
        let mut plan = Plan::for_crew(CrewMode::Shantytown);
        plan.crew.as_mut().unwrap().shantytown = Some(ShantytownSetup {
            root: self.root().join("store"),
            socket: "blue".into(),
        });
        plan.write(&self.root().join("caboodle-plan.toml")).unwrap();
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.root().join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Setup must stop at the version probe and leave the host as it was.
    fn assert_declined(&self, command: &str, reason: &str) {
        let config = self.root().join("store/shantytown.toml");
        let inode = config.metadata().unwrap().ino();
        self.tambo(&[command])
            .failure()
            .stderr(contains(
                "socket setup unsupported: present but its version is unreadable",
            ))
            .stderr(contains(reason))
            .stderr(contains("refusing to replace it"));
        assert_eq!(self.calls(), ["st --version"]);

        let meta = config.metadata().unwrap();
        assert_eq!(meta.ino(), inode);
        assert_eq!(meta.modified().unwrap(), UNIX_EPOCH);
        assert_eq!(fs::read_to_string(&config).unwrap(), SETTINGS);
        assert_eq!(names(&self.root().join("store")), ["shantytown.toml"]);
        // No state, installed runtime or linked binary in the private home.
        assert_eq!(
            names(&self.root()),
            ["bin", "caboodle-plan.toml", "calls", "store"]
        );
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn successful_probe_without_an_st_version_declines_setup() {
    for command in ["apply", "update"] {
        for (probe, reason) in [
            (":", "succeeded with empty output"),
            ("echo", "succeeded with empty output"),
            ("echo 'st 0.4.0' >&2", "succeeded with empty output"),
            ("echo 'usage: st'", "unrelated output \"usage: st\""),
            // Lower than the reviewed release, but not a version of st.
            ("echo 'other 0.3.9'", "unrelated output \"other 0.3.9\""),
        ] {
            Host::new(probe).assert_declined(command, reason);
        }
    }
}

#[test]
fn failed_probe_is_reported_as_a_failure_even_with_the_reviewed_version() {
    Host::new("echo 'st 0.4.0'; exit 42").assert_declined("apply", "st failed (exit status: 42)");
}

/// Controls: a version of st passes the gate, so the sentinels and the settings
/// checks above can observe what declining prevents.
#[test]
fn recognized_versions_reach_the_installers() {
    for probe in ["echo 'st 0.4.0'", "echo 'st 0.3.9'"] {
        let host = Host::new(probe);
        host.tambo(&["apply"])
            .failure()
            .stderr(contains("tool(s) failed to apply"));
        let calls = host.calls();
        assert_eq!(calls[0], "st --version", "{probe}");
        assert!(
            calls.iter().any(|call| call.starts_with("curl ")),
            "{probe}"
        );
    }
}

#[test]
fn reviewed_version_reaches_the_settings_write() {
    let host = Host::new("echo 'st 0.4.0'");
    let store = host.root().join("store");
    host.tambo(&[
        "crew-socket",
        "--shanty-root",
        store.to_str().unwrap(),
        "--tmux-socket",
        "blue",
    ])
    .success();
    let config = store.join("shantytown.toml");
    assert_ne!(config.metadata().unwrap().modified().unwrap(), UNIX_EPOCH);
    let saved = fs::read_to_string(config).unwrap();
    assert!(saved.starts_with(SETTINGS));
    assert!(saved.contains("socket = \"blue\""));
}
