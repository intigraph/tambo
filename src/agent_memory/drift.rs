//! What counts as drift from an applied memory plan. The plan retains whole
//! files so restore is lossless, but shared configuration files also carry
//! settings this plan never reviewed. Verification therefore compares only the
//! memory-owned settings in shared files, and everything else exactly.
use std::{collections::BTreeMap, path::Path};

use serde_json::Value;

use super::{
    lifecycle::{self, Change, Plan},
    BUNDLE_NAME,
};

/// Every shantytown environment key the plan sets.
pub(super) const OWNED_ENV: &[&str] = &[
    "CAMAYOC_CAPTURE",
    "CAMAYOC_CAPTURE_CONFIG",
    "CAMAYOC_MEMORY_REDIRECT",
    "CAMAYOC_PERSON",
    "SHANTY_STOP_RULING_MEMORY",
    "BOBBIN_MEMORY_RECALL",
];
/// The Bobbin setting the plan reviews.
pub(super) const OWNED_BOBBIN: &[&str] = &["knowledge_budget_pct"];

/// Every occurrence of an owned key, by full path. Looking beyond the table the
/// plan wrote catches an override added in another table.
fn owned(value: &toml::Value, keys: &[&str], at: &str, out: &mut BTreeMap<String, toml::Value>) {
    match value {
        toml::Value::Table(table) => {
            for (key, child) in table {
                let path = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                if keys.contains(&key.as_str()) {
                    out.insert(path, child.clone());
                } else {
                    owned(child, keys, &path, out);
                }
            }
        }
        toml::Value::Array(rows) => {
            for (i, row) in rows.iter().enumerate() {
                owned(row, keys, &format!("{at}[{i}]"), out);
            }
        }
        _ => {}
    }
}
fn owned_in(text: &str, keys: &[&str]) -> Option<BTreeMap<String, toml::Value>> {
    let mut out = BTreeMap::new();
    owned(&text.parse().ok()?, keys, "", &mut out);
    Some(out)
}
/// The reviewed memory settings of a shared file, or `None` for a file the plan
/// owns whole. An unrecognized file is never treated as shared.
fn shared(
    plan: &Plan,
    change: &Change,
) -> Option<(&'static [&'static str], BTreeMap<String, toml::Value>)> {
    let (keys, required) = if change.path == plan.root.join("shantytown.toml") {
        (OWNED_ENV, "env.CAMAYOC_CAPTURE")
    } else {
        (OWNED_BOBBIN, "context.knowledge_budget_pct")
    };
    let reviewed = owned_in(&change.after, keys)?;
    reviewed.contains_key(required).then_some((keys, reviewed))
}

#[derive(Default)]
pub(super) struct Findings {
    /// Fails verification.
    pub drift: Vec<String>,
    /// Reported only: later edits outside the reviewed memory settings.
    pub unrelated: Vec<String>,
}

/// Compare one planned file with its current bytes. Setting names are reported;
/// values never are, because shared files may hold credentials.
pub(super) fn file(plan: &Plan, change: &Change, found: &mut Findings) {
    let path = change.path.display();
    let now = std::fs::read_to_string(&change.path).ok();
    if now.as_deref() == Some(change.after.as_str()) {
        return;
    }
    let (Some(now), Some((keys, reviewed))) = (now, shared(plan, change)) else {
        found.drift.push(format!("configured file differs: {path}"));
        return;
    };
    let Some(current) = owned_in(&now, keys) else {
        found
            .drift
            .push(format!("configured file is not valid TOML: {path}"));
        return;
    };
    let before = found.drift.len();
    for (key, value) in &reviewed {
        match current.get(key) {
            None => found
                .drift
                .push(format!("memory setting removed: {key} in {path}")),
            Some(v) if v != value => found
                .drift
                .push(format!("memory setting changed: {key} in {path}")),
            Some(_) => {}
        }
    }
    for key in current.keys().filter(|k| !reviewed.contains_key(*k)) {
        found
            .drift
            .push(format!("memory setting added: {key} in {path}"));
    }
    if found.drift.len() == before {
        found.unrelated.push(path.to_string());
    }
}

