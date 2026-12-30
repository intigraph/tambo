#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt};

use caboodle::crew_seeds::{apply, verify, Location};

const SD: &str = r#"#!/bin/sh
set -eu
read -r mode < "$0.mode"
echo "$1" >> "$0.calls"
graph=urn:example:board
case "$1" in
    init)
        mkdir .seeds
        echo board > .seeds/project-id
        echo '[project]' > .seeds/config.toml
        printf '{"prefix":"crew","graph":"%s"}' "$graph" ;;
    export)
        mkdir "$3" ;;
    import)
        test -d "$2"
        echo partial > "$4"
        if [ "$mode" = fail-import ]; then
            echo 'interrupted import' >&2
            exit 1
        fi
        echo complete > "$4" ;;
    info)
        test "$(cat .seeds/seeds.db)" = complete
        if [ "$mode" = wrong-graph ]; then
            graph=urn:example:other
        fi
        printf '{"graph":"%s","database_path":"%s/.seeds/seeds.db","config":{"issue_prefix":"crew"},"issue_count":0}' "$graph" "$HOME" ;;
    *) exit 1 ;;
esac
"#;

fn check_recovery(fault: &str, expected_error: &str, failed_calls: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("crew");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let config = root.join("shantytown.toml");
    let original = b"# Keep formatting\n[env]\nCUSTOM  = 'original'\n";
    fs::write(&config, original).unwrap();

    let sd = dir.path().join("sd");
    let mode = sd.with_extension("mode");
    let calls = sd.with_extension("calls");
    fs::write(&sd, SD).unwrap();
    fs::set_permissions(&sd, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&mode, format!("{fault}\n")).unwrap();

    let error = apply(&root, None, &sd).unwrap_err();
    assert!(error.to_string().contains(expected_error), "{error:#}");
    assert_eq!(fs::read_to_string(&calls).unwrap(), failed_calls);
    assert_eq!(fs::read(&config).unwrap(), original);
    // Only the original config may remain, including when import wrote a partial store.
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);

    fs::write(&mode, "ok\n").unwrap();
    let board = apply(&root, None, &sd).unwrap();
    let store = root.join(".seeds/seeds.db");
    assert_eq!(board.location, Location::Store(store.clone()));
    assert_eq!(board.graph, "urn:example:board");
    assert_eq!(fs::read_to_string(&store).unwrap(), "complete\n");
    assert_eq!(verify(&root, None).unwrap(), board);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);

    let installed = fs::read(&config).unwrap();
    assert_eq!(apply(&root, None, &sd).unwrap(), board);
    assert_eq!(fs::read(&config).unwrap(), installed);
    assert_eq!(
        fs::read_to_string(calls).unwrap(),
        format!("{failed_calls}init\nexport\nimport\ninfo\n")
    );
}

#[test]
fn failed_import_discards_partial_store_and_allows_retry() {
    check_recovery(
        "fail-import",
        "sd import failed: interrupted import",
        "init\nexport\nimport\n",
    );
}

#[test]
fn mismatched_info_graph_discards_imported_board_and_allows_retry() {
    check_recovery(
        "wrong-graph",
        "sd did not resolve the new empty project",
        "init\nexport\nimport\ninfo\n",
    );
}
