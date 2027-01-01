//! Preview and reverse changes to an explicitly selected private Codex directory.
//! The caller must authenticate the owner, present the complete review privately
//! and exclude external writers. The advisory lock serializes cooperating calls.

mod files;
#[cfg(test)]
mod tests;

use anyhow::{ensure, Context, Result};
use files::Directory;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const ACTIVE: &str = "AGENTS.md";
const GUIDE: &str = "ENGINEERING_PRINCIPLES.md";
const STANDARD: &str = "\
# AEGIS

Read project instructions before editing. For engineering work, consult the
owner-maintained ENGINEERING_PRINCIPLES.md beside this global AGENTS.md.
Use the development identity for ordinary work. Leave administration and
protected default branch merges to the owner. Respect native safeguards.

";

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Groups {
    pub preserved: Vec<String>,
    pub conflicting: Vec<String>,
    pub unfamiliar: Vec<String>,
}

mod merge;
use merge::merge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerDecision {
    Decline,
    Approve,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Declined,
    Unchanged,
    Changed,
}

/// The archive is the complete original, including quarantined instructions.
/// An absent original and an empty file use distinct archive names.
fn archive_name(original: Option<&str>) -> String {
    let kind = if original.is_some() { "file" } else { "absent" };
    format!(
        "AGENTS.md.aegis-{kind}-{:x}.bak",
        Sha256::digest(original.unwrap_or_default())
    )
}

pub struct Review {
    path: PathBuf,
    identity: (u64, u64),
    guide: String,
    before: Option<String>,
    after: Option<String>,
    archive: Option<String>,
    groups: Groups,
    restoring: bool,
}

impl Review {
    pub fn directory(&self) -> &Path {
        &self.path
    }
    pub fn guide(&self) -> &str {
        &self.guide
    }
    pub fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }
    pub fn after(&self) -> Option<&str> {
        self.after.as_deref()
    }
    pub fn archive(&self) -> Option<&str> {
        self.archive.as_deref()
    }
    /// Groups describe the forward merge. Restore reactivates the entire original.
    pub fn groups(&self) -> &Groups {
        &self.groups
    }
    pub fn restoring(&self) -> bool {
        self.restoring
    }

    fn check(&self, dir: &Directory) -> Result<Option<String>> {
        ensure!(
            dir.identity()? == self.identity && dir.read(GUIDE)?.as_ref() == Some(&self.guide),
            "Guidance directory or engineering guide changed. Preview again"
        );
        let current = dir.read(ACTIVE)?;
        ensure!(
            current == self.before || current == self.after,
            "AGENTS.md changed. Preserve the edits and preview again"
        );
        Ok(current)
    }

    /// Recheck the reviewed inputs even on a retry after a lost response.
    pub fn apply(&self, decision: OwnerDecision) -> Result<Outcome> {
        if decision == OwnerDecision::Decline {
            return Ok(Outcome::Declined);
        }
        let dir = Directory::open(&self.path)?;
        dir.lock()?;
        let current = self.check(&dir)?;
        if let Some(name) = self.archive() {
            let original = if self.restoring {
                self.after()
            } else {
                self.before()
            }
            .unwrap_or_default();
            if !self.restoring && current != self.after && dir.read(name)?.is_none() {
                dir.publish(name, Some(original), None)?;
            }
            ensure!(
                dir.read(name)?.as_deref() == Some(original),
                "Missing or changed guidance archive {name}. Review it before proceeding"
            );
        }
        if current == self.after {
            return Ok(Outcome::Unchanged);
        }
        self.check(&dir)?;
        dir.publish(ACTIVE, self.after(), self.before())?;
        ensure!(
            self.check(&Directory::open(&self.path)?)? == self.after,
            "Guidance verification failed. Inspect AGENTS.md and its archive"
        );
        Ok(Outcome::Changed)
    }
}

pub fn preview(directory: &Path) -> Result<Review> {
    inspect(directory, None)
}

/// Supply the archive basename returned by the forward review. Restore only
/// while AGENTS.md matches that merge or is already restored.
pub fn preview_restore(directory: &Path, archive: &str) -> Result<Review> {
    inspect(directory, Some(archive))
}

fn inspect(path: &Path, restore: Option<&str>) -> Result<Review> {
    let dir = Directory::open(path)?;
    let guide = dir
        .read(GUIDE)?
        .filter(|text| !text.trim().is_empty())
        .context("Provide a nonempty owner-maintained ENGINEERING_PRINCIPLES.md in .codex")?;
    let before = dir.read(ACTIVE)?;
    let original = match restore {
        None => before.clone(),
        Some(name) => {
            ensure!(
                name.starts_with("AGENTS.md.aegis-") && !name.contains('/'),
                "Use the original guidance archive basename"
            );
            let data = dir
                .read(name)?
                .context("Locate the original guidance archive")?;
            if name == archive_name(None) && data.is_empty() {
                None
            } else {
                ensure!(
                    name == archive_name(Some(&data)),
                    "Review mismatched guidance archive {name}"
                );
                Some(data)
            }
        }
    };
    let (merged, groups) = merge(original.as_deref().unwrap_or_default());
    ensure!(
        merged.len() <= files::LIMIT,
        "Keep merged AGENTS.md within 1 MiB"
    );
    let name = archive_name(original.as_deref());
    let (after, archive) = if restore.is_some() {
        ensure!(
            before == original || before.as_ref() == Some(&merged),
            "AGENTS.md differs from the archived merge. Preserve newer edits before recovery"
        );
        (original, Some(name))
    } else if original.as_ref() == Some(&merged) {
        (original, None)
    } else {
        if let Some(saved) = dir.read(&name)? {
            ensure!(
                saved == original.as_deref().unwrap_or_default(),
                "Preserve the conflicting guidance archive {name} for review"
            );
        }
        (Some(merged), Some(name))
    };
    Ok(Review {
        path: path.into(),
        identity: dir.identity()?,
        guide,
        before,
        after,
        archive,
        groups,
        restoring: restore.is_some(),
    })
}
