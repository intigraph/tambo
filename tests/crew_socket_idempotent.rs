#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    time::UNIX_EPOCH,
};

use assert_cmd::Command;
use predicates::str::contains;

const CONFIG: &str = "# preferences
[startup]
mode   = 'lite'

[tmux]
history = 500
socket = 'blue' # chosen by hand
mouse = true

[profiles.dev]
colors = [ 'green','red' ]
";

/// Every call is logged, so a call the setup ignores still fails the test.
/// No tmux server is running, so starting one would be the tempting repair.
const TOOLS: [(&str, &str); 3] = [
    (
        "st",
        r#"if [ "$*" = --version ]; then echo 'st 0.4.0'; exit; fi
root=$2
[ "$1" = --root ]
[ "$root" != "$HOME/store" ]
[ -f "$root/shantytown.toml" ]
shift 2
echo "st --root scratch $*" >> "$HOME/calls""#,
    ),
    (
        "tmux",
        r#"echo "tmux $1 $2 $3" >> "$HOME/calls"
echo 'no server running' >&2
exit 1"#,
    ),
    ("sd", r#"echo "sd $*" >> "$HOME/calls""#),
];

#[test]
fn leaves_matching_private_config_alone_on_every_setup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let config = store.join("shantytown.toml");
    fs::write(&config, CONFIG).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
    // An old timestamp exposes in-place rewrites, even on coarse clocks.
    fs::File::open(&config)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();

    for (name, script) in TOOLS {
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

    let identity = || {
        let meta = config.symlink_metadata().unwrap();
        (
            (meta.dev(), meta.ino(), meta.nlink()),
            (meta.uid(), meta.gid(), meta.mode()),
            (meta.mtime(), meta.mtime_nsec()),
        )
    };
    let before = identity();
    let calls = root.join("calls");
    for run in ["first", "second"] {
        cmd.assert()
            .success()
            .stdout(contains("verified socket blue in "));

        assert_eq!(fs::read(&config).unwrap(), CONFIG.as_bytes(), "{run} setup");
        assert_eq!(identity(), before, "{run} setup");
        let entries: Vec<_> = fs::read_dir(&store)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries.as_slice(), std::slice::from_ref(&config));

        // Setup only checks a scratch copy and lists sessions. It starts no
        // session, opens no board and never points st at the store itself.
        let log = fs::read_to_string(&calls).unwrap();
        let mut seen: Vec<_> = log.lines().collect();
        seen.dedup();
        assert_eq!(
            seen,
            [
                "st --root scratch --registry files roles --check",
                "tmux -L blue list-sessions",
            ],
            "{run} setup"
        );
        fs::remove_file(&calls).unwrap();
    }
}
