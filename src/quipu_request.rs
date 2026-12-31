//! Host-own Quipu credentials: the bearer is created here and stays here. Only
//! the registry entry (identifiers and a SHA-256 verifier) is ever emitted.
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::doctor::{Finding, Level};

/// The only audience Quipu accepts in its named-credential registry.
const AUDIENCE: &str = "quipu";
const CHECK: &str = "quipu credential identity";

/// Exactly one entry of the server's version 1 `credentials` array. The server
/// denies unknown fields, so nothing local may be added to this type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    pub credential_id: String,
    pub principal: String,
    pub audience: String,
    pub token_sha256: String,
}

/// Host-local, non-secret record that lets doctor recognize this credential.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    created_at: u64,
    registration: Registration,
}

pub(crate) struct Request {
    pub registration: Registration,
    pub token_file: PathBuf,
    /// False when an unfinished request was emitted again.
    pub created: bool,
}

fn config_dir(home: &Path) -> PathBuf {
    home.join(".config/quipu")
}

fn requests_dir(home: &Path) -> PathBuf {
    config_dir(home).join("requests")
}

fn token_path(home: &Path, id: &str) -> PathBuf {
    requests_dir(home).join(format!("{id}.token"))
}

pub(crate) fn digest(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.trim().as_bytes()))
}

/// The server's identifier alphabet, minus names that could hide or act as flags.
fn check_id(id: &str) -> Result<()> {
    if id.len() > 128
        || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        bail!("credential id must start with a letter or digit and hold at most 128 of [A-Za-z0-9._-]");
    }
    Ok(())
}

/// Stricter than the server: one malformed principal makes it reject a whole
/// registry. The value is not echoed, because a pasted secret could be in it.
fn check_principal(value: &str) -> Result<()> {
    let (scheme, rest) = value.split_once(':').unwrap_or_default();
    let authority = rest
        .strip_prefix("//")
        .map(|r| r.split(['/', '?', '#']).next().unwrap_or_default());
    let escapes_valid = value.split('%').skip(1).all(|part| {
        part.as_bytes()
            .get(..2)
            .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
    });
    if value.len() > 2048
        || !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
        || rest.is_empty()
        || authority.is_some_and(|a| a.is_empty() || a.contains('@'))
        || !value.bytes().all(|b| b.is_ascii_graphic())
        || value.contains(['<', '>', '"', '{', '}', '|', '^', '`', '\\', '[', ']'])
        || value.matches('#').count() > 1
        || !escapes_valid
    {
        bail!("--principal must be an absolute ASCII IRI of at most 2048 bytes without user information");
    }
    Ok(())
}

/// Create (or tighten) a directory only its owner can enter.
pub(crate) fn private_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
            .with_context(|| format!("create private directory {}", path.display()))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .with_context(|| format!("set mode 0700 on {}", path.display()))
    }
    #[cfg(not(unix))]
    bail!(
        "cannot prove private permissions for {} on this platform",
        path.display()
    )
}

/// A synced 0400 file beside its destination, ready for an atomic rename.
pub(crate) fn stage(parent: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let mut file = tempfile::NamedTempFile::new_in(parent).context("stage private file")?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o400))?;
    }
    file.as_file().sync_all()?;
    Ok(file)
}

fn new_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .context("read 32 random bytes from /dev/urandom")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn read_record(path: &Path) -> Result<Record> {
    let record: Record = serde_json::from_str(&fs::read_to_string(path)?)?;
    let id = &record.registration.credential_id;
    if path.file_name() != Some(format!("{id}.json").as_ref()) {
        bail!("record name does not match its credential id");
    }
    Ok(record)
}

/// Every record on this host, each with its path. A damaged one stays visible.
fn records(home: &Path) -> Result<Vec<(PathBuf, Result<Record>)>> {
    let entries = match fs::read_dir(requests_dir(home)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("read Quipu credential requests"),
    };
    let mut paths = entries
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    paths.retain(|path| path.extension().is_some_and(|ext| ext == "json"));
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|path| {
            let record = read_record(&path);
            (path, record)
        })
        .collect())
}

