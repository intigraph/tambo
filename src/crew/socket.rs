use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
    process::Command,
};

use anyhow::{bail, Context, Result};
use rustix::{
    fs::{linkat, mkdirat, openat, renameat, unlinkat, AtFlags, Mode, OFlags},
    io::Errno,
};
use toml_edit::{value, DocumentMut, Item, Table};

use crate::{crew_seeds, model::ShantytownSetup};

const CONFIG: &str = "shantytown.toml";
const DIRECTORY: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

struct Store {
    parent: File,
    dir: Option<File>,
}

impl Store {
    fn open(setup: &ShantytownSetup) -> Result<Self> {
        setup.validate()?;
        let root = &setup.root;
        let mut parent = File::open("/")?;
        // Open one component per call so NOFOLLOW also covers every ancestor.
        for component in root.parent().unwrap().iter().skip(1) {
            parent = openat(&parent, component, DIRECTORY, Mode::empty())
                .with_context(|| format!("open store parent without symlinks: {}", root.display()))?
                .into();
        }
        let dir = open_optional(&parent, root.file_name().unwrap(), DIRECTORY)?;
        if let Some(dir) = &dir {
            check_owner(root, &dir.metadata()?)?;
        }
        Ok(Self { parent, dir })
    }

    fn existing(&self) -> Result<&File> {
        self.dir
            .as_ref()
            .context("expected an existing Shantytown store directory")
    }
}

fn open_optional(parent: &File, name: &std::ffi::OsStr, flags: OFlags) -> Result<Option<File>> {
    match openat(
        parent,
        name,
        flags | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => Ok(Some(fd.into())),
        Err(Errno::NOENT) => Ok(None),
        Err(e) => Err(e).with_context(|| format!("open {name:?} without symlinks")),
    }
}

fn same_dir(a: &File, b: &File) -> Result<bool> {
    let (a, b) = (a.metadata()?, b.metadata()?);
    Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
}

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

fn read(dir: &File, name: &str) -> Result<Option<(String, fs::Permissions)>> {
    let Some(mut file) = open_optional(
        dir,
        name.as_ref(),
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY,
    )?
    else {
        return Ok(None);
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("expected a regular file at {name}");
    }
    check_owner(Path::new(name), &meta)?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(Some((text, meta.permissions())))
}

struct Change {
    original: Option<(String, fs::Permissions)>,
    body: String,
    configured: bool,
}

fn inspect(setup: &ShantytownSetup, store: &Store) -> Result<Change> {
    let root = &setup.root;
    let mut original = None;
    if let Some(dir) = &store.dir {
        if let Some(settings) = open_optional(dir, "settings".as_ref(), DIRECTORY)? {
            check_owner(&root.join("settings"), &settings.metadata()?)?;
            if let Some((legacy, _)) = read(&settings, "tmux-socket")? {
                if legacy.trim() != setup.socket {
                    bail!("conflicting settings/tmux-socket in {}", root.display());
                }
            }
        }
        original = read(dir, CONFIG)?;
    }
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
    let change = inspect(setup, &Store::open(setup)?)?;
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
    let store = Store::open(setup)?;
    store.existing()?;
    configure(setup, store, false)
}

pub(super) fn install(setup: &ShantytownSetup) -> Result<()> {
    configure(setup, Store::open(setup)?, true)
}

fn configure(setup: &ShantytownSetup, mut store: Store, install: bool) -> Result<()> {
    let mut change = inspect(setup, &store)?;
    super::shantytown_version().context("socket setup requires the reviewed st release")?;
    check_config(&change.body)?;
    if store.dir.is_none() {
        if !same_dir(&store.parent, &Store::open(setup)?.parent)? {
            bail!("Shantytown store parent changed during setup");
        }
        let name = setup.root.file_name().unwrap();
        mkdirat(&store.parent, name, Mode::RWXU)?;
        store.dir = open_optional(&store.parent, name, DIRECTORY)?;
        check_owner(&setup.root, &store.existing()?.metadata()?)?;
    }
    let dir = store.existing()?;
    if !same_dir(dir, Store::open(setup)?.existing()?)? {
        bail!("Shantytown store changed during setup");
    }
    if install {
        let mut doc = change.body.parse::<DocumentMut>()?;
        let (_, changed, stage) =
            crew_seeds::prepare(&setup.root, &mut doc, None, Path::new("sd"))?;
        if changed {
            change.body = doc.to_string();
            change.configured = false;
            check_config(&change.body)?;
        }
        if let Some(stage) = stage {
            if !same_dir(dir, Store::open(setup)?.existing()?)?
                || open_optional(dir, ".seeds".as_ref(), DIRECTORY)?.is_some()
            {
                bail!("Shantytown store or Seeds project changed during setup");
            }
            let staged = openat(
                dir,
                stage.path().file_name().unwrap(),
                DIRECTORY,
                Mode::empty(),
            )?;
            renameat(&staged, ".seeds", dir, ".seeds")?;
            if let Err(error) = persist(setup, &store, &change) {
                renameat(dir, ".seeds", &staged, ".seeds")
                    .context("restore staged Seeds project")?;
                return Err(error);
            }
            return verify(setup);
        }
    }
    if !change.configured {
        persist(setup, &store, &change)?;
    }
    verify_socket(setup, install)
}

fn persist(setup: &ShantytownSetup, store: &Store, change: &Change) -> Result<()> {
    let dir = store.existing()?;
    let tmp = format!(".{CONFIG}.{}.tmp", std::process::id());
    let mut file = File::from(openat(
        dir,
        tmp.as_str(),
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    let result = (|| -> Result<()> {
        file.write_all(change.body.as_bytes())?;
        if let Some((_, permissions)) = &change.original {
            file.set_permissions(permissions.clone())?;
        }
        file.sync_all()?;
        if !same_dir(dir, Store::open(setup)?.existing()?)?
            || inspect(setup, store)?.original != change.original
        {
            bail!("Shantytown configuration changed during setup");
        }
        if change.original.is_some() {
            renameat(dir, tmp.as_str(), dir, CONFIG)?;
        } else {
            // Linking fails atomically if another writer created the config.
            linkat(dir, tmp.as_str(), dir, CONFIG, AtFlags::empty())?;
        }
        Ok(())
    })();
    if result.is_err() || change.original.is_none() {
        let cleanup = unlinkat(dir, tmp.as_str(), AtFlags::empty());
        result?;
        cleanup?;
    }
    Ok(())
}

pub(super) fn verify(setup: &ShantytownSetup) -> Result<()> {
    verify_socket(setup, true)
}

fn verify_socket(setup: &ShantytownSetup, install: bool) -> Result<()> {
    let store = Store::open(setup)?;
    store.existing()?;
    let change = inspect(setup, &store)?;
    if !change.configured {
        bail!(
            "missing [tmux] socket in {}; rerun apply",
            setup.root.join(CONFIG).display()
        );
    }
    if install {
        crew_seeds::verify_document(&change.body.parse()?, None)?;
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
    match sessions.ok().filter(|output| output.status.success()) {
        Some(output) if output.stdout.is_empty() => {
            println!(
                "shantytown: session readiness unverified; tmux listed no sessions on socket {}",
                setup.socket
            );
        }
        Some(_) => {
            println!("shantytown: tmux sessions visible; confirm the intended pane with st --root <store> attach --no-start <agent>");
        }
        None => println!(
            "shantytown: session readiness unverified; check tmux -L {} list-sessions",
            setup.socket
        ),
    }
    Ok(())
}
