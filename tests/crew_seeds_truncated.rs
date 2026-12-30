//! A damaged local store must not disturb the persisted Seeds selection.
//! Offline: the store is a fixture and the recording sd only notes that it ran.
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::UNIX_EPOCH,
};

use caboodle::crew_seeds::{apply, verify, Board, Location};

const CONTENTS: &[u8] = b"existing board";

/// Select a store, let `damage` replace it, then require refusal until it is restored.
fn check_damaged_store(damage: impl FnOnce(&Path), assert_damaged: impl Fn(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("crew");
    let config = root.join("shantytown.toml");
    let store = dir.path().join("existing.db");
    let backup = dir.path().join("backup.db");
    let called = dir.path().join("sd-called");
    let sd = dir.path().join("sd");
    fs::write(&sd, "#!/bin/sh\n: > \"${0%/*}/sd-called\"\nexit 1\n").unwrap();
    fs::set_permissions(&sd, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&store, CONTENTS).unwrap();

    let board = Board {
        prefix: "team".into(),
        graph: "urn:example:team".into(),
        location: Location::Store(store.clone()),
    };
    assert_eq!(apply(&root, Some(&board), &sd).unwrap(), board);
    let selected = fs::read(&config).unwrap();
    // A fixed old timestamp exposes same-content rewrites.
    fs::File::options()
        .write(true)
        .open(&config)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    let inode = config.metadata().unwrap().ino();
    let assert_selection_unchanged = || {
        let metadata = config.metadata().unwrap();
        assert_eq!(metadata.ino(), inode);
        assert_eq!(metadata.modified().unwrap(), UNIX_EPOCH);
        assert_eq!(fs::read(&config).unwrap(), selected);
        // Only the configuration: no project, staging directory or new store.
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(!called.try_exists().unwrap());
    };

    fs::rename(&store, &backup).unwrap();
    damage(&store);
    for requested in [None, Some(&board)] {
        for apply_store in [false, true] {
            let result = if apply_store {
                apply(&root, requested, &sd)
            } else {
                verify(&root, requested)
            };
            assert_eq!(
                result.unwrap_err().to_string(),
                "Seeds requires an existing absolute local store"
            );
            assert_damaged(&store);
            assert_selection_unchanged();
        }
    }

    if store.is_dir() {
        fs::remove_dir_all(&store).unwrap();
    }
    fs::rename(&backup, &store).unwrap();
    for _ in 0..2 {
        for requested in [None, Some(&board)] {
            assert_eq!(verify(&root, requested).unwrap(), board);
            assert_eq!(apply(&root, requested, &sd).unwrap(), board);
            assert_eq!(fs::read(&store).unwrap(), CONTENTS);
            assert_selection_unchanged();
        }
    }
}

#[test]
fn zero_byte_store_is_refused_until_the_original_is_restored() {
    check_damaged_store(
        |store| fs::write(store, b"").unwrap(),
        |store| {
            let metadata = store.symlink_metadata().unwrap();
            assert!(metadata.is_file());
            assert_eq!(metadata.len(), 0);
        },
    );
}

#[test]
fn directory_store_is_refused_until_the_original_is_restored() {
    // An entry keeps the reported length nonzero on every filesystem, so only
    // the regular-file check can refuse this store.
    check_damaged_store(
        |store| {
            fs::create_dir(store).unwrap();
            fs::write(store.join("keep"), CONTENTS).unwrap();
        },
        |store| {
            assert_eq!(fs::read_dir(store).unwrap().count(), 1);
            assert_eq!(fs::read(store.join("keep")).unwrap(), CONTENTS);
        },
    );
}
