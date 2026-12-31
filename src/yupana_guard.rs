//! Converge the guard to an explicit reviewed deployment choice.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    process::{Command, Stdio},
};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardPlan {
    pub mode: String,
    pub endpoint: String,
    pub scopes: BTreeMap<String, Scope>,
    pub cases: Vec<RuleCase>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scope {
    pub allow_paths: Vec<String>,
    pub deny_paths: Vec<String>,
    pub allow_targets: Vec<String>,
    pub deny_targets: Vec<String>,
    pub max_impacted_symbols: Option<usize>,
    pub max_impacted_files: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleCase {
    pub rule: String,
    pub text: String,
    pub expect: String,
    pub path: Option<String>,
    pub repo: Option<String>,
}

impl GuardPlan {
    pub fn validate(&self) -> Result<()> {
        if !matches!(self.mode.as_str(), "off" | "advise" | "enforce") {
            bail!("yupana_guard.mode must be off, advise or enforce");
        }
        crate::model::QuipuMcp {
            url: self.endpoint.clone(),
            token_file: None,
        }
        .validate()?;
        if self.scopes.is_empty() || self.scopes.keys().any(|s| s.trim().is_empty()) {
            bail!("yupana_guard.scopes must explicitly name every deployment tenant");
        }
        if self
            .cases
            .iter()
            .any(|c| c.rule.trim().is_empty() || !matches!(c.expect.as_str(), "match" | "no-match"))
        {
            bail!("guard cases require a rule and match/no-match expectation");
        }
        let paired = self.cases.iter().any(|a| {
            a.expect == "match"
                && self
                    .cases
                    .iter()
                    .any(|b| b.rule == a.rule && b.expect == "no-match")
        });
        if !paired {
            bail!(
                "guard verification requires match and no-match cases for the same projected rule"
            );
        }
        Ok(())
    }
}

pub(crate) fn selected(plan: &crate::model::Plan) -> Result<Option<&GuardPlan>> {
    if !plan.tools.contains(&crate::model::ToolName::Yupana) {
        return Ok(None);
    }
    let guard = plan.yupana_guard.as_ref().context("Yupana needs a reviewed [yupana_guard] plan: mode, endpoint, tenant scopes and rule cases; refusing compiled defaults")?;
    guard.validate()?;
    Ok(Some(guard))
}

fn run(tenant: &str, args: &[&str]) -> Result<Value> {
    let out = Command::new("yupana")
        .args(["--json", "--tenant", tenant])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .context("run Yupana guard operation")?;
    if !out.status.success() {
        bail!(
            "Yupana guard operation {} failed ({})",
            args.join(" "),
            out.status
        );
    }
    serde_json::from_slice(&out.stdout).context("Yupana guard operation did not return JSON")
}

pub fn converge(plan: &crate::model::Plan) -> Result<()> {
    let Some(guard) = selected(plan)? else {
        return Ok(());
    };
    // Prove the issued credential before changing policy or harness settings.
    crate::quipu_credential::verify(&guard.endpoint)?;
    let path = crate::configuration::default_path()?;
    configure(guard, &path)?;
    let out = Command::new("yupana")
        .args(["hooks", "install"])
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        bail!("Yupana hooks installation failed ({})", out.status);
    }
    for tenant in guard.scopes.keys() {
        let refreshed = run(tenant, &["refresh-projection"])?;
        if refreshed["outcome"] != "refreshed" {
            bail!("Yupana projection refresh is unproven");
        }
    }
    verify(plan)
}

fn configure(guard: &GuardPlan, path: &std::path::Path) -> Result<()> {
    let mut doc = if path.exists() {
        fs::read_to_string(path)?.parse::<toml_edit::DocumentMut>()?
    } else {
        toml_edit::DocumentMut::new()
    };
    if doc.get("yupana").is_none() {
        doc["yupana"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if doc["yupana"].get("policy").is_none() {
        doc["yupana"]["policy"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if doc["yupana"]["policy"].get("scopes").is_none() {
        doc["yupana"]["policy"]["scopes"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    doc["yupana"]["policy"]["mode"] = toml_edit::value(&guard.mode);
    doc["yupana"]["quipu"]["endpoint"] = toml_edit::value(&guard.endpoint);
    doc["yupana"]["quipu"]["enabled"] = toml_edit::value(true);
    let scopes = toml::to_string(&guard.scopes)?.parse::<toml_edit::DocumentMut>()?;
    for (tenant, scope) in scopes.iter() {
        let current = doc
            .get("yupana")
            .and_then(|v| v.get("policy"))
            .and_then(|v| v.get("scopes"))
            .and_then(|v| v.get(tenant));
        let equal = current
            .and_then(|v| v.as_table())
            .and_then(|v| v.to_string().parse::<toml::Table>().ok())
            .zip(
                scope
                    .as_table()
                    .and_then(|v| v.to_string().parse::<toml::Table>().ok()),
            )
            .is_some_and(|(actual, expected)| actual == expected);
        if !equal {
            doc["yupana"]["policy"]["scopes"][tenant] = scope.clone();
        }
    }
    let parent = path.parent().context("guard config has no parent")?;
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(doc.to_string().as_bytes())?;
    staged.persist(path).context("replace guard config")?;
    Ok(())
}

pub fn verify(plan: &crate::model::Plan) -> Result<()> {
    let Some(guard) = selected(plan)? else {
        return Ok(());
    };
    let configured: toml::Value =
        toml::from_str(&fs::read_to_string(crate::configuration::default_path()?)?)?;
    crate::quipu_credential::verify(&guard.endpoint)?;
    for (tenant, scope) in &guard.scopes {
        let actual: Scope = configured
            .get("yupana")
            .and_then(|v| v.get("policy"))
            .and_then(|v| v.get("scopes"))
            .and_then(|v| v.get(tenant))
            .context("reviewed tenant scope missing from user configuration")?
            .clone()
            .try_into()?;
        if &actual != scope {
            bail!("configured scope for {tenant} differs from reviewed plan");
        }
        let status = run(tenant, &["status"])?;
        if status
            .pointer("/policy_mode_provenance/effective")
            .and_then(Value::as_str)
            != Some(&guard.mode)
            || status
                .pointer("/policy_mode_provenance/source")
                .and_then(Value::as_str)
                .map_or(true, |s| s == "compiled default")
            || status.pointer("/policy/scope_configured") != Some(&Value::Bool(true))
            || !matches!(
                status.pointer("/quipu/auth/state").and_then(Value::as_str),
                Some("accepted" | "configured_acceptance_unproven")
            )
            || status.pointer("/rule_set/state").and_then(Value::as_str) != Some("loaded")
            || status
                .pointer("/rule_set/projected")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                == 0
            || status
                .pointer("/rule_set/digest")
                .and_then(Value::as_str)
                .map_or(true, str::is_empty)
        {
            bail!("Yupana guard state for tenant {tenant} does not prove the reviewed policy, scope, auth and projected rules");
        }
        let hooks = Command::new("yupana")
            .args(["--tenant", tenant, "hooks", "status"])
            .output()?;
        // Exit 1 is how yupana reports zero or unconfigured items, also those of
        // a harness this host does not have; its lines carry the counts to judge.
        if !matches!(hooks.status.code(), Some(0 | 1)) {
            bail!("Yupana hook read-back failed ({})", hooks.status);
        }
        crate::doctor::verify_yupana_hooks(&String::from_utf8_lossy(&hooks.stdout))?;
        let mut cases = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(&mut cases, &guard.cases)?;
        let report = run(
            tenant,
            &[
                "rule-test",
                "--cases",
                cases
                    .path()
                    .to_str()
                    .context("case file path is not UTF-8")?,
            ],
        )?;
        if report.pointer("/summary/pass").and_then(Value::as_u64) != Some(guard.cases.len() as u64)
            || report.pointer("/summary/fail").and_then(Value::as_u64) != Some(0)
            || report.pointer("/summary/unknown").and_then(Value::as_u64) != Some(0)
        {
            bail!("Yupana rule-test did not prove every positive and negative case");
        }
        println!("yupana guard [{tenant}]: reviewed policy and both rule-test directions verified");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan() -> GuardPlan {
        GuardPlan {
            mode: "enforce".into(),
            endpoint: "https://graph.example.com".into(),
            scopes: BTreeMap::from([(
                "developer".into(),
                Scope {
                    allow_paths: vec!["src/**".into()],
                    ..Scope::default()
                },
            )]),
            cases: vec![
                RuleCase {
                    rule: "example-rule".into(),
                    text: "forbidden".into(),
                    expect: "match".into(),
                    path: None,
                    repo: None,
                },
                RuleCase {
                    rule: "example-rule".into(),
                    text: "clean".into(),
                    expect: "no-match".into(),
                    path: None,
                    repo: None,
                },
            ],
        }
    }
    #[test]
    fn requires_explicit_mode_tenants_and_both_directions() {
        let good = plan();
        good.validate().unwrap();
        let mut bad = good.clone();
        bad.mode = "default".into();
        assert!(bad.validate().is_err());
        bad = good.clone();
        bad.scopes.clear();
        assert!(bad.validate().is_err());
        bad = good.clone();
        bad.cases.pop();
        assert!(bad.validate().is_err());
        bad = good;
        bad.cases[1].rule = "different-rule".into();
        assert!(bad.validate().is_err());
        assert!(selected(&crate::model::Plan::for_profile(
            crate::model::Profile::CodeIntel
        ))
        .is_err());
        assert!(
            selected(&crate::model::Plan::for_profile(crate::model::Profile::Kg))
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn clean_machine_fixture_has_reviewed_guard_cases() {
        let plan: crate::model::Plan = toml::from_str(&format!(
            "{}{}",
            toml::to_string(&crate::model::Plan::for_profile(
                crate::model::Profile::Everything
            ))
            .unwrap(),
            include_str!("../tests/fixtures/yupana-guard.toml")
        ))
        .unwrap();
        selected(&plan).unwrap().unwrap().validate().unwrap();
    }

    #[test]
    fn configuration_creates_reviewed_scope_on_clean_machine() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let guard = plan();
        configure(&guard, &path).unwrap();
        let parsed: toml::Value = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let scope: Scope = parsed["yupana"]["policy"]["scopes"]["developer"]
            .clone()
            .try_into()
            .unwrap();
        assert_eq!(&scope, &guard.scopes["developer"]);
    }

    #[test]
    fn configuration_is_idempotent_and_preserves_unrelated_settings() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        fs::write(&path, "# retained\n[search]\nlimit = 17\n[yupana.policy.scopes.other]\nallow_paths = ['docs/**']\n").unwrap();
        let guard = plan();
        configure(&guard, &path).unwrap();
        let first = fs::read_to_string(&path).unwrap();
        configure(&guard, &path).unwrap();
        assert_eq!(first, fs::read_to_string(&path).unwrap());
        let parsed: toml::Value = toml::from_str(&first).unwrap();
        assert_eq!(parsed["search"]["limit"].as_integer(), Some(17));
        assert!(first.contains("# retained"));
        assert_eq!(parsed["yupana"]["policy"]["mode"].as_str(), Some("enforce"));
        assert_eq!(
            parsed["yupana"]["quipu"]["endpoint"].as_str(),
            Some(guard.endpoint.as_str())
        );
        let scope: Scope = parsed["yupana"]["policy"]["scopes"]["developer"]
            .clone()
            .try_into()
            .unwrap();
        assert_eq!(&scope, &guard.scopes["developer"]);
        assert!(parsed["yupana"]["policy"]["scopes"].get("other").is_some());
    }
}
