use anyhow::{bail, Context, Result};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use super::BUNDLE_NAME;

pub trait Runner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<String>;
    fn input(&mut self, _program: &str, _args: &[String], _body: &str) -> Result<String> {
        bail!("runner cannot exchange stdio metadata");
    }
    fn report(&mut self, program: &str, args: &[String]) -> Result<String> {
        self.run(program, args)
    }
}
// Owner diagnostics may include paths, command arguments or configuration.
// Pass through only diagnostic words, never arbitrary values or later lines.
fn owner_reason(stderr: &[u8]) -> String {
    let line = stderr
        .split(|b| matches!(b, b'\r' | b'\n'))
        .next()
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&line[..line.len().min(512)]);
    let mut words = Vec::new();
    for word in text.split_ascii_whitespace().take(24) {
        let word = word.trim_matches([':', ',', '.']).to_ascii_lowercase();
        match word.as_str() {
            "error" | "failed" | "refused" | "cannot" | "could" | "not" | "to" | "for" | "no"
            | "such" | "file" | "or" | "directory" | "permission" | "denied" | "access"
            | "invalid" | "missing" | "unknown" | "unsupported" | "required" | "unavailable"
            | "busy" | "locked" | "timeout" | "timed" | "out" | "read" | "write" | "create"
            | "open" | "parse" | "load" | "settings" | "configuration" | "config" | "registry"
            | "bundle" | "hook" | "hooks" | "owner" | "provision" | "provisioning" | "agent"
            | "agents" | "policy" | "conflict" | "stale" | "version" | "schema" | "mismatch"
            | "is" | "in" | "space" | "left" | "on" | "device" | "read-only" | "system" => {
                words.push(word)
            }
            _ if words.last().map(String::as_str) != Some("[redacted]") => {
                words.push("[redacted]".into())
            }
            _ => {}
        }
    }
    if words.is_empty() {
        return "no diagnostic".into();
    }
    words.join(" ").chars().take(160).collect()
}

pub struct System;
impl Runner for System {
    fn run(&mut self, program: &str, args: &[String]) -> Result<String> {
        let out = Command::new(program)
            .args(args)
            .output()
            .with_context(|| format!("start {program}"))?;
        if !out.status.success() {
            if program == "st" {
                bail!(
                    "{} (exit {:?})",
                    owner_reason(&out.stderr),
                    out.status.code()
                );
            }
            bail!(
                "{program} refused or failed (exit {:?}); no success claimed",
                out.status.code()
            );
        }
        String::from_utf8(out.stdout).context("command returned non-UTF8 output")
    }
    fn input(&mut self, program: &str, args: &[String], body: &str) -> Result<String> {
        use std::{
            io::Read,
            process::Stdio,
            time::{Duration, Instant},
        };
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        if let Err(error) = child
            .stdin
            .take()
            .context("no metadata stdin")?
            .write_all(body.as_bytes())
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
        let stdout = child.stdout.take().context("no metadata stdout")?;
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            stdout
                .take(4 * 1024 * 1024 + 1)
                .read_to_end(&mut out)
                .map(|_| out)
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    bail!("stdio metadata probe failed or exceeded deadline");
                }
            }
        };
        let out = reader
            .join()
            .map_err(|_| anyhow::anyhow!("metadata reader failed"))??;
        if !status.success() || out.len() > 4 * 1024 * 1024 {
            bail!("stdio metadata probe refused or exceeded output bound");
        }
        String::from_utf8(out).context("metadata response is not UTF8")
    }
    fn report(&mut self, program: &str, args: &[String]) -> Result<String> {
        let out = Command::new(program)
            .args(args)
            .output()
            .context("read owner report")?;
        if !matches!(out.status.code(), Some(0..=2)) {
            bail!("owner check could not run");
        }
        String::from_utf8(out.stdout).context("owner returned non-UTF8 report")
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub schema: u32,
    pub root: PathBuf,
    pub source_revision: String,
    pub redirect_mode: super::RedirectMode,
    pub harness_configs: Vec<PathBuf>,
    pub skill_directories: Vec<PathBuf>,
    pub changes: Vec<Change>,
    pub bundles: Vec<Value>,
    pub expected_tools: Value,
    pub id: String,
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn plan_id(p: &Plan) -> Result<String> {
    let mut clone = p.clone();
    clone.id.clear();
    Ok(digest(&serde_json::to_vec(&clone)?))
}
fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() || m.file_type().is_symlink() => bail!(
            "configuration destination must be a regular file: {}",
            path.display()
        ),
        Ok(m) if m.len() > 4 * 1024 * 1024 => bail!("configuration exceeds 4MiB bound"),
        Ok(_) => Ok(Some(
            fs::read_to_string(path).context("read configuration")?,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("inspect configuration destination"),
    }
}
fn absolute(path: &Path) -> Result<PathBuf> {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    if full
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        bail!("paths must not contain parent traversals");
    }
    if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("refusing symlink destination");
    }
    let mut ancestor = full.clone();
    let mut tail = Vec::new();
    while fs::symlink_metadata(&ancestor).is_err() {
        tail.push(
            ancestor
                .file_name()
                .context("path has no existing ancestor")?
                .to_os_string(),
        );
        ancestor = ancestor
            .parent()
            .context("path has no existing ancestor")?
            .to_path_buf();
    }
    let mut canonical = ancestor.canonicalize()?;
    for part in tail.into_iter().rev() {
        canonical.push(part);
    }
    Ok(canonical)
}
pub fn private_write(path: &Path, body: &[u8]) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let parent = path.parent().context("file has no parent")?;
    fs::create_dir_all(parent)?;
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("refusing symlink destination");
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    let mode = fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o777)
        .unwrap_or(0o600);
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    file.write_all(body)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}

