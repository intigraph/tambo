use std::{fs, io::ErrorKind, os::unix::fs::symlink};

use super::{apply, recovery::recording_sd, verify, Location};

fn check_dangling_link(name: &str, expected_error: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("crew");
    fs::create_dir(&root).unwrap();
    let config = root.join("shantytown.toml");
    let original = b"# Keep formatting\n[env]\nCUSTOM  = 'original'\n";
    fs::write(&config, original).unwrap();
    let (sd, calls) = recording_sd(dir.path(), "ok");
    let link = root.join(name);
    let target = dir.path().join("missing");
    symlink(&target, &link).unwrap();

    let error = apply(&root, None, &sd).unwrap_err();
    assert!(error.to_string().contains(expected_error), "{error:#}");
    for path in [&calls, &target] {
        assert_eq!(
            path.symlink_metadata().unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(fs::read(&config).unwrap(), original);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);

    fs::remove_file(link).unwrap();
    let board = apply(&root, None, &sd).unwrap();
    assert_eq!(
        board.location,
        Location::Store(root.join(".seeds/seeds.db"))
    );
    assert_eq!(verify(&root, None).unwrap(), board);
    assert_eq!(
        fs::read_to_string(calls).unwrap(),
        "init\nexport\nimport\ninfo\n"
    );
}

#[test]
fn dangling_seeds_blocks_bootstrap() {
    check_dangling_link(".seeds", "existing .seeds needs explicit board selection");
}

#[test]
fn dangling_quipu_blocks_bootstrap() {
    check_dangling_link(".quipu", "existing .quipu needs explicit board selection");
}

#[test]
fn dangling_items_blocks_bootstrap() {
    check_dangling_link("items", "existing file tasks require explicit migration");
}
