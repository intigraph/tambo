use super::*;
use serde_json::json;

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
    "claude: 198 hook item(s) via st; configured ok 198, live ok 30, firing ok 20, silent 0\n\
codex: 8 hook item(s) via st; configured ok 8, live ok 8, firing ok 4, silent 0\n";

const HOOKS_CODEX_ZERO: &str =
    "claude: 198 hook item(s) via st; configured ok 198, live ok 30, firing ok 20, silent 0\n\
codex: 0 hook item(s) via st; configured ok 0, live ok 0, firing ok 0, silent 0\n";

/// `n` Yupana items of one harness in the given st states.
type States<'a> = (usize, &'a str, &'a str, &'a str);

/// A synthetic `st ops hooks check --json` report.
fn st_report(harnesses: &[(&str, &[States])]) -> Value {
    let mut items = vec![
        // Another bundle's defect and another harness say nothing about these hooks.
        json!({"bundle":"other","harness":"claude","configured":"ok","live":"ok","firing":"silent"}),
        json!({"bundle":"yupana","harness":"opencode","configured":"missing","live":"stale","firing":"not-checked"}),
    ];
    for (harness, states) in harnesses {
        for (n, configured, live, firing) in *states {
            for _ in 0..*n {
                items.push(json!({"bundle":"yupana","harness":harness,
                    "configured":configured,"live":live,"firing":firing}));
            }
        }
    }
    json!({"schema":"st.hook-check/1","store_error":null,"registry_errors":[],"items":items})
}

/// The report behind `HOOKS_BOTH`.
fn both_report() -> Value {
    st_report(&[
        (
            "claude",
            &[
                (20, "ok", "ok", "ok"),
                (10, "ok", "ok", "not-checked"),
                (168, "ok", "not-checked", "not-checked"),
            ],
        ),
        (
            "codex",
            &[(4, "ok", "ok", "ok"), (4, "ok", "ok", "not-checked")],
        ),
    ])
}

fn guard_with(
    tenant: Option<&str>,
    status: &str,
    hooks: Option<&str>,
    present: &dyn Fn(&str) -> bool,
    report: &dyn Fn() -> anyhow::Result<Value>,
) -> Vec<Finding> {
    guard_findings(tenant, status, hooks, present, &HookCheck::new(report))
}

fn guard(
    tenant: Option<&str>,
    status: &str,
    hooks: Option<&str>,
    present: &dyn Fn(&str) -> bool,
) -> Vec<Finding> {
    guard_with(tenant, status, hooks, present, &|| Ok(both_report()))
}

fn everywhere(_: &str) -> bool {
    true
}

fn warnings(findings: &[Finding]) -> Vec<&Finding> {
    findings.iter().filter(|f| f.level != Level::Ok).collect()
}

#[test]
fn guarding_host_is_clean() {
    let got = guard(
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
        && f.detail.contains("configured 8, live 8, firing 4")));
}

