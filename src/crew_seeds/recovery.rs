use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use super::{apply, verify, Location};

const SD: &str = r#"#!/bin/sh
set -eu
read -r mode < "$0.mode"
echo "$1" >> "$0.calls"
graph=urn:example:board
case "$1" in
    init)
        prefix=crew
        mkdir .seeds
        echo board > .seeds/project-id
        echo '[project]' > .seeds/config.toml
        case "$mode" in
            missing-project-id) rm .seeds/project-id ;;
            missing-config) rm .seeds/config.toml ;;
            wrong-prefix) prefix=other ;;
            omitted-graph) printf '{"prefix":"crew"}'; exit 0 ;;
        esac
        printf '{"prefix":"%s","graph":"%s"}' "$prefix" "$graph" ;;
    export)
        mkdir "$3"
        if [ "$mode" = fail-export ]; then
            printf '{"id":' > "$3/issues.jsonl"
            echo 'interrupted export' >&2
            exit 1
        fi ;;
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
        database_path="$HOME/.seeds/seeds.db"
        issue_count=0
        case "$mode" in
            truncated-info) printf '{"graph":"%s"' "$graph"; exit 0 ;;
            wrong-graph) graph=urn:example:other ;;
            wrong-path) database_path="$HOME/.seeds/other.db" ;;
            nonempty) issue_count=1 ;;
        esac
        printf '{"graph":"%s","database_path":"%s","config":{"issue_prefix":"crew"},"issue_count":%s}' "$graph" "$database_path" "$issue_count" ;;
    *) exit 1 ;;
esac
"#;

pub(super) fn recording_sd(dir: &Path, fault: &str) -> (PathBuf, PathBuf) {
    let sd = dir.join("sd");
    let mode = sd.with_extension("mode");
    let calls = sd.with_extension("calls");
    fs::write(&sd, SD).unwrap();
    fs::set_permissions(&sd, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&mode, format!("{fault}\n")).unwrap();

    (sd, calls)
}

pub(super) fn check_recovery(fault: &str, expected_error: &str, failed_calls: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("crew");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let config = root.join("shantytown.toml");
    let original = b"# Keep formatting\n[env]\nCUSTOM  = 'original'\n";
    fs::write(&config, original).unwrap();

    let sentinel = root.join("unrelated.txt");
    fs::write(&sentinel, b"keep me").unwrap();

    let (sd, calls) = recording_sd(dir.path(), fault);
    let error = apply(&root, None, &sd).unwrap_err();
    assert!(error.to_string().contains(expected_error), "{error:#}");
    assert_eq!(fs::read_to_string(&calls).unwrap(), failed_calls);
    assert_eq!(fs::read(&config).unwrap(), original);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep me");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);

    fs::write(sd.with_extension("mode"), "ok\n").unwrap();
    let board = apply(&root, None, &sd).unwrap();
    let store = root.join(".seeds/seeds.db");
    assert_eq!(board.location, Location::Store(store.clone()));
    assert_eq!(board.graph, "urn:example:board");
    assert_eq!(fs::read_to_string(&store).unwrap(), "complete\n");
    assert_eq!(verify(&root, None).unwrap(), board);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep me");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);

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
fn truncated_info_discards_imported_board_and_allows_retry() {
    check_recovery(
        "truncated-info",
        "EOF while parsing an object",
        "init\nexport\nimport\ninfo\n",
    );
}

fn check_info_recovery(fault: &str) {
    check_recovery(
        fault,
        "sd did not resolve the new empty project",
        "init\nexport\nimport\ninfo\n",
    );
}

#[test]
fn mismatched_info_graph_discards_imported_board_and_allows_retry() {
    check_info_recovery("wrong-graph");
}

#[test]
fn unexpected_database_path_discards_imported_board_and_allows_retry() {
    check_info_recovery("wrong-path");
}

#[test]
fn nonzero_issue_count_discards_imported_board_and_allows_retry() {
    check_info_recovery("nonempty");
}
