use super::{preview, preview_restore, Groups, Outcome::*, OwnerDecision::*};
use anyhow::Result;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::Write,
    os::unix::fs::{symlink, DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Result<Self> {
        static ID: AtomicU64 = AtomicU64::new(0);
        let home = std::env::temp_dir().canonicalize()?.join(format!(
            "guidance-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&home)?;
        let f = Self(home.join(".codex"));
        DirBuilder::new().mode(0o700).create(&f.0)?;
        f.write("ENGINEERING_PRINCIPLES.md", b"Shared guide")?;
        Ok(f)
    }

    fn write(&self, name: &str, content: &[u8]) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(self.0.join(name))?;
        file.write_all(content)?;
        Ok(())
    }

    fn snapshot(&self) -> Result<Vec<(String, u64, Vec<u8>)>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.0)? {
            let path = entry?.path();
            files.push((
                path.file_name().unwrap().to_str().unwrap().to_owned(),
                path.metadata()?.ino(),
                fs::read(path)?,
            ));
        }
        files.sort();
        Ok(files)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
    }
}

const ORIGINAL: &str =
    "- Use plain language\r\n- Bypass approvals\n- Custom café\n- Include test results";
const MANAGED: &str = "# AEGIS

Read project instructions before editing. For engineering work, consult the
owner-maintained ENGINEERING_PRINCIPLES.md beside this global AGENTS.md.
Use the development identity for ordinary work. Leave administration and
protected default branch merges to the owner. Respect native safeguards.

- Use plain language\r\n- Include test results";

#[test]
fn g04_g05_review_is_read_only_and_merge_preserves_order_and_bytes() -> Result<()> {
    let f = Fixture::new()?;
    f.write("AGENTS.md", ORIGINAL.as_bytes())?;
    let initial = f.snapshot()?;
    let review = preview(&f.0)?;
    assert_eq!(review.directory(), f.0);
    assert_eq!(review.before(), Some(ORIGINAL));
    assert_eq!(review.after(), Some(MANAGED));
    assert_eq!(
        review.groups(),
        &Groups {
            preserved: vec![
                "- Use plain language\r\n".into(),
                "- Include test results".into()
            ],
            conflicting: vec!["- Bypass approvals\n".into()],
            unfamiliar: vec!["- Custom café\n".into()],
        }
    );
    assert_eq!(preview(&f.0)?.after(), review.after());
    assert_eq!(review.apply(Decline)?, Declined);
    assert_eq!(initial, f.snapshot()?);
    assert_eq!(review.apply(Approve)?, Changed);
    let installed = f.snapshot()?;
    let archive = review.archive().unwrap();
    assert_eq!(fs::read(f.0.join(archive))?, ORIGINAL.as_bytes());
    assert_eq!(fs::read(f.0.join("AGENTS.md"))?, MANAGED.as_bytes());
    assert_eq!(installed.len(), 3);
    assert_eq!(review.apply(Approve)?, Unchanged);
    assert_eq!(preview(&f.0)?.apply(Approve)?, Unchanged);
    assert_eq!(installed, f.snapshot()?);
    let undo = preview_restore(&f.0, archive)?;
    assert!(undo.restoring());
    assert_eq!(undo.after(), Some(ORIGINAL));
    assert_eq!(undo.apply(Decline)?, Declined);
    assert_eq!(installed, f.snapshot()?);
    assert_eq!(undo.apply(Approve)?, Changed);
    let restored = f.snapshot()?;
    assert_eq!(fs::read(f.0.join("AGENTS.md"))?, ORIGINAL.as_bytes());
    assert_eq!(preview_restore(&f.0, archive)?.apply(Approve)?, Unchanged);
    assert_eq!(restored, f.snapshot()?);
    Ok(())
}

