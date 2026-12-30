use super::{apply, verify, Board, Location};
use std::{fs, path::Path, process::Command};

fn remote() -> Board {
    Board {
        prefix: "team".into(),
        graph: "urn:example:team".into(),
        location: Location::Quipu("https://example.invalid".into()),
    }
}

#[test]
fn remote_merges_only_missing_keys_and_preserves_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = root.join("shantytown.toml");
    let existing = r#"# keep
[env]
OTHER = 'x'
"SHANTY_SD_PREFIX" = 'team' # keep prefix
'SEEDS_QUIPU_URL' = 'https://example.invalid' # keep endpoint
"#;
    let unrelated = r#"
[other] # independent settings
SHANTY_SD_PREFIX = 'other'
SEEDS_QUIPU_URL = 'https://other.invalid'
SHANTY_SD_QUIPU = 'https://other.invalid'
SEEDS_GRAPH = 'urn:example:other'
"#;
    fs::write(&config, format!("{existing}{unrelated}")).unwrap();
    let sd = root.join("missing-sd");
    assert_eq!(apply(root, Some(&remote()), &sd).unwrap(), remote());
    let first = fs::read_to_string(&config).unwrap();
    assert!(first.starts_with(existing));
    assert!(first.ends_with(unrelated));
    let doc: toml::Table = first.parse().unwrap();
    let env = doc["env"].as_table().unwrap();
    for (key, expected) in [
        ("OTHER", "x"),
        ("SHANTY_BACKEND", "seeds"),
        ("SHANTY_SD_PREFIX", "team"),
        ("SEEDS_PREFIX", "team"),
        ("SEEDS_GRAPH", "urn:example:team"),
        ("SHANTY_SD_QUIPU", "https://example.invalid"),
        ("SEEDS_QUIPU_URL", "https://example.invalid"),
    ] {
        assert_eq!(env[key].as_str(), Some(expected), "{key}");
    }
    assert!(!env.contains_key("SHANTY_SD_STORE"));
    assert!(!env.contains_key("SEEDS_QUIPU_STORE"));
    assert_eq!(apply(root, None, &sd).unwrap(), remote());
    assert_eq!(fs::read(&config).unwrap(), first.as_bytes());

    let conflict = first.replace(
        "'SEEDS_QUIPU_URL' = 'https://example.invalid'",
        "'SEEDS_QUIPU_URL' = 'https://other.invalid'",
    );
    fs::write(&config, &conflict).unwrap();
    let error = apply(root, Some(&remote()), &sd).unwrap_err();
    assert!(error
        .to_string()
        .contains("SHANTY_SD_QUIPU conflicts with SEEDS_QUIPU_URL"));
    assert_eq!(fs::read(config).unwrap(), conflict.as_bytes());
    assert!(!root.join(".seeds").exists());
}

#[test]
fn existing_board_supplies_both_clients_without_reinitializing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = root.join("existing.db");
    fs::write(&store, "existing").unwrap();
    fs::write(root.join("shantytown.toml"),format!("[env]\nSHANTY_BACKEND='seeds'\nSHANTY_SD_STORE='{}'\nSEEDS_GRAPH='urn:project:demo'\nSHANTY_SD_PREFIX='demo'\n",store.display())).unwrap();
    assert!(verify(root, None).is_err());
    let board = apply(root, None, Path::new("/unused")).unwrap();
    assert_eq!(board.location, Location::Store(store.clone()));
    assert_eq!(fs::read_to_string(&store).unwrap(), "existing");
    fs::remove_file(store).unwrap();
    assert!(apply(root, None, Path::new("/unused")).is_err());
    assert!(!root.join(".seeds").exists());
}

#[test]
fn conflicting_or_incomplete_config_remains_untouched() {
    for settings in [
        "SHANTY_BACKEND='files'",
        "SHANTY_BACKEND='br'",
        "SHANTY_SD_PREFIX='other'",
        "SEEDS_PREFIX='team'\nSHANTY_SD_PREFIX='different'",
        "SEEDS_GRAPH='urn:wrong'",
        "SHANTY_SD_STORE='/tmp/test'\nSEEDS_QUIPU_URL='https://example.invalid'",
        "SEEDS_GRAPH=1",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = root.join("shantytown.toml");
        let original = format!("[env]\n{settings}\n");
        fs::write(&config, &original).unwrap();
        for selected in [None, Some(&remote())] {
            assert!(apply(root, selected, Path::new("/unused")).is_err());
            assert_eq!(fs::read_to_string(&config).unwrap(), original);
        }
        assert!(!root.join(".seeds").exists());
    }
}

