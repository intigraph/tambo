use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
    process::Command,
};

use anyhow::{bail, Context, Result};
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
    let result = Command::new("st")
        .arg("--root")
        .arg(scratch.path())
        .args(["--registry", "files", "roles", "--check"])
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
        if metadata(&setup.root)?.is_none() {
            let mut dir = fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
            dir.create(&setup.root)
                .with_context(|| format!("create store {}", setup.root.display()))?;
        }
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
