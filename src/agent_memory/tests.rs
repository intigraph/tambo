use super::{
    assess, hooks,
    lifecycle::{self, Runner},
    render, verify, BUNDLE_NAME,
};
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Owner {
    root: PathBuf,
    registry: Vec<Value>,
    calls: Vec<Vec<String>>,
    fail_cy: bool,
    fail_register: bool,
    fail_provision: bool,
    report: Value,
    wrong_tools: bool,
}
impl Owner {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            registry: vec![],
            calls: vec![],
            fail_cy: false,
            fail_register: false,
            fail_provision: false,
            report: full_report(),
            wrong_tools: false,
        }
    }
}
impl Runner for Owner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<String> {
        self.calls.push(
            std::iter::once(program.to_string())
                .chain(args.iter().cloned())
                .collect(),
        );
        if program == "git" {
            if args.last().is_some_and(|s| s.ends_with("mcp-tools.json")) {
                return Ok(json!({"schema":"camayoc-mcp-tools/1","server":"camayoc-memory","tools":[{"name":"record_decision","inputSchema":{"type":"object"}}]}).to_string());
            }
            return Ok(if args.iter().any(|s| s == "rev-parse") {
                "a".repeat(40)
            } else {
                "---\nname: camayoc-memory\n---\nGenerated producer skill: cy record decision; cy recall decision\n".to_string()
            });
        }
        if program == "bobbin" {
            return Ok(crate::hook_bundles::BUNDLES[0].1.to_string());
        }
        if program == "cy" {
            if self.fail_cy {
                bail!("fixture missing CLI");
            }
            return Ok("camayoc 0.1.4 --hook".to_string());
        }
        if program != "st" {
            bail!("unexpected command");
        }
        if args.iter().any(|s| s == "list") {
            return Ok(json!({"bundles":self.registry,"errors":[]}).to_string());
        }
        if args.iter().any(|s| s == "check") {
            let mut report = self.report.clone();
            report["root"] = json!(args[1]);
            return Ok(report.to_string());
        }
        if args.iter().any(|s| s == "provision") {
            if self.fail_provision {
                bail!("permission denied");
            }
            return Ok(json!({"version":1,"owner":"shantytown","agents":[{"name":"fixture","servers":["existing-owner-server"]}]}).to_string());
        }
        let directory = self.root.join("hook-bundles");
        fs::create_dir_all(&directory)?;
        if args.iter().any(|s| s == "register") {
            if self.fail_register {
                bail!("fixture registration refused");
            }
            let value: Value = serde_json::from_slice(&fs::read(args.last().unwrap())?)?;
            let name = value["name"].as_str().unwrap();
            self.registry.retain(|r| r["name"] != name);
            fs::write(
                directory.join(format!("{name}.json")),
                serde_json::to_vec(&value)?,
            )?;
            self.registry.push(value.clone());
            return Ok(format!("{name}: installed"));
        }
        if args.iter().any(|s| s == "unregister") {
            let name = args.last().unwrap();
            self.registry.retain(|r| r["name"] != *name);
            fs::remove_file(directory.join(format!("{name}.json")))?;
            return Ok("removed".to_string());
        }
        bail!("unexpected owner command")
    }
    fn input(&mut self, program: &str, args: &[String], body: &str) -> Result<String> {
        assert_eq!(program, "cy");
        assert_eq!(args, &["mcp".to_string()]);
        assert!(!body.contains("tools/call"));
        assert!(body.contains("tools/list"));
        if self.wrong_tools {
            return Ok(format!(
                "{}\n{}\n",
                json!({"id":1,"result":{"serverInfo":{"name":"camayoc-memory"}}}),
                json!({"id":2,"result":{"tools":[]}})
            ));
        }
        Ok(format!(
            "{}\n{}\n",
            json!({"id":1,"result":{"serverInfo":{"name":"camayoc-memory"}}}),
            json!({"id":2,"result":{"tools":[{"name":"record_decision","inputSchema":{"type":"object"}}]}})
        ))
    }
}
fn prepare(root: &Path) -> (PathBuf, Owner) {
    prepare_mode(root, super::RedirectMode::Copy)
}
fn prepare_mode(root: &Path, mode: super::RedirectMode) -> (PathBuf, Owner) {
    let crew = root.join("crew");
    fs::create_dir_all(&crew).unwrap();
    fs::write(
        crew.join("shantytown.toml"),
        "# original\n[env]\nUNRELATED = 'keep'\n",
    )
    .unwrap();
    let bobbin = root.join("bobbin.toml");
    fs::write(
        &bobbin,
        "# budget\n[context]\nknowledge_budget_pct = 20.0\n",
    )
    .unwrap();
    let output = root.join("memory-plan");
    let mut owner = Owner::new(crew.clone());
    lifecycle::create(
        lifecycle::Create {
            root: &crew,
            bobbin: &bobbin,
            person: "person-fixture",
            output: &output,
            source: &root.join("source"),
            claude_home: &root.join("claude"),
            codex_home: &root.join("codex"),
            issuer_name: Some("Fixture"),
            redirect_mode: mode,
        },
        &mut owner,
    )
    .unwrap();
    (output, owner)
}
fn full_report() -> Value {
    let mut rows = Vec::new();
    for harness in ["claude", "codex"] {
        rows.push(json!({"harness":harness,"bundle":"bobbin","version":"0.21.0","event":"UserPromptSubmit","configured":"ok","live":"ok","firing":"ok"}));
        for event in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "Stop",
            "SessionEnd",
        ] {
            if harness == "codex" && event == "SessionEnd" {
                continue;
            }
            rows.push(json!({"harness":harness,"bundle":BUNDLE_NAME,"version":"1.0.0","event":event,"configured":"ok","live":"ok","firing":"ok"}));
        }
    }
    json!({"schema":"st.hook-check/1","items":rows,"registry_errors":[]})
}

