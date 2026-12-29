use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, ensure, Context, Result};
use toml_edit::{value, DocumentMut, Item, Table};

use crate::model::ShantytownSetup;

const CONFIG: &str = "shantytown.toml";

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("inspect {}", path.display())),
    }
}

#[cfg(unix)]
fn check_owner(path: &Path, meta: &fs::Metadata) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no arguments or preconditions.
    if meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o7022 != 0
        || (meta.is_file() && meta.nlink() != 1)
    {
        bail!(
            "unsafe owner, permissions or hard links on {}",
            path.display()
        );
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_owner(_: &Path, _: &fs::Metadata) -> Result<()> {
    bail!("named tmux setup requires Unix file permissions")
}

fn read(path: &Path) -> Result<Option<(String, fs::Permissions)>> {
    let Some(meta) = metadata(path)? else {
        return Ok(None);
    };
    if !meta.is_file() {
        bail!("expected a regular file at {}", path.display());
    }
    check_owner(path, &meta)?;
    Ok(Some((fs::read_to_string(path)?, meta.permissions())))
}

struct Change {
    original: Option<(String, fs::Permissions)>,
    body: String,
    configured: bool,
}

fn inspect(setup: &ShantytownSetup) -> Result<Change> {
    setup.validate()?;
    let root = &setup.root;
    for dir in [root.clone(), root.join("settings")] {
        if let Some(meta) = metadata(&dir)? {
            if !meta.is_dir() {
                bail!("expected a directory at {}", dir.display());
            }
            check_owner(&dir, &meta)?;
        }
    }
    if let Some((legacy, _)) = read(&root.join("settings/tmux-socket"))? {
        if legacy.trim() != setup.socket {
            bail!("conflicting settings/tmux-socket in {}", root.display());
        }
    }
    let original = read(&root.join(CONFIG))?;
    let text = original.as_ref().map_or("", |(s, _)| s.as_str());
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|_| anyhow::anyhow!("invalid Shantytown TOML in {}", root.display()))?;
    let table = doc
        .entry("tmux")
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .context("expected a [tmux] table")?;
    let configured = match table.get("socket") {
        Some(item) if item.as_str() == Some(&setup.socket) => true,
        Some(_) => bail!("conflicting [tmux] socket in {}", root.display()),
        None => {
            table.insert("socket", value(&setup.socket));
            false
        }
    };
    let body = if configured {
        text.to_owned()
    } else {
        doc.to_string()
    };
    Ok(Change {
        original,
        body,
        configured,
    })
}

pub(super) fn preflight(setup: &ShantytownSetup, installed: bool) -> Result<()> {
    let change = inspect(setup)?;
    check_pointer(setup)?;
    crate::crew_seeds::preflight(&setup.root)?;
    crate::adapter::checked("tmux", ["-V"], None).context("crew setup requires tmux")?;
    if installed {
        check_config(&change.body)?;
    }
    Ok(())
}

// In the reviewed release roles --check loads the entire config, warning on
// fallback. Use an empty files registry so it cannot inspect any live cards.
fn check_config(body: &str) -> Result<()> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let scratch = builder.tempdir()?;
    fs::create_dir(scratch.path().join("crew"))?;
    fs::write(scratch.path().join(CONFIG), body)?;
    let mut st = Command::new("st");
    st.arg("--root")
        .arg(scratch.path())
        .args(["--registry", "files"]);
    if super::SHANTYTOWN_VERSION != "0.4.0" {
        st.arg("fleet");
    }
    let result = st
        .args(["roles", "--check"])
        .env_remove("TMUX")
        .env_remove("SHANTY_ROOT")
        .env_remove("SHANTY_TMUX_SOCKET")
        .output()
        .context("check config with st")?;
    if !result.status.success() || !result.stderr.is_empty() {
        bail!("st rejected or warned about the proposed Shantytown configuration; check shantytown.toml and st compatibility");
    }
    Ok(())
}

pub fn configure_socket(setup: &ShantytownSetup) -> Result<()> {
    let change = inspect(setup)?;
    super::shantytown_version().context("socket setup requires the reviewed st release")?;
    check_config(&change.body)?;
    let path = setup.root.join(CONFIG);
    if !change.configured {
        create_root(setup)?;
        let mut file = tempfile::NamedTempFile::new_in(&setup.root)?;
        file.write_all(change.body.as_bytes())?;
        if let Some((_, permissions)) = &change.original {
            file.as_file().set_permissions(permissions.clone())?;
        }
        file.as_file().sync_all()?;
        if inspect(setup)?.original != change.original {
            bail!("Shantytown configuration changed during setup");
        }
        if change.original.is_some() {
            file.persist(&path)?;
        } else {
            file.persist_noclobber(&path)?;
        }
    }
    verify(setup)
}

