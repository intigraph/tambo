use super::*;

/// `yupana status --json` (yupana 0.19.3), with the knobs each fixture turns.
fn status(mode: &str, source: &str, auth: &str) -> String {
    format!(
        r#"{{
  "base_ref": "main",
  "policy": {{"enforcing_without_scope": false, "mode": "{mode}", "scope": "fleet", "scope_configured": true}},
  "policy_mode_provenance": {{"effective": "{mode}", "lowered_by_project": false, "source": "{source}", "user_mode": null}},
  "quipu": {{"auth": {{"session_scope": "harness_session", "state": "{auth}"}}, "enabled": true}},
  "rule_set": {{"digest": "sha256:6a73e0b6", "projected": 12, "state": "loaded"}},
  "signed_rule_set": {{"loaded": true, "state": "loaded"}},
  "tenant": "worker",
  "tiers": ["treesitter"]
}}"#
    )
}

const USER_CONFIG: &str = "/home/op/.config/bobbin/config.toml";

const HOOKS_BOTH: &str =
    "claude: 198 hook item(s) via st; configured ok 198, live ok 198, firing ok 198, silent 0\n\
codex: 8 hook item(s) via st; configured ok 8, live ok 8, firing ok 8, silent 0\n";

const HOOKS_CODEX_ZERO: &str =
    "claude: 198 hook item(s) via st; configured ok 198, live ok 198, firing ok 198, silent 0\n\
codex: 0 hook item(s) via st; configured ok 0, live ok 0, firing ok 0, silent 0\n";

fn everywhere(_: &str) -> bool {
    true
}

fn warnings(findings: &[Finding]) -> Vec<&Finding> {
    findings.iter().filter(|f| f.level != Level::Ok).collect()
}

#[test]
fn guarding_host_is_clean() {
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some(HOOKS_BOTH),
        &everywhere,
    );
    assert!(warnings(&got).is_empty(), "{got:#?}");
    let head = &got[0];
    assert_eq!(head.subject, "yupana guard [worker]");
    for part in [
        "policy mode enforce",
        USER_CONFIG,
        "scope fleet",
        "12 projected rule(s)",
        "sha256:6a73e0b6",
        "quipu auth accepted",
        "signed resident cache present",
    ] {
        assert!(
            head.detail.contains(part),
            "{part} missing from {}",
            head.detail
        );
    }
    assert!(got.iter().any(|f| f.subject.ends_with("hooks codex")
        && f.detail.contains("configured 8, live 8, firing 8")));
}

#[test]
fn mode_off_from_compiled_default_warns() {
    let got = guard_findings(
        None,
        &status("off", "compiled default", "accepted"),
        Some(HOOKS_BOTH),
        &everywhere,
    );
    assert_eq!(got[0].level, Level::Warn);
    assert!(
        got[0].detail.starts_with("NOT GUARDING"),
        "{}",
        got[0].detail
    );
}

#[test]
fn explicitly_recorded_off_is_reported_and_warned() {
    let got = guard_findings(
        None,
        &status("off", USER_CONFIG, "accepted"),
        Some(HOOKS_BOTH),
        &everywhere,
    );
    assert_eq!(warnings(&got).len(), 1);
    assert!(got[0]
        .detail
        .starts_with(&format!("off by explicit choice recorded in {USER_CONFIG}")));
}

#[test]
fn unproven_quipu_auth_warns() {
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "configured_acceptance_unproven"),
        Some(HOOKS_BOTH),
        &everywhere,
    );
    let warned = warnings(&got);
    assert_eq!(warned.len(), 1, "{got:#?}");
    assert_eq!(warned[0].subject, "yupana guard [worker] quipu auth");
    assert!(warned[0]
        .detail
        .starts_with("configured_acceptance_unproven"));
}

#[test]
fn present_codex_with_zero_hooks_warns() {
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some(HOOKS_CODEX_ZERO),
        &everywhere,
    );
    let warned = warnings(&got);
    assert_eq!(warned.len(), 1, "{got:#?}");
    assert_eq!(warned[0].subject, "yupana guard [worker] hooks codex");
    assert!(warned[0].detail.contains("0 yupana hook items"));
}

#[test]
fn absent_harness_with_zero_hooks_is_not_a_warning() {
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some(HOOKS_CODEX_ZERO),
        &|h: &str| h == "claude",
    );
    assert!(warnings(&got).is_empty(), "{got:#?}");
}

#[test]
fn unparseable_output_is_unknown_not_healthy() {
    for bad in ["policy mode: off\n", "{\"tenant\": \"worker\"}", ""] {
        let got = guard_findings(Some("worker"), bad, Some(HOOKS_BOTH), &everywhere);
        assert_eq!(got.len(), 1, "{got:#?}");
        assert_eq!(got[0].level, Level::Warn);
        assert!(got[0].detail.starts_with("UNKNOWN"), "{}", got[0].detail);
    }
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some("claude hooks are fine"),
        &everywhere,
    );
    let warned = warnings(&got);
    assert_eq!(warned.len(), 1);
    assert!(warned[0].detail.starts_with("UNKNOWN"));
}

#[test]
fn hooks_status_parses_both_shapes() {
    let st = parse_hooks_status(HOOKS_BOTH).unwrap();
    assert_eq!(
        st[0],
        HarnessHooks {
            harness: "claude".into(),
            items: 198,
            expected: None,
            counts: Some((198, 198, 198))
        }
    );
    let direct = parse_hooks_status("claude: 0/6 yupana hook(s) in /h/.claude/settings.json\ncodex: 2/2 yupana hook(s) in /h/.codex/config.toml\n").unwrap();
    assert_eq!(direct[0].items, 0);
    assert_eq!(direct[1].items, 2);
    assert!(parse_hooks_status("").is_none());
    assert!(parse_hooks_status("claude: 3 hook item(s) via st\nnonsense\n").is_none());
}

