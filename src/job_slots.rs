//! Explicit macOS job accounts from Shantytown's reviewed slot inventory.
//! No key/token enrollment, helper install, readiness toggle, or UID recycling.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u32,
    uid_min: u32,
    uid_max: u32,
    slots: BTreeMap<String, Reservation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reservation {
    uid: u32,
    sha256: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Account {
    pub principal: String,
    pub username: String,
    pub uid: u32,
    pub controller_uid: u32,
    pub home: String,
    pub manifest_sha256: String,
    pub launch_fields_complete: bool,
}
#[derive(Debug, Serialize)]
pub struct Plan {
    pub uid_min: u32,
    pub uid_max: u32,
    pub accounts: Vec<Account>,
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn principal(value: &str) -> bool {
    value
        .strip_prefix("eph-")
        .and_then(|v| v.rsplit_once('-'))
        .is_some_and(|(kind, suffix)| {
            ["review", "merge", "triage", "task"].contains(&kind) && hex(suffix, 6)
        })
}
fn bounded(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > maximum {
        bail!("slot input is not a bounded regular file");
    }
    let raw = fs::read(path)?;
    if raw.len() as u64 > maximum {
        bail!("slot input grew beyond its bound");
    }
    Ok(raw)
}
fn native_id(value: &str) -> Result<u32> {
    let value: i64 = value.parse()?;
    if !(i32::MIN as i64..=u32::MAX as i64).contains(&value) {
        bail!("native UID/GID outside uid_t range");
    }
    // Directory Services spells nobody as -2; the kernel's uid_t is u32.
    Ok(value as u32)
}
fn not_admin(answer: &str, username: &str) -> bool {
    answer.trim() == format!("no {username} is NOT a member of admin")
}
fn absent(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// Read-only preparation, also usable off macOS. Manifest bytes must match the
/// exact reviewed catalog; only account metadata is emitted, never argv/env.
pub fn load(directory: &Path) -> Result<Plan> {
    let catalog: Catalog =
        serde_json::from_slice(&bounded(&directory.join("slots.json"), 1_048_576)?)?;
    if catalog.version != 1
        || catalog.uid_min < 10000
        || catalog.uid_max < catalog.uid_min
        || catalog.slots.is_empty()
        || catalog.slots.len() > 1024
    {
        bail!("explicit bounded UID slot plan required");
    }
    let actual: BTreeSet<String> = fs::read_dir(directory)?
        .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|n| n.starts_with("eph-") && n.ends_with(".json"))
        .map(|n| n.strip_suffix(".json").unwrap_or(&n).to_owned())
        .collect();
    if actual != catalog.slots.keys().cloned().collect() {
        bail!("manifest set differs from reviewed slots");
    }
    let mut uids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut controllers = BTreeSet::new();
    let mut accounts = Vec::new();
    for (name, slot) in catalog.slots {
        if !principal(&name)
            || !(catalog.uid_min..=catalog.uid_max).contains(&slot.uid)
            || !hex(&slot.sha256, 64)
            || !uids.insert(slot.uid)
        {
            bail!("invalid or reused slot UID/principal");
        }
        let raw = bounded(&directory.join(format!("{name}.json")), 65536)?;
        if format!("{:x}", Sha256::digest(&raw)) != slot.sha256 {
            bail!("manifest digest differs from reviewed slot");
        }
        let value: Value = serde_json::from_slice(&raw)?;
        let identity: BTreeSet<&str> = [
            "version",
            "principal",
            "uid",
            "gid",
            "controller_uid",
            "username",
            "home",
            "root",
        ]
        .into_iter()
        .collect();
        let launch: BTreeSet<&str> = identity
            .iter()
            .copied()
            .chain([
                "controller_root",
                "workspace",
                "settings",
                "harness",
                "request",
                "argv",
                "environment",
                "review",
            ])
            .collect();
        let fields: BTreeSet<&str> = value
            .as_object()
            .context("slot manifest must be an object")?
            .keys()
            .map(String::as_str)
            .collect();
        if fields != identity && fields != launch {
            bail!("slot manifest must be identity-only or contain all launch fields");
        }
        let launch_fields_complete = fields == launch;
        let username = value["username"]
            .as_str()
            .context("slot username missing")?;
        let home = format!("/var/lib/shantytown/agents/crew-{name}");
        let controller = value["controller_uid"]
            .as_u64()
            .context("controller UID missing")?;
        if value["version"] != 1
            || value["principal"] != name
            || value["uid"] != slot.uid
            || value["gid"] != slot.uid
            || value["home"] != home
            || value["root"] != format!("/var/lib/shantytown/job-stores/{name}")
            || controller < 10000
            || controller > u32::MAX as u64
            || controller == slot.uid as u64
            || !(username == "_stjobs"
                || username.strip_prefix("_stjobs_").is_some_and(|s| hex(s, 6)))
            || !names.insert(username.to_owned())
        {
            bail!("slot account identity is not isolated");
        }
        controllers.insert(controller as u32);
        accounts.push(Account {
            principal: name,
            username: username.to_owned(),
            uid: slot.uid,
            controller_uid: controller as u32,
            home,
            manifest_sha256: slot.sha256,
            launch_fields_complete,
        });
    }
    if controllers.iter().any(|uid| uids.contains(uid)) {
        bail!("job UID cannot be a controller");
    }
    Ok(Plan {
        uid_min: catalog.uid_min,
        uid_max: catalog.uid_max,
        accounts,
    })
}

/// Fixed native commands only. No shell, caller executable, or arbitrary user
/// property is accepted. Separate per-job primary group, disabled login, hidden.
pub fn commands(account: &Account) -> Vec<Vec<String>> {
    let group = format!("/Groups/{}", account.username);
    let user = format!("/Users/{}", account.username);
    let ds = |target: &str, property: &str, value: &str| {
        vec![
            "/usr/bin/dscl".into(),
            ".".into(),
            "-create".into(),
            target.into(),
            property.into(),
            value.into(),
        ]
    };
    vec![
        ds(&group, "PrimaryGroupID", &account.uid.to_string()),
        ds(&group, "Password", "*"),
        ds(&user, "UniqueID", &account.uid.to_string()),
        ds(&user, "PrimaryGroupID", &account.uid.to_string()),
        ds(&user, "NFSHomeDirectory", &account.home),
        ds(&user, "UserShell", "/usr/bin/false"),
        ds(&user, "Password", "*"),
        ds(&user, "AuthenticationAuthority", ";DisabledUser;"),
        ds(&user, "IsHidden", "1"),
    ]
}

#[cfg(unix)]
mod native {
    use super::*;
    use fs2::FileExt;
    use std::{
        fs::{File, OpenOptions},
        io::{Read, Seek},
        os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    const BASE: &str = "/Library/Application Support/Shantytown/jobs";
    const NOFOLLOW: i32 = 0x100; // Darwin SDK sys/fcntl.h O_NOFOLLOW

    fn protected(path: &Path) -> Result<()> {
        for entry in path.ancestors() {
            let meta = fs::symlink_metadata(entry)?;
            if meta.uid() != 0 || meta.mode() & 0o022 != 0 || (!meta.is_dir() && !meta.is_file()) {
                bail!("account plan path is not immutable root-owned input");
            }
        }
        Ok(())
    }
    fn run(args: &[String]) -> Result<(bool, String)> {
        run_with_caller(args, None)
    }
    fn run_with_caller(args: &[String], caller: Option<u32>) -> Result<(bool, String)> {
        run_with_budget(args, caller, Duration::from_secs(10))
    }
    fn run_with_budget(
        args: &[String],
        caller: Option<u32>,
        budget: Duration,
    ) -> Result<(bool, String)> {
        // Regular private capture files cannot wait for EOF from a descendant
        // retaining a pipe after the fixed native command has exited.
        let mut stdout = tempfile::tempfile()?;
        let stderr = tempfile::tempfile()?;
        let mut command = Command::new(&args[0]);
        command
            .args(&args[1..])
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("LC_ALL", "C");
        if let Some(uid) = caller {
            command.env("SUDO_UID", uid.to_string());
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout.try_clone()?))
            .stderr(Stdio::from(stderr.try_clone()?))
            .spawn()?;
        let start = Instant::now();
        let status = loop {
            let oversized =
                stdout.metadata()?.len() > 1_048_576 || stderr.metadata()?.len() > 1_048_576;
            if oversized || start.elapsed() > budget {
                let _ = child.kill();
                child.wait()?;
                bail!("native account command exceeded time/byte budget; preserve reservation");
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            thread::sleep(Duration::from_millis(20));
        };
        stdout.rewind()?;
        let mut bytes = Vec::new();
        stdout.take(1_048_577).read_to_end(&mut bytes)?;
        if bytes.len() > 1_048_576 || stderr.metadata()?.len() > 1_048_576 {
            bail!("native account answer exceeded byte budget");
        }
        Ok((status.success(), String::from_utf8(bytes)?))
    }
    pub(super) fn require_root() -> Result<()> {
        if !cfg!(any(target_os = "macos", target_os = "linux")) {
            bail!("unsupported native provisioning platform");
        }
        protected(&std::env::current_exe()?)?;
        protected(Path::new("/usr/bin/id"))?;
        let (known, uid) = run(&["/usr/bin/id".into(), "-u".into()])?;
        if !known || uid.trim() != "0" {
            bail!("provisioning requires separately admitted root execution");
        }
        Ok(())
    }
    fn protected_plan(directory: &Path) -> Result<Plan> {
        let expected = if cfg!(target_os = "macos") {
            BASE
        } else {
            "/etc/shantytown/jobs"
        };
        if directory != Path::new(expected) {
            bail!("fixed protected host inventory required");
        }
        protected(directory)?;
        protected(&directory.join("slots.json"))?;
        let plan = load(directory)?;
        for row in &plan.accounts {
            protected(&directory.join(format!("{}.json", row.principal)))?;
        }
        Ok(plan)
    }
    pub(super) fn metadata(directory: &Path) -> Result<bool> {
        require_root()?;
        let plan = protected_plan(directory)?;
        let helper = "/usr/local/libexec/st-job-launcher";
        protected(Path::new(helper))?;
        let mut changed = false;
        for row in plan
            .accounts
            .into_iter()
            .filter(|row| row.launch_fields_complete)
        {
            // Root provisioning prepares public files only. No actor is assumed
            // and no launch/probe/signing operation is available on this path.
            let (ok, answer) = run_with_caller(
                &[
                    helper.into(),
                    "prepare".into(),
                    row.principal,
                    row.manifest_sha256.clone(),
                ],
                Some(row.controller_uid),
            )?;
            let created = format!("PREPARED {} CREATED", row.manifest_sha256);
            let same = format!("PREPARED {} UNCHANGED", row.manifest_sha256);
            if !ok || (answer.trim() != created && answer.trim() != same) {
                bail!("job metadata preparation unproved; retain its state");
            }
            changed |= answer.trim() == created;
        }
        Ok(changed)
    }
    pub(super) fn policy(directory: &Path, replace_sha256: Option<&str>) -> Result<bool> {
        require_root()?;
        protected_plan(directory)?;
        let text = super::sudoers(directory)?;
        let parent = Path::new(if cfg!(target_os = "macos") {
            "/private/etc/sudoers.d"
        } else {
            "/etc/sudoers.d"
        });
        root_dir(parent)?;
        let target = parent.join("st-job-slots");
        if !absent(&target)? {
            protected(&target)?;
        }
        protected(Path::new("/usr/sbin/visudo"))?;
        install_policy(parent, text.as_bytes(), replace_sha256, |staged| {
            if !run(&[
                "/usr/sbin/visudo".into(),
                "-cf".into(),
                staged.to_str().context("policy path")?.into(),
            ])?
            .0
            {
                bail!("candidate job policy refused; retain staging");
            }
            Ok(())
        })
    }

    struct PolicyLock(File);

    impl Drop for PolicyLock {
        fn drop(&mut self) {
            // A concurrent fork may retain this open file description until exec.
            // Release ownership now rather than waiting for every copy to close.
            let _ = FileExt::unlock(&self.0);
        }
    }

    #[test]
    fn policy_lock_release_does_not_wait_for_inherited_descriptor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        FileExt::try_lock_exclusive(&file).unwrap();
        let inherited = file.try_clone().unwrap();
        let contender = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let owner = PolicyLock(file);
        assert!(FileExt::try_lock_exclusive(&contender).is_err());
        drop(owner);
        FileExt::try_lock_exclusive(&contender).unwrap();
        FileExt::unlock(&contender).unwrap();
        drop(inherited);
    }

    fn install_policy(
        parent: &Path,
        text: &[u8],
        replace_sha256: Option<&str>,
        validate: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<bool> {
        use std::io::Write;
        let flags = if cfg!(target_os = "macos") {
            0x100
        } else {
            0x20000
        };
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(flags)
            .open(parent.join(".st-job-slots.lock"))?;
        let meta = lock.metadata()?;
        if !meta.is_file()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
        {
            bail!("invalid policy replacement lock");
        }
        FileExt::try_lock_exclusive(&lock)?;
        let _lock = PolicyLock(lock);
        let target = parent.join("st-job-slots");
        let old = if absent(&target)? {
            None
        } else {
            Some(bounded(&target, 1_048_576)?)
        };
        if let Some(raw) = &old {
            if fs::symlink_metadata(&target)?.mode() & 0o777 != 0o440 {
                bail!("installed job policy mode differs");
            }
            if raw == text {
                return Ok(false);
            }
            let expected = replace_sha256
                .context("different job policy installed; explicit --replace-sha256 required")?;
            if !hex(expected, 64) || format!("{:x}", Sha256::digest(raw)) != expected {
                bail!("installed policy differs from the exact replacement pin");
            }
        } else if replace_sha256.is_some() {
            bail!("replacement requested but no predecessor policy exists");
        }
        let staged = parent.join(".st-job-slots.pending");
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(flags)
            .open(&staged)?;
        file.write_all(text)?;
        file.sync_all()?;
        validate(&staged)?;
        if let Some(raw) = &old {
            let digest = format!("{:x}", Sha256::digest(raw));
            let archive = parent.join(format!(".st-job-slots.previous.{digest}"));
            if absent(&archive)? {
                let mut saved = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .custom_flags(flags)
                    .open(&archive)?;
                saved.write_all(raw)?;
                saved.sync_all()?;
                File::open(parent)?.sync_all()?;
            } else if bounded(&archive, 1_048_576)? != *raw {
                bail!("policy archive differs; preserve it");
            }
            if bounded(&target, 1_048_576)? != *raw
                || fs::symlink_metadata(&target)?.mode() & 0o777 != 0o440
            {
                bail!("installed policy changed during validation; retain staging and archive");
            }
        } else if !absent(&target)? {
            bail!("another policy appeared; retain staging");
        }
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o440))?;
        file.sync_all()?;
        if old.is_some() {
            fs::rename(&staged, &target)?;
        } else {
            fs::hard_link(&staged, &target)?;
            fs::remove_file(&staged)?;
        }
        File::open(parent)?.sync_all()?;
        if bounded(&target, 1_048_576)? != text {
            bail!("policy readback differs; retain predecessor archive");
        }
        Ok(true)
    }

    #[test]
    fn policy_replacement_requires_exact_predecessor_and_keeps_rollback_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("st-job-slots");
        assert!(install_policy(dir.path(), b"old policy\n", None, |_| Ok(())).unwrap());
        assert!(!install_policy(dir.path(), b"old policy\n", None, |_| Ok(())).unwrap());
        assert!(install_policy(dir.path(), b"new policy\n", None, |_| Ok(())).is_err());
        assert!(
            install_policy(dir.path(), b"new policy\n", Some(&"0".repeat(64)), |_| Ok(
                ()
            ))
            .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"old policy\n");
        let digest = format!("{:x}", Sha256::digest(b"old policy\n"));
        assert!(install_policy(dir.path(), b"new policy\n", Some(&digest), |_| Ok(())).unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"new policy\n");
        assert_eq!(
            fs::read(dir.path().join(format!(".st-job-slots.previous.{digest}"))).unwrap(),
            b"old policy\n"
        );
        assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o440);
    }
    #[test]
    fn policy_validation_or_concurrent_change_never_overwrites_predecessor() {
        for concurrent in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("st-job-slots");
            install_policy(dir.path(), b"old", None, |_| Ok(())).unwrap();
            let digest = format!("{:x}", Sha256::digest(b"old"));
            assert!(install_policy(dir.path(), b"new", Some(&digest), |_| {
                if concurrent {
                    // Simulate a privileged competing writer even when this
                    // fixture runs as an unprivileged CI user.
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o600))?;
                    fs::write(&target, b"foreign")?;
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o440))?;
                    Ok(())
                } else {
                    bail!("fixture syntax refusal")
                }
            })
            .is_err());
            assert_eq!(
                fs::read(&target).unwrap(),
                if concurrent {
                    b"foreign".as_slice()
                } else {
                    b"old".as_slice()
                }
            );
            assert!(dir.path().join(".st-job-slots.pending").is_file());
        }
    }

    #[test]
    fn delegated_setup_uses_its_own_finite_process_budget() {
        let started = Instant::now();
        let answer = run_with_budget(
            &["/bin/sleep".into(), "2".into()],
            None,
            Duration::from_millis(20),
        );
        assert!(answer.is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn inherited_output_descriptor_does_not_block_native_readback() {
        let started = Instant::now();
        let answer = run(&[
            "/bin/sh".into(),
            "-c".into(),
            "sleep 3 & printf fixture".into(),
        ]);
        let elapsed = started.elapsed();
        // Let this fixture's own descendant finish even if an assertion fails.
        thread::sleep(Duration::from_secs(3));
        assert_eq!(answer.unwrap(), (true, "fixture".into()));
        assert!(
            elapsed < Duration::from_secs(1),
            "readback waited {elapsed:?}"
        );
    }
    fn inventory(kind: &str, property: &str) -> Result<BTreeMap<String, u32>> {
        let (ok, text) = run(&[
            "/usr/bin/dscl".into(),
            ".".into(),
            "-list".into(),
            kind.into(),
            property.into(),
        ])?;
        if !ok || text.trim().is_empty() {
            bail!("native account inventory unknown");
        }
        let mut values = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() != 2
                || values
                    .insert(fields[0].into(), native_id(fields[1])?)
                    .is_some()
            {
                bail!("native account inventory malformed");
            }
        }
        Ok(values)
    }
    fn check(account: &Account) -> Result<()> {
        let (ok, text) = run(&[
            "/usr/bin/dscl".into(),
            ".".into(),
            "-read".into(),
            format!("/Users/{}", account.username),
            "UniqueID".into(),
            "PrimaryGroupID".into(),
            "NFSHomeDirectory".into(),
            "UserShell".into(),
            "IsHidden".into(),
            "AuthenticationAuthority".into(),
        ])?;
        if !ok {
            bail!("job account readback unknown");
        }
        let fields = native_properties(&text)?;
        for (key, expected) in [
            ("UniqueID", account.uid.to_string()),
            ("PrimaryGroupID", account.uid.to_string()),
            ("NFSHomeDirectory", account.home.clone()),
            ("UserShell", "/usr/bin/false".into()),
            ("IsHidden", "1".into()),
            ("AuthenticationAuthority", ";DisabledUser;".into()),
        ] {
            if fields.get(key) != Some(&expected.as_str()) {
                bail!("job account is only partially provisioned");
            }
        }
        let (member, answer) = run(&[
            "/usr/sbin/dseditgroup".into(),
            "-o".into(),
            "checkmember".into(),
            "-m".into(),
            account.username.clone(),
            "admin".into(),
        ])?;
        if member || !not_admin(&answer, &account.username) {
            bail!("job account administrative membership is not disproved");
        }
        let home = fs::symlink_metadata(&account.home)?;
        if !home.is_dir() || home.uid() != account.uid || home.mode() & 0o077 != 0 {
            bail!("job home is not private to its UID");
        }
        Ok(())
    }
    fn root_dir(path: &Path) -> Result<()> {
        if absent(path)? {
            let mut builder = fs::DirBuilder::new();
            builder.mode(0o755).create(path)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        }
        if !fs::symlink_metadata(path)?.is_dir() {
            bail!("root account path is not a directory");
        }
        protected(path)
    }
    fn save(path: &Path, account: &Account, state: &str, exclusive: bool) -> Result<()> {
        use std::io::Write;
        let raw = serde_json::to_vec(
            &serde_json::json!({"principal":account.principal,"uid":account.uid,"sha256":account.manifest_sha256,"state":state}),
        )?;
        if exclusive {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(NOFOLLOW)
                .open(path)?;
            file.write_all(&raw)?;
            file.sync_all()?;
        } else {
            protected(path)?;
            let mut file = tempfile::NamedTempFile::new_in(
                path.parent().context("reservation parent missing")?,
            )?;
            file.write_all(&raw)?;
            file.as_file().sync_all()?;
            file.persist(path)?;
        }
        File::open(path.parent().context("reservation parent missing")?)?.sync_all()?;
        Ok(())
    }

    pub(super) fn resume_accounts(directory: &Path) -> Result<Plan> {
        require_root()?;
        let plan = protected_plan(directory)?;
        let digest = format!(
            "{:x}",
            Sha256::digest(bounded(&directory.join("slots.json"), 1_048_576)?)
        );
        let helper = "/usr/local/libexec/st-job-launcher";
        protected(Path::new(helper))?;
        // New single-repo setup belongs to Shantytown. Tambo passes only the
        // exact protected catalog pin to its installed root-only operation.
        let (ok, answer) = run_with_budget(
            &[
                helper.into(),
                "resume-accounts".into(),
                "inventory".into(),
                digest.clone(),
            ],
            None,
            Duration::from_secs(30 * 60),
        )?;
        if !ok || answer.trim() != format!("ACCOUNTS READY {digest}") {
            bail!("Shantytown account setup did not verify the exact inventory; retain its state");
        }
        Ok(plan)
    }
    pub fn apply(directory: &Path) -> Result<Plan> {
        if !cfg!(target_os = "macos") {
            bail!("macOS account apply requires native Darwin; Linux uses its IaC role");
        }
        require_root()?;
        if directory != Path::new(BASE) {
            bail!("account apply requires the fixed protected host inventory");
        }
        protected(directory)?;
        protected(&directory.join("slots.json"))?;
        let mut lock = OpenOptions::new();
        lock.read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(NOFOLLOW);
        let lock = lock.open(directory.join(".account-lock"))?;
        if lock.metadata()?.uid() != 0 || lock.metadata()?.mode() & 0o077 != 0 {
            bail!("invalid account reservation lock");
        }
        FileExt::try_lock_exclusive(&lock)?;
        let plan = load(directory)?;
        for account in &plan.accounts {
            protected(&directory.join(format!("{}.json", account.principal)))?;
        }
        let receipts = directory.join("account-receipts");
        root_dir(&receipts)?;
        let users = inventory("/Users", "UniqueID")?;
        let groups = inventory("/Groups", "PrimaryGroupID")?;
        let mut fresh = Vec::new();
        for account in &plan.accounts {
            let receipt = receipts.join(format!("{}.json", account.uid));
            if !absent(&receipt)? {
                protected(&receipt)?;
                let value: Value = serde_json::from_slice(&bounded(&receipt, 4096)?)?;
                if value
                    != serde_json::json!({"principal":account.principal,"uid":account.uid,"sha256":account.manifest_sha256,"state":"complete"})
                {
                    bail!("retained UID reservation needs explicit recovery; never recycle it");
                }
                if users.get(&account.username) != Some(&account.uid)
                    || groups.get(&account.username) != Some(&account.uid)
                    || users.values().filter(|uid| **uid == account.uid).count() != 1
                    || groups.values().filter(|uid| **uid == account.uid).count() != 1
                {
                    bail!("retained job identity differs from native accounts");
                }
                check(account)?;
            } else {
                if users.contains_key(&account.username)
                    || groups.contains_key(&account.username)
                    || users.values().any(|uid| *uid == account.uid)
                    || groups.values().any(|uid| *uid == account.uid)
                    || !absent(Path::new(&account.home))?
                {
                    bail!("slot account/UID/home is already occupied; no adoption");
                }
                fresh.push(account);
            }
        }
        // Reserve every UID durably before the first account change. Any later
        // error retains all prepared reservations, including an unused account.
        for account in &fresh {
            save(
                &receipts.join(format!("{}.json", account.uid)),
                account,
                "prepared",
                true,
            )?;
        }
        for path in [
            "/private/var",
            "/private/var/lib",
            "/private/var/lib/shantytown",
            "/private/var/lib/shantytown/agents",
        ] {
            root_dir(Path::new(path))?;
        }
        for account in fresh {
            for command in commands(account) {
                if !run(&command)?.0 {
                    bail!("native account creation failed; retain reservation");
                }
            }
            let canonical = PathBuf::from(format!(
                "/private/var/lib/shantytown/agents/crew-{}",
                account.principal
            ));
            fs::DirBuilder::new().mode(0o700).create(&canonical)?;
            fs::set_permissions(&canonical, fs::Permissions::from_mode(0o700))?;
            if !run(&[
                "/usr/sbin/chown".into(),
                format!("{}:{}", account.uid, account.uid),
                canonical.to_string_lossy().into_owned(),
            ])?
            .0
            {
                bail!("job home ownership unproved");
            }
            let users = inventory("/Users", "UniqueID")?;
            let groups = inventory("/Groups", "PrimaryGroupID")?;
            if users.get(&account.username) != Some(&account.uid)
                || groups.get(&account.username) != Some(&account.uid)
                || users.values().filter(|uid| **uid == account.uid).count() != 1
                || groups.values().filter(|uid| **uid == account.uid).count() != 1
            {
                bail!("job UID/GID uniqueness unproved");
            }
            check(account)?;
            save(
                &receipts.join(format!("{}.json", account.uid)),
                account,
                "complete",
                false,
            )?;
        }
        Ok(plan)
    }
}
#[cfg(unix)]
pub use native::apply;