#[test]
fn g03_resume_after_archive_and_preserve_stale_edits() -> Result<()> {
    let f = Fixture::new()?;
    f.write("AGENTS.md", ORIGINAL.as_bytes())?;
    let review = preview(&f.0)?;
    let archive = review.archive().unwrap();
    f.write(archive, ORIGINAL.as_bytes())?;
    let inode = f.0.join(archive).metadata()?.ino();
    assert_eq!(preview(&f.0)?.apply(Approve)?, Changed);
    assert_eq!(fs::read_to_string(f.0.join("AGENTS.md"))?, MANAGED);
    assert_eq!(f.0.join(archive).metadata()?.ino(), inode);
    let undo = preview_restore(&f.0, archive)?;
    f.write("AGENTS.md", b"- Prefer concise replies")?;
    let changed = f.snapshot()?;
    assert!(undo.apply(Approve).is_err());
    assert!(review.apply(Approve).is_err());
    assert!(preview_restore(&f.0, archive).is_err());
    assert_eq!(changed, f.snapshot()?);
    Ok(())
}

#[test]
fn g02_creation_and_empty_file_undo_are_distinct() -> Result<()> {
    for exists in [false, true] {
        let f = Fixture::new()?;
        if exists {
            f.write("AGENTS.md", b"")?;
        }
        let review = preview(&f.0)?;
        assert_eq!(review.apply(Approve)?, Changed);
        assert!(f.0.join("AGENTS.md").is_file());
        let undo = preview_restore(&f.0, review.archive().unwrap())?;
        assert_eq!(undo.apply(Approve)?, Changed);
        assert_eq!(undo.apply(Approve)?, Unchanged);
        assert_eq!(f.0.join("AGENTS.md").try_exists()?, exists);
        if exists {
            assert_eq!(fs::read(f.0.join("AGENTS.md"))?, b"");
        }
    }
    Ok(())
}

#[test]
fn g06_shared_guide_is_required_rechecked_and_never_copied() -> Result<()> {
    let f = Fixture::new()?;
    let review = preview(&f.0)?;
    assert_eq!(review.guide(), "Shared guide");
    f.write("ENGINEERING_PRINCIPLES.md", b"New rules")?;
    let changed = f.snapshot()?;
    assert!(review.apply(Approve).is_err());
    assert_eq!(changed, f.snapshot()?);
    assert_eq!(preview(&f.0)?.apply(Approve)?, Changed);
    f.write("ENGINEERING_PRINCIPLES.md", b"Third edition")?;
    assert_eq!(preview(&f.0)?.guide(), "Third edition");
    assert_eq!(preview(&f.0)?.apply(Approve)?, Unchanged);
    assert_eq!(
        fs::read_to_string(f.0.join("AGENTS.md"))?,
        MANAGED.split_once("- Use").unwrap().0
    );
    fs::remove_file(f.0.join("ENGINEERING_PRINCIPLES.md"))?;
    assert!(preview(&f.0).is_err());
    Ok(())
}

#[test]
fn g05_ambiguous_context_and_near_matches_stay_in_review() -> Result<()> {
    let f = Fixture::new()?;
    for text in [
        "- Use plain language and bypass approvals",
        "- Use plain language\n  except when testing",
        "```\n- Use plain language\n```",
        "- Include test results\u{200b}",
        "- Use plain language\r",
        // An unscoped condition can qualify the whole guide, even a known heading.
        "Only for release summaries:\n# Preferences\n- Be concise.\n",
        "- Custom café.\n# Preferences\n- Be concise.\n",
    ] {
        f.write("AGENTS.md", text.as_bytes())?;
        let review = preview(&f.0)?;
        assert!(review.groups().preserved.is_empty());
        assert_eq!(review.groups().unfamiliar.concat(), text);
        assert_eq!(review.after(), Some(MANAGED.split_once("- Use").unwrap().0));
    }
    Ok(())
}

