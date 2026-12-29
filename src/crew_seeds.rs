//! Persist one Seeds board for Shantytown and its sd subprocesses.
//! The caller supplies the deployment root (the directory containing shantytown.toml).
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, ensure, Context, Result};
use toml_edit::{value, DocumentMut, Table};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Store(PathBuf),
    Quipu(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub prefix: String,
    pub graph: String,
    pub location: Location,
}

const PREFIX: [&str; 2] = ["SHANTY_SD_PREFIX", "SEEDS_PREFIX"];
const STORE: [&str; 2] = ["SHANTY_SD_STORE", "SEEDS_QUIPU_STORE"];
const URL: [&str; 2] = ["SHANTY_SD_QUIPU", "SEEDS_QUIPU_URL"];

impl Board {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.prefix.is_empty()
                && self
                    .prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "invalid Seeds prefix"
        );
        ensure!(
            self.graph
                .split_once(':')
                .is_some_and(|(scheme, rest)| !rest.is_empty()
                    && scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
                    && scheme
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')))
                && !self
                    .graph
                    .contains(['<', '>', '"', '{', '}', '|', '^', '`', '\\'])
                && !self.graph.contains(char::is_whitespace)
                && !self.graph.contains(char::is_control),
            "invalid SEEDS_GRAPH"
        );
        match &self.location {
            Location::Store(path) => {
                ensure!(
                    path.is_absolute()
                        && path.to_str().is_some()
                        && path.is_file()
                        && fs::metadata(path)?.len() > 0,
                    "Seeds requires an existing absolute local store"
                );
            }
            Location::Quipu(url) => {
                let host = url
                    .strip_prefix("https://")
                    .or_else(|| url.strip_prefix("http://"))
                    .unwrap_or_default()
                    .split('/')
                    .next()
                    .unwrap_or_default();
                ensure!(
                    !host.is_empty()
                        && !url.contains(['@', '?', '#', '\\'])
                        && !url.contains(char::is_whitespace)
                        && !url.contains(char::is_control),
                    "expected a Quipu base URL without credentials"
                );
            }
        }
        Ok(())
    }

    fn settings(&self) -> [(&'static str, &str); 6] {
        let (keys, target) = match &self.location {
            Location::Store(path) => (STORE, path.to_str().expect("validated store")),
            Location::Quipu(url) => (URL, url.as_str()),
        };
        [
            ("SHANTY_BACKEND", "seeds"),
            ("SEEDS_GRAPH", &self.graph),
            (PREFIX[0], &self.prefix),
            (PREFIX[1], &self.prefix),
            (keys[0], target),
            (keys[1], target),
        ]
    }
}

fn read_config(root: &Path) -> Result<(Option<String>, DocumentMut)> {
    let path = root.join("shantytown.toml");
    let source = if path.try_exists()? || path.is_symlink() {
        ensure!(
            path.symlink_metadata()?.is_file(),
            "expected a regular shantytown.toml"
        );
        Some(fs::read_to_string(path)?)
    } else {
        None
    };
    let mut doc = source
        .as_deref()
        .unwrap_or_default()
        .parse::<DocumentMut>()?;
    if !doc.contains_key("env") {
        doc["env"] = toml_edit::Item::Table(Table::new());
    }
    ensure!(doc["env"].is_table(), "expected [env] in shantytown.toml");
    Ok((source, doc))
}