/// Create a pending bearer on this host, or return the unfinished request for
/// the same principal. The active credential is neither read nor changed.
pub(crate) fn request(home: &Path, principal: &str, id: Option<&str>) -> Result<Request> {
    check_principal(principal)?;
    if let Some(id) = id {
        check_id(id)?;
    }
    for (path, record) in records(home)? {
        let registration = record
            // Parser text can quote the file, so name only the path.
            .map_err(|_| anyhow::anyhow!("unreadable credential request {}", path.display()))?
            .registration;
        let token_file = token_path(home, &registration.credential_id);
        if registration.principal != principal
            || id.is_some_and(|id| id != registration.credential_id)
            || !token_file.exists()
        {
            continue;
        }
        let token = fs::read_to_string(&token_file)
            .with_context(|| format!("read pending credential {}", token_file.display()))?;
        if digest(&token) != registration.token_sha256 {
            bail!(
                "pending credential {} does not match its request record; remove both files and request again",
                token_file.display()
            );
        }
        return Ok(Request {
            registration,
            token_file,
            created: false,
        });
    }

    let token = new_token()?;
    let token_sha256 = digest(&token);
    let id = match id {
        Some(id) => id.to_owned(),
        None => {
            // Readable, unique per token, and built only from emitted values.
            let name: String = principal
                .rsplit(['/', '#', ':'])
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(64)
                .collect();
            let name = name.trim_matches(['-', '_']);
            let name = if name.is_empty() { "host" } else { name };
            format!("{name}-{}", &token_sha256[..12])
        }
    };
    let registration = Registration {
        credential_id: id,
        principal: principal.to_owned(),
        audience: AUDIENCE.to_owned(),
        token_sha256,
    };
    let record = Record {
        created_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        registration,
    };
    private_dir(&config_dir(home))?;
    let dir = requests_dir(home);
    private_dir(&dir)?;
    let id = &record.registration.credential_id;
    let record_path = dir.join(format!("{id}.json"));
    if record_path.exists() {
        bail!(
            "credential id {id} was already requested on this host; choose a new --credential-id"
        );
    }
    let token_file = token_path(home, id);
    let staged_record = stage(&dir, &serde_json::to_vec_pretty(&record)?)?;
    stage(&dir, token.as_bytes())?
        .persist_noclobber(&token_file)
        .map_err(|error| error.error)
        .with_context(|| format!("create pending credential {}", token_file.display()))?;
    if let Err(error) = staged_record.persist_noclobber(&record_path) {
        // Without a record nothing was emitted, so this bearer is of no use.
        let _ = fs::remove_file(&token_file);
        return Err(error.error).with_context(|| format!("create {}", record_path.display()));
    }
    Ok(Request {
        registration: record.registration,
        token_file,
        created: true,
    })
}

/// After installation the pending copy is redundant. Remove it only when the
/// issued file is one of ours and still holds the installed value.
pub(crate) fn discard_installed(home: &Path, source: &Path, installed: &str) -> Result<bool> {
    let (Ok(source), Ok(dir)) = (source.canonicalize(), requests_dir(home).canonicalize()) else {
        return Ok(false);
    };
    if source.parent() != Some(dir.as_path())
        || source.extension() != Some("token".as_ref())
        || fs::read_to_string(&source)?.trim() != installed
    {
        return Ok(false);
    }
    fs::remove_file(&source).context("credential installed, but its pending copy remains")?;
    Ok(true)
}

fn age(seconds: Option<u64>) -> String {
    match seconds {
        None => "age unknown".to_owned(),
        Some(s) if s < 3600 => format!("{}m old", s / 60),
        Some(s) if s < 86400 => format!("{}h old", s / 3600),
        Some(s) => format!("{}d old", s / 86400),
    }
}

fn since(epoch: u64) -> Option<u64> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    now.checked_sub(epoch)
}

