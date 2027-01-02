//! Linux directory-relative operations. Never follow links or overwrite an archive.

use anyhow::{ensure, Context, Result};
use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) const LIMIT: usize = 1024 * 1024;
pub(super) struct Directory(File);

fn open_at(dir: &File, name: &CString, flags: i32) -> io::Result<File> {
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            0o600 as libc::mode_t,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // Successful openat returns a fresh owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

impl Directory {
    pub(super) fn open(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute()
                && path.file_name().is_some_and(|name| name == ".codex")
                && fs::canonicalize(path)?.as_os_str() == path.as_os_str(),
            "directory={path:?} must be an absolute canonical .codex directory"
        );
        let mut dir = File::open("/")?;
        for component in path.iter().skip(1) {
            dir = open_at(
                &dir,
                &CString::new(component.as_bytes())?,
                libc::O_RDONLY | libc::O_DIRECTORY,
            )?;
        }
        let meta = dir.metadata()?;
        ensure!(
            meta.uid() == unsafe { libc::getuid() } && meta.mode() & 0o7777 == 0o700,
            "Use an owner-controlled .codex directory with mode 0700"
        );
        let result = Self(dir);
        ensure!(
            result.read("AGENTS.override.md")?.is_none(),
            "Review AGENTS.override.md before managing global guidance"
        );
        Ok(result)
    }

    pub(super) fn identity(&self) -> Result<(u64, u64)> {
        let meta = self.0.metadata()?;
        Ok((meta.dev(), meta.ino()))
    }

    pub(super) fn lock(&self) -> Result<()> {
        self.0
            .try_lock()
            .context("Guidance directory busy. Retry after the other operation finishes")
    }

    pub(super) fn read(&self, name: &str) -> Result<Option<String>> {
        let file = match open_at(
            &self.0,
            &CString::new(name)?,
            libc::O_RDONLY | libc::O_NONBLOCK,
        ) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("Check .codex/{name} for links or access problems"))
            }
        };
        let meta = file.metadata()?;
        ensure!(
            meta.is_file()
                && meta.uid() == unsafe { libc::getuid() }
                && meta.nlink() == 1
                && meta.mode() & 0o7777 == 0o600,
            "Use an owner-only regular file .codex/{name} with mode 0600 and no links"
        );
        let mut text = String::new();
        file.take((LIMIT + 1) as u64)
            .read_to_string(&mut text)
            .with_context(|| format!("Check UTF-8 in .codex/{name}"))?;
        ensure!(
            text.len() <= LIMIT && !text.contains('\0'),
            "Use at most 1 MiB of text without NUL bytes in .codex/{name}"
        );
        Ok(Some(text))
    }

    pub(super) fn publish(
        &self,
        name: &str,
        next: Option<&str>,
        prior: Option<&str>,
    ) -> Result<()> {
        let fd = self.0.as_raw_fd();
        let to = CString::new(name)?;
        if let Some(text) = next {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            // A partial stage left by a crash is inert. Never reuse its bytes.
            let (stage, from, mut file) = loop {
                let stage = format!(
                    ".aegis-guidance-{}-{}",
                    std::process::id(),
                    SEQUENCE.fetch_add(1, Ordering::Relaxed)
                );
                let from = CString::new(stage.as_str())?;
                match open_at(
                    &self.0,
                    &from,
                    libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
                ) {
                    Ok(file) => break (stage, from, file),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                }
            };
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            ensure!(
                self.read(&stage)?.as_deref() == next && self.read(name)?.as_deref() == prior,
                "Guidance changed while staging {name}. Preserve the files and review again"
            );
            let flags = if prior.is_some() {
                0
            } else {
                libc::RENAME_NOREPLACE
            };
            if unsafe { libc::renameat2(fd, from.as_ptr(), fd, to.as_ptr(), flags) } != 0 {
                return Err(io::Error::last_os_error()).context("Could not publish guidance");
            }
        } else {
            // Only undo creation when the exact installed bytes are still present.
            ensure!(
                self.read(name)?.as_deref() == prior,
                "Guidance changed before removal"
            );
            if unsafe { libc::unlinkat(fd, to.as_ptr(), 0) } != 0 {
                return Err(io::Error::last_os_error())
                    .context("Could not reverse guidance creation");
            }
        }
        self.0.sync_all()?;
        Ok(())
    }
}