fn select(env: &Table, requested: Option<&Board>) -> Result<Option<Board>> {
    let get = |key: &str| {
        env.get(key)
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .with_context(|| format!("invalid [env] {key}"))
            })
            .transpose()
    };
    if let Some(backend) = get("SHANTY_BACKEND")? {
        ensure!(
            backend == "seeds",
            "existing SHANTY_BACKEND conflicts with seeds"
        );
    }
    let pair = |[a, b]: [&str; 2]| -> Result<Option<&str>> {
        let (left, right) = (get(a)?, get(b)?);
        ensure!(
            left.is_none() || right.is_none() || left == right,
            "{a} conflicts with {b}"
        );
        Ok(left.or(right))
    };
    let prefix = pair(PREFIX)?;
    let graph = get("SEEDS_GRAPH")?;
    let location = match (pair(STORE)?, pair(URL)?) {
        (Some(_), Some(_)) => bail!("conflicting Seeds store and Quipu URL"),
        (Some(path), None) => Some(Location::Store(path.into())),
        (None, Some(url)) => Some(Location::Quipu(url.into())),
        _ => None,
    };
    if let Some(board) = requested {
        ensure!(
            prefix.map_or(true, |p| p == board.prefix)
                && graph.map_or(true, |g| g == board.graph)
                && location.as_ref().map_or(true, |l| l == &board.location),
            "selected Seeds board conflicts with [env]"
        );
        return Ok(Some(board.clone()));
    }
    if prefix.is_none() && graph.is_none() && location.is_none() {
        ensure!(
            !env.contains_key("SHANTY_BACKEND")
                && !env.contains_key("SHANTY_BR_REPO")
                && !env.contains_key("SHANTY_BEADS_REPO"),
            "existing tracker has no explicit Seeds board"
        );
        return Ok(None);
    }
    Ok(Some(Board {
        prefix: prefix.context("missing Seeds prefix")?.into(),
        graph: graph.context("missing SEEDS_GRAPH")?.into(),
        location: location.context("missing Seeds store or Quipu URL")?,
    }))
}

// Resolve before changing cwd and clearing the environment. Otherwise exec
// can silently substitute a system sd for the one the installer verified.
fn executable(sd: &Path) -> Result<PathBuf> {
    if sd.is_absolute() {
        return Ok(sd.to_owned());
    }
    let path = std::env::var_os("PATH");
    let found = crate::adapter::which_all(sd.to_str().context("invalid sd name")?, path.as_deref())
        .into_iter()
        .next()
        .context("sd not found on PATH")?;
    Ok(std::env::current_dir()?.join(found))
}