fn file_age(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    since(modified.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// What this host knows about the selected credential. `file` is where it was
/// read from, or None for an environment value, which has no age.
pub(crate) fn findings(home: &Path, token: Option<&str>, file: Option<&Path>) -> Vec<Finding> {
    let mut findings = Vec::new();
    let active = token.map(digest);
    let mut named = None;
    let mut pending = Vec::new();
    match records(home) {
        Err(error) => findings.push(Finding::new(Level::Warn, CHECK, format!("{error:#}"))),
        Ok(records) => {
            for (path, record) in records {
                match record {
                    // Parser text can quote the file, so name only the path.
                    Err(_) => findings.push(Finding::new(
                        Level::Warn,
                        CHECK,
                        format!("unreadable request record {}", path.display()),
                    )),
                    Ok(record) if active.as_ref() == Some(&record.registration.token_sha256) => {
                        named = Some(record);
                    }
                    Ok(record) => pending.push(record),
                }
            }
        }
    }
    if let Some(record) = &named {
        let Registration {
            credential_id,
            principal,
            ..
        } = &record.registration;
        findings.push(Finding::new(
            Level::Ok,
            CHECK,
            format!(
                "NAMED credential {credential_id}, created on this host for {principal}; {}",
                age(since(record.created_at))
            ),
        ));
    } else if token.is_some() {
        let age = file.map_or_else(
            || "age unknown (environment value)".to_owned(),
            |path| format!("{} by file time", age(file_age(path))),
        );
        findings.push(Finding::new(
            Level::Ok,
            CHECK,
            format!("NOT created on this host: the shared bearer, or a credential an administrator issued (the server does not say which); {age}. For one that can be revoked alone, run `tambo request-quipu-credential --principal <IRI>`"),
        ));
    }
    for record in pending {
        let id = &record.registration.credential_id;
        let path = token_path(home, id);
        if !path.exists() {
            continue; // already provisioned once, and since replaced
        }
        let mode = if private(&path) {
            ""
        } else {
            "; UNSAFE permissions, expected file 0400 in directory 0700"
        };
        findings.push(Finding::new(
            Level::Warn,
            "quipu credential request",
            format!(
                "{id} is pending and not in use; {}{mode}. After the administrator registers it, run `tambo provision-quipu-token --from {} --server <URL>` (add --replace if a credential is installed)",
                age(since(record.created_at)),
                path.display()
            ),
        ));
    }
    let previous = previous_path(home);
    if previous.exists() {
        findings.push(Finding::new(
            Level::Warn,
            "quipu credential rollback",
            format!(
                "the replaced credential is still kept at {}; remove it once the new one is confirmed",
                previous.display()
            ),
        ));
    }
    findings
}

fn private(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| {
            fs::symlink_metadata(path)
                .ok()
                .map(|m| m.permissions().mode() & 0o777)
        };
        mode(path) == Some(0o400) && path.parent().and_then(mode) == Some(0o700)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Where an explicit replacement keeps the credential it replaced.
pub(crate) fn previous_path(home: &Path) -> PathBuf {
    config_dir(home).join("token.previous")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_and_id_are_at_least_as_strict_as_the_server() {
        for good in [
            "https://example.org/crew/deck",
            "https://example.org/ns#deck",
            "urn:crew:deck",
            "https://example.org/a%20b",
        ] {
            assert!(check_principal(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "deck",
            ":deck",
            "urn:",
            "1x:deck",
            "https:///deck",
            "https://user:SYNTHETIC@example.org/deck",
            "https://example.org/a b",
            "https://example.org/a\n",
            "https://example.org/<a>",
            "https://example.org/a#b#c",
            "https://example.org/%zz",
            "https://example.org/%2",
            "https://[bad/deck",
        ] {
            assert!(check_principal(bad).is_err(), "{bad}");
        }
        assert!(check_principal(&format!("urn:{}", "a".repeat(2048))).is_err());
        for good in ["deck-1", "a.b_c", &"a".repeat(128)] {
            assert!(check_id(good).is_ok(), "{good}");
        }
        for bad in ["", ".", "../x", "-x", ".x", "a/b", "a b", &"a".repeat(129)] {
            assert!(check_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn derived_ids_are_valid_and_tokens_are_random() {
        for principal in ["urn:crew:deck", "https://example.org/", "urn:x:%20--"] {
            let home = tempfile::tempdir().unwrap();
            let made = request(home.path(), principal, None).unwrap();
            check_id(&made.registration.credential_id).unwrap();
        }
        let token = new_token().unwrap();
        assert_eq!(token.len(), 64);
        assert_ne!(token, new_token().unwrap());
    }

    #[test]
    fn ages_are_plain_and_never_invented() {
        assert_eq!(age(None), "age unknown");
        assert_eq!(age(Some(59)), "0m old");
        assert_eq!(age(Some(7200)), "2h old");
        assert_eq!(age(Some(3 * 86400 + 5)), "3d old");
        assert_eq!(since(u64::MAX), None);
    }
}
