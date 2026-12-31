//! Invalid endpoints must not disturb an existing remote Seeds selection.
//! Offline: `.invalid` never resolves and the named sd executable is absent.

use std::{fs, path::Path, time::UNIX_EPOCH};

use caboodle::crew_seeds::{apply, verify, Board, Location};

const ENDPOINT: &str = "https://example.invalid/quipu";
const SECRET: &str = "synthetic-secret";
const INVALID: [&str; 9] = [
    "https://example.invalid/quipu?synthetic-secret",
    "https://example.invalid/quipu#synthetic-secret",
    "https://user:synthetic-secret@example.invalid/quipu",
    "https://synthetic-secret@example.invalid/quipu",
    "https://",
    "https:///synthetic-secret",
    "https://?synthetic-secret",
    "https://:443/synthetic-secret",
    "http://:/synthetic-secret",
];

fn board(endpoint: &str) -> Board {
    Board {
        prefix: "team".into(),
        graph: "urn:example:team".into(),
        location: Location::Quipu(endpoint.into()),
    }
}

fn config(endpoint: &str) -> String {
    format!(
        "# keep\n[env]\nOTHER = 'x'\nSHANTY_BACKEND = 'seeds'\n\
         SEEDS_GRAPH = 'urn:example:team'\nSHANTY_SD_PREFIX = 'team'\nSEEDS_PREFIX = 'team'\n\
         SHANTY_SD_QUIPU = '{endpoint}'\nSEEDS_QUIPU_URL = '{endpoint}' # keep endpoint\n"
    )
}

/// Write `contents`, then require `run` to leave the deployment untouched.
fn unchanged<T>(root: &Path, contents: &str, run: impl FnOnce() -> T) -> T {
    let path = root.join("shantytown.toml");
    fs::write(&path, contents).unwrap();
    // A fixed old timestamp exposes replacement and same-content rewrites.
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    let result = run();
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    assert_eq!(path.metadata().unwrap().modified().unwrap(), UNIX_EPOCH);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    result
}

fn assert_refused(result: anyhow::Result<Board>, reason: &str, endpoint: &str) {
    let error = result.expect_err(endpoint);
    assert_eq!(error.to_string(), reason, "{endpoint}");
    for cause in error.chain() {
        assert!(!cause.to_string().contains(SECRET), "{endpoint}");
        assert!(!format!("{cause:?}").contains(SECRET), "{endpoint}");
    }
}

#[test]
fn requested_invalid_endpoint_preserves_the_selected_remote() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sd = root.join("missing-sd");
    let valid = config(ENDPOINT);
    for endpoint in INVALID {
        unchanged(root, &valid, || {
            assert_refused(
                apply(root, Some(&board(endpoint)), &sd),
                "selected Seeds board conflicts with [env]",
                endpoint,
            );
            for requested in [None, Some(&board(ENDPOINT))] {
                assert_eq!(apply(root, requested, &sd).unwrap(), board(ENDPOINT));
            }
            assert_eq!(verify(root, None).unwrap(), board(ENDPOINT));
        });
    }
}

#[test]
fn persisted_invalid_endpoint_is_refused_until_the_original_is_restored() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sd = root.join("missing-sd");
    for endpoint in INVALID {
        let invalid = board(endpoint);
        for requested in [None, Some(&invalid)] {
            // Matching aliases pass conflict checks and reach endpoint validation.
            unchanged(root, &config(endpoint), || {
                for result in [apply(root, requested, &sd), verify(root, requested)] {
                    assert_refused(
                        result,
                        "expected a Quipu base URL without credentials",
                        endpoint,
                    );
                }
            });
            unchanged(root, &config(ENDPOINT), || {
                assert_eq!(apply(root, None, &sd).unwrap(), board(ENDPOINT));
            });
        }
    }
}