#[cfg(unix)]
pub(super) fn recording_sd(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;

    let sd = dir.join("sd");
    let called = dir.join("sd-called");
    fs::write(&sd, "#!/bin/sh\n: > \"${0%/*}/sd-called\"\nexit 1\n").unwrap();
    fs::set_permissions(&sd, fs::Permissions::from_mode(0o700)).unwrap();

    (sd, called)
}

#[cfg(unix)]
#[test]
fn verify_requires_each_persisted_board_setting() {
    // Isolate PATH so even an unexpected sd lookup hits the recorder.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    if std::env::var_os("TAMBO_VERIFY_CHILD").is_none() {
        let (_, called) = recording_sd(root);
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "crew_seeds::tests::verify_requires_each_persisted_board_setting",
            ])
            .env_clear()
            .env("PATH", root)
            .env("TMPDIR", root)
            .env("TAMBO_VERIFY_CHILD", "1")
            .status()
            .unwrap();
        assert!(status.success());
        assert!(!called.try_exists().unwrap());
        return;
    }

    let config = root.join("shantytown.toml");
    let store = root.join("existing.db");
    fs::write(&store, b"existing").unwrap();
    let check = |contents: &str| {
        fs::write(&config, contents).unwrap();
        fs::File::options()
            .write(true)
            .open(&config)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        let result = verify(root, None);
        assert_eq!(fs::read(&config).unwrap(), contents.as_bytes());
        assert_eq!(
            fs::metadata(&config).unwrap().modified().unwrap(),
            std::time::UNIX_EPOCH
        );
        assert_eq!(fs::read(&store).unwrap(), b"existing");
        assert!(!root.join(".seeds").try_exists().unwrap());
        result
    };

    for (board, left, right, target) in [
        (
            remote(),
            "SHANTY_SD_QUIPU",
            "SEEDS_QUIPU_URL",
            "https://example.invalid",
        ),
        (
            Board {
                location: Location::Store(store.clone()),
                ..remote()
            },
            "SHANTY_SD_STORE",
            "SEEDS_QUIPU_STORE",
            store.to_str().unwrap(),
        ),
    ] {
        let complete = format!(
            "# keep\n[env]\nSHANTY_BACKEND='seeds'\nSEEDS_GRAPH='urn:example:team'\n\
             SHANTY_SD_PREFIX='team'\nSEEDS_PREFIX='team'\n{left}='{target}'\n{right}='{target}'\n"
        );
        assert_eq!(check(&complete).unwrap(), board);
        for line in complete.lines().skip(2) {
            let (key, _) = line.split_once('=').unwrap();
            let incomplete = complete.replace(&format!("{line}\n"), "");
            let err = check(&incomplete).unwrap_err();
            assert!(err.to_string().contains(key), "missing {key}: {err}");
            assert_eq!(check(&complete).unwrap(), board);
        }
    }
}