pub struct Create<'a> {
    pub root: &'a Path,
    pub bobbin: &'a Path,
    pub person: &'a str,
    pub output: &'a Path,
    pub source: &'a Path,
    pub claude_home: &'a Path,
    pub codex_home: &'a Path,
    pub issuer_name: Option<&'a str>,
    pub redirect_mode: super::RedirectMode,
}
pub fn create(options: Create<'_>, runner: &mut impl Runner) -> Result<()> {
    let Create {
        root,
        bobbin,
        person,
        output,
        source,
        claude_home,
        codex_home,
        issuer_name,
        redirect_mode,
    } = options;
    use std::os::unix::fs::DirBuilderExt;
    let output = absolute(output)?;
    if output.exists() {
        bail!("plan output already exists; retain it for review/resume");
    }
    let root = absolute(root)?;
    let harness_configs = vec![
        absolute(&claude_home.join("settings.json"))?,
        absolute(&codex_home.join("config.toml"))?,
    ];
    check_existing_redirect(&harness_configs)?;
    let mut skill_directories = Vec::new();
    let mut changes = Vec::new();
    let crew_path = root.join("shantytown.toml");
    let bobbin = absolute(bobbin)?;
    let crew_before = read(&crew_path)?;
    let bobbin_before = read(&bobbin)?;
    let (mut crew, config) = super::render_with_mode(
        crew_before.as_deref().unwrap_or(""),
        bobbin_before.as_deref().unwrap_or(""),
        person,
        redirect_mode,
    )?;
    let capture_path = output.join("capture.json");
    let mut document: toml_edit::DocumentMut = crew.parse()?;
    document["env"]["CAMAYOC_CAPTURE_CONFIG"] =
        toml_edit::value(capture_path.display().to_string());
    crew = document.to_string();
    let mut issuers = serde_json::Map::new();
    if let Some(name) = issuer_name {
        if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            bail!("invalid issuer name");
        }
        issuers.insert(name.to_string(), json!(person));
    }
    changes.push(Change {
        path: capture_path,
        before: None,
        after: serde_json::to_string_pretty(&json!({"prompt_author":person,"issuers":issuers}))?,
    });
    changes.push(Change {
        path: crew_path,
        before: crew_before,
        after: crew,
    });
    changes.push(Change {
        path: bobbin,
        before: bobbin_before,
        after: config,
    });
    // Read producer-generated surfaces from one exact immutable Git tree, not
    // from mutable working-tree files or a separately maintained Tambo template.
    let source = absolute(source)?;
    let revision = runner
        .run(
            "git",
            &[
                "-C".into(),
                source.display().to_string(),
                "rev-parse".into(),
                "HEAD".into(),
            ],
        )?
        .trim()
        .to_string();
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("source has no full Git revision");
    }
    for (relative, destination) in [
        (
            "skills/camayoc-memory/SKILL.md",
            claude_home.join("skills/camayoc-memory/SKILL.md"),
        ),
        (
            ".agents/skills/camayoc-memory/SKILL.md",
            codex_home.join("skills/camayoc-memory/SKILL.md"),
        ),
    ] {
        let after = runner.run(
            "git",
            &[
                "-C".into(),
                source.display().to_string(),
                "show".into(),
                format!("{revision}:{relative}"),
            ],
        )?;
        if after.len() > 1024 * 1024 || !after.contains("cy record") {
            bail!("source does not contain the generated memory skill");
        }
        let path = absolute(&destination)?;
        skill_directories.push(
            path.parent()
                .context("skill has no directory")?
                .to_path_buf(),
        );
        changes.push(Change {
            before: read(&path)?,
            path,
            after,
        });
    }
    let catalogue = runner.run(
        "git",
        &[
            "-C".into(),
            source.display().to_string(),
            "show".into(),
            format!("{revision}:camayoc_cli/data/mcp-tools.json"),
        ],
    )?;
    if catalogue.len() > 4 * 1024 * 1024 {
        bail!("producer tool catalogue exceeds bound");
    }
    let catalogue: Value = serde_json::from_str(&catalogue)?;
    if catalogue["schema"] != "camayoc-mcp-tools/1"
        || catalogue["server"] != "camayoc-memory"
        || !catalogue["tools"].as_array().is_some_and(|t| !t.is_empty())
    {
        bail!("unsupported producer catalogue");
    }
    let mut paths = std::collections::BTreeSet::new();
    for change in &changes {
        if !paths.insert(&change.path) {
            bail!("memory destinations overlap");
        }
    }
    let candidate = runner
        .run("bobbin", &["hooks".into(), "bundle".into()])
        .ok();
    let bobbin_bundle =
        crate::tool_bundles::resolve_with(&crate::hook_bundles::selected(["bobbin"]), |_| {
            candidate.clone()
        });
    let mut plan = Plan {
        schema: 1,
        root,
        source_revision: revision,
        redirect_mode,
        harness_configs,
        skill_directories,
        changes,
        expected_tools: catalogue["tools"].clone(),
        bundles: vec![
            serde_json::from_str(&bobbin_bundle[0].1)?,
            super::hooks::bundle(&output, redirect_mode),
        ],
        id: String::new(),
    };
    plan.id = plan_id(&plan)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&output)?;
    private_write(
        &output.join("plan.json"),
        &serde_json::to_vec_pretty(&plan)?,
    )?;
    for (i, bundle) in plan.bundles.iter().enumerate() {
        private_write(
            &output.join(format!("bundle-{i}.json")),
            &serde_json::to_vec_pretty(bundle)?,
        )?;
    }
    Ok(())
}