#[test]
fn rendering_preserves_choices_and_never_touches_auto_memory() {
    let (crew, bobbin) = render(
        "# keep\n[env]\nEXTRA='x'\n",
        "[context]\nknowledge_budget_pct=20\n",
        "person-fixture",
    )
    .unwrap();
    assert!(crew.contains("# keep") && crew.contains("EXTRA"));
    assert!(crew.contains("SHANTY_STOP_RULING_MEMORY") && crew.contains("CAMAYOC_MEMORY_REDIRECT"));
    assert!(bobbin.contains("knowledge_budget_pct=20"));
    assert!(!crew.contains("autoMemoryEnabled"));
    let (_, default) = render("", "", "person-fixture").unwrap();
    assert!(default.contains("15.0"));
    for input in [
        "[context]\nknowledge_budget_pct=0\n",
        "[context]\nknowledge_budget_pct=101\n",
        "context='bad'\n",
    ] {
        assert!(render("", input, "person-fixture").is_err());
    }
    assert!(render("env='bad'", "", "person-fixture").is_err());
}
#[test]
fn private_plan_does_not_mutate_targets_and_pins_generated_source() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let (plan, _) = prepare(temp.path());
    let loaded = lifecycle::load(&plan).unwrap();
    assert_eq!(loaded.source_revision, "a".repeat(40));
    assert_eq!(
        fs::metadata(&plan).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(plan.join("plan.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(fs::read_to_string(loaded.root.join("shantytown.toml"))
        .unwrap()
        .contains("UNRELATED = 'keep'"));
    assert!(!temp
        .path()
        .join("claude/skills/camayoc-memory/SKILL.md")
        .exists());
}
#[test]
fn bobbin_reinstall_and_rollback_preserve_independent_stop_hooks() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let registry = owner.root.join("hook-bundles");
    fs::create_dir_all(&registry).unwrap();
    let quipu: Value = serde_json::from_str(include_str!("../../hook-bundles/quipu.json")).unwrap();
    let feedback = json!({
        "schema": "st.hook-bundle/1", "name": "feedback", "version": "1",
        "owner": "fixture", "roles": ["*"],
        "hooks": [{"event": "Stop", "command": "fixture-reminder", "harnesses": ["claude", "codex"]}]
    });
    for bundle in [quipu, feedback] {
        let name = bundle["name"].as_str().unwrap();
        fs::write(registry.join(format!("{name}.json")), bundle.to_string()).unwrap();
        owner.registry.push(bundle);
    }
    let before = owner.registry.clone();
    let shipped: Value =
        serde_json::from_str(include_str!("../../hook-bundles/bobbin.json")).unwrap();

    // Inspect registrations only. The memory plan also owns unrelated prompt and Stop hooks.
    let check = |owner: &Owner, installed: bool| {
        for harness in ["claude", "codex", "opencode", "agy"] {
            let mut prompts = Vec::new();
            let mut stops = Vec::new();
            for bundle in &owner.registry {
                if bundle["name"] == BUNDLE_NAME {
                    continue;
                }
                for hook in bundle["hooks"].as_array().unwrap() {
                    if let Some(names) = hook.get("harnesses") {
                        if !names.as_array().unwrap().iter().any(|name| name == harness) {
                            continue;
                        }
                    }
                    let command = hook["command"].as_str().unwrap();
                    match hook["event"].as_str().unwrap() {
                        "UserPromptSubmit" => prompts.push(command),
                        "Stop" => stops.push(command),
                        _ => {}
                    }
                }
            }
            if installed {
                assert_eq!(
                    prompts,
                    ["bobbin hook inject-context --budget 60 || true"],
                    "{harness}"
                );
            } else {
                assert!(prompts.is_empty(), "{harness}");
            }
            stops.sort_unstable();
            if matches!(harness, "claude" | "codex") {
                assert_eq!(
                    stops,
                    [
                        "$HOME/.gt/hooks/quipu-session-capture.sh",
                        "fixture-reminder"
                    ],
                    "{harness}"
                );
            } else {
                assert!(stops.is_empty(), "{harness}");
            }
        }
    };

    check(&owner, false);
    for _ in 0..2 {
        lifecycle::apply(&directory, &mut owner).unwrap();
        let registered: Value =
            serde_json::from_slice(&fs::read(registry.join("bobbin.json")).unwrap()).unwrap();
        assert_eq!(registered, shipped);
        check(&owner, true);
    }
    lifecycle::restore(&directory, &mut owner).unwrap();
    check(&owner, false);
    assert_eq!(owner.registry, before);
    assert!(!registry.join("bobbin.json").exists());
}