#[cfg(unix)]
#[test]
fn reinstall_requires_matching_endpoint_and_store_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (sd, called) = recording_sd(root);
    let config = root.join("shantytown.toml");
    let store = root.join("existing.db");
    let other = root.join("other.db");
    fs::write(&store, b"existing").unwrap();
    fs::write(&other, b"other").unwrap();

    for (left, right, target, alternative, board) in [
        (
            "SHANTY_SD_QUIPU",
            "SEEDS_QUIPU_URL",
            "https://example.invalid",
            "https://example.invalid/other",
            remote(),
        ),
        (
            "SHANTY_SD_STORE",
            "SEEDS_QUIPU_STORE",
            store.to_str().unwrap(),
            other.to_str().unwrap(),
            Board {
                location: Location::Store(store.clone()),
                ..remote()
            },
        ),
    ] {
        for value in [target, alternative] {
            let original = format!(
                "# keep\n[env]\nSHANTY_BACKEND='seeds'\nSEEDS_GRAPH='urn:example:team'\n\
                 SHANTY_SD_PREFIX='team'\nSEEDS_PREFIX='team'\n{left}='{target}'\n{right}='{value}'\n"
            );
            fs::write(&config, &original).unwrap();
            for selected in [None, Some(&board)] {
                let result = apply(root, selected, &sd);
                if value == target {
                    assert_eq!(result.unwrap(), board);
                } else {
                    assert_eq!(
                        result.unwrap_err().to_string(),
                        format!("{left} conflicts with {right}")
                    );
                }
                assert_eq!(fs::read(&config).unwrap(), original.as_bytes());
                assert_eq!(fs::read(&store).unwrap(), b"existing");
                assert_eq!(fs::read(&other).unwrap(), b"other");
                assert!(!root.join(".seeds").try_exists().unwrap());
                assert!(!called.try_exists().unwrap());
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn reinstall_preserves_board_until_missing_store_is_restored() {
    use std::os::unix::fs::MetadataExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (sd, called) = recording_sd(root);
    let config = root.join("shantytown.toml");
    let store = root.join("existing.db");
    let backup = root.join("backup.db");
    fs::write(&store, b"existing").unwrap();
    let original = format!(
        "# keep\n[env]\nSHANTY_BACKEND='seeds'\nSEEDS_GRAPH='urn:example:team'\n\
         SHANTY_SD_PREFIX='team'\nSEEDS_PREFIX='team'\n\
         SHANTY_SD_STORE='{0}'\nSEEDS_QUIPU_STORE='{0}'\n",
        store.display()
    );
    fs::write(&config, &original).unwrap();
    let board = verify(root, None).unwrap();
    let inode = config.metadata().unwrap().ino();
    let assert_unchanged = || {
        assert_eq!(config.metadata().unwrap().ino(), inode);
        assert_eq!(fs::read(&config).unwrap(), original.as_bytes());
        assert!(!called.try_exists().unwrap());
        assert!(!root.join(".seeds").try_exists().unwrap());
    };

    fs::rename(&store, &backup).unwrap();
    let error = apply(root, None, &sd).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Seeds requires an existing absolute local store"
    );
    assert!(!store.try_exists().unwrap());
    assert_unchanged();

    fs::rename(&backup, &store).unwrap();
    assert_eq!(apply(root, None, &sd).unwrap(), board);
    assert_eq!(fs::read(&store).unwrap(), b"existing");
    assert_unchanged();
}

#[cfg(unix)]
#[test]
fn linked_config_is_refused_before_board_bootstrap() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let (sd, called) = recording_sd(dir.path());
    let control = dir.path().join("control");
    fs::create_dir(&control).unwrap();
    let target = control.join("shantytown.toml");
    fs::write(&target, "# keep\n[env]\n").unwrap();
    assert_eq!(apply(&control, Some(&remote()), &sd).unwrap(), remote());
    assert_eq!(verify(&control, None).unwrap(), remote());
    let original = fs::read(&target).unwrap();

    for name in ["valid", "dangling"] {
        if name == "dangling" {
            fs::remove_file(&target).unwrap();
        }
        let root = dir.path().join(name);
        fs::create_dir(&root).unwrap();
        let config = root.join("shantytown.toml");
        symlink(&target, &config).unwrap();

        let assert_unchanged = || {
            assert_eq!(fs::read_link(&config).unwrap(), target);
            if name == "valid" {
                assert_eq!(fs::read(&target).unwrap(), original);
            } else {
                assert_eq!(
                    target.symlink_metadata().unwrap_err().kind(),
                    std::io::ErrorKind::NotFound
                );
            }
            assert!(!called.try_exists().unwrap());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        };
        let error = apply(&root, None, &sd).unwrap_err();
        assert_eq!(error.to_string(), "expected a regular shantytown.toml");
        assert_unchanged();
        let error = verify(&root, None).unwrap_err();
        assert_eq!(error.to_string(), "expected a regular shantytown.toml");
        assert_unchanged();
    }
}

#[test]
fn file_tasks_and_unselected_projects_block_bootstrap() {
    for existing in ["items/task.json", ".seeds/project-id", ".quipu/local.db"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(existing);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "preserve").unwrap();
        let error = apply(root, None, Path::new("/unused")).unwrap_err();
        assert!(error.to_string().contains("existing"));
        assert_eq!(fs::read_to_string(path).unwrap(), "preserve");
        assert!(!root.join("shantytown.toml").exists());
    }
}