pub(crate) fn require_root() -> Result<()> {
    native::require_root()
}

/// Reviewable exact-argument policy; no wildcard, shell, interpreter or installer grant.
pub fn sudoers(directory: &Path) -> Result<String> {
    let plan = load(directory)?;
    let mut lines = vec![
        "# Explicit protected job slots; never a general impersonation grant.".to_string(),
        "Defaults!/usr/local/libexec/st-job-launcher use_pty".to_string(),
    ];
    for row in plan
        .accounts
        .into_iter()
        .filter(|row| row.launch_fields_complete)
    {
        for (uid, operations) in [
            (
                row.controller_uid,
                &["prepare", "check", "launch", "stop", "poll"][..],
            ),
            (row.uid, &["submit"][..]),
        ] {
            let commands = operations
                .iter()
                .map(|operation| {
                    format!(
                        "/usr/local/libexec/st-job-launcher {operation} {} {}",
                        row.principal, row.manifest_sha256
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("#{uid} ALL=(root) NOPASSWD: NOSETENV: {commands}"));
        }
    }
    Ok(lines.join("\n") + "\n")
}
pub fn apply_policy(directory: &Path) -> Result<bool> {
    native::policy(directory, None)
}
pub fn replace_policy(directory: &Path, expected_sha256: &str) -> Result<bool> {
    native::policy(directory, Some(expected_sha256))
}
pub fn resume_accounts(directory: &Path) -> Result<Plan> {
    native::resume_accounts(directory)
}
pub fn prepare_metadata(directory: &Path) -> Result<bool> {
    native::metadata(directory)
}

#[cfg(any(unix, test))]
fn native_properties(text: &str) -> Result<BTreeMap<&str, &str>> {
    let mut fields = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line
            .strip_prefix("dsAttrTypeNative:")
            .unwrap_or(line)
            .split_once(':')
            .context("job account readback malformed")?;
        if fields.insert(key.trim(), value.trim()).is_some() {
            bail!("job account has multiple property values");
        }
    }
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_property_prefix_and_duplicate_controls() {
        let fields = native_properties("UniqueID: 51001\ndsAttrTypeNative:IsHidden: 1\nAuthenticationAuthority: ;DisabledUser;\n").unwrap();
        assert_eq!(fields.get("IsHidden"), Some(&"1"));
        assert_eq!(fields.get("UniqueID"), Some(&"51001"));
        for duplicate in [
            "IsHidden: 1\ndsAttrTypeNative:IsHidden: 1",
            "dsAttrTypeNative:IsHidden: 1\ndsAttrTypeNative:IsHidden: 0",
        ] {
            assert!(native_properties(duplicate).is_err());
        }
        let fields = native_properties("other:IsHidden: 1").unwrap();
        assert!(!fields.contains_key("IsHidden"));
        assert!(native_properties("malformed").is_err());
    }

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let name = "eph-task-123abc";
        let raw = serde_json::to_vec(&serde_json::json!({"version":1,"principal":name,"uid":51001,"gid":51001,
            "controller_uid":51000,"username":"_stjobs_123abc","home":format!("/var/lib/shantytown/agents/crew-{name}"),
            "root":format!("/var/lib/shantytown/job-stores/{name}")})).unwrap();
        fs::write(root.path().join(format!("{name}.json")), &raw).unwrap();
        fs::write(
            root.path().join("slots.json"),
            serde_json::to_vec(
                &serde_json::json!({"version":1,"uid_min":51001,"uid_max":51016,
            "slots":{name:{"uid":51001,"sha256":format!("{:x}",Sha256::digest(&raw))}}}),
            )
            .unwrap(),
        )
        .unwrap();
        root
    }
    #[test]
    fn exact_plan_generates_only_disabled_hidden_own_account_commands() {
        let root = fixture();
        let plan = load(root.path()).unwrap();
        assert_eq!(plan.accounts.len(), 1);
        let cmds = commands(&plan.accounts[0]);
        assert!(cmds
            .iter()
            .all(|c| c[0] == "/usr/bin/dscl" && c[1] == "." && c[2] == "-create"));
        assert!(cmds.iter().any(|c| c[4] == "IsHidden" && c[5] == "1"));
        assert!(cmds
            .iter()
            .any(|c| c[4] == "UserShell" && c[5] == "/usr/bin/false"));
        assert!(cmds
            .iter()
            .all(|c| !c.iter().any(|v| v == "admin" || v == "sudo")));
    }
    #[test]
    fn changed_missing_or_extra_manifest_refuses_before_any_native_command() {
        for fault in ["changed", "missing", "extra"] {
            let root = fixture();
            let path = root.path().join("eph-task-123abc.json");
            match fault {
                "changed" => fs::write(path, "{}").unwrap(),
                "missing" => fs::remove_file(path).unwrap(),
                _ => fs::write(root.path().join("eph-task-ffffff.json"), "{}").unwrap(),
            }
            assert!(load(root.path()).is_err());
        }
    }
    #[test]
    fn low_unbounded_or_empty_uid_plan_refuses() {
        for (lo, hi, empty) in [
            (9999, 51016, false),
            (51001, 50000, false),
            (51001, 51016, true),
        ] {
            let root = fixture();
            let path = root.path().join("slots.json");
            let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            value["uid_min"] = lo.into();
            value["uid_max"] = hi.into();
            if empty {
                value["slots"] = serde_json::json!({});
            }
            fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(load(root.path()).is_err());
        }
    }
    #[test]
    fn negative_directory_ids_do_not_hide_reserved_kernel_uid_collisions() {
        assert_eq!(native_id("-2").unwrap(), 4294967294);
        assert_eq!(native_id("51001").unwrap(), 51001);
        assert!(native_id("4294967296").is_err());
    }
    #[test]
    fn shared_login_controller_refuses_with_a_matching_manifest_hash() {
        let root = fixture();
        let path = root.path().join("eph-task-123abc.json");
        let mut row: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        row["controller_uid"] = 501.into();
        let raw = serde_json::to_vec(&row).unwrap();
        fs::write(&path, &raw).unwrap();
        let catalog = root.path().join("slots.json");
        let mut plan: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        plan["slots"]["eph-task-123abc"]["sha256"] = format!("{:x}", Sha256::digest(raw)).into();
        fs::write(catalog, serde_json::to_vec(&plan).unwrap()).unwrap();
        assert!(load(root.path())
            .unwrap_err()
            .to_string()
            .contains("not isolated"));
    }
    #[test]
    fn permission_fragment_has_exact_roles_and_passes_native_syntax_control() {
        let root = fixture();
        let path = root.path().join("eph-task-123abc.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for (key, extra) in serde_json::json!({"controller_root":"/controller", "workspace":"/var/lib/shantytown/agents/crew-eph-task-123abc/worktree", "settings":"/var/lib/shantytown/agents/crew-eph-task-123abc/settings", "harness":"codex", "request":{"job":"task","item":"example-1","repo":null,"pr":null,"checkout":null,"head":null,"request_id":null}, "argv":["/usr/bin/true"], "environment":{}, "review":null}).as_object().unwrap() {
            value[key] = extra.clone();
        }
        let raw = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &raw).unwrap();
        let catalog = root.path().join("slots.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        value["slots"]["eph-task-123abc"]["sha256"] = format!("{:x}", Sha256::digest(raw)).into();
        fs::write(catalog, serde_json::to_vec(&value).unwrap()).unwrap();
        let text = super::sudoers(root.path()).unwrap();
        assert!(text
            .lines()
            .any(|line| line == "Defaults!/usr/local/libexec/st-job-launcher use_pty"));
        let job = text
            .lines()
            .find(|line| line.starts_with("#51001 "))
            .unwrap();
        assert!(job.contains(" submit eph-task-123abc "));
        for operation in ["prepare", "check", "launch", "stop", "poll"] {
            assert!(!job.contains(&format!(" {operation} ")));
        }
        let controller = text
            .lines()
            .find(|line| line.starts_with("#51000 "))
            .unwrap();
        assert!(!controller.contains(" submit "));
        assert_eq!(
            job.split_once("NOSETENV: ").unwrap().1.split(',').count(),
            1
        );
        assert_eq!(
            controller
                .split_once("NOSETENV: ")
                .unwrap()
                .1
                .split(',')
                .count(),
            5
        );
        assert!(!text.contains('*') && !text.contains("/bin/sh") && !text.contains("SETENV: ALL"));
        let path = root.path().join("sudoers-fixture");
        fs::write(&path, &text).unwrap();
        let check = || {
            std::process::Command::new("/usr/sbin/visudo")
                .arg("-cf")
                .arg(&path)
                .output()
                .unwrap()
        };
        assert!(check().status.success(), "candidate fragment failed syntax");
        fs::write(&path, "root ALL=(root) NOPASSWD:\n").unwrap();
        assert!(
            !check().status.success(),
            "malformed policy was not refused"
        );
    }
    #[test]
    fn partially_filled_launch_manifest_refuses_even_with_current_digest() {
        let root = fixture();
        let path = root.path().join("eph-task-123abc.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["harness"] = "codex".into();
        let raw = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &raw).unwrap();
        let catalog = root.path().join("slots.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        value["slots"]["eph-task-123abc"]["sha256"] = format!("{:x}", Sha256::digest(raw)).into();
        fs::write(catalog, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(load(root.path()).is_err());
    }

    #[test]
    fn provision_only_inventory_grants_no_launch_permissions() {
        let root = fixture();
        assert!(!load(root.path()).unwrap().accounts[0].launch_fields_complete);
        let text = sudoers(root.path()).unwrap();
        assert!(!text.contains("NOPASSWD"));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn apply_off_macos_refuses_without_even_reading_input() {
        assert!(apply(Path::new("/does-not-exist"))
            .unwrap_err()
            .to_string()
            .contains("native Darwin"));
    }
}

#[cfg(test)]
mod membership_tests {
    #[test]
    fn ambiguous_nonmembership_errors_are_not_negative_proof() {
        assert!(super::not_admin(
            "no _stjobs_123abc is NOT a member of admin\n",
            "_stjobs_123abc"
        ));
        assert!(!super::not_admin("no admin group found", "_stjobs_123abc"));
        assert!(!super::not_admin(
            "yes _stjobs_123abc is a member of admin",
            "_stjobs_123abc"
        ));
    }
}