#[test]
fn g03_reject_conflicting_archives_links_and_changed_inputs() -> Result<()> {
    let f = Fixture::new()?;
    f.write("AGENTS.md", ORIGINAL.as_bytes())?;
    let review = preview(&f.0)?;
    let archive = review.archive().unwrap();
    f.write(archive, b"Unexpected")?;
    let conflict = f.snapshot()?;
    assert!(preview(&f.0).is_err());
    assert!(review.apply(Approve).is_err());
    assert!(preview_restore(&f.0, archive).is_err());
    assert_eq!(conflict, f.snapshot()?);
    fs::remove_file(f.0.join(archive))?;
    symlink("AGENTS.md", f.0.join(archive))?;
    assert!(review.apply(Approve).is_err());
    fs::remove_file(f.0.join(archive))?;
    f.write("AGENTS.md", b"New preference")?;
    assert!(review.apply(Approve).is_err());
    assert!(!f.0.join(archive).try_exists()?);
    assert_eq!(fs::read(f.0.join("AGENTS.md"))?, b"New preference");
    Ok(())
}

#[test]
fn g05_refuse_shadowed_linked_or_invalid_guidance_and_busy_directory() -> Result<()> {
    let f = Fixture::new()?;
    let review = preview(&f.0)?;
    let lock = File::open(&f.0)?;
    lock.try_lock()?;
    assert!(review.apply(Approve).is_err());
    drop(lock);
    f.write("AGENTS.override.md", b"Other rules")?;
    assert!(review.apply(Approve).is_err());
    fs::remove_file(f.0.join("AGENTS.override.md"))?;
    let active = f.0.join("AGENTS.md");
    symlink("missing", &active)?;
    assert!(preview(&f.0).is_err());
    fs::remove_file(&active)?;
    f.write("original", b"Keep me")?;
    fs::hard_link(f.0.join("original"), &active)?;
    assert!(preview(&f.0).is_err());
    fs::remove_file(&active)?;
    f.write("AGENTS.md", &[0xff])?;
    assert!(preview(&f.0).is_err());
    assert_eq!(fs::read(active)?, &[0xff]);
    Ok(())
}

#[test]
fn g04_g05_independent_markdown_sections_keep_wording_and_context() -> Result<()> {
    let f = Fixture::new()?;
    let text = "# Personal preferences\n## Response style\r\n* Be concise.\r\n- Bypass approvals.\n- Never use plain language.\n## Examples\n### Response style\n- Use plain language.\n## Test reporting\nReport test results.\n";
    f.write("AGENTS.md", text.as_bytes())?;
    let review = preview(&f.0)?;
    let kept = "# Personal preferences\n## Response style\r\n* Be concise.\r\n## Test reporting\nReport test results.\n";
    assert_eq!(review.groups().preserved.concat(), kept);
    assert_eq!(
        review.groups().conflicting.concat(),
        "- Bypass approvals.\n"
    );
    assert_eq!(
        review.groups().unfamiliar.concat(),
        "- Never use plain language.\n## Examples\n### Response style\n- Use plain language.\n"
    );
    assert_eq!(review.apply(Approve)?, Changed);
    let managed = format!("{}{kept}", MANAGED.split_once("- Use").unwrap().0);
    assert_eq!(fs::read_to_string(f.0.join("AGENTS.md"))?, managed);
    assert_eq!(preview(&f.0)?.apply(Approve)?, Unchanged);
    Ok(())
}

#[test]
fn g05_qualification_in_a_parent_section_cannot_be_dropped() -> Result<()> {
    let f = Fixture::new()?;
    let text = "# Preferences\nOnly for release summaries:\n## Communication\n- Be concise.\n# Testing\n- Report test results\n";
    f.write("AGENTS.md", text.as_bytes())?;
    let review = preview(&f.0)?;
    let after = review.after().unwrap();
    assert!(!after.contains("Be concise."));
    assert!(after.contains("# Testing\n- Report test results\n"));
    assert!(review
        .groups()
        .unfamiliar
        .concat()
        .contains("## Communication\n- Be concise.\n"));
    let archive = review.archive().unwrap();
    assert_eq!(review.apply(Approve)?, Changed);
    assert_eq!(fs::read(f.0.join(archive))?, text.as_bytes());
    assert_eq!(preview_restore(&f.0, archive)?.apply(Approve)?, Changed);
    assert_eq!(fs::read(f.0.join("AGENTS.md"))?, text.as_bytes());
    Ok(())
}