pub fn load(directory: &Path) -> Result<Plan> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let path = directory.join("plan.json");
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("memory plan is missing: plan.json")
        }
        result => result.context("inspect memory plan: plan.json")?,
    };
    let dir = fs::symlink_metadata(directory)?;
    if meta.file_type().is_symlink()
        || !meta.is_file()
        || meta.len() > 16 * 1024 * 1024
        || meta.permissions().mode() & 0o077 != 0
        || dir.file_type().is_symlink()
        || !dir.is_dir()
        || dir.permissions().mode() & 0o077 != 0
        || dir.uid() != meta.uid()
    {
        bail!("memory plan must be private regular data in its private directory");
    }
    let plan: Plan = serde_json::from_slice(&fs::read(path)?)?;
    if plan.schema != 1 || plan.id != plan_id(&plan)? {
        bail!("memory plan digest/schema does not match; regenerate for review");
    }
    Ok(plan)
}
fn st(plan: &Plan, args: &[&str], runner: &mut impl Runner) -> Result<String> {
    let mut argv = vec!["--root".into(), plan.root.display().to_string()];
    argv.extend(args.iter().map(|s| (*s).to_string()));
    let command = match args {
        ["ops", "hooks", action, ..] => format!("st ops hooks {action}"),
        ["ops", "provision", "--json"] => "st ops provision --json".into(),
        _ => "st".into(),
    };
    runner
        .run("st", &argv)
        .map_err(|error| anyhow::anyhow!("{command}: {error}"))
}
fn existing(plan: &Plan, runner: &mut impl Runner) -> Result<Vec<Value>> {
    let v: Value = serde_json::from_str(&st(plan, &["ops", "hooks", "list", "--json"], runner)?)?;
    if !v["errors"].as_array().is_some_and(Vec::is_empty) {
        bail!("settings-owner registry unreadable");
    }
    Ok(v["bundles"]
        .as_array()
        .context("owner returned no bundles")?
        .clone())
}
/// What an absent `harnesses` field means in a registered bundle.
pub(super) const DEFAULT_HARNESSES: [&str; 3] = ["claude", "codex", "opencode"];
fn normalized(bundle: &Value) -> Value {
    json!({"name":bundle["name"],"version":bundle["version"],"owner":bundle["owner"],"roles":bundle["roles"],
        "hooks":bundle["hooks"].as_array().map(|rows| rows.iter().map(|r| json!({
            "event":r["event"],"command":r["command"],"matcher":r["matcher"],"timeout":r["timeout"],"harnesses":r.get("harnesses").cloned().unwrap_or_else(|| json!(DEFAULT_HARNESSES))})).collect::<Vec<_>>())})
}
/// The registered file with each hook's absent `harnesses` taken from the
/// owner's listing of the same hook: the owner fills that default itself (st
/// added agy to it), so only the fields the file actually states are compared
/// with the listing (aegis-9uq.1: the Mac apply refused an untouched prior
/// bobbin bundle as "owner registry changed during snapshot").
fn as_listed(file: &Value, listed: &Value) -> Value {
    // Only a WIDER default is the owner's own fill: a listing narrower than the
    // file's absent-means-every-harness default is a real change and must
    // still compare unequal (malcolm, tambo#326).
    let default = DEFAULT_HARNESSES;
    let mut out = file.clone();
    if let Some(hooks) = out["hooks"].as_array_mut() {
        // Hooks pair by index. A listing that reorders, adds or drops hooks
        // pairs the wrong rows, and normalized() then differs, so that fails closed.
        for (i, hook) in hooks.iter_mut().enumerate() {
            if hook.get("harnesses").is_none() {
                if let Some(h) = listed["hooks"].get(i).and_then(|l| l.get("harnesses")) {
                    let widens = h
                        .as_array()
                        .is_some_and(|names| default.iter().all(|d| names.iter().any(|n| n == d)));
                    if widens {
                        hook["harnesses"] = h.clone();
                    }
                }
            }
        }
    }
    out
}
/// The bundle as the owner registry holds it on disk, for drift checks. The
/// owner's `hooks list` fills defaults (a hook with no `harnesses` is listed
/// with every harness the owner supports, which grew when st learned agy), so
/// comparing listings flagged an untouched bundle as changed (aegis-9uq.1).
/// The registered file keeps absent fields absent; the listing is the fallback.
fn registered(plan: &Plan, listed: &Value) -> Result<Value> {
    let name = listed["name"]
        .as_str()
        .context("owner bundle name missing")?;
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        bail!("invalid bundle name");
    }
    match read(&plan.root.join("hook-bundles").join(format!("{name}.json")))? {
        Some(raw) => Ok(serde_json::from_str(&raw)?),
        None => Ok(listed.clone()),
    }
}
const REBASED: &str = "rebased-changes.json";
/// The plan's changes, with any target rebased on resume (see `rebase`)
/// replaced by its recorded before/after. plan.json itself is never rewritten.
pub fn changes(directory: &Path, plan: &Plan) -> Result<Vec<Change>> {
    let mut out = plan.changes.clone();
    if let Some(text) = read(&directory.join(REBASED))? {
        let rebased: Vec<Change> = serde_json::from_str(&text)?;
        for r in rebased {
            match out.iter_mut().find(|c| c.path == r.path) {
                Some(slot) => *slot = r,
                None => bail!("rebased change is outside this plan: {}", r.path.display()),
            }
        }
    }
    Ok(out)
}
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}
/// Resume an interrupted apply over a target edited since review (aegis-9uq.1):
/// only when the reviewed change is ONE block of inserted lines and every
/// inserted line is present exactly once in the current bytes, in the reviewed
/// order (operators may have added lines around or between them; measured on
/// the Mac plan), and no line between them opens a TOML table (`[`), and the table headers
/// above them are exactly the ones they were reviewed under. The new before is the current file without those lines, so a
/// later restore removes only the reviewed lines and keeps the operator's
/// edits; the new after is the current file. Anything else refuses.
fn rebase(change: &Change, now: &str) -> Option<Change> {
    let before = lines(change.before.as_deref()?);
    let after = lines(&change.after);
    let prefix = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = before[prefix..]
        .iter()
        .rev()
        .zip(after[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if prefix + suffix != before.len() || after.len() <= before.len() {
        return None;
    }
    let block = &after[prefix..after.len() - suffix];
    let current = lines(now);
    let mut at = Vec::with_capacity(block.len());
    for line in block {
        let hits: Vec<usize> = (0..current.len())
            .filter(|&i| current[i] == *line)
            .collect();
        if hits.len() != 1 || at.last().is_some_and(|&last| hits[0] <= last) {
            return None;
        }
        at.push(hits[0]);
    }
    // A TOML table header between reviewed lines would move the later ones into
    // another table while read-back still matched (malcolm, tambo#321 review).
    let (first, last) = (*at.first()?, *at.last()?);
    if (first..=last)
        .filter(|i| !at.contains(i))
        .any(|i| current[i].trim_start().starts_with('['))
    {
        return None;
    }
    // So would a header inserted above the block: the reviewed lines must still
    // sit under the table they were reviewed under (malcolm, tambo#323 F2). The
    // whole header list is compared, not only the nearest one, because an extra
    // repeated `[[array]]` header reads the same but opens a new element (F4).
    let headers = |ls: &[&str], end: usize| -> Vec<String> {
        ls[..end]
            .iter()
            .filter(|l| l.trim_start().starts_with('['))
            .map(|l| l.trim().to_string())
            .collect()
    };
    if headers(&current, first) != headers(&after, prefix) {
        return None;
    }
    let kept: String = current
        .iter()
        .enumerate()
        .filter(|(i, _)| !at.contains(i))
        .map(|(_, l)| *l)
        .collect();
    Some(Change {
        path: change.path.clone(),
        before: Some(kept),
        after: now.to_string(),
    })
}
fn journal(directory: &Path, phase: &str) -> Result<()> {
    journal_result(directory, phase, None)
}
fn journal_result(directory: &Path, phase: &str, error: Option<&str>) -> Result<()> {
    let mut state = json!({"schema":1,"phase":phase,
        "at":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64()});
    if let Some(message) = error {
        state["error"] = json!(message);
    }
    private_write(&directory.join("state.json"), &serde_json::to_vec(&state)?)
}
struct LifecycleLock(fs::File);

impl Drop for LifecycleLock {
    fn drop(&mut self) {
        // A concurrent fork can retain the open file description until exec.
        // Release the lock explicitly instead of waiting for every copy to close.
        let _ = FileExt::unlock(&self.0);
    }
}

fn lock(directory: &Path) -> Result<LifecycleLock> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = directory.join("apply.lock");
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink() || !m.is_file()) {
        bail!("invalid memory lifecycle lock");
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    file.try_lock_exclusive()
        .context("another memory lifecycle operation is running")?;
    Ok(LifecycleLock(file))
}
pub fn check_tools(plan: &Plan, runner: &mut impl Runner) -> Result<()> {
    let requests=concat!("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"tambo-memory-verify\",\"version\":\"1\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n");
    let response = runner.input("cy", &["mcp".into()], requests)?;
    let rows: Vec<Value> = response
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    let init = rows
        .iter()
        .find(|r| r["id"] == 1)
        .context("MCP initialization response missing")?;
    let list = rows
        .iter()
        .find(|r| r["id"] == 2)
        .context("MCP tools response missing")?;
    if init["result"]["serverInfo"]["name"] != "camayoc-memory"
        || list["result"]["tools"] != plan.expected_tools
    {
        bail!("installed Camayoc tool schemas differ from reviewed producer revision");
    }
    Ok(())
}
fn exact_bundles(plan: &Plan, directory: &Path, current: &[Value], prior: &[Value]) -> Result<()> {
    for (i, wanted) in plan.bundles.iter().enumerate() {
        let name = wanted["name"].as_str().context("bundle name missing")?;
        let old = prior.iter().find(|r| r["name"] == name);
        if let Some(old) = old {
            let backup: Value = serde_json::from_str(
                &read(&directory.join(format!("prior-{i}.json")))?
                    .context("prior bundle backup missing")?,
            )?;
            if &backup != old {
                bail!("prior bundle backup changed; preserve it for inspection");
            }
        }
        if current.iter().any(|r| r["name"] == name) {
            let raw: Value = serde_json::from_str(
                &read(&plan.root.join("hook-bundles").join(format!("{name}.json")))?
                    .context("owner bundle bytes unavailable")?,
            )?;
            if raw != *wanted && old != Some(&raw) {
                bail!("registered bundle bytes changed; preserve operator edits");
            }
        }
    }
    Ok(())
}
pub fn apply(directory: &Path, runner: &mut impl Runner) -> Result<()> {
    apply_with_recovery(directory, None, runner)
}

// Compare the complete generated commands (including evidence) without
// interpreting shell input from the registry.
fn check_recovery(old: &Path, bundle: &Value) -> Result<()> {
    use super::RedirectMode;
    if ![RedirectMode::Copy, RedirectMode::Off]
        .into_iter()
        .any(|mode| super::hooks::bundle(old, mode) == *bundle)
    {
        bail!("registered memory bundle does not match the specified old plan");
    }
    match fs::symlink_metadata(old.join("plan.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).context("cannot confirm missing memory plan"),
        Ok(_) => bail!("memory bundle already owned by another plan; restore it first"),
    }
}

pub fn apply_with_recovery(
    directory: &Path,
    recover: Option<&Path>,
    runner: &mut impl Runner,
) -> Result<()> {
    let plan = load(directory)?;
    let _lock = lock(directory)?;
    check_existing_redirect(&plan.harness_configs)?;
    let saved = directory.join("registry-before.json");
    let current = existing(&plan, runner)
        .map_err(|e| anyhow::anyhow!("apply stopped before changes: {e}"))?;
    let recover = recover.map(absolute).transpose()?;
    let mut memory = current.iter().filter(|r| r["name"] == BUNDLE_NAME);
    let active = memory.next();
    if recover.is_some() && (active.is_none() || memory.next().is_some()) {
        bail!("recovery requires exactly one registered memory bundle");
    }
    if !saved.try_exists()? {
        if active.is_some() && recover.is_none() {
            bail!("memory bundle already owned by another plan; restore it first");
        }
        let mut snapshot = current.clone();
        for (i, wanted) in plan.bundles.iter().enumerate() {
            if let Some(prior) = current.iter().find(|r| r["name"] == wanted["name"]) {
                let name = prior["name"]
                    .as_str()
                    .context("owner bundle name missing")?;
                if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    bail!("invalid bundle name");
                }
                let raw = read(&plan.root.join("hook-bundles").join(format!("{name}.json")))?
                    .context("exact prior bundle unavailable; no lossless rollback")?;
                let value: Value = serde_json::from_str(&raw)?;
                if normalized(&as_listed(&value, prior)) != normalized(prior) {
                    bail!("owner registry changed during snapshot");
                }
                if name == BUNDLE_NAME {
                    check_recovery(
                        recover.as_deref().context("explicit recovery required")?,
                        &value,
                    )?;
                }
                if let Some(slot) = snapshot.iter_mut().find(|r| r["name"] == wanted["name"]) {
                    *slot = value;
                }
                private_write(&directory.join(format!("prior-{i}.json")), raw.as_bytes())?;
            }
        }
        private_write(&saved, &serde_json::to_vec(&snapshot)?)?;
    }
    let prior: Vec<Value> = serde_json::from_slice(&fs::read(&saved)?)?;
    for (i, wanted) in plan.bundles.iter().enumerate() {
        let path = directory.join(format!("bundle-{i}.json"));
        if serde_json::from_slice::<Value>(&fs::read(&path)?)? != *wanted {
            bail!("staged bundle differs from reviewed plan");
        }
        if let Some(listed) = current.iter().find(|r| r["name"] == wanted["name"]) {
            let now = registered(&plan, listed)?;
            if normalized(&now) != normalized(wanted)
                && prior
                    .iter()
                    .find(|r| r["name"] == wanted["name"])
                    .map(normalized)
                    .as_ref()
                    != Some(&normalized(&now))
            {
                bail!("registered bundle changed since plan application");
            }
        }
    }
    exact_bundles(&plan, directory, &current, &prior)?;
    // A retry after registration sees the replacement. The exact saved
    // bundle still identifies the lost plan and remains the rollback target.
    match (
        prior.iter().find(|r| r["name"] == BUNDLE_NAME),
        recover.as_deref(),
    ) {
        (Some(old), Some(path)) => {
            check_recovery(path, old)?;
            eprintln!("Recovering missing memory plan. Older undo data is gone. Restore can only return to the saved configuration and broken hooks.");
        }
        (Some(_), None) => bail!("repeat apply with --recover-missing-plan to resume recovery"),
        (None, Some(_)) => bail!("no prior memory bundle to recover"),
        (None, None) => {}
    }
    // Every target is checked before the first write, including on resume.
    // An interrupted apply (phase "applying") may resume over a target edited
    // since review when the reviewed lines are still present (`rebase`).
    let resuming = read(&directory.join("state.json"))?
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|state| state["phase"] == "applying");
    let mut changes = changes(directory, &plan)?;
    let mut rebased = Vec::new();
    for c in changes.iter_mut() {
        let now = read(&c.path)?;
        if now != c.before && now.as_deref() != Some(c.after.as_str()) {
            match now
                .as_deref()
                .filter(|_| resuming)
                .and_then(|n| rebase(c, n))
            {
                Some(r) => {
                    *c = r;
                    rebased.push(c.clone());
                }
                None => bail!(
                    "configuration changed since plan review: {}",
                    c.path.display()
                ),
            }
        }
    }
    for args in [
        vec!["--version"],
        vec!["record", "decision", "--help"],
        vec!["record", "directive", "--help"],
        vec!["record", "preference", "--help"],
        vec!["record", "handoff", "--help"],
        vec!["record", "reference", "--help"],
        vec!["hook", "memory-redirect", "--help"],
        vec!["flush", "--help"],
    ] {
        runner.run("cy", &args.iter().map(|s| (*s).to_string()).collect::<Vec<_>>())
            .context("install a current Camayoc CLI with its generated memory tools before applying this plan")?;
    }
    let help = runner.run("cy", &["flush".into(), "--help".into()])?;
    if !help.contains("--hook") {
        bail!("Camayoc lacks bounded hook replay; update it before applying");
    }
    runner.run(
        "cy",
        &["hook".into(), "session-end".into(), "--help".into()],
    )?;
    runner.run(
        "bobbin",
        &["hook".into(), "memory-refresh".into(), "--help".into()],
    )?;
    check_tools(&plan, runner)?;
    let created = directory.join("created-skill-directories.json");
    let restored = read(&directory.join("state.json"))?
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|state| state["phase"] == "restored");
    if !created.exists() || restored {
        let missing: Vec<_> = plan
            .skill_directories
            .iter()
            .filter(|p| !p.exists())
            .collect();
        private_write(&created, &serde_json::to_vec(&missing)?)?;
    }
    if !rebased.is_empty() {
        let mut all: Vec<Change> = match read(&directory.join(REBASED))? {
            Some(text) => serde_json::from_str(&text)?,
            None => Vec::new(),
        };
        for r in rebased {
            all.retain(|c| c.path != r.path);
            all.push(r);
        }
        private_write(&directory.join(REBASED), &serde_json::to_vec_pretty(&all)?)?;
    }
    journal(directory, "applying")?;
    for c in &changes {
        if read(&c.path)?.as_deref() != Some(c.after.as_str()) {
            private_write(&c.path, c.after.as_bytes())?;
        }
    }
    for i in 0..plan.bundles.len() {
        let path = directory.join(format!("bundle-{i}.json"));
        st(
            &plan,
            &[
                "ops",
                "hooks",
                "register",
                path.to_str().context("non-UTF8 plan path")?,
            ],
            runner,
        )
        .map_err(|e| {
            anyhow::anyhow!(
                "apply stopped during registration (files written, {i} bundles confirmed): {e}"
            )
        })?;
    }
    let output = st(&plan, &["ops", "provision", "--json"], runner).map_err(|e| {
        anyhow::anyhow!("apply stopped after files written and bundles registered: {e}")
    })?;
    let receipt: Value = serde_json::from_str(&output)
        .context("apply stopped after files written and bundles registered: invalid st ops provision --json receipt")?;
    if receipt["version"] != 1
        || receipt["owner"] != "shantytown"
        || !receipt["agents"].as_array().is_some_and(|a| !a.is_empty())
    {
        bail!("apply stopped after files written and bundles registered: st ops provision --json returned no verified nonempty registration receipt");
    }
    for c in &changes {
        if read(&c.path)?.as_deref() != Some(c.after.as_str()) {
            bail!("configuration read-back differs");
        }
    }
    for wanted in &plan.bundles {
        let name = wanted["name"].as_str().context("bundle has no name")?;
        let raw = read(&plan.root.join("hook-bundles").join(format!("{name}.json")))?
            .context("registered bundle missing on read-back")?;
        if serde_json::from_str::<Value>(&raw)? != *wanted {
            bail!("registered bundle read-back differs");
        }
    }
    journal(directory, "applied")
}