#[test]
fn apply_and_restore_are_lossless_and_keep_prior_bundle_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let plan = lifecycle::load(&directory).unwrap();
    let before = fs::read(plan.root.join("shantytown.toml")).unwrap();
    let old = json!({"schema":"st.hook-bundle/1","name":"bobbin","version":"prior","owner":"producer","roles":["*"],
        "hooks":[{"event":"UserPromptSubmit","command":"bobbin hook old","evidence":{"command":"producer-evidence","max_age_seconds":42}}]});
    fs::create_dir_all(plan.root.join("hook-bundles")).unwrap();
    fs::write(
        plan.root.join("hook-bundles/bobbin.json"),
        serde_json::to_vec(&old).unwrap(),
    )
    .unwrap();
    owner.registry.push(old.clone());
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert!(temp
        .path()
        .join("claude/skills/camayoc-memory/SKILL.md")
        .exists());
    assert!(temp
        .path()
        .join("codex/skills/camayoc-memory/SKILL.md")
        .exists());
    lifecycle::apply(&directory, &mut owner).unwrap();
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert_eq!(fs::read(plan.root.join("shantytown.toml")).unwrap(), before);
    assert!(!temp
        .path()
        .join("codex/skills/camayoc-memory/SKILL.md")
        .exists());
    assert!(!temp.path().join("claude/skills/camayoc-memory").exists());
    assert!(!temp.path().join("codex/skills/camayoc-memory").exists());
    let restored: Value =
        serde_json::from_slice(&fs::read(plan.root.join("hook-bundles/bobbin.json")).unwrap())
            .unwrap();
    assert_eq!(restored, old);
    let stamp = fs::metadata(plan.root.join("shantytown.toml"))
        .unwrap()
        .modified()
        .unwrap();
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert_eq!(
        fs::metadata(plan.root.join("shantytown.toml"))
            .unwrap()
            .modified()
            .unwrap(),
        stamp
    );
}
#[test]
fn edits_since_review_and_since_apply_are_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let path = owner.root.join("shantytown.toml");
    let before = fs::read(&path).unwrap();
    fs::write(&path, "# operator edit\n").unwrap();
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# operator edit\n");
    fs::write(&path, before).unwrap();
    lifecycle::apply(&directory, &mut owner).unwrap();
    fs::write(&path, "# later edit\n").unwrap();
    assert!(lifecycle::restore(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# later edit\n");
}
#[test]
fn missing_prerequisite_and_changed_staged_bundle_cannot_write_targets() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let path = owner.root.join("shantytown.toml");
    let before = fs::read(&path).unwrap();
    owner.fail_cy = true;
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    owner.fail_cy = false;
    fs::write(directory.join("bundle-1.json"), "{}").unwrap();
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}
#[test]
fn partial_application_remains_restorable() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let path = owner.root.join("shantytown.toml");
    let before = fs::read(&path).unwrap();
    owner.fail_register = true;
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    let state: Value =
        serde_json::from_slice(&fs::read(directory.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["phase"], "applying");
    owner.fail_register = false;
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert_eq!(fs::read(path).unwrap(), before);
}
#[test]
fn configured_and_live_are_not_firing_and_one_harness_is_insufficient() {
    for value in ["unknown", "not-checked", "silent"] {
        let mut report = full_report();
        report["items"][1]["firing"] = json!(value);
        assert_eq!(assess(&report).unwrap()["hook_setup_status"], "pending");
    }
    let mut report = full_report();
    report["items"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["harness"] != "codex");
    assert_eq!(assess(&report).unwrap()["hook_setup_status"], "pending");
    assert!(assess(&json!({"schema":"unsupported","items":[]})).is_err());
}
#[test]
fn hook_success_never_approves_disabling_auto_memory() {
    let report = assess(&full_report()).unwrap();
    assert_eq!(report["hook_setup_status"], "verified");
    assert_eq!(report["auto_memory_eligible"], false);
    assert_eq!(report["auto_memory_changed"], false);
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    let user = temp.path().join("claude/settings.json");
    fs::write(&user, "{\"autoMemoryEnabled\":true,\"other\":1}").unwrap();
    let bytes = fs::read(&user).unwrap();
    let time = fs::metadata(&user).unwrap().modified().unwrap();
    assert!(super::disable_auto_memory(&directory, &mut owner).is_err());
    assert_eq!(fs::read(&user).unwrap(), bytes);
    assert_eq!(fs::metadata(&user).unwrap().modified().unwrap(), time);
}
#[test]
fn verification_checks_actual_files_as_well_as_owner_report() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "verified"
    );
    fs::remove_file(temp.path().join("codex/skills/camayoc-memory/SKILL.md")).unwrap();
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
}
#[test]
fn receipts_require_current_applied_plan_success_and_session_identity() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    assert!(hooks::record(&directory, "codex", "Stop", "session", 0).is_err());
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert!(hooks::record(&directory, "codex", "Stop", "", 0).is_err());
    assert!(hooks::record(&directory, "codex", "Stop", "session", 1).is_err());
    assert!(hooks::record(&directory, "codex", "SessionEnd", "session", 0).is_err());
    hooks::record(&directory, "codex", "Stop", "session", 0).unwrap();
    assert!(hooks::evidence(&directory, "codex", "Stop").unwrap() > 0.0);
    assert!(hooks::evidence(&directory, "claude", "Stop").is_err());
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert!(hooks::evidence(&directory, "codex", "Stop").is_err());
}
#[test]
fn receipts_do_not_store_prompt_text_and_malformed_receipts_never_prove_firing() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    hooks::record(&directory, "claude", "PreToolUse", "fixture-session", 2).unwrap();
    let path = directory.join("receipts/claude-PreToolUse.json");
    let v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(v.get("text").is_none() && v.get("prompt").is_none());
    fs::write(path, "{partial").unwrap();
    assert!(hooks::evidence(&directory, "claude", "PreToolUse").is_err());
}
#[test]
fn plan_tampering_or_nonprivate_plan_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let (directory, _) = prepare(temp.path());
    let path = directory.join("plan.json");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(lifecycle::load(&directory).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let mut v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["source_revision"] = json!("b".repeat(40));
    fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(lifecycle::load(&directory).is_err());
}

