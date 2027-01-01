//! Interactive System Setup preview using only disposable sample files.
use aegis_setup::guidance::{preview, preview_restore, Outcome, OwnerDecision, Review};
use anyhow::{ensure, Context, Result};
use std::{
    env, fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const ACTIVE: &str = "AGENTS.md";
const GUIDE: &str = "ENGINEERING_PRINCIPLES.md";
const ORIGINAL: &str =
    "# Preferences\n- Use plain language\n- Push directly to main\n- Send a weekly summary\n";
const PRINCIPLES: &str = "# Engineering principles\nReview changes before applying them.\n";

struct Demo(PathBuf);

impl Demo {
    fn create() -> Result<Self> {
        let parent = env::temp_dir()
            .canonicalize()
            .context("Open the temporary directory")?;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        for suffix in 0..1000 {
            let root = parent.join(format!(
                "aegis-guide-preview-{}-{suffix}",
                std::process::id()
            ));
            match builder.create(&root) {
                Ok(()) => return Ok(Self(root)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).context("Create a private demo directory"),
            }
        }
        anyhow::bail!("Could not reserve a fresh demo directory. Try again")
    }

    fn seed(&self) -> Result<PathBuf> {
        let dir = self.0.join(".codex");
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        for (name, contents) in [(ACTIVE, ORIGINAL), (GUIDE, PRINCIPLES)] {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(dir.join(name))?
                .write_all(contents.as_bytes())?;
        }
        Ok(dir)
    }
}

fn confirm(action: &str, description: &str) -> Result<bool> {
    loop {
        print!("\n{description}\nType '{action}' to continue, or press Enter to finish > ");
        io::stdout().flush()?;
        let mut reply = String::new();
        io::stdin().read_line(&mut reply)?;
        match reply.trim() {
            "" | "quit" | "decline" => return Ok(false),
            value if value == action => return Ok(true),
            _ => println!("That choice was not recognized. No action taken."),
        }
    }
}

fn show_text(title: &str, text: Option<&str>) {
    println!("\n{title}");
    print!("{}", text.unwrap_or("(file absent)\n"));
}

fn apply_choice(review: &Review, approved: bool, expected: Outcome) -> Result<()> {
    let decision = if approved {
        OwnerDecision::Approve
    } else {
        OwnerDecision::Decline
    };
    ensure!(
        review.apply(decision)?
            == if approved {
                expected
            } else {
                Outcome::Declined
            },
        "Unexpected guidance result. End this preview and start a fresh run"
    );
    Ok(())
}

fn check_bytes(path: &Path, expected: &[u8]) -> Result<()> {
    ensure!(
        fs::read(path)? == expected,
        "File verification failed for {}",
        path.display()
    );
    Ok(())
}

fn run(dir: &Path) -> Result<()> {
    println!("AEGIS System Setup | Early preview\nReview, apply, repeat and undo a sample guidance change.\nOnly temporary files are used. Your real settings stay untouched.\nPress Enter at any choice to end the preview and remove the sample.");
    println!("Sample folder is {}", dir.display());
    let active = dir.join(ACTIVE);
    let original = fs::read(&active)?;
    let review = preview(dir)?;
    println!("\n1. Review the proposed AGENTS.md");
    show_text("Current file", review.before());
    show_text("Proposed file", review.after());
    let groups = review.groups();
    for (label, items) in [
        ("Would keep active", &groups.preserved),
        (
            "Would set aside because it conflicts with safeguards",
            &groups.conflicting,
        ),
        ("Would set aside for your review", &groups.unfamiliar),
    ] {
        println!("\n{label}");
        for item in items {
            print!("{item}");
        }
    }
    show_text(
        "Referenced owner guide (kept as written)",
        Some(review.guide()),
    );
    let archive = review
        .archive()
        .context("Expected a recovery archive for this sample")?;
    println!("\nIf you apply, the full original will be saved as\n{archive}");
    let approved = confirm(
        "apply",
        "Apply this proposal to the sample and save the recovery copy?",
    )?;
    apply_choice(&review, approved, Outcome::Changed)?;
    if !approved {
        check_bytes(&active, &original)?;
        ensure!(
            !dir.join(archive).try_exists()?,
            "Unexpected recovery copy after decline"
        );
        println!("\nDeclined. Verified the original sample is still active.");
        return Ok(());
    }
    let proposed = review.after().context("Missing proposed text")?.as_bytes();
    check_bytes(&active, proposed)?;
    check_bytes(&dir.join(archive), &original)?;
    println!("\n2. Applied and verified\nAGENTS.md matches the proposal. The recovery copy matches the original.");
    if !confirm(
        "repeat",
        "Run the same setup again to check for further changes?",
    )? {
        return Ok(());
    }
    let repeated = preview(dir)?;
    apply_choice(&repeated, true, Outcome::Unchanged)?;
    check_bytes(&active, proposed)?;
    check_bytes(&dir.join(archive), &original)?;
    println!("\n3. Repeated setup\nAlready applied. No files needed writing.");
    let undo = preview_restore(dir, archive)?;
    show_text(
        "4. Undo preview | AGENTS.md after restoring the recovery copy",
        undo.after(),
    );
    let approved = confirm(
        "undo",
        "Restore the original sample, including the archived instructions?",
    )?;
    apply_choice(&undo, approved, Outcome::Changed)?;
    if approved {
        check_bytes(&active, &original)?;
        println!("\nRestored. AGENTS.md matches the original byte for byte.");
    } else {
        check_bytes(&active, proposed)?;
        println!("\nUndo declined. The reviewed proposal is still active in the sample.");
    }
    check_bytes(&dir.join(GUIDE), PRINCIPLES.as_bytes())
}

fn main() -> Result<()> {
    ensure!(
        env::args_os().len() == 1,
        "Run guide-preview without arguments to try the disposable example"
    );
    let demo = Demo::create()?;
    let result = demo.seed().and_then(|dir| run(&dir));
    fs::remove_dir_all(&demo.0).with_context(|| {
        format!(
            "Check the disposable folder {} after cleanup failed",
            demo.0.display()
        )
    })?;
    println!(
        "\nDisposable files removed. To give feedback, mention the step and what you expected."
    );
    result
}
