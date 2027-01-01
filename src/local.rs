//! Test the local file transition in a private, synthetic Linux home.

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::{CString, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path},
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: usize = 1024 * 1024;
const CONFIG: &str = "config.toml";
const PREFERENCES: &[&str] = &[
    "model",
    "model_reasoning_effort",
    "model_reasoning_summary",
    "model_verbosity",
    "personality",
    "service_tier",
    "review_model",
];

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// Resolve each component from the open directory, including across a rename.
fn open_child(
    dir: &File,
    name: &OsStr,
    flags: libc::c_int,
    mode: libc::mode_t,
) -> io::Result<File> {
    let name = CString::new(name.as_bytes())?;
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            mode,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // openat returned a new owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn child_directory(dir: &File, name: &OsStr) -> io::Result<File> {
    open_child(dir, name, libc::O_RDONLY | libc::O_DIRECTORY, 0)
}

fn checked(status: libc::c_int) -> io::Result<()> {
    if status == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn directory(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
}

fn check_dir(dir: &File, private: bool) -> Result<()> {
    let m = dir.metadata()?;
    ensure!(
        m.uid() == unsafe { libc::getuid() }
            && m.mode() & 0o022 == 0
            && (!private || m.mode() & 0o7777 == 0o700),
        "Use owner-controlled directories without group or other writes and 0700 for .codex"
    );
    // O_PATH with O_NOFOLLOW also detects a dangling .git symlink.
    match open_child(dir, OsStr::new(".git"), libc::O_PATH, 0) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => anyhow::bail!("Keep the project outside every Git checkout"),
    }
}

fn open_project(home: &Path, project: &Path) -> Result<File> {
    let message =
        "Use a private outer project directory below the canonical home without traversal";
    ensure!(
        home.is_absolute() && fs::canonicalize(home)?.as_os_str() == home.as_os_str(),
        "{message}"
    );
    let relative = project.strip_prefix(home).context(message)?;
    ensure!(relative.components().next().is_some(), "{message}");
    let mut dir = directory(Path::new("/"))?;
    for component in home.components() {
        if let Component::Normal(name) = component {
            dir = child_directory(&dir, name)?;
        }
    }
    check_dir(&dir, false)?;
    for component in relative.components() {
        let Component::Normal(name) = component else {
            anyhow::bail!("{message}")
        };
        dir = child_directory(&dir, name)?;
        check_dir(&dir, false)?;
    }
    Ok(dir)
}

