//! Credential proof for the live client, separate from isolated database tests.
use std::{env, fs, path::Path, process::Command};

use anyhow::{bail, Context, Result};

const FIX: &str = "create a host-own credential with `tambo request-quipu-credential --principal <IRI>`, or install the issued token with `install -d -m 700 \"$HOME/.config/quipu\" && install -m 400 /secure/issued-token \"$HOME/.config/quipu/token\"`; run `tambo doctor`";

fn check_file(home: &Path) -> Result<()> {
    let path = home.join(".config/quipu/token");
    let metadata = fs::metadata(&path).with_context(|| {
        format!("missing canonical Quipu credential ~/.config/quipu/token; {FIX}")
    })?;
    if !metadata.is_file() {
        bail!("canonical Quipu credential is not a regular file; {FIX}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let parent = fs::metadata(path.parent().expect("token has parent"))?;
        if metadata.permissions().mode() & 0o777 != 0o400
            || parent.permissions().mode() & 0o777 != 0o700
        {
            bail!("Quipu credential requires file mode 0400 and parent mode 0700; {FIX}");
        }
    }
    let value = fs::read_to_string(path)
        .with_context(|| format!("canonical Quipu credential is unreadable or not UTF-8; {FIX}"))?;
    if value.trim().is_empty() {
        bail!("canonical Quipu credential is empty; {FIX}");
    }
    Ok(())
}

fn classify(code: u16) -> Result<()> {
    match code {
        200..=299 => Ok(()),
        401 => bail!("Quipu credential rejected by authenticated /shapes read; checked QUIPU_AUTH_TOKEN > QUIPU_AUTH_TOKEN_FILE > ~/.config/quipu/token; verify issuer and server; {FIX}"),
        other => bail!("Quipu credential acceptance unproven: /shapes HTTP {other}; check server/connectivity; run `tambo doctor`"),
    }
}

/// Prove the canonical file and the resolver-selected credential on this host.
/// `/shapes` is an authenticated read; public health/query cannot prove auth.
pub(crate) fn verify(server: &str) -> Result<String> {
    let source = crate::quipu_auth::source();
    verify_current(server).with_context(|| format!("Quipu credential source: {source}"))?;
    Ok(source)
}

fn verify_current(server: &str) -> Result<()> {
    let home =
        env::var_os("HOME").context("HOME missing; cannot check canonical Quipu credential")?;
    check_file(Path::new(&home))?;
    let auth = crate::quipu_auth::config()?.with_context(|| format!(
        "Quipu credential missing; checked QUIPU_AUTH_TOKEN > QUIPU_AUTH_TOKEN_FILE > ~/.config/quipu/token; {FIX}"
    ))?;
    let control = read_status(server, None, "auth-negative-probe")?;
    if control != 401 {
        bail!("Quipu credential acceptance unproven: unauthenticated /shapes control returned HTTP {control}, expected 401; run `tambo doctor`");
    }
    classify(read_status(server, Some(auth.path()), "caboodle-verify")?)
}

/// What provisioning did to the canonical file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Installed {
    New,
    Unchanged,
    Replaced,
}

/// Install an issued credential after proving it. A different credential that
/// is already installed stays unless the caller explicitly asked to replace it.
pub(crate) fn provision(
    source: &Path,
    server: &str,
    home: &Path,
    replace: bool,
) -> Result<Installed> {
    use std::io::Write;
    let value = fs::read_to_string(source).context("cannot read issued Quipu credential file")?;
    let value = value.trim();
    if value.is_empty() {
        bail!("issued Quipu credential is empty; {FIX}");
    }
    let mut auth =
        tempfile::NamedTempFile::new().context("create private credential probe config")?;
    auth.write_all(crate::adapter::curl_auth_header_line(value)?.as_bytes())?;
    if read_status(server, None, "auth-negative-probe")? != 401 {
        bail!(
            "Quipu credential acceptance unproven: unauthenticated /shapes control must return 401"
        );
    }
    classify(read_status(server, Some(auth.path()), "caboodle-verify")?)?;
    let installed = install(value, home, replace)?;
    check_file(home)?;
    crate::quipu_request::discard_installed(home, source, value)?;
    Ok(installed)
}

/// The installed credential, or None when there is none. Refuses a different
/// one unless replacement was requested.
fn existing(path: &Path, value: &str, replace: bool) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(existing) if existing.trim() != value && !replace => bail!("refusing to replace an existing Quipu credential; rotation requires a separate explicit decision (--replace)"),
        Ok(existing) => Ok(Some(existing)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => bail!("cannot inspect existing Quipu credential; refusing to replace it"),
    }
}

