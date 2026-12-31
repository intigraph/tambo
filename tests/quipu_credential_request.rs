//! Offline proof of the host-own credential flow: synthetic tokens, a temporary
//! HOME and a fake `curl` that accepts only the tokens listed in HOME/accepted.
#![cfg(unix)]
use assert_cmd::Command;
use predicates::prelude::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::Output,
};

const PRINCIPAL: &str = "https://example.org/crew/deck";
const SHARED: &str = "synthetic-shared-bearer";

struct Host(tempfile::TempDir);

impl Host {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let curl = bin.join("curl");
        fs::write(
            &curl,
            r#"#!/bin/sh
echo "$*" >> "$HOME/curl.log"
[ "${FAKE_TRANSPORT:-}" = down ] && exit 7
config=''; previous=''
for arg do
  if [ "$previous" = --config ]; then config=$arg; fi
  previous=$arg
done
case "$*" in
  *"/shapes"*)
    if [ -z "$config" ]; then printf '%s' "${FAKE_CONTROL:-401}"; exit 0; fi
    if [ -n "${FAKE_STATUS:-}" ]; then printf '%s' "$FAKE_STATUS"; exit 0; fi
    while read -r token; do
      if grep -q "Bearer $token\"" "$config"; then printf '200'; exit 0; fi
    done < "$HOME/accepted"
    printf '401' ;;
  *"/query"*) echo '{"count":0,"rows":[]}' ;;
  *"/episode"*) printf '401' ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
        let host = Self(root);
        host.accept(&[]);
        host
    }
    fn with_shared() -> Self {
        let host = Self::new();
        let dir = host.path(".config/quipu");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(host.token(), SHARED).unwrap();
        fs::set_permissions(host.token(), fs::Permissions::from_mode(0o400)).unwrap();
        host.accept(&[SHARED]);
        host
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
    fn token(&self) -> PathBuf {
        self.path(".config/quipu/token")
    }
    fn previous(&self) -> PathBuf {
        self.path(".config/quipu/token.previous")
    }
    /// What the server administrator's registry change makes the server accept.
    fn accept(&self, tokens: &[&str]) {
        let lines: String = tokens.iter().map(|token| format!("{token}\n")).collect();
        fs::write(self.path("accepted"), lines).unwrap();
    }
    fn command(&self) -> Command {
        let mut command = Command::cargo_bin("tambo").unwrap();
        command
            .current_dir(self.0.path())
            .env_clear()
            .env("HOME", self.0.path())
            .env("QUIPU_SERVER", "http://quipu.test")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            );
        command
    }
    fn request(&self, extra: &[&str]) -> (serde_json::Value, PathBuf, Output) {
        let output = self
            .command()
            .args(["request-quipu-credential", "--principal", PRINCIPAL])
            .args(extra)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        // Stdout is the entry and nothing else.
        let entry: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let id = entry["credential_id"].as_str().unwrap();
        let pending = self.path(&format!(".config/quipu/requests/{id}.token"));
        (entry, pending, output)
    }
    fn provision(&self, from: &Path, replace: bool) -> Command {
        let mut command = self.command();
        command
            .args(["provision-quipu-token", "--server", "http://quipu.test"])
            .arg("--from")
            .arg(from);
        if replace {
            command.arg("--replace");
        }
        command
    }
    fn doctor(&self) -> String {
        let output = self.command().arg("doctor").output().unwrap();
        String::from_utf8(output.stdout).unwrap() + &String::from_utf8_lossy(&output.stderr)
    }
    fn curl_log(&self) -> String {
        fs::read_to_string(self.path("curl.log")).unwrap_or_default()
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn request_keeps_the_token_private_and_emits_only_the_registry_entry() {
    let host = Host::with_shared();
    let (entry, pending, output) = host.request(&[]);
    let token = read(&pending);

    // Field for field what the server accepts; it denies any other field.
    let mut keys: Vec<_> = entry.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["audience", "credential_id", "principal", "token_sha256"]
    );
    assert_eq!(entry["principal"], PRINCIPAL);
    assert_eq!(entry["audience"], "quipu");
    assert_eq!(
        entry["token_sha256"],
        format!("{:x}", Sha256::digest(token.as_bytes()))
    );
    assert_eq!(token.len(), 64);
    assert!(!text(&output).contains(&token));

    let requests = host.path(".config/quipu/requests");
    assert_eq!(mode(&pending), 0o400);
    assert_eq!(mode(&requests), 0o700);
    assert_eq!(mode(&host.path(".config/quipu")), 0o700);
    let record = pending.with_extension("json");
    assert!(!read(&record).contains(&token));

    // Neither the network nor the active credential was touched.
    assert_eq!(host.curl_log(), "");
    assert_eq!(read(&host.token()), SHARED);
    assert_eq!(mode(&host.token()), 0o400);

    // Lost output can be printed again without a second token.
    let (again, _, output) = host.request(&[]);
    assert_eq!(again, entry);
    assert!(text(&output).contains("no new token"));
    assert_eq!(fs::read_dir(&requests).unwrap().count(), 2);

    let (other, _, _) = host.request(&["--credential-id", "deck-second"]);
    assert_eq!(other["credential_id"], "deck-second");
    assert_ne!(other["token_sha256"], entry["token_sha256"]);
}