fn config_dir(root: &File) -> Result<Option<File>> {
    match child_directory(root, OsStr::new(".codex")) {
        Ok(file) => {
            check_dir(&file, true)?;
            Ok(Some(file))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn read(dir: &File, name: &str) -> Result<Option<Vec<u8>>> {
    let f = match open_child(dir, OsStr::new(name), libc::O_RDONLY | libc::O_NONBLOCK, 0) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let m = f.metadata()?;
    ensure!(
        m.is_file()
            && m.uid() == unsafe { libc::getuid() }
            && m.nlink() == 1
            && m.mode() & 0o7777 == 0o600,
        "Use an owner-only regular file .codex/{name} with mode 0600 and no links"
    );
    let mut bytes = Vec::new();
    f.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= LIMIT, "Keep .codex/{name} within 1 MiB");
    Ok(Some(bytes))
}

fn merge(data: &[u8], desired: &Value) -> Result<(Vec<u8>, Vec<String>)> {
    // Prepending settings would move an initial BOM into the document body.
    ensure!(
        !data.starts_with(b"\xef\xbb\xbf"),
        "Review invalid UTF-8 TOML in .codex/config.toml"
    );
    let existing: toml::Table = std::str::from_utf8(data)
        .ok()
        .and_then(|s| toml::from_str(s).ok())
        .context("Review invalid UTF-8 TOML in .codex/config.toml")?;
    for (key, value) in &existing {
        if let Some(expected) = desired.get(key) {
            ensure!(
                value.as_str() == expected.as_str(),
                "Review .codex/config.toml {key}={value:?}, expected {expected}"
            );
        } else {
            ensure!(
                PREFERENCES.contains(&key.as_str()) && value.is_str(),
                "Review unsupported .codex/config.toml setting {key:?} separately"
            );
        }
    }
    let mut result = Vec::new();
    let mut changes = Vec::new();
    for key in ["approval_policy", "sandbox_mode", "web_search"] {
        if !existing.contains_key(key) {
            writeln!(result, "{key} = {}", desired[key])?;
            changes.push(format!("Set {key} to '{}'", desired[key].as_str().unwrap()));
        }
    }
    result.extend_from_slice(data);
    ensure!(
        result.len() <= LIMIT,
        "Keep .codex/config.toml within 1 MiB"
    );
    Ok((result, changes))
}

struct Inspection {
    preview: Value,
    dir: Option<File>,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

fn inspect(root: &File, project: &Path, settings: &Value) -> Result<Inspection> {
    crate::config::seed::validate_settings(settings)?;
    let mut desired = settings.clone();
    desired["web_search"] = json!("disabled");
    let dir = config_dir(root)?;
    let mut changes = Vec::new();
    let before = match &dir {
        Some(d) => read(d, CONFIG)?,
        None => {
            changes.push("Create private .codex directory (0700)".to_owned());
            None
        }
    };
    let previous = before.as_deref().map(digest);
    let (after, missing) = merge(before.as_deref().unwrap_or_default(), &desired)?;
    let mut backup = None;
    if !missing.is_empty() {
        if let (Some(hash), Some(dir)) = (&previous, &dir) {
            let name = format!("{CONFIG}.aegis-{hash}.bak");
            match read(dir, &name)? {
                Some(bytes) => ensure!(
                    Some(&bytes) == before.as_ref(),
                    "Preserve and review the conflicting configuration backup"
                ),
                None => changes.push(format!("Back up .codex/{CONFIG} to .codex/{name} (0600)")),
            }
            backup = Some(name);
        }
    }
    changes.extend(missing);
    let preview = json!({"project":project.to_str().context("Project path must be UTF-8")?,
        "file":".codex/config.toml","settings":desired,"before_sha256":previous,
        "after_sha256":digest(&after),"backup":backup,"changes":changes,
        "scope":"Project file only. Client trust, overrides and runtime access remain unverified."});
    Ok(Inspection {
        preview,
        dir,
        before,
        after,
    })
}

/// The caller supplies the verified home. Planning reads only.
pub fn plan(home: &Path, project: &Path, settings: &Value) -> Result<Value> {
    Ok(inspect(&open_project(home, project)?, project, settings)?.preview)
}

fn same_file(first: &File, second: &File) -> Result<bool> {
    let a = first.metadata()?;
    let b = second.metadata()?;
    Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
}

fn publish(dir: &File, name: &str, bytes: &[u8], previous: Option<&[u8]>) -> Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let (temporary, mut file) = loop {
        let temp = format!(
            ".aegis-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        match open_child(
            dir,
            OsStr::new(&temp),
            libc::O_CREAT | libc::O_EXCL | libc::O_WRONLY,
            0o600,
        ) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let from = CString::new(temporary.as_str())?;
    let to = CString::new(name)?;
    let stage = (|| -> Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        ensure!(
            read(dir, &temporary)?.as_deref() == Some(bytes),
            "Staged project configuration changed"
        );
        let flags = if let Some(original) = previous {
            ensure!(
                read(dir, name)?.as_deref() == Some(original),
                "Project settings changed"
            );
            0
        } else {
            // Refuse a destination created between inspection and publication.
            libc::RENAME_NOREPLACE
        };
        checked(unsafe {
            libc::renameat2(
                dir.as_raw_fd(),
                from.as_ptr(),
                dir.as_raw_fd(),
                to.as_ptr(),
                flags,
            )
        })?;
        Ok(())
    })();
    if let Err(e) = stage {
        checked(unsafe { libc::unlinkat(dir.as_raw_fd(), from.as_ptr(), 0) })?;
        return Err(e);
    }
    dir.sync_all()?;
    Ok(())
}

/// Apply an exact preview under a nonblocking project lock and verify the result.
pub fn apply(home: &Path, project: &Path, settings: &Value, preview: &Value) -> Result<()> {
    let root = open_project(home, project)?;
    if unsafe { libc::flock(root.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    let cur = inspect(&root, project, settings)?;
    let stale = "Project settings changed. Review a fresh preview";
    if cur.preview["changes"] == json!([]) {
        ensure!(
            ["project", "settings", "after_sha256"]
                .iter()
                .all(|k| cur.preview[*k] == preview[*k]),
            "{stale}"
        );
        return Ok(());
    }
    ensure!(&cur.preview == preview, "{stale}");
    if cur.dir.is_none() {
        checked(unsafe { libc::mkdirat(root.as_raw_fd(), c".codex".as_ptr(), 0o700) })?;
        root.sync_all()?;
    }
    let dest = config_dir(&root)?.context("Project configuration moved")?;
    if let Some(original) = &cur.dir {
        ensure!(same_file(original, &dest)?, "Project configuration moved");
    }
    if let Some(backup) = cur.preview["backup"].as_str() {
        let original = cur
            .before
            .as_deref()
            .context("Missing original configuration")?;
        if read(&dest, backup)?.is_none() {
            publish(&dest, backup, original, None)?;
        }
        ensure!(
            read(&dest, backup)?.as_deref() == Some(original),
            "Review the configuration backup"
        );
    }
    publish(&dest, CONFIG, &cur.after, cur.before.as_deref())?;
    let verified = plan(home, project, settings)?;
    ensure!(
        verified["changes"] == json!([])
            && verified["before_sha256"] == cur.preview["after_sha256"],
        "Review .codex/config.toml. Configuration readback failed"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::DirBuilder,
        os::unix::fs::{symlink, DirBuilderExt, PermissionsExt},
        path::PathBuf,
    };

    struct Fixture {
        home: PathBuf,
        project: PathBuf,
        settings: Value,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let tmp = PathBuf::from(std::env::var_os("TMPDIR").expect("private test TMPDIR"));
            let home = tmp.join(format!(
                "aegis-local-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            DirBuilder::new().mode(0o700).create(&home).unwrap();
            let project = home.join("example");
            DirBuilder::new().mode(0o700).create(&project).unwrap();
            Self {
                home,
                project,
                settings: json!({"approval_policy":"on-request","sandbox_mode":"read-only"}),
            }
        }
        fn plan(&self) -> Result<Value> {
            plan(&self.home, &self.project, &self.settings)
        }
        fn apply(&self, p: &Value) -> Result<()> {
            apply(&self.home, &self.project, &self.settings, p)
        }
        fn dir(&self) -> PathBuf {
            self.project.join(".codex")
        }
        fn file(&self) -> PathBuf {
            self.dir().join(CONFIG)
        }
        fn existing(&self, data: &[u8]) {
            DirBuilder::new().mode(0o700).create(self.dir()).unwrap();
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(self.file())
                .unwrap()
                .write_all(data)
                .unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.home).unwrap();
        }
    }

    #[test]
    fn moved_directory_handle_binds_publication_to_its_original_directory() {
        let f = Fixture::new();
        f.existing(b"# original");
        let dest = directory(&f.dir()).unwrap();
        let moved = f.project.join("previous");
        fs::rename(f.dir(), &moved).unwrap();
        f.existing(b"# independent");
        publish(&dest, CONFIG, b"# reviewed", Some(b"# original")).unwrap();
        assert_eq!(fs::read(moved.join(CONFIG)).unwrap(), b"# reviewed");
        assert_eq!(fs::read(f.file()).unwrap(), b"# independent");
    }

    #[test]
    fn publication_refuses_racing_creator_and_concurrent_project_lock() {
        let f = Fixture::new();
        f.existing(b"# independent");
        let p = f.plan().unwrap();
        let dir = directory(&f.dir()).unwrap();
        assert!(publish(&dir, CONFIG, b"changed", None).is_err());
        assert!(publish(&dir, CONFIG, b"changed", Some(b"# stale")).is_err());
        let lock = open_project(&f.home, &f.project).unwrap();
        assert_eq!(
            unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        assert!(f.apply(&p).is_err());
        assert_eq!(fs::read(f.file()).unwrap(), b"# independent");
        assert_eq!(fs::read_dir(f.dir()).unwrap().count(), 1);
    }

    #[test]
    fn reviewed_choices_reach_disk_and_replay_preserves_inode() {
        for approval in ["on-request", "untrusted"] {
            let mut f = Fixture::new();
            f.settings["approval_policy"] = json!(approval);
            let p = f.plan().unwrap();
            assert!(!f.dir().exists());
            f.apply(&p).unwrap();
            let actual: toml::Table =
                toml::from_str(&fs::read_to_string(f.file()).unwrap()).unwrap();
            assert_eq!(actual["approval_policy"].as_str(), Some(approval));
            assert_eq!(actual["web_search"].as_str(), Some("disabled"));
            assert_eq!(actual["sandbox_mode"].as_str(), Some("read-only"));
            let m = fs::metadata(f.file()).unwrap();
            assert_eq!(m.mode() & 0o7777, 0o600);
            assert_eq!(fs::metadata(f.dir()).unwrap().mode() & 0o7777, 0o700);
            let fresh = f.plan().unwrap();
            assert_eq!(fresh["changes"], json!([]));
            f.apply(&p).unwrap();
            f.apply(&fresh).unwrap();
            assert_eq!(fs::metadata(f.file()).unwrap().ino(), m.ino());
        }
    }

    #[test]
    fn interrupted_backup_must_match_and_current_bytes_are_preserved() {
        let f = Fixture::new();
        let original = b"# private fixture\r\nmodel='test'\r\napproval_policy='on-request'";
        f.existing(original);
        let p = f.plan().unwrap();
        assert!(!p.to_string().contains("private fixture"));
        let backup = f.dir().join(p["backup"].as_str().unwrap());
        let mut staged = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&backup)
            .unwrap();
        staged.write_all(b"conflict").unwrap();
        assert!(f.plan().is_err());
        fs::write(&backup, original).unwrap();
        let resumed = f.plan().unwrap();
        f.apply(&resumed).unwrap();
        assert_eq!(fs::read(backup).unwrap(), original);
        assert!(fs::read(f.file()).unwrap().ends_with(original));
    }

    #[test]
    fn drift_or_different_approved_policy_rejects_apply() {
        let mut f = Fixture::new();
        f.existing(b"");
        let p = f.plan().unwrap();
        f.settings["approval_policy"] = json!("untrusted");
        assert!(f.apply(&p).is_err());
        f.settings["approval_policy"] = json!("on-request");
        fs::write(f.file(), b"# edited").unwrap();
        assert!(f.apply(&p).is_err());
        assert_eq!(fs::read(f.file()).unwrap(), b"# edited");
        assert_eq!(fs::read_dir(f.dir()).unwrap().count(), 1);
    }

    #[test]
    fn refuses_invalid_authority_links_shared_files_and_checkouts() {
        let f = Fixture::new();
        f.existing(b"");
        for data in [
            b"[profiles.x]".as_slice(),
            b"model=3",
            b"web_search='live'",
            b"not toml",
            b"\xef\xbb\xbfmodel='a'",
            b"\xff",
        ] {
            fs::write(f.file(), data).unwrap();
            assert!(f.plan().is_err());
        }
        fs::write(f.file(), b"").unwrap();
        fs::set_permissions(f.file(), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(f.plan().is_err());
        fs::set_permissions(f.file(), fs::Permissions::from_mode(0o600)).unwrap();
        let link = f.dir().join("another");
        fs::hard_link(f.file(), &link).unwrap();
        assert!(f.plan().is_err());
        fs::remove_file(&link).unwrap();
        for dir in [&f.home, &f.project, &f.dir()] {
            let marker = dir.join(".git");
            symlink("missing", &marker).unwrap();
            assert!(f.plan().is_err());
            fs::remove_file(marker).unwrap();
        }
        symlink(&f.project, f.home.join("linked")).unwrap();
        assert!(plan(&f.home, &f.home.join("linked"), &f.settings).is_err());
        assert!(plan(&f.home, &f.project.join(".."), &f.settings).is_err());
        assert!(plan(&f.home, &f.home, &f.settings).is_err());
        assert!(f.plan().is_ok());
    }
}