#[test]
fn tenants_default_to_yupanas_own() {
    assert_eq!(tenants_from_env(None), vec![None]);
    assert_eq!(tenants_from_env(Some(" , ")), vec![None]);
    assert_eq!(
        tenants_from_env(Some("worker, sattler")),
        vec![Some("worker".to_owned()), Some("sattler".to_owned())]
    );
}

#[test]
fn missing_present_harness_and_partial_hooks_warn() {
    let base = status("enforce", USER_CONFIG, "accepted");
    let missing = guard_findings(
        None,
        &base,
        Some("claude: 6/6 yupana hook(s) in settings.json\n"),
        &everywhere,
    );
    assert!(warnings(&missing)
        .iter()
        .any(|f| f.subject.ends_with("hooks codex")));
    for hooks in [
        "claude: 1/6 yupana hook(s) in settings.json\ncodex: 2/2 yupana hook(s) in config.toml\n",
        "claude: 6 hook item(s) via st; configured ok 6, live ok 0, firing ok 0\ncodex: 2/2 yupana hook(s) in config.toml\n",
    ] {
        let got = guard_findings(None, &base, Some(hooks), &everywhere);
        assert!(warnings(&got).iter().any(|f| f.detail.contains("incomplete hook coverage")));
    }
}

#[test]
fn absent_signed_cache_warns() {
    let base =
        status("enforce", USER_CONFIG, "accepted").replace("\"loaded\": true", "\"loaded\": false");
    let got = guard_findings(None, &base, Some(HOOKS_BOTH), &everywhere);
    assert!(warnings(&got)
        .iter()
        .any(|f| f.subject.ends_with("signed cache")));
}

fn check_coverage(codex: &str, expected: &str) {
    let body =
        format!("claude: 2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2\n{codex}");
    let got = guard_findings(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some(&body),
        &everywhere,
    );
    let result = super::super::verify_hooks_with(&body, everywhere, || {
        panic!("unexpected inactivity check for {body}")
    });
    if expected == "complete" {
        assert!(warnings(&got).is_empty(), "{got:?}");
        result.unwrap();
    } else {
        assert!(
            warnings(&got).iter().any(|f| f.detail.contains(expected)),
            "{body}: {got:?}"
        );
        assert!(!got
            .iter()
            .any(|f| f.subject.ends_with("hooks codex") && f.level == Level::Ok));
        let error = result.unwrap_err().to_string();
        assert!(error.contains(expected), "{body}: {error}");
    }
}

#[test]
fn partial_or_inconsistent_counts_are_incomplete() {
    for (c, l, f) in [
        (1, 1, 1),
        (1, 2, 2),
        (2, 1, 2),
        (2, 2, 1),
        (2, 2, 0),
        (2, 0, 2),
        (3, 2, 2),
        (2, 3, 2),
        (2, 2, 3),
    ] {
        check_coverage(
            &format!("codex: 2 hook item(s) via st; configured ok {c}, live ok {l}, firing ok {f}"),
            "incomplete",
        );
    }
    check_coverage(
        "codex: 0 hook item(s) via st; configured ok 0, live ok 0, firing ok 0",
        "incomplete",
    );
}

#[test]
fn missing_or_malformed_counts_are_unknown() {
    for suffix in [
        "",
        "; configured ok 2, live ok x, firing ok 2",
        "; configured ok 2, live ok 0",
        "; configured ok 2, live ok 2, firing ok 2x",
        "; configured ok 2, live ok 2, firing ok 2, firing ok 1",
    ] {
        check_coverage(&format!("codex: 2 hook item(s) via st{suffix}"), "UNKNOWN");
    }
}

#[test]
fn both_present_harnesses_need_one_complete_result() {
    let complete = "codex: 2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2";
    check_coverage(complete, "complete");
    check_coverage("", "UNKNOWN");
    check_coverage(&format!("{complete}\n{complete}"), "UNKNOWN");
    check_coverage("codex: 1/2 yupana hook(s) in config.toml", "incomplete");
    check_coverage("codex: 2/2 yupana hook(s) in config.toml", "complete");
}

#[test]
fn silent_count_cannot_exceed_total() {
    check_coverage(
        "codex: 2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 3",
        "UNKNOWN",
    );
    check_coverage(
        "codex: 2 hook item(s) via st; configured ok 2, live ok 3, firing ok 2, silent 1",
        "UNKNOWN",
    );
}

#[test]
fn firing_and_silent_must_fit_live_hooks() {
    check_coverage(
        "codex: 2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 1",
        "UNKNOWN",
    );
    check_coverage(
        "codex: 2 hook item(s) via st; configured ok 2, live ok 1, firing ok 1, silent 1",
        "UNKNOWN",
    );
}

#[test]
fn silent_hooks_require_live_hooks_even_when_idle() {
    check_coverage(
        "codex: 1 hook item(s) via st; configured ok 1, live ok 0, firing ok 0, silent 1",
        "UNKNOWN",
    );
}

#[test]
fn firing_and_silent_cannot_overflow() {
    let n = u64::MAX;
    check_coverage(
        &format!("codex: {n} hook item(s) via st; configured ok {n}, live ok {n}, firing ok {n}, silent 1"),
        "UNKNOWN",
    );
}

#[test]
fn valid_silent_counts_preserve_coverage_diagnostics() {
    check_coverage(
        "codex: 2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 0",
        "complete",
    );
    for live in [2, 3] {
        check_coverage(
            &format!("codex: 3 hook item(s) via st; configured ok 3, live ok {live}, firing ok 1, silent 1"),
            "incomplete",
        );
    }
}