/// Write a value whose acceptance is already proven.
fn install(value: &str, home: &Path, replace: bool) -> Result<Installed> {
    let path = home.join(".config/quipu/token");
    if existing(&path, value, replace)?.is_some_and(|old| old.trim() == value) {
        return Ok(Installed::Unchanged);
    }
    let parent = path.parent().expect("token has parent");
    crate::quipu_request::private_dir(parent)?;
    // Two replacements at once could otherwise lose the rollback copy.
    let lock = fs::File::open(parent)?;
    fs2::FileExt::lock_exclusive(&lock).context("lock the Quipu credential directory")?;
    let Some(old) = existing(&path, value, replace)? else {
        crate::quipu_request::stage(parent, value.as_bytes())?
            .persist_noclobber(&path)
            .map_err(|_| {
                anyhow::anyhow!(
                    "canonical credential appeared during provisioning; refusing to replace it"
                )
            })?;
        return Ok(Installed::New);
    };
    if old.trim() == value {
        return Ok(Installed::Unchanged);
    }
    if fs::symlink_metadata(&path)?.file_type().is_symlink() {
        bail!("canonical Quipu credential is a symbolic link managed elsewhere; refusing to replace it");
    }
    let previous = crate::quipu_request::previous_path(home);
    let kept = match fs::read_to_string(&previous) {
        Ok(kept) => Some(kept),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => bail!("cannot inspect ~/.config/quipu/token.previous; nothing replaced"),
    };
    // Rolling back swaps the two files; any third credential must not be lost.
    if kept
        .as_deref()
        .is_some_and(|kept| kept.trim() != value && kept.trim() != old.trim())
    {
        bail!("~/.config/quipu/token.previous holds another credential; remove it once it is no longer needed for rollback; nothing replaced");
    }
    swap(&path, &previous, value, &old, kept.as_deref())?;
    lock.sync_all()?;
    Ok(Installed::Replaced)
}

/// Keep `old` for rollback and put `value` in its place. On failure both files
/// are as they were.
fn swap(path: &Path, previous: &Path, value: &str, old: &str, kept: Option<&str>) -> Result<()> {
    use crate::quipu_request::stage;
    let parent = path.parent().expect("token has parent");
    let candidate = stage(parent, value.as_bytes())?;
    stage(parent, old.as_bytes())?
        .persist(previous)
        .map_err(|error| error.error)
        .context("keep the current credential for rollback; nothing replaced")?;
    // One rename: a reader sees the old credential or the new one, never none.
    let Err(error) = candidate.persist(path) else {
        return Ok(());
    };
    match kept {
        Some(kept) => {
            stage(parent, kept.as_bytes())?
                .persist(previous)
                .map_err(|error| error.error)?;
        }
        None => fs::remove_file(previous)?,
    }
    Err(error.error).context("install the new Quipu credential; the current one is unchanged")
}

fn read_status(server: &str, auth: Option<&Path>, client: &str) -> Result<u16> {
    let mut command = Command::new("curl");
    command
        .args([
            "--disable",
            "--silent",
            "--max-time",
            "5",
            "--request",
            "POST",
            "--header",
            "Content-Type: application/json",
            "--header",
        ])
        .arg(format!("X-Quipu-Client: {client}"))
        .args([
            "--data",
            "{\"action\":\"list\"}",
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}",
        ]);
    if let Some(path) = auth {
        command.arg("--config").arg(path);
    }
    let output = command
        .arg(format!("{}/shapes", server.trim_end_matches('/')))
        .output()
        .context("cannot run authenticated Quipu credential read")?;
    if !output.status.success() {
        bail!("Quipu credential acceptance unproven: authenticated read transport failed; check server/connectivity; run `tambo doctor`");
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auth_status_never_confuses_public_health_or_refusal_with_acceptance() {
        assert!(classify(200).is_ok());
        assert!(classify(204).is_ok());
        for code in [0, 301, 400, 401, 403, 500] {
            assert!(classify(code).is_err());
        }
        assert!(classify(401).unwrap_err().to_string().contains("rejected"));
    }
    #[test]
    #[cfg(unix)]
    fn failed_swap_restores_the_rollback_copy() {
        let dir = tempfile::tempdir().unwrap();
        let previous = dir.path().join("token.previous");
        // A directory cannot be replaced by a file, so the last rename fails.
        let path = dir.path().join("token");
        fs::create_dir(&path).unwrap();
        assert!(swap(&path, &previous, "new", "old", None).is_err());
        assert!(!previous.exists());
        fs::write(&previous, "new").unwrap();
        let error = swap(&path, &previous, "new", "old", Some("new")).unwrap_err();
        assert!(error.to_string().contains("current one is unchanged"));
        assert_eq!(fs::read_to_string(&previous).unwrap(), "new");
        assert!(path.is_dir());
        // No staged secret is left behind.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
    #[test]
    #[cfg(unix)]
    fn canonical_file_requires_content_and_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        assert!(check_file(home.path()).is_err());
        let parent = home.path().join(".config/quipu");
        fs::create_dir_all(&parent).unwrap();
        let token = parent.join("token");
        fs::write(&token, "fixture-not-a-live-credential").unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&token, fs::Permissions::from_mode(0o400)).unwrap();
        assert!(check_file(home.path()).is_ok());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_file(home.path()).is_err());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(check_file(home.path()).is_err());
        fs::remove_file(&token).unwrap();
        fs::write(&token, "\n").unwrap();
        fs::set_permissions(&token, fs::Permissions::from_mode(0o400)).unwrap();
        assert!(check_file(home.path()).is_err());
    }
}