#[test]
fn request_refuses_bad_input_without_writing_or_echoing_it() {
    let host = Host::new();
    for args in [
        ["--principal", "https://user:SYNTHETIC@example.org/x", "ok"],
        ["--principal", "SYNTHETIC", "ok"],
        ["--principal", PRINCIPAL, "../SYNTHETIC"],
    ] {
        host.command()
            .arg("request-quipu-credential")
            .args(&args[..2])
            .args(["--credential-id", args[2]])
            .assert()
            .failure()
            .stdout("")
            .stderr(predicate::str::contains("SYNTHETIC").not());
    }
    assert!(!host.path(".config").exists());
}

#[test]
fn a_tampered_pending_token_is_never_registered_again() {
    let host = Host::new();
    let (_, pending, _) = host.request(&[]);
    fs::remove_file(&pending).unwrap();
    fs::write(&pending, "synthetic-other").unwrap();
    host.command()
        .args(["request-quipu-credential", "--principal", PRINCIPAL])
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains("does not match"))
        .stderr(predicate::str::contains("synthetic-other").not());
}

#[test]
fn new_host_goes_from_missing_to_a_named_credential() {
    let host = Host::new();
    assert!(host.doctor().contains("tambo request-quipu-credential"));
    let (entry, pending, _) = host.request(&[]);
    let id = entry["credential_id"].as_str().unwrap();
    let token = read(&pending);

    // Before registration the server refuses it and nothing is installed.
    host.provision(&pending, false)
        .assert()
        .failure()
        .stderr(predicate::str::contains("credential rejected"));
    assert!(!host.token().exists());
    let report = host.doctor();
    assert!(
        report.contains(&format!("{id} is pending and not in use")),
        "{report}"
    );
    assert!(!report.contains("NAMED credential"), "{report}");

    host.accept(&[&token]);
    host.provision(&pending, false).assert().success();
    assert_eq!(read(&host.token()), token);
    assert_eq!(mode(&host.token()), 0o400);
    assert!(!pending.exists(), "only one copy of the secret remains");
    assert!(!host.previous().exists());
    let report = host.doctor();
    assert!(
        report.contains(&format!("NAMED credential {id}"))
            && report.contains(PRINCIPAL)
            && report.contains("0m old"),
        "{report}"
    );
    assert!(!report.contains("is pending"), "{report}");
    assert!(!report.contains(&token) && !host.curl_log().contains(&token));
}

#[test]
fn every_failed_replacement_leaves_the_current_credential_working() {
    let host = Host::with_shared();
    let (_, pending, _) = host.request(&[]);
    let token = read(&pending);
    let unchanged = |case: &str| {
        assert_eq!(read(&host.token()), SHARED, "{case}");
        assert_eq!(mode(&host.token()), 0o400, "{case}");
        assert!(!host.previous().exists(), "{case}");
        assert_eq!(read(&pending), token, "{case}");
    };
    for (key, value) in [
        ("UNREGISTERED", ""),
        ("FAKE_TRANSPORT", "down"),
        ("FAKE_CONTROL", "200"),
        ("FAKE_STATUS", "403"),
        ("FAKE_STATUS", "500"),
    ] {
        let registered = [SHARED, &token];
        let count = if key == "UNREGISTERED" { 1 } else { 2 };
        host.accept(&registered[..count]);
        let output = host
            .provision(&pending, true)
            .env(key, value)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{key}={value}");
        assert!(!text(&output).contains(&token) && !text(&output).contains(SHARED));
        unchanged(key);
    }
    // Acceptance alone does not replace an identity.
    host.provision(&pending, false)
        .assert()
        .failure()
        .stderr(predicate::str::contains("refusing to replace"));
    unchanged("without --replace");
    assert!(!host.curl_log().contains(&token) && !host.curl_log().contains(SHARED));
}