pub fn restore(directory: &Path, runner: &mut impl Runner) -> Result<()> {
    let plan = load(directory)?;
    let _lock = lock(directory)?;
    let created_dirs: Vec<PathBuf> = match read(&directory.join("created-skill-directories.json"))?
    {
        Some(text) => serde_json::from_str(&text)?,
        None => Vec::new(),
    };
    if created_dirs
        .iter()
        .any(|p| !plan.skill_directories.contains(p))
    {
        bail!("created skill directory is outside this plan");
    }
    let saved: Vec<Value> = serde_json::from_slice(
        &fs::read(directory.join("registry-before.json")).context("plan was never applied")?,
    )?;
    let current = existing(&plan, runner)?;
    // A target edited since this plan wrote it is restored by removing only the
    // reviewed lines (`rebase`), keeping the operator's edits (aegis-9uq.1).
    let mut changes = changes(directory, &plan)?;
    for c in changes.iter_mut() {
        let now = read(&c.path)?;
        if now != c.before && now.as_deref() != Some(c.after.as_str()) {
            match now.as_deref().and_then(|n| rebase(c, n)) {
                Some(r) => *c = r,
                None => bail!(
                    "preserve edited configuration; restore refused: {}",
                    c.path.display()
                ),
            }
        }
    }
    for wanted in &plan.bundles {
        if let Some(listed) = current.iter().find(|r| r["name"] == wanted["name"]) {
            let now = registered(&plan, listed)?;
            let prior = saved.iter().find(|r| r["name"] == wanted["name"]);
            if normalized(&now) != normalized(wanted)
                && prior.map(normalized).as_ref() != Some(&normalized(&now))
            {
                bail!("registered bundle changed; restore refused");
            }
        }
    }
    exact_bundles(&plan, directory, &current, &saved)?;
    journal(directory, "restoring")?;
    for (i, wanted) in plan.bundles.iter().enumerate() {
        let name = wanted["name"].as_str().context("bundle has no name")?;
        if let Some(old) = saved.iter().find(|r| r["name"] == name) {
            // list receipts omit evidence; restoring from them would lose it.
            // The exact original bundle is saved separately before registration.
            let path = directory.join(format!("prior-{i}.json"));
            let _ = old;
            if !path.exists() {
                bail!("exact prior bundle required for lossless restore");
            }
            st(
                &plan,
                &[
                    "ops",
                    "hooks",
                    "register",
                    path.to_str().context("non-UTF8 path")?,
                ],
                runner,
            )?;
        } else if current.iter().any(|r| r["name"] == name) {
            st(&plan, &["ops", "hooks", "unregister", name], runner)?;
        }
    }
    for c in &changes {
        if read(&c.path)? == c.before {
            continue;
        }
        if let Some(before) = &c.before {
            private_write(&c.path, before.as_bytes())?;
        } else if c.path.exists() {
            fs::remove_file(&c.path)?;
        }
    }
    for path in created_dirs {
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() && fs::read_dir(&path)?.next().is_none() => {
                fs::remove_dir(&path)?
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    if let Err(error) = st(&plan, &["ops", "provision", "--json"], runner) {
        let message =
            format!("restored, owner provisioning failed: {error} (files and bundles restored)");
        journal_result(directory, "restored", Some(&message))?;
        bail!("{message}");
    }
    journal(directory, "restored")
}

/// Refuse standalone #202 installations before adding an owner-managed hook.
/// Parse commands, so JSON escapes or TOML quoting cannot hide a duplicate.
pub fn check_existing_redirect(paths: &[PathBuf]) -> Result<()> {
    fn command(value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.iter().any(|(key, val)| {
                (key == "command"
                    && val
                        .as_str()
                        .is_some_and(|s| s.contains("hook memory-redirect")))
                    || command(val)
            }),
            Value::Array(values) => values.iter().any(command),
            _ => false,
        }
    }
    for path in paths {
        let Some(text) = read(path)? else {
            continue;
        };
        if text.contains("# >>> tambo: camayoc memory-redirect hook") {
            bail!("standalone memory redirect installed in {}; uninstall it with scripts/memory-redirect-hook.py before planning/applying", path.display());
        }
        let value: Value = if path.extension().is_some_and(|s| s == "json") {
            serde_json::from_str(&text).context("parse existing Claude settings")?
        } else {
            serde_json::to_value(
                text.parse::<toml::Value>()
                    .context("parse existing Codex settings")?,
            )?
        };
        if command(&value) {
            bail!("standalone memory redirect installed in {}; uninstall it with scripts/memory-redirect-hook.py before planning/applying", path.display());
        }
    }
    Ok(())
}
#[cfg(test)]
mod rebase_tests {
    #[test]
    fn lifecycle_lock_releases_with_a_duplicate_descriptor_alive() {
        let directory = tempfile::tempdir().unwrap();
        let held = super::lock(directory.path()).unwrap();
        let duplicate = held.0.try_clone().unwrap();
        assert!(super::lock(directory.path()).is_err());
        drop(held);
        let reacquired = super::lock(directory.path()).unwrap();
        assert!(super::lock(directory.path()).is_err());
        drop(duplicate);
        assert!(super::lock(directory.path()).is_err());
        drop(reacquired);
        assert!(super::lock(directory.path()).is_ok());
    }

    use super::*;
    fn change(before: &str, after: &str) -> Change {
        Change {
            path: PathBuf::from("t.toml"),
            before: Some(before.into()),
            after: after.into(),
        }
    }
    #[test]
    fn a_repeated_array_header_above_the_block_refuses() {
        // malcolm, tambo#324 F4: an extra "[[a]]" above the block has the same
        // text as the reviewed nearest header but opens a new element.
        let c = change("[[a]]\nx = 1\n", "[[a]]\nx = 1\nnew = 2\n");
        assert!(rebase(&c, "[[a]]\nx = 1\n[[a]]\nnew = 2\n").is_none());
        // Control: an operator comment in the same place still rebases.
        let r = rebase(&c, "[[a]]\nx = 1\n# note\nnew = 2\n").unwrap();
        assert_eq!(r.before.as_deref(), Some("[[a]]\nx = 1\n# note\n"));
    }
}

#[test]
fn owner_diagnostic_is_bounded_and_excludes_values() {
    let reason = owner_reason(
        b"Error: permission denied /private/path token=secret bearer xyz\nother failure",
    );
    assert_eq!(reason, "error permission denied [redacted]");
    assert!(owner_reason("configuration ".repeat(80).as_bytes()).len() <= 160);
}