#[test]
fn generated_schema_mismatch_refuses_before_configuration_writes() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let path = owner.root.join("shantytown.toml");
    let before = fs::read(&path).unwrap();
    owner.wrong_tools = true;
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read(path).unwrap(), before);
}
#[test]
fn edited_registered_evidence_is_preserved_on_restore() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    let path = owner.root.join("hook-bundles/camayoc-memory.json");
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["hooks"][0]["evidence"]["command"] = json!("operator-custom-evidence");
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(lifecycle::restore(&directory, &mut owner).is_err());
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        value
    );
}
#[test]
fn idle_roles_are_reported_without_demanding_a_fleet_restart() {
    let mut report = full_report();
    let mut idle = report["items"][1].clone();
    idle["live"] = json!("not-checked");
    idle["firing"] = json!("not-checked");
    report["items"].as_array_mut().unwrap().push(idle);
    assert_eq!(assess(&report).unwrap()["hook_setup_status"], "verified");
}
#[test]
fn bundle_does_not_emit_unsupported_codex_events_or_a_second_recall_hook() {
    let bundle = hooks::bundle(Path::new("/tmp/private plan"), super::RedirectMode::Copy);
    for row in bundle["hooks"].as_array().unwrap() {
        assert!(!row["command"].as_str().unwrap().contains("inject-context"));
        if row["harnesses"][0] == "codex" {
            assert_ne!(row["event"], "SessionEnd");
            assert_ne!(row["event"], "PreCompact");
        }
        assert!(row["evidence"]["command"]
            .as_str()
            .unwrap()
            .contains("--plan '/tmp/private plan'"));
    }
}