#[test]
fn replacement_and_rollback_swap_without_losing_either_credential() {
    let host = Host::with_shared();
    let report = host.doctor();
    assert!(
        report.contains("NOT created on this host") && report.contains("by file time"),
        "{report}"
    );
    let (entry, pending, _) = host.request(&[]);
    let named = read(&pending);
    host.accept(&[SHARED, &named]);

    host.provision(&pending, true)
        .assert()
        .success()
        .stdout(predicate::str::contains("token.previous"));
    assert_eq!(read(&host.token()), named);
    assert_eq!(read(&host.previous()), SHARED);
    assert_eq!(
        (mode(&host.token()), mode(&host.previous())),
        (0o400, 0o400)
    );
    let report = host.doctor();
    assert!(report.contains(&format!(
        "NAMED credential {}",
        entry["credential_id"].as_str().unwrap()
    )));
    assert!(report.contains("quipu credential rollback"), "{report}");

    // A third credential would push the shared one out of the rollback slot.
    let (_, third, _) = host.request(&["--credential-id", "third"]);
    let third_token = read(&third);
    host.accept(&[SHARED, &named, &third_token]);
    host.provision(&third, true)
        .assert()
        .failure()
        .stderr(predicate::str::contains("nothing replaced"));
    assert_eq!(read(&host.token()), named);
    assert_eq!(read(&host.previous()), SHARED);

    // Rollback proves the kept credential too: a retired one is refused.
    host.accept(&[&named]);
    host.provision(&host.previous(), true).assert().failure();
    assert_eq!(read(&host.token()), named);
    host.accept(&[SHARED, &named]);
    host.provision(&host.previous(), true).assert().success();
    assert_eq!(read(&host.token()), SHARED);
    assert_eq!(read(&host.previous()), named);
    assert!(host.doctor().contains("NOT created on this host"));
    for secret in [SHARED, &named, &third_token] {
        assert!(!host.curl_log().contains(secret) && !host.doctor().contains(secret));
    }
}

#[test]
fn replacement_refuses_a_link_managed_elsewhere() {
    let host = Host::with_shared();
    let (_, pending, _) = host.request(&[]);
    host.accept(&[SHARED, &read(&pending)]);
    let target = host.path("managed-token");
    fs::rename(host.token(), &target).unwrap();
    symlink(&target, host.token()).unwrap();
    host.provision(&pending, true)
        .assert()
        .failure()
        .stderr(predicate::str::contains("symbolic link"));
    assert_eq!(read(&target), SHARED);
    assert!(host.token().is_symlink() && !host.previous().exists());
}

#[test]
fn doctor_judges_the_credential_in_use_and_flags_unsafe_pending_files() {
    let host = Host::new();
    let (_, pending, _) = host.request(&[]);
    let token = read(&pending);
    host.accept(&[SHARED, &token]);
    host.provision(&pending, false).assert().success();

    // An override wins over the canonical file, so it is what gets described.
    let output = host
        .command()
        .arg("doctor")
        .env("QUIPU_AUTH_TOKEN", SHARED)
        .output()
        .unwrap();
    let report = text(&output);
    assert!(
        report.contains("NOT created on this host") && report.contains("(environment value)"),
        "{report}"
    );
    assert!(!report.contains("NAMED credential") && !report.contains(SHARED));

    // Revoked: identity is still known, and acceptance is reported as failed.
    host.accept(&[SHARED]);
    let report = host.doctor();
    assert!(
        report.contains("FAIL quipu credential") && report.contains("NAMED credential"),
        "{report}"
    );

    let (_, second, _) = host.request(&[]);
    assert!(!host.doctor().contains("UNSAFE"));
    fs::set_permissions(&second, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(host.doctor().contains("UNSAFE permissions"));

    fs::write(
        host.path(".config/quipu/requests/broken.json"),
        "synthetic-misplaced-secret",
    )
    .unwrap();
    let report = host.doctor();
    assert!(report.contains("unreadable request record"), "{report}");
    assert!(!report.contains("synthetic-misplaced-secret"));
}