/// Plain `major.minor.patch`; anything else has no defined compatibility.
fn version(bundle: &Value) -> Option<[u64; 3]> {
    let parts: Vec<u64> = bundle["version"]
        .as_str()?
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}
/// `wanted`'s names are all in `now`; an absent list means `default`.
fn covers(now: &Value, wanted: &Value, default: &[&str]) -> bool {
    let names = |v: &Value| -> Option<Vec<String>> {
        if v.is_null() {
            return Some(default.iter().map(|s| (*s).to_string()).collect());
        }
        v.as_array()?
            .iter()
            .map(|s| s.as_str().map(str::to_string))
            .collect()
    };
    match (names(now), names(wanted)) {
        (Some(now), Some(wanted)) => wanted.iter().all(|w| now.contains(w)),
        _ => false,
    }
}
/// Why a registered bundle cannot stand in for the reviewed one, if it cannot.
///
/// The memory bundle is Tambo's own and must be exactly the reviewed one.
/// Bobbin's bundle follows the installed tool, so a later release is accepted
/// when it has the same major version, comes from the same owner or from Bobbin
/// itself, and keeps every reviewed prompt (recall) hook: same command, matcher
/// and timeout, no fewer roles or harnesses, firing evidence still declared
/// with no longer an age limit, and no additional prompt hook. Its other hooks
/// are not part of the memory setup. A same-version edit, a downgrade, another
/// major version or an unrecognized version is incompatible.
pub(super) fn incompatible(reviewed: &Value, now: &Value) -> Option<&'static str> {
    if now == reviewed {
        return None;
    }
    if reviewed["name"] == BUNDLE_NAME {
        return Some("differs from the reviewed memory bundle");
    }
    if now["schema"] != reviewed["schema"] || now["name"] != reviewed["name"] {
        return Some("has another schema or name");
    }
    let (Some(old), Some(new)) = (version(reviewed), version(now)) else {
        return Some("has a version with no defined compatibility");
    };
    if new == old {
        return Some("was edited without a version change");
    }
    if new < old {
        return Some("is older than the reviewed version");
    }
    if new[0] != old[0] {
        return Some("has another major version");
    }
    if now["owner"] != reviewed["owner"] && now["owner"] != now["name"] {
        return Some("has another owner");
    }
    if !covers(&now["roles"], &reviewed["roles"], &[]) {
        return Some("covers fewer roles");
    }
    let recall = |bundle: &Value| -> Vec<Value> {
        bundle["hooks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|h| h["event"] == "UserPromptSubmit")
            .cloned()
            .collect()
    };
    let (old, new) = (recall(reviewed), recall(now));
    let kept = old.len() == new.len()
        && old.iter().zip(&new).all(|(a, b)| {
            let age = |h: &Value| h["evidence"]["max_age_seconds"].as_f64();
            ["command", "matcher", "timeout"]
                .iter()
                .all(|k| a[*k] == b[*k])
                && covers(
                    &b["harnesses"],
                    &a["harnesses"],
                    &lifecycle::DEFAULT_HARNESSES,
                )
                && (a["evidence"].is_null()
                    || b["evidence"]["command"]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty())
                        && matches!((age(a), age(b)), (Some(a), Some(b)) if b <= a))
        });
    (!kept).then_some("changes the reviewed recall hook")
}

/// Compare the registered bundle file, and the owner's report of it, with the
/// reviewed bundle. A missing or unreadable registration is drift.
pub(super) fn bundle(root: &Path, reviewed: &Value, owner: &Value, found: &mut Findings) {
    let name = reviewed["name"].as_str().unwrap_or("unknown");
    let path = root.join("hook-bundles").join(format!("{name}.json"));
    let Some(now) = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        found
            .drift
            .push(format!("registered bundle missing or unreadable: {name}"));
        return;
    };
    if let Some(why) = incompatible(reviewed, &now) {
        found
            .drift
            .push(format!("registered bundle incompatible: {name} {why}"));
    } else if now != *reviewed {
        found.unrelated.push(format!(
            "compatible bundle update: {name} {} -> {}",
            reviewed["version"].as_str().unwrap_or("?"),
            now["version"].as_str().unwrap_or("?")
        ));
    }
    if owner["items"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|r| r["bundle"] == name && r["version"] != now["version"])
    {
        found.drift.push(format!(
            "owner report and registered bundle disagree on version: {name}"
        ));
    }
}