#[test]
fn mode_off_from_compiled_default_warns() {
    let got = guard(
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
    let got = guard(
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
    let got = guard(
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
    let got = guard(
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
    let got = guard(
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
        let got = guard(Some("worker"), bad, Some(HOOKS_BOTH), &everywhere);
        assert_eq!(got.len(), 1, "{got:#?}");
        assert_eq!(got[0].level, Level::Warn);
        assert!(got[0].detail.starts_with("UNKNOWN"), "{}", got[0].detail);
    }
    let got = guard(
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
            counts: Some((198, 30, 20))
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
    let missing = guard(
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
        let got = guard_with(None, &base, Some(hooks), &everywhere, &|| {
            Ok(st_report(&[(
                "claude",
                &[(6, "ok", "not-checked", "not-checked")],
            )]))
        });
        assert!(warnings(&got).iter().any(|f| f.detail.contains("incomplete hook coverage")));
    }
}

#[test]
fn absent_signed_cache_warns() {
    let base =
        status("enforce", USER_CONFIG, "accepted").replace("\"loaded\": true", "\"loaded\": false");
    let got = guard(None, &base, Some(HOOKS_BOTH), &everywhere);
    assert!(warnings(&got)
        .iter()
        .any(|f| f.subject.ends_with("signed cache")));
}

const HARNESSES: [&str; 2] = ["claude", "codex"];

/// Put one harness line through doctor and through verify, with only that
/// harness present, and require the two to agree with `expected`:
/// "complete", "incomplete" or "UNKNOWN". Returns doctor's detail.
fn judge(
    harness: &str,
    line: &str,
    report: &dyn Fn() -> anyhow::Result<Value>,
    expected: &str,
) -> String {
    let present = |name: &str| name == harness;
    let got = guard_with(
        None,
        &status("enforce", USER_CONFIG, "accepted"),
        Some(line),
        &present,
        report,
    );
    let hooks: Vec<_> = got
        .iter()
        .filter(|f| {
            f.subject.ends_with("] hooks") || f.subject.ends_with(&format!("hooks {harness}"))
        })
        .collect();
    assert_eq!(hooks.len(), 1, "{line}: {got:?}");
    let detail = hooks[0].detail.clone();
    let result = super::super::verify_hooks_with(line, present, report);
    if expected == "complete" {
        assert_eq!(hooks[0].level, Level::Ok, "{line}: {detail}");
        result.unwrap_or_else(|error| panic!("{line}: {error}"));
    } else {
        assert_eq!(hooks[0].level, Level::Warn, "{line}: {detail}");
        assert!(detail.contains(expected), "{line}: {detail}");
        let error = result.expect_err(line).to_string();
        assert!(error.contains(expected), "{line}: {error}");
    }
    detail
}

/// The line Yupana prints for these items.
fn line_for(harness: &str, states: &[States]) -> String {
    let count = |hit: &dyn Fn(&States) -> bool| -> usize {
        states.iter().filter(|s| hit(s)).map(|s| s.0).sum()
    };
    format!(
        "{harness}: {} hook item(s) via st; configured ok {}, live ok {}, firing ok {}, silent {}",
        count(&|_| true),
        count(&|s| s.1 == "ok"),
        count(&|s| s.2 == "ok"),
        count(&|s| s.3 == "ok"),
        count(&|s| s.3 == "silent"),
    )
}

/// Judge a line and its matching report for both harnesses.
fn judge_states(states: &[States], expected: &str) -> String {
    let mut detail = String::new();
    for harness in HARNESSES {
        detail = judge(
            harness,
            &line_for(harness, states),
            &|| Ok(st_report(&[(harness, states)])),
            expected,
        );
    }
    detail
}

fn no_check() -> anyhow::Result<Value> {
    panic!("unexpected st hook check")
}

/// Judge a line that must be settled without reading the st report.
fn judge_line(rest: &str, expected: &str) {
    for harness in HARNESSES {
        judge(harness, &format!("{harness}: {rest}"), &no_check, expected);
    }
}

#[test]
fn healthy_hosts_with_unchecked_hooks_pass() {
    for (states, line, proven, unchecked) in [
        (
            &[
                (12, "ok", "ok", "ok"),
                (6, "ok", "ok", "not-checked"),
                (18, "ok", "not-checked", "not-checked"),
            ][..],
            "36 hook item(s) via st; configured ok 36, live ok 18, firing ok 12, silent 0",
            12,
            24,
        ),
        (
            &[
                (4, "ok", "ok", "ok"),
                (128, "ok", "not-checked", "not-checked"),
            ],
            "132 hook item(s) via st; configured ok 132, live ok 4, firing ok 4, silent 0",
            4,
            128,
        ),
        (
            &[(4, "ok", "ok", "ok"), (2, "ok", "ok", "not-checked")],
            "6 hook item(s) via st; configured ok 6, live ok 6, firing ok 4, silent 0",
            4,
            2,
        ),
    ] {
        assert!(line_for("claude", states).ends_with(line), "{line}");
        let detail = judge_states(states, "complete");
        assert!(
            detail.contains(&format!("{proven} proven firing, {unchecked} not checked")),
            "{detail}"
        );
    }
}

#[test]
fn live_hook_without_a_firing_verdict_passes_but_is_not_proven() {
    let detail = judge_states(&[(1, "ok", "ok", "not-checked")], "complete");
    assert!(
        detail.contains("0 proven firing, 1 not checked"),
        "{detail}"
    );
}

#[test]
fn capture_off_passes_and_is_named_separately() {
    let detail = judge_states(
        &[
            (1, "ok", "ok", "ok"),
            (2, "ok", "ok", "capture-off"),
            (3, "ok", "ok", "not-checked"),
        ],
        "complete",
    );
    assert!(
        detail.contains("1 proven firing, 3 not checked, 2 capture off"),
        "{detail}"
    );
}

#[test]
fn one_defective_item_is_incomplete_and_counted() {
    for (item, named) in [
        ((1, "ok", "stale", "not-checked"), "1 stale"),
        ((1, "ok", "ok", "silent"), "1 silent"),
        (
            (1, "missing", "not-checked", "not-checked"),
            "1 not configured",
        ),
        (
            (1, "unsupported", "not-checked", "not-checked"),
            "1 not configured",
        ),
        ((1, "duplicate", "ok", "ok"), "1 not configured"),
        (
            (1, "unreadable", "not-checked", "not-checked"),
            "1 not configured",
        ),
    ] {
        let detail = judge_states(&[(5, "ok", "ok", "ok"), item], "incomplete");
        assert!(detail.contains(named), "{detail}");
    }
}

#[test]
fn one_unknown_item_is_unknown() {
    for item in [
        (1, "ok", "unknown", "not-checked"),
        (1, "ok", "ok", "unknown"),
        // Words this code does not know.
        (1, "paused", "ok", "ok"),
        (1, "ok", "paused", "not-checked"),
        (1, "ok", "ok", "paused"),
        // Combinations st does not produce.
        (1, "ok", "not-checked", "ok"),
        (1, "ok", "ok", "not-in-use"),
        (1, "ok", "not-in-use", "not-in-use"),
    ] {
        judge_states(&[(5, "ok", "ok", "ok"), item], "UNKNOWN");
    }
    let detail = judge_states(&[(1, "paused", "paused", "paused")], "UNKNOWN");
    assert!(detail.contains("1 item(s) in an unknown"), "{detail}");
}

#[test]
fn unusable_report_is_unknown() {
    let states: &[States] = &[(2, "ok", "ok", "ok")];
    for harness in HARNESSES {
        let line = line_for(harness, states);
        let good = st_report(&[(harness, states)]);
        judge(harness, &line, &|| Ok(good.clone()), "complete");
        for (key, value) in [
            ("schema", json!("st.hook-check/2")),
            ("schema", Value::Null),
            ("store_error", json!("no store found")),
            ("registry_errors", json!([{"file":"x","reason":"y"}])),
            ("registry_errors", Value::Null),
            ("items", Value::Null),
            ("items", json!([])),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            judge(harness, &line, &|| Ok(bad.clone()), "UNKNOWN");
        }
        for key in ["schema", "store_error", "registry_errors", "items"] {
            let mut bad = good.clone();
            bad.as_object_mut().unwrap().remove(key);
            judge(harness, &line, &|| Ok(bad.clone()), "UNKNOWN");
        }
        for key in ["configured", "live", "firing"] {
            let mut bad = good.clone();
            let last = bad["items"].as_array_mut().unwrap().last_mut().unwrap();
            last.as_object_mut().unwrap().remove(key);
            judge(harness, &line, &|| Ok(bad.clone()), "UNKNOWN");
        }
        judge(harness, &line, &|| Ok(json!({})), "UNKNOWN");
        judge(harness, &line, &|| anyhow::bail!("no st"), "UNKNOWN");
    }
}

#[test]
fn differing_item_total_is_unknown() {
    let states: &[States] = &[(2, "ok", "ok", "ok")];
    for harness in HARNESSES {
        for reported in [1, 3] {
            let report = st_report(&[(harness, &[(reported, "ok", "ok", "ok")])]);
            judge(
                harness,
                &line_for(harness, states),
                &|| Ok(report.clone()),
                "UNKNOWN",
            );
        }
    }
}

#[test]
fn differing_item_total_is_unknown_when_the_configured_counts_agree() {
    for harness in HARNESSES {
        // Yupana counts one item more than st: nothing else tells them apart.
        let line = format!(
            "{harness}: 3 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 0"
        );
        let report = st_report(&[(harness, &[(2, "ok", "ok", "ok")])]);
        let detail = judge(harness, &line, &|| Ok(report.clone()), "UNKNOWN");
        assert!(
            detail.contains("yupana reports 3 hook item(s) and st reports 2"),
            "{detail}"
        );
    }
}

#[test]
fn stale_hooks_say_to_relaunch_the_older_sessions() {
    const ADVICE: &str = "relaunch the sessions that were started before the hook change";
    let healthy = (5, "ok", "ok", "ok");
    for harness in HARNESSES {
        let states: &[States] = &[healthy, (1, "ok", "stale", "not-checked")];
        let line = line_for(harness, states);
        let report = || Ok(st_report(&[(harness, states)]));
        assert!(judge(harness, &line, &report, "incomplete").contains(ADVICE));
        let error = super::super::verify_hooks_with(&line, |n| n == harness, report)
            .unwrap_err()
            .to_string();
        assert!(error.contains(ADVICE), "{error}");
    }
    // A relaunch repairs no other defect.
    let silent = judge_states(&[healthy, (1, "ok", "ok", "silent")], "incomplete");
    assert!(!silent.contains("relaunch"), "{silent}");
}

#[test]
fn live_and_firing_totals_of_the_two_reads_are_not_compared() {
    for harness in HARNESSES {
        for (live, firing) in [(0, 0), (1, 0), (3, 3)] {
            let line = format!("{harness}: 3 hook item(s) via st; configured ok 3, live ok {live}, firing ok {firing}, silent 0");
            let report = st_report(&[(
                harness,
                &[
                    (2, "ok", "ok", "ok"),
                    (1, "ok", "not-checked", "not-checked"),
                ],
            )]);
            judge(harness, &line, &|| Ok(report.clone()), "complete");
        }
    }
}

#[test]
fn configured_count_of_the_line_must_match_the_report() {
    for harness in HARNESSES {
        let line = format!(
            "{harness}: 2 hook item(s) via st; configured ok 1, live ok 2, firing ok 2, silent 0"
        );
        let report = st_report(&[(harness, &[(2, "ok", "ok", "ok")])]);
        judge(harness, &line, &|| Ok(report.clone()), "UNKNOWN");
    }
}

#[test]
fn zero_items_are_incomplete() {
    judge_line(
        "0 hook item(s) via st; configured ok 0, live ok 0, firing ok 0, silent 0",
        "incomplete",
    );
}

#[test]
fn no_live_item_needs_proven_inactivity() {
    judge_states(&[(2, "ok", "not-checked", "not-checked")], "incomplete");
    let idle: &[States] = &[(2, "ok", "not-in-use", "not-in-use")];
    for harness in HARNESSES {
        // Verify accepts proven inactivity; doctor still warns about it.
        let line = line_for(harness, idle);
        let mut report = st_report(&[(harness, idle)]);
        report["items"].as_array_mut().unwrap().remove(0);
        super::super::verify_hooks_with(&line, |n| n == harness, || Ok(report.clone())).unwrap();
        let got = guard_with(
            None,
            &status("enforce", USER_CONFIG, "accepted"),
            Some(&line),
            &|n| n == harness,
            &|| Ok(report.clone()),
        );
        assert!(warnings(&got)
            .iter()
            .any(|f| f.detail.contains("incomplete hook coverage")
                && f.detail.contains("not in use")));
        // Another bundle of the harness without that verdict withdraws the proof.
        report["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"bundle":"other","harness":harness,
            "configured":"ok","live":"not-checked","firing":"not-checked"}));
        judge(harness, &line, &|| Ok(report.clone()), "incomplete");
    }
}

#[test]
fn impossible_or_malformed_lines_are_unknown() {
    for rest in [
        "2 hook item(s) via st",
        "2 hook item(s) via st; configured ok 2, live ok x, firing ok 2",
        "2 hook item(s) via st; configured ok 2, live ok 0",
        "2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2x",
        "2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, firing ok 1",
        "2 hook item(s) via st; configured ok 3, live ok 2, firing ok 2",
        "2 hook item(s) via st; configured ok 2, live ok 3, firing ok 2",
        "2 hook item(s) via st; configured ok 2, live ok 2, firing ok 3",
        "2 hook item(s) via st; configured ok 2, live ok 0, firing ok 2",
        "2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 3",
        "2 hook item(s) via st; configured ok 2, live ok 3, firing ok 2, silent 1",
        "2 hook item(s) via st; configured ok 2, live ok 2, firing ok 2, silent 1",
        "2 hook item(s) via st; configured ok 2, live ok 1, firing ok 1, silent 1",
        "1 hook item(s) via st; configured ok 1, live ok 0, firing ok 0, silent 1",
        "18446744073709551615 hook item(s) via st; configured ok 18446744073709551615, live ok 18446744073709551615, firing ok 18446744073709551615, silent 1",
        "18446744073709551616 hook item(s) via st; configured ok 1, live ok 1, firing ok 1, silent 0",
    ] {
        judge_line(rest, "UNKNOWN");
    }
}

#[test]
fn a_present_harness_needs_exactly_one_line() {
    let line = "2/2 yupana hook(s) in config";
    judge("codex", &format!("claude: {line}"), &no_check, "UNKNOWN");
    judge(
        "codex",
        &format!("codex: {line}\ncodex: {line}"),
        &no_check,
        "UNKNOWN",
    );
}

#[test]
fn direct_registration_needs_have_to_equal_want() {
    judge_line("2/2 yupana hook(s) in config", "complete");
    for fraction in ["1/2", "3/2", "0/2", "0/0"] {
        judge_line(
            &format!("{fraction} yupana hook(s) in config"),
            "incomplete",
        );
    }
}

#[test]
fn one_report_serves_both_harnesses() {
    let calls = std::cell::Cell::new(0);
    let read = || {
        calls.set(calls.get() + 1);
        Ok(both_report())
    };
    super::super::verify_hooks_with(HOOKS_BOTH, everywhere, read).unwrap();
    assert_eq!(calls.get(), 1);
}
