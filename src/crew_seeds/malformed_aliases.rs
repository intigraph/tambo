//! A malformed alias must stop selection even when its pair is valid.
use std::{fs, os::unix::fs::MetadataExt, path::Path};

use super::{apply, recovery::recording_sd, verify, Board, Location, PREFIX, STORE, URL};

const MALFORMED: [&str; 5] = ["''", "\" \\t\"", "7", "false", "['team']"];

fn check_pair(pair: [&str; 2], location: impl Fn(&Path) -> Location) {
    for invalid_key in pair {
        for malformed in MALFORMED {
            for explicit in [false, true] {
                check_repair(pair, invalid_key, malformed, &location, explicit);
            }
        }
    }
}

fn check_repair(
    pair: [&str; 2],
    invalid_key: &str,
    malformed: &str,
    location: impl Fn(&Path) -> Location,
    explicit: bool,
) {
    let case = format!("{invalid_key}={malformed}, explicit={explicit}");
    let dir = tempfile::tempdir().unwrap();
    let (sd, called) = recording_sd(dir.path(), "ok");
    let root = dir.path().join("crew");
    fs::create_dir(&root).unwrap();
    let config = root.join("shantytown.toml");
    let store = dir.path().join("existing.db");
    fs::write(&store, b"existing").unwrap();

    let board = Board {
        prefix: "team".into(),
        graph: "urn:example:team".into(),
        location: location(&store),
    };
    let requested = explicit.then_some(&board);

    // Leave out SHANTY_BACKEND so an accepted selection has a key to persist.
    let mut env = String::from("# keep\n[env]\nOTHER  = 'x' # keep spacing\n");
    let mut invalid_line = String::new();
    let mut valid_line = String::new();
    for (key, setting) in board.settings() {
        if key == "SHANTY_BACKEND" {
            continue;
        }
        let line = format!("{key} = '{setting}'\n");
        if key == invalid_key {
            invalid_line = format!("{key} = {malformed}\n");
            valid_line = line;
            env.push_str(&invalid_line);
        } else {
            env.push_str(&line);
        }
    }
    let other = format!("\n[other]\n{} = 7\n{} = ''\n", pair[0], pair[1]);
    let original = format!("{env}{other}");
    fs::write(&config, &original).unwrap();
    let inode = config.metadata().unwrap().ino();

    let assert_no_side_effects = || {
        assert!(!called.try_exists().unwrap(), "{case}: sd was invoked");
        assert_eq!(fs::read(&store).unwrap(), b"existing", "{case}");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "{case}");
    };

    for _ in 0..2 {
        let error = apply(&root, requested, &sd).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("invalid [env] {invalid_key}"),
            "{case}"
        );
        assert_eq!(fs::read_to_string(&config).unwrap(), original, "{case}");
        assert_eq!(config.metadata().unwrap().ino(), inode, "{case}");
        assert_no_side_effects();
    }

    let corrected_env = env.replace(&invalid_line, &valid_line);
    fs::write(&config, format!("{corrected_env}{other}")).unwrap();
    assert_eq!(apply(&root, requested, &sd).unwrap(), board, "{case}");
    let installed = format!("{corrected_env}SHANTY_BACKEND = \"seeds\"\n{other}");
    assert_eq!(fs::read_to_string(&config).unwrap(), installed, "{case}");
    assert_no_side_effects();

    let inode = config.metadata().unwrap().ino();
    for requested in [None, Some(&board)] {
        assert_eq!(apply(&root, requested, &sd).unwrap(), board, "{case}");
        assert_eq!(fs::read_to_string(&config).unwrap(), installed, "{case}");
        assert_eq!(config.metadata().unwrap().ino(), inode, "{case}");
        assert_no_side_effects();
    }
    assert_eq!(verify(&root, None).unwrap(), board, "{case}");
}

#[test]
fn malformed_prefix_alias_is_refused_until_corrected() {
    check_pair(PREFIX, |store| Location::Store(store.into()));
}

#[test]
fn malformed_store_alias_is_refused_until_corrected() {
    check_pair(STORE, |store| Location::Store(store.into()));
}

#[test]
fn malformed_remote_url_alias_is_refused_until_corrected() {
    check_pair(URL, |_| Location::Quipu("https://example.invalid".into()));
}