#[test]
fn redirect_choice_is_pinned_and_off_needs_no_pre_tool_firing() {
    use super::RedirectMode;
    for mode in [RedirectMode::Copy, RedirectMode::Block, RedirectMode::Off] {
        let temp = tempfile::tempdir().unwrap();
        let (directory, mut owner) = prepare_mode(temp.path(), mode);
        let plan = lifecycle::load(&directory).unwrap();
        assert_eq!(plan.redirect_mode, mode);
        let config: toml::Value = plan
            .changes
            .iter()
            .find(|c| c.path.ends_with("shantytown.toml"))
            .unwrap()
            .after
            .parse()
            .unwrap();
        assert_eq!(
            config["env"]["CAMAYOC_MEMORY_REDIRECT"].as_str(),
            Some(mode.as_str())
        );
        let pre: Vec<_> = plan.bundles[1]["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["event"] == "PreToolUse")
            .collect();
        if mode == RedirectMode::Off {
            assert!(pre.is_empty());
            assert!(hooks::producer_calls("claude", "PreToolUse", mode)
                .unwrap()
                .is_empty());
        } else {
            assert_eq!(pre.len(), 2);
            assert_eq!(
                hooks::producer_calls("claude", "PreToolUse", mode).unwrap(),
                vec![vec!["hook", "memory-redirect", "--mode", mode.as_str()]]
            );
        }
        lifecycle::apply(&directory, &mut owner).unwrap();
        owner.report["items"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["event"] != "PreToolUse");
        let result = verify(&directory, &mut owner).unwrap();
        assert_eq!(
            result["hook_setup_status"],
            if mode == RedirectMode::Off {
                "verified"
            } else {
                "pending"
            }
        );
        assert_eq!(result["auto_memory_eligible"], false);
    }
    assert_eq!(RedirectMode::default(), RedirectMode::Copy);
}

#[test]
fn standalone_redirect_is_refused_in_markers_and_parsed_commands() {
    for (relative, text) in [
        ("claude/settings.json", r#"{"hooks":{"PreToolUse":[{"hooks":[{"command":"cy hook memory\u002dredirect --mode copy"}]}]}}"#),
        ("codex/config.toml", "# >>> tambo: camayoc memory-redirect hook (aegis-gshu.1) >>>\n"),
        ("codex/config.toml", "[[hooks.PreToolUse]]\n[[hooks.PreToolUse.hooks]]\ncommand='cy hook memory-redirect --mode block'\n"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        let before = fs::read(&path).unwrap();
        let mut owner = Owner::new(temp.path().join("crew"));
        let result = lifecycle::create(lifecycle::Create {
            root: &temp.path().join("crew"), bobbin: &temp.path().join("bobbin.toml"), person: "person-fixture",
            output: &temp.path().join("plan"), source: &temp.path().join("source"),
            claude_home: &temp.path().join("claude"), codex_home: &temp.path().join("codex"),
            issuer_name: None, redirect_mode: super::RedirectMode::Copy,
        }, &mut owner);
        assert!(result.unwrap_err().to_string().contains("uninstall"));
        assert!(!temp.path().join("plan").exists());
        assert_eq!(before, fs::read(path).unwrap());
    }
}

#[test]
fn standalone_redirect_added_after_planning_refuses_apply_before_targets() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let plan = lifecycle::load(&directory).unwrap();
    let path = temp.path().join("claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"hooks":{"PreToolUse":[{"hooks":[{"command":"cy hook memory-redirect"}]}]}}"#,
    )
    .unwrap();
    assert!(lifecycle::apply(&directory, &mut owner)
        .unwrap_err()
        .to_string()
        .contains("uninstall"));
    for change in &plan.changes {
        let now = fs::read_to_string(&change.path).ok();
        assert_eq!(now, change.before);
    }
}

#[test]
fn restore_preserves_preexisting_or_nonempty_skill_directories() {
    let temp = tempfile::tempdir().unwrap();
    let existing = temp.path().join("claude/skills/camayoc-memory");
    fs::create_dir_all(&existing).unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    let added = temp.path().join("codex/skills/camayoc-memory/keep.txt");
    fs::write(&added, "user addition").unwrap();
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert!(existing.is_dir());
    assert_eq!(fs::read_to_string(added).unwrap(), "user addition");
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert!(existing.is_dir());
}

#[test]
fn reapply_takes_fresh_skill_directory_ownership_after_restore() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    lifecycle::restore(&directory, &mut owner).unwrap();
    let user_dir = temp.path().join("claude/skills/camayoc-memory");
    fs::create_dir_all(&user_dir).unwrap();
    lifecycle::apply(&directory, &mut owner).unwrap();
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert!(user_dir.is_dir());
    assert!(!temp.path().join("codex/skills/camayoc-memory").exists());
}
fn interrupted(temp: &Path) -> (PathBuf, Owner, PathBuf, String) {
    let (directory, mut owner) = prepare(temp);
    let path = owner.root.join("shantytown.toml");
    let before = fs::read_to_string(&path).unwrap();
    owner.fail_register = true;
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    owner.fail_register = false;
    (directory, owner, path, before)
}
fn phase(directory: &Path) -> Value {
    serde_json::from_slice::<Value>(&fs::read(directory.join("state.json")).unwrap()).unwrap()
        ["phase"]
        .clone()
}
#[test]
fn interrupted_apply_resumes_over_operator_edits_and_restore_keeps_them() {
    // aegis-9uq.1: the Mac plan stuck in "applying" because shantytown.toml
    // gained unrelated operator lines; apply and restore both refused forever.
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner, path, before) = interrupted(temp.path());
    assert_eq!(phase(&directory), "applying");
    let applied = fs::read_to_string(&path).unwrap();
    assert_ne!(applied, before);
    // Operator lines around AND between the reviewed lines (the Mac shape).
    let added: Vec<&str> = applied
        .split_inclusive('\n')
        .filter(|l| !before.split_inclusive('\n').any(|b| b == *l))
        .collect();
    assert!(added.len() >= 2, "fixture inserts too few lines to split");
    let split = applied.replacen(added[0], &format!("{}# between\n", added[0]), 1);
    let edited = format!("# operator edit\n{split}[later]\nkey = 1\n");
    fs::write(&path, &edited).unwrap();
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert_eq!(phase(&directory), "applied");
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    assert!(directory.join("rebased-changes.json").exists());
    lifecycle::restore(&directory, &mut owner).unwrap();
    let expected: String = edited
        .split_inclusive('\n')
        .filter(|l| !added.contains(l))
        .collect();
    assert!(expected.contains("# between\n") && expected.contains("[later]\n"));
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}
#[test]
fn resume_refuses_when_the_reviewed_lines_were_edited_or_are_ambiguous() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner, path, before) = interrupted(temp.path());
    let applied = fs::read_to_string(&path).unwrap();
    let added: Vec<&str> = applied
        .split_inclusive('\n')
        .filter(|l| !before.split_inclusive('\n').any(|b| b == *l))
        .collect();
    assert!(!added.is_empty());
    // A reviewed line changed: no rebase, no write.
    let changed = applied.replacen(added[0], "TAMPERED = 1\n", 1);
    fs::write(&path, &changed).unwrap();
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
    // The reviewed block twice: ambiguous, no rebase.
    let twice = format!("{applied}{}", added.concat());
    fs::write(&path, &twice).unwrap();
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), twice);
    // The reviewed lines out of order: no rebase.
    if added.len() >= 2 {
        let swapped = applied
            .replacen(added[0], "@@A@@\n", 1)
            .replacen(added[1], added[0], 1)
            .replacen("@@A@@\n", added[1], 1);
        fs::write(&path, &swapped).unwrap();
        assert!(lifecycle::apply(&directory, &mut owner).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), swapped);
    }
    assert!(!directory.join("rebased-changes.json").exists());
    assert_eq!(phase(&directory), "applying");
}
#[test]
fn a_plan_never_started_still_refuses_edits_since_review() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let path = owner.root.join("shantytown.toml");
    let edited = format!("# operator\n{}", fs::read_to_string(&path).unwrap());
    fs::write(&path, &edited).unwrap();
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
}
#[test]
fn owner_listing_default_harnesses_are_not_a_bundle_change() {
    // st's hooks list now fills a hook's absent harnesses with every harness it
    // supports (agy included); the registered file is unchanged (aegis-9uq.1).
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    lifecycle::apply(&directory, &mut owner).unwrap();
    let mut expanded = 0;
    for bundle in owner.registry.iter_mut() {
        for hook in bundle["hooks"].as_array_mut().unwrap() {
            if hook.get("harnesses").is_none() {
                hook["harnesses"] = json!(["claude", "codex", "opencode", "agy"]);
                expanded += 1;
            }
        }
    }
    assert!(
        expanded > 0,
        "fixture has no default-harness hook to expand"
    );
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert_eq!(phase(&directory), "applied");
    lifecycle::restore(&directory, &mut owner).unwrap();
    // A real edit to the registered file still refuses.
    lifecycle::apply(&directory, &mut owner).unwrap();
    let file = owner
        .root
        .join("hook-bundles")
        .join(format!("{BUNDLE_NAME}.json"));
    let mut raw: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["hooks"][0]["command"] = json!("operator-edited");
    fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    assert!(lifecycle::restore(&directory, &mut owner).is_err());
}
#[test]
fn a_hook_on_an_unapplied_plan_leaves_a_capture_off_marker_that_evidence_names() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    assert_eq!(hooks::run(&directory, "claude", "Stop"), 0);
    let marker: Value =
        serde_json::from_slice(&fs::read(directory.join(hooks::CAPTURE_OFF)).unwrap()).unwrap();
    assert!(marker["reason"].as_str().unwrap().contains("not applied"));
    assert_eq!(marker["event"], "Stop");
    let why = hooks::evidence(&directory, "claude", "Stop")
        .unwrap_err()
        .to_string();
    assert!(why.starts_with("capture off: "), "{why}");
    lifecycle::apply(&directory, &mut owner).unwrap();
    hooks::record(&directory, "claude", "Stop", "session", 0).unwrap();
    assert!(!directory.join(hooks::CAPTURE_OFF).exists());
    assert!(hooks::evidence(&directory, "claude", "Stop").unwrap() > 0.0);
}
#[test]
fn restore_of_an_interrupted_plan_removes_only_the_reviewed_lines() {
    // The roll-back path for a stale plan (installed tool schemas moved on):
    // restore must work over operator edits too, keeping them.
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner, path, before) = interrupted(temp.path());
    let applied = fs::read_to_string(&path).unwrap();
    let edited = format!("{applied}# operator after\n");
    fs::write(&path, &edited).unwrap();
    owner.wrong_tools = true;
    assert!(lifecycle::apply(&directory, &mut owner).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    lifecycle::restore(&directory, &mut owner).unwrap();
    assert_eq!(phase(&directory), "restored");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{before}# operator after\n")
    );
}
#[test]
fn resume_refuses_a_table_header_between_the_reviewed_lines() {
    // malcolm's tambo#321 finding: "[other]" between reviewed lines would move
    // the later ones out of their table while read-back still passed.
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner, path, before) = interrupted(temp.path());
    let applied = fs::read_to_string(&path).unwrap();
    let added: Vec<&str> = applied
        .split_inclusive('\n')
        .filter(|l| !before.split_inclusive('\n').any(|b| b == *l))
        .collect();
    assert!(added.len() >= 2, "fixture inserts too few lines to split");
    for header in ["[other]\n", "  [[array]]\n"] {
        let split = applied.replacen(added[0], &format!("{}{header}", added[0]), 1);
        fs::write(&path, &split).unwrap();
        assert!(
            lifecycle::apply(&directory, &mut owner).is_err(),
            "{header}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), split);
        assert!(!directory.join("rebased-changes.json").exists());
        assert!(
            lifecycle::restore(&directory, &mut owner).is_err(),
            "{header}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), split);
    }
    // A non-header operator line in the same place still rebases.
    let split = applied.replacen(added[0], &format!("{}# note\n", added[0]), 1);
    fs::write(&path, &split).unwrap();
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert_eq!(phase(&directory), "applied");
}
#[test]
fn resume_refuses_a_table_header_above_the_reviewed_lines() {
    // malcolm's tambo#323 F2: "[other]" inserted just above the block moves
    // every reviewed line into another table; each line is still present once
    // and in order, so only the nearest-header check catches it.
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner, path, before) = interrupted(temp.path());
    let applied = fs::read_to_string(&path).unwrap();
    let added: Vec<&str> = applied
        .split_inclusive('\n')
        .filter(|l| !before.split_inclusive('\n').any(|b| b == *l))
        .collect();
    assert!(!added.is_empty());
    for header in ["[other]\n", "  [[array]]\n"] {
        let moved = applied.replacen(added[0], &format!("{header}{}", added[0]), 1);
        fs::write(&path, &moved).unwrap();
        assert!(
            lifecycle::apply(&directory, &mut owner).is_err(),
            "{header}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), moved);
        assert!(!directory.join("rebased-changes.json").exists());
        assert!(
            lifecycle::restore(&directory, &mut owner).is_err(),
            "{header}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), moved);
    }
    // A comment in the same place keeps the table and still rebases.
    let moved = applied.replacen(added[0], &format!("# note\n{}", added[0]), 1);
    fs::write(&path, &moved).unwrap();
    lifecycle::apply(&directory, &mut owner).unwrap();
    assert_eq!(phase(&directory), "applied");
}
#[test]
fn a_prior_bundle_listed_with_default_harnesses_snapshots_and_a_real_edit_refuses() {
    // aegis-9uq.1 Mac apply: st listed the untouched prior bobbin bundle's
    // harness-less hooks with all four harnesses (agy included), and the
    // snapshot check refused it as "owner registry changed during snapshot".
    // "narrower" (malcolm, tambo#326): a listing narrower than the default must
    // not be copied over the file's absent field; it is a real change.
    for case in ["default", "edited", "narrower"] {
        let edited = case != "default";
        let temp = tempfile::tempdir().unwrap();
        let (directory, mut owner) = prepare(temp.path());
        let plan = lifecycle::load(&directory).unwrap();
        let file = json!({"schema":"st.hook-bundle/1","name":"bobbin","version":"prior","owner":"producer","roles":["*"],
            "hooks":[{"event":"UserPromptSubmit","command":"bobbin hook old"},
                     {"event":"SessionStart","command":"bobbin hook start","harnesses":["claude"]}]});
        fs::create_dir_all(plan.root.join("hook-bundles")).unwrap();
        fs::write(
            plan.root.join("hook-bundles/bobbin.json"),
            serde_json::to_vec(&file).unwrap(),
        )
        .unwrap();
        let mut listed = file.clone();
        listed["hooks"][0]["harnesses"] = json!(["claude", "codex", "opencode", "agy"]);
        if case == "edited" {
            // The file changed between listing and read: still refuses.
            listed["hooks"][0]["command"] = json!("bobbin hook other");
        }
        if case == "narrower" {
            listed["hooks"][0]["harnesses"] = json!(["claude"]);
        }
        owner.registry.push(listed);
        let result = lifecycle::apply(&directory, &mut owner);
        if edited {
            let why = result.unwrap_err().to_string();
            assert!(
                why.contains("owner registry changed during snapshot"),
                "{why}"
            );
            assert!(!directory.join("registry-before.json").exists());
        } else {
            result.unwrap();
            assert_eq!(phase(&directory), "applied");
        }
    }
}

fn applied(temp: &Path) -> (PathBuf, Owner) {
    let (directory, mut owner) = prepare(temp);
    lifecycle::apply(&directory, &mut owner).unwrap();
    (directory, owner)
}
#[test]
fn the_plan_sets_only_settings_that_verification_owns() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, _) = prepare(temp.path());
    let plan = lifecycle::load(&directory).unwrap();
    let crew = &plan.changes[1];
    let parse = |s: &str| s.parse::<toml::Value>().unwrap()["env"].clone();
    let before = parse(crew.before.as_deref().unwrap());
    let mut added: Vec<_> = parse(&crew.after)
        .as_table()
        .unwrap()
        .keys()
        .filter(|k| before.get(k.as_str()).is_none())
        .cloned()
        .collect();
    let mut owned = super::drift::OWNED_ENV.to_vec();
    added.sort();
    owned.sort_unstable();
    assert_eq!(added, owned);
}
#[test]
fn unrelated_edits_to_shared_files_are_reported_but_not_drift() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = applied(temp.path());
    let crew = owner.root.join("shantytown.toml");
    let text = fs::read_to_string(&crew).unwrap();
    let edited = text.replace("UNRELATED = 'keep'", "UNRELATED = 'secret-value'");
    assert_ne!(edited, text);
    fs::write(&crew, format!("{edited}[later]\nkey = 1\n")).unwrap();
    let bobbin = temp.path().join("bobbin.toml");
    let text = fs::read_to_string(&bobbin).unwrap();
    fs::write(&bobbin, format!("{text}other = true\n")).unwrap();
    let report = verify(&directory, &mut owner).unwrap();
    assert_eq!(report["hook_setup_status"], "verified", "{report}");
    assert_eq!(report["configuration_drift"], json!([]));
    assert_eq!(report["unrelated_changes"].as_array().unwrap().len(), 2);
    assert!(!report.to_string().contains("secret-value"));
    // Unrelated edits do not excuse missing firing evidence.
    owner.report["items"][1]["firing"] = json!("silent");
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
}
#[test]
fn changed_removed_or_overridden_memory_settings_remain_drift() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = applied(temp.path());
    let crew = owner.root.join("shantytown.toml");
    let bobbin = temp.path().join("bobbin.toml");
    let mut cases = Vec::new();
    let text = fs::read_to_string(&crew).unwrap();
    for key in super::drift::OWNED_ENV {
        let line = text
            .lines()
            .find(|l| l.starts_with(&format!("{key} =")))
            .unwrap();
        cases.push((&crew, text.replace(line, &format!("{key} = \"changed\""))));
        cases.push((&crew, text.replace(&format!("{line}\n"), "")));
    }
    cases.push((
        &crew,
        format!("{text}[roles.worker.env]\nCAMAYOC_CAPTURE = \"0\"\n"),
    ));
    cases.push((&crew, text.replace("[env]", "[moved]")));
    cases.push((&crew, format!("{text}not toml")));
    let text = fs::read_to_string(&bobbin).unwrap();
    cases.push((&bobbin, text.replace("20.0", "1.0")));
    cases.push((&bobbin, "[context]\n".to_string()));
    let capture = directory.join("capture.json");
    let skill = temp.path().join("claude/skills/camayoc-memory/SKILL.md");
    cases.push((&capture, "{}".to_string()));
    cases.push((&skill, "edited cy record".to_string()));
    for (path, body) in cases {
        let reviewed = fs::read_to_string(path).unwrap();
        assert_ne!(reviewed, body);
        fs::write(path, &body).unwrap();
        let report = verify(&directory, &mut owner).unwrap();
        assert_eq!(report["hook_setup_status"], "pending", "{body}");
        assert_ne!(report["configuration_drift"], json!([]), "{body}");
        assert_eq!(report["unrelated_changes"], json!([]), "{body}");
        fs::write(path, reviewed).unwrap();
    }
    fs::remove_file(&crew).unwrap();
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
}
#[test]
fn only_compatible_bundle_updates_verify() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = applied(temp.path());
    let report = owner.report.clone();
    let mut check = |name: &str, edit: &dyn Fn(&mut Value)| {
        let path = owner.root.join(format!("hook-bundles/{name}.json"));
        let reviewed = fs::read(&path).unwrap();
        let mut bundle: Value = serde_json::from_slice(&reviewed).unwrap();
        edit(&mut bundle);
        fs::write(&path, serde_json::to_vec(&bundle).unwrap()).unwrap();
        owner.report = report.clone();
        for row in owner.report["items"].as_array_mut().unwrap() {
            if row["bundle"] == name {
                row["version"] = bundle["version"].clone();
            }
        }
        let result = verify(&directory, &mut owner).unwrap();
        fs::write(&path, reviewed).unwrap();
        result["hook_setup_status"] == "verified"
    };
    let newer = |b: &mut Value| b["version"] = json!("0.36.0");
    assert!(check("bobbin", &|_| {}));
    // The shape of a real release: the tool ships its own bundle with a new
    // evidence reader and different hooks for events memory does not use.
    assert!(check("bobbin", &|b| {
        newer(b);
        b["owner"] = json!("bobbin");
        b["hooks"][0]["evidence"]["command"] = json!("new-reader");
        b["hooks"].as_array_mut().unwrap().truncate(2);
    }));
    let refused: &[&dyn Fn(&mut Value)] = &[
        &|b| b["version"] = json!("0.20.9"),
        &|b| b["version"] = json!("1.0.0"),
        &|b| b["version"] = json!("0.36.0-rc.1"),
        &|b| b["version"] = json!("latest"),
        &|b| b["hooks"][1]["timeout"] = json!(99),
        &|b| {
            newer(b);
            b["owner"] = json!("someone-else");
        },
        &|b| {
            newer(b);
            b["roles"] = json!(["worker"]);
        },
        &|b| {
            newer(b);
            b["hooks"][0]["command"] = json!("true");
        },
        &|b| {
            newer(b);
            b["hooks"][0]["harnesses"] = json!(["claude"]);
        },
        &|b| {
            newer(b);
            b["hooks"][0].as_object_mut().unwrap().remove("evidence");
        },
        &|b| {
            newer(b);
            b["hooks"][0]["evidence"]["max_age_seconds"] = json!(999_999);
        },
        &|b| {
            newer(b);
            b["hooks"].as_array_mut().unwrap().remove(0);
        },
        &|b| {
            newer(b);
            let again = b["hooks"][0].clone();
            b["hooks"].as_array_mut().unwrap().push(again);
        },
    ];
    for (i, edit) in refused.iter().enumerate() {
        assert!(!check("bobbin", *edit), "bobbin case {i}");
    }
    assert!(!check(BUNDLE_NAME, &|b| b["version"] = json!("1.0.1")));
    assert!(!check(BUNDLE_NAME, &|b| b["hooks"][0]["command"] = json!("true")));
}
#[test]
fn missing_registration_or_a_stale_owner_report_is_drift() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = applied(temp.path());
    owner.report["items"][0]["version"] = json!("0.36.0");
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
    owner.report = full_report();
    fs::remove_file(owner.root.join("hook-bundles/bobbin.json")).unwrap();
    assert_eq!(
        verify(&directory, &mut owner).unwrap()["hook_setup_status"],
        "pending"
    );
}