pub(super) fn verify(setup: &ShantytownSetup) -> Result<()> {
    let change = inspect(setup)?;
    if !change.configured {
        bail!(
            "missing [tmux] socket in {}; rerun apply",
            setup.root.join(CONFIG).display()
        );
    }
    check_config(&change.body)?;
    println!(
        "shantytown: verified socket {} in {}",
        setup.socket,
        setup.root.join(CONFIG).display()
    );
    let sessions = Command::new("tmux")
        .args([
            "-L",
            &setup.socket,
            "list-sessions",
            "-F",
            "#{session_name}",
        ])
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .output();
    if sessions.is_ok_and(|o| o.status.success() && !o.stdout.is_empty()) {
        println!("shantytown: tmux sessions visible; confirm the intended pane with st --root <store> attach --no-start <agent>");
    } else {
        println!(
            "shantytown: session readiness unverified; check tmux -L {} list-sessions",
            setup.socket
        );
    }
    Ok(())
}

fn pointer() -> Result<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or(super::home()?.join(".config"));
    ensure!(
        config.is_absolute(),
        "expected an absolute configuration directory"
    );
    Ok(config.join("shantytown/root"))
}

fn pointed_root() -> Result<Option<PathBuf>> {
    read(&pointer()?)?
        .map(|(body, _)| {
            let root = PathBuf::from(body.trim());
            ShantytownSetup::validate_root(&root)?;
            ensure!(root.is_dir(), "stale Shantytown root pointer");
            Ok(root)
        })
        .transpose()
}

fn active_root() -> Result<Option<PathBuf>> {
    let cwd = env::current_dir()?;
    Ok(env::var_os("SHANTY_ROOT")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            cwd.ancestors()
                .map(|p| p.join(".shanty"))
                .find(|p| p.is_dir())
        }))
}

pub(super) fn discover() -> Result<ShantytownSetup> {
    let root = active_root()?
        .or(pointed_root()?)
        .unwrap_or(super::home()?.join(".shanty"));
    ShantytownSetup::validate_root(&root)?;
    let doc = read(&root.join(CONFIG))?
        .map(|(body, _)| body.parse::<DocumentMut>())
        .transpose()?;
    let socket = doc
        .as_ref()
        .and_then(|d| d.get("tmux")?.get("socket")?.as_str())
        .map(str::to_owned)
        .or(read(&root.join("settings/tmux-socket"))?.map(|(s, _)| s.trim().to_owned()))
        .unwrap_or_else(|| "shanty".into());
    let setup = ShantytownSetup { root, socket };
    inspect(&setup)?;
    Ok(setup)
}

fn check_pointer(setup: &ShantytownSetup) -> Result<bool> {
    let name = setup
        .root
        .to_str()
        .context("expected UTF-8 deployment path")?;
    ensure!(
        name.trim() == name && !name.contains(char::is_control),
        "invalid deployment path"
    );
    if let Some(root) = active_root()? {
        ensure!(
            root == setup.root,
            "active Shantytown root differs from plan"
        );
    }
    if let Some(root) = pointed_root()? {
        ensure!(root == setup.root, "conflicting Shantytown root pointer");
        return Ok(true);
    }
    Ok(false)
}

fn dependencies() -> Result<()> {
    for (program, flag) in [("tmux", "-V"), ("sd", "--version")] {
        crate::adapter::checked(program, [flag], None)
            .with_context(|| format!("crew setup requires {program}"))?;
    }
    Ok(())
}

pub(super) fn configure(setup: &ShantytownSetup) -> Result<()> {
    dependencies()?;
    let change = inspect(setup)?;
    let pending = if check_pointer(setup)? {
        None
    } else {
        let path = pointer()?;
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        writeln!(file, "{}", setup.root.display())?;
        file.as_file().sync_all()?;
        Some((file, path))
    };
    create_root(setup)?;
    crate::crew_seeds::apply_with(
        &setup.root,
        None,
        Path::new("sd"),
        Some((
            &change.body,
            change.original.as_ref().map(|(body, _)| body.as_str()),
        )),
        check_config,
    )?;
    if let Some((file, path)) = pending {
        file.persist_noclobber(path)?;
    }
    // Registration renders only existing role files. Give the first worker
    // a settings target so the normal hook check can inspect the result.
    let settings = setup.root.join("settings");
    if !settings.try_exists()?
        || fs::read_dir(&settings)?.all(|entry| entry.is_ok_and(|e| e.file_name() == "tmux-socket"))
    {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let stage = builder.tempdir_in(&setup.root)?;
        let worker = stage.path().join("codex/worker");
        fs::create_dir_all(&worker)?;
        fs::write(worker.join("config.toml"), "")?;
        if settings.try_exists()? {
            fs::rename(stage.path().join("codex"), settings.join("codex"))?;
        } else {
            fs::rename(stage.path(), settings)?;
        }
    }
    verify_deployment(setup)
}

pub(super) fn verify_deployment(setup: &ShantytownSetup) -> Result<()> {
    dependencies()?;
    ensure!(check_pointer(setup)?, "missing Shantytown root pointer");
    inspect(setup)?;
    let board = crate::crew_seeds::verify(&setup.root, None)?;
    crate::crew_seeds::check_project(&setup.root, &board, Path::new("sd"))?;
    verify(setup)
}

fn create_root(setup: &ShantytownSetup) -> Result<()> {
    if metadata(&setup.root)?.is_none() {
        let mut dir = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
        dir.create(&setup.root)
            .with_context(|| format!("create store {}", setup.root.display()))?;
    }
    Ok(())
}