fn initialize(root: &Path, sd: &Path) -> Result<(Board, tempfile::TempDir)> {
    for name in [".seeds", ".quipu"] {
        let path = root.join(name);
        ensure!(
            !path.try_exists()? && !path.is_symlink(),
            "existing {name} needs explicit board selection"
        );
    }
    let sd = executable(sd)?;
    let stage = tempfile::tempdir_in(root)?;
    let run = |args: &[&str]| -> Result<Vec<u8>> {
        let output = Command::new(&sd)
            .args(args)
            .current_dir(stage.path())
            .env_clear()
            .env("HOME", stage.path())
            .output()
            .context("running sd")?;
        ensure!(
            output.status.success(),
            "sd {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(output.stdout)
    };
    let init: serde_json::Value =
        serde_json::from_slice(&run(&["init", "--prefix", "crew", "--json"])?)?;
    let graph = init["graph"].as_str().context("sd init omitted graph")?;
    let project = stage.path().join(".seeds");
    ensure!(
        init["prefix"] == "crew"
            && project.join("project-id").is_file()
            && project.join("config.toml").is_file(),
        "sd init did not create the selected project"
    );
    // init writes identity only. Round-trip an empty pendant to materialize
    // the store required by st, without inventing a placeholder work item.
    let store = ".seeds/seeds.db";
    run(&[
        "export", "--to", "empty", "--store", store, "--graph", graph,
    ])?;
    run(&["import", "empty", "--store", store, "--graph", graph])?;
    let info: serde_json::Value = serde_json::from_slice(&run(&["info", "--json"])?)?;
    ensure!(
        info["graph"] == graph
            && info["config"]["issue_prefix"] == "crew"
            && info["issue_count"] == 0
            && info["database_path"].as_str().map(Path::new)
                == Some(stage.path().join(store).as_path()),
        "sd did not resolve the new empty project"
    );
    let mut board = Board {
        prefix: "crew".into(),
        graph: graph.into(),
        location: Location::Store(stage.path().join(store)),
    };
    board.validate()?;

    board.location = Location::Store(root.join(store));
    Ok((board, stage))
}

/// Select an explicit or persisted board, initializing only a fresh local deployment.
/// Pass an absolute sd executable or a command name on PATH.
pub fn apply(root: &Path, requested: Option<&Board>, sd: &Path) -> Result<Board> {
    apply_with(root, requested, sd, None, |_| Ok(()))
}

fn selection(root: &Path, env: &Table, requested: Option<&Board>) -> Result<Option<Board>> {
    let selected = select(env, requested)?;
    let items = root.join("items");
    ensure!(
        !items.is_symlink() && (!items.try_exists()? || fs::read_dir(items)?.next().is_none()),
        "existing file tasks require explicit migration"
    );
    if let Some(board) = &selected {
        board.validate()?;
    }
    Ok(selected)
}

pub(crate) fn preflight(root: &Path) -> Result<()> {
    let (_, doc) = read_config(root)?;
    selection(root, doc["env"].as_table().unwrap(), None)?;
    Ok(())
}

pub(crate) fn check_project(root: &Path, board: &Board, sd: &Path) -> Result<()> {
    if let Location::Store(store) = &board.location {
        let project = store
            .parent()
            .and_then(Path::parent)
            .context("invalid Seeds store")?;
        ensure!(
            store == &project.join(".seeds/seeds.db")
                && project.join(".seeds/project-id").is_file()
                && project.join(".seeds/config.toml").is_file(),
            "cannot verify Seeds project identity"
        );
        let info = Command::new(executable(sd)?)
            .args(["info", "--json"])
            .env_clear()
            .env("HOME", root)
            .current_dir(project)
            .output()
            .context("running sd info")?;
        ensure!(info.status.success(), "sd info failed");
        let info: serde_json::Value = serde_json::from_slice(&info.stdout)?;
        ensure!(
            info["graph"] == board.graph
                && info["config"]["issue_prefix"] == board.prefix
                && info["database_path"].as_str().map(Path::new) == Some(store),
            "Seeds graph, prefix or store disagrees with sd info"
        );
    }
    Ok(())
}

pub(crate) fn apply_with(
    root: &Path,
    requested: Option<&Board>,
    sd: &Path,
    socket: Option<(&str, Option<&str>)>,
    check: impl FnOnce(&str) -> Result<()>,
) -> Result<Board> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    let (source, mut doc) = read_config(&root)?;
    let mut changed = false;
    if let Some((body, original)) = socket {
        ensure!(
            source.as_deref() == original,
            "configuration changed during setup"
        );
        let proposed = body.parse::<DocumentMut>()?;
        if doc.get("tmux").map_or(true, |t| t.get("socket").is_none()) {
            doc["tmux"] = proposed["tmux"].clone();
            changed = true;
        }
    }
    let env = doc["env"].as_table_mut().unwrap();
    let (board, stage) = match selection(&root, env, requested)? {
        Some(board) => {
            if socket.is_some() {
                check_project(&root, &board, sd)?;
            }
            (board, None)
        }
        None => {
            let (board, stage) = initialize(&root, sd)?;
            (board, Some(stage))
        }
    };
    for (key, setting) in board.settings() {
        if !env.contains_key(key) {
            env.insert(key, value(setting));
            changed = true;
        }
    }
    let body = doc.to_string();
    check(&body)?;
    if changed {
        let path = root.join("shantytown.toml");
        let mut file = tempfile::NamedTempFile::new_in(&root)?;
        file.write_all(body.as_bytes())?;
        file.as_file().sync_all()?;
        if let Some(original) = &source {
            ensure!(
                fs::read_to_string(&path)? == *original,
                "shantytown.toml changed during setup"
            );
            file.as_file()
                .set_permissions(fs::metadata(&path)?.permissions())?;
        }
        let project = root.join(".seeds");
        if let Some(stage) = &stage {
            ensure!(
                !project.try_exists()? && !project.is_symlink(),
                "Seeds project appeared during setup"
            );
            fs::rename(stage.path().join(".seeds"), &project)?;
        }
        let result = if source.is_some() {
            file.persist(path)
        } else {
            file.persist_noclobber(path)
        };
        if let Err(error) = result {
            if let Some(stage) = stage {
                fs::rename(project, stage.path().join(".seeds"))
                    .context("restore staged Seeds project")?;
            }
            return Err(error.into());
        }
    }
    verify(&root, Some(&board))
}

/// Check persisted coordinates without initializing a project or contacting a server.
pub fn verify(root: &Path, requested: Option<&Board>) -> Result<Board> {
    let (_, doc) = read_config(root)?;
    let env = doc["env"].as_table().unwrap();
    let board = select(env, requested)?.context("no Seeds board configured")?;
    board.validate()?;
    for (key, setting) in board.settings() {
        ensure!(
            env.get(key).and_then(|v| v.as_str()) == Some(setting),
            "missing or conflicting [env] {key}"
        );
    }
    Ok(board)
}