#[test]
fn missing_applied_plan_names_the_file_without_blocking() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, _) = applied(temp.path());
    fs::remove_file(directory.join("plan.json")).unwrap();
    assert_eq!(hooks::run(&directory, "claude", "Stop"), 0);
    let why = hooks::evidence(&directory, "claude", "Stop")
        .unwrap_err()
        .to_string();
    assert!(why.starts_with("capture off: memory plan is missing: plan.json"));
}

#[test]
fn recovery_requires_the_exact_missing_owner_and_keeps_rollback_on_retry() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (old, mut owner) = applied(root);
    let replacement = root.join("replacement");
    let original = owner.registry.clone();
    let config = owner.root.join("shantytown.toml");
    let before = fs::read(&config).unwrap();
    lifecycle::create(
        lifecycle::Create {
            root: &root.join("crew"),
            bobbin: &root.join("bobbin.toml"),
            person: "person-fixture",
            output: &replacement,
            source: &root.join("source"),
            claude_home: &root.join("claude"),
            codex_home: &root.join("codex"),
            issuer_name: None,
            redirect_mode: super::RedirectMode::Copy,
        },
        &mut owner,
    )
    .unwrap();
    let recover =
        |owner: &mut Owner| lifecycle::apply_with_recovery(&replacement, Some(&old), owner);
    assert!(recover(&mut owner)
        .unwrap_err()
        .to_string()
        .contains("restore it first"));
    fs::remove_dir_all(&old).unwrap();
    assert!(lifecycle::apply(&replacement, &mut owner).is_err());
    assert!(lifecycle::apply_with_recovery(
        &replacement,
        Some(&root.join("unrelated")),
        &mut owner
    )
    .is_err());
    assert!(!replacement.join("registry-before.json").exists());
    assert_eq!(fs::read(&config).unwrap(), before);
    owner.fail_register = true;
    assert!(recover(&mut owner).is_err());
    let backup = replacement.join("prior-1.json");
    assert_eq!(
        fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&backup).unwrap()).unwrap(),
        original[1]
    );
    owner.fail_register = false;
    assert!(lifecycle::apply(&replacement, &mut owner).is_err());
    owner.fail_provision = true;
    assert!(recover(&mut owner).is_err());
    owner.fail_provision = false;
    recover(&mut owner).unwrap();
    assert_ne!(owner.registry, original);
    let producer = root.join("producer");
    fs::write(
        &producer,
        r#"#!/bin/sh
[ "$*" = "hook stop" ] || exit 1
cat > "$0.stored"
"#,
    )
    .unwrap();
    fs::set_permissions(&producer, fs::Permissions::from_mode(0o700)).unwrap();
    let payload = br#"{"session_id":"session","message":"fixture"}"#;
    assert_eq!(
        hooks::run_with(&replacement, "claude", "Stop", &payload[..], &producer),
        0
    );
    assert_eq!(fs::read(root.join("producer.stored")).unwrap(), payload);
    assert!(hooks::evidence(&replacement, "claude", "Stop").is_ok());
    lifecycle::restore(&replacement, &mut owner).unwrap();
    assert_eq!(owner.registry, original);
    assert_eq!(fs::read(config).unwrap(), before);
}

#[test]
fn provisioning_failure_distinguishes_apply_from_completed_rollback() {
    let temp = tempfile::tempdir().unwrap();
    let (directory, mut owner) = prepare(temp.path());
    let config = owner.root.join("shantytown.toml");
    let before = fs::read(&config).unwrap();
    owner.fail_provision = true;
    let error = lifecycle::apply(&directory, &mut owner)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("files written and bundles registered"),
        "{error}"
    );
    assert!(error.contains("st ops provision --json"), "{error}");
    assert_eq!(owner.registry.len(), 2);
    assert_ne!(fs::read(&config).unwrap(), before);
    assert_eq!(phase(&directory), "applying");
    let error = lifecycle::restore(&directory, &mut owner)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("restored, owner provisioning failed: st ops provision --json"),
        "{error}"
    );
    assert!(error.contains("permission denied"));
    assert!(owner.registry.is_empty());
    assert_eq!(fs::read(&config).unwrap(), before);
    assert_eq!(phase(&directory), "restored");
    let state: Value =
        serde_json::from_slice(&fs::read(directory.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["error"], error);
    owner.fail_provision = false;
    lifecycle::restore(&directory, &mut owner).unwrap();
}