#[test]
fn failed_init_leaves_no_board_or_config() {
    let dir = tempfile::tempdir().unwrap();
    assert!(apply(dir.path(), None, &dir.path().join("missing")).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn isolated_local_board_survives_a_fresh_shell() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("deployment");
    let clean = |bin: &str| {
        let mut command = Command::new(bin);
        command
            .env_clear()
            .env("HOME", dir.path())
            .env("PATH", std::env::var_os("PATH").unwrap())
            .current_dir(dir.path());
        command
    };
    if !clean("sd").arg("--version").output().is_ok_and(|o| {
        o.stdout.starts_with(b"sd ") && String::from_utf8_lossy(&o.stdout).contains("seeds")
    }) {
        eprintln!("Seeds CLI unavailable");
        return;
    }
    let sd = Path::new("sd");
    let board = apply(&root, None, sd).unwrap();
    let id = fs::read(root.join(".seeds/project-id")).unwrap();
    assert_eq!(apply(&root, None, Path::new("/unused")).unwrap(), board);
    assert_eq!(fs::read(root.join(".seeds/project-id")).unwrap(), id);
    let output = clean("sd")
        .current_dir(&root)
        .args(["create", "isolated test task", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let task: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let key = task["id"].as_str().unwrap();
    assert!(key.starts_with("crew-"));
    if clean("st").arg("--version").output().is_err() {
        eprintln!("Shantytown unavailable");
        return;
    }
    let read = clean("st")
        .arg("--root")
        .arg(&root)
        .args(["work", "item", "show", key])
        .output()
        .unwrap();
    assert!(
        read.status.success(),
        "{}",
        String::from_utf8_lossy(&read.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(result["title"], "isolated test task");
}

#[test]
fn invalid_board_input_never_reaches_disk() {
    let dir = tempfile::tempdir().unwrap();
    for board in [
        Board {
            graph: "1:bad".into(),
            ..remote()
        },
        Board {
            prefix: "two words".into(),
            ..remote()
        },
        Board {
            location: Location::Quipu("https://user:secret@example.invalid".into()),
            ..remote()
        },
        Board {
            location: Location::Store("relative.db".into()),
            ..remote()
        },
    ] {
        assert!(apply(dir.path(), Some(&board), Path::new("/unused")).is_err());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn bootstrap_uses_the_graph_reported_by_sd_and_never_repeats() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("crew");
    let sd = dir.path().join("sd");
    fs::write(&sd, r#"#!/bin/sh
set -eu
test "$HOME" = "$PWD"
test -z "${SEEDS_QUIPU_URL-}${SEEDS_QUIPU_STORE-}${SEEDS_GRAPH-}${SHANTY_BACKEND-}"
case "$*" in
    "init --prefix crew --json")
        mkdir .seeds
        echo persistent >.seeds/project-id
        echo '[project]' >.seeds/config.toml
        echo '{"prefix":"crew","graph":"urn:example:generated"}' ;;
    "export --to empty --store .seeds/seeds.db --graph urn:example:generated")
        mkdir empty ;;
    "import empty --store .seeds/seeds.db --graph urn:example:generated")
        test -d empty
        echo empty >.seeds/seeds.db ;;
    "info --json")
        printf '{"database_path":"%s/.seeds/seeds.db","config":{"issue_prefix":"crew"},"graph":"urn:example:generated","issue_count":0}' "$PWD" ;;
    *) exit 1 ;;
esac
"#).unwrap();
    fs::set_permissions(&sd, fs::Permissions::from_mode(0o700)).unwrap();
    let board = apply(&root, None, &sd).unwrap();
    assert_eq!(board.graph, "urn:example:generated");
    assert_eq!(
        board.location,
        Location::Store(root.canonicalize().unwrap().join(".seeds/seeds.db"))
    );
    fs::remove_file(sd).unwrap();
    assert_eq!(apply(&root, None, Path::new("/unused")).unwrap(), board);
    assert_eq!(verify(&root, None).unwrap(), board);
}
