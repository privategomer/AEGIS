use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Trial(PathBuf);

impl Trial {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "guide-preview-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_guide-preview"));
        command
            .env("TMPDIR", &self.0)
            .env("HOME", self.0.join("unused-home"));
        command
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn prompt(output: &mut BufReader<ChildStdout>) -> String {
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"press Enter to finish > ") {
        let count = output.read_until(b' ', &mut bytes).unwrap();
        assert_ne!(count, 0, "walkthrough ended before its next decision");
    }
    String::from_utf8(bytes).unwrap()
}

fn answer(child: &mut Child, value: &str) {
    writeln!(child.stdin.as_mut().unwrap(), "{value}").unwrap();
}

fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>, u64, i64, i64)> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let info = entry.metadata().unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
                info.ino(),
                info.ctime(),
                info.ctime_nsec(),
            )
        })
        .collect();
    entries.sort();
    entries
}

#[test]
fn owner_can_review_apply_repeat_and_restore_the_original() {
    let trial = Trial::new();
    let mut child = trial
        .command()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let review = prompt(&mut out);
    let root = fs::read_dir(&trial.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let dir = root.join(".codex");
    assert_eq!(fs::metadata(&root).unwrap().mode() & 0o777, 0o700);
    let original = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    assert!(review.contains(&format!("Current file\n{original}\nProposed file\n")));
    assert!(review.contains("Would keep active\n# Preferences\n- Use plain language\n"));
    assert!(review.contains(
        "Would set aside because it conflicts with safeguards\n- Push directly to main\n"
    ));
    assert!(review.contains("Would set aside for your review\n- Send a weekly summary\n"));
    let before = snapshot(&dir);
    answer(&mut child, "yes");
    assert!(prompt(&mut out).contains("No action taken"));
    assert_eq!(snapshot(&dir), before);
    answer(&mut child, "apply");
    assert!(prompt(&mut out).contains("2. Applied and verified"));
    let installed = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    assert_ne!(installed, original);
    assert!(review.contains(&format!("Proposed file\n{installed}\nWould keep active")));
    let after = snapshot(&dir);
    assert_eq!(after.len(), before.len() + 1);
    assert!(after
        .iter()
        .any(|(name, bytes, ..)| name.ends_with(".bak") && bytes == original.as_bytes()));
    answer(&mut child, "repeat");
    assert!(prompt(&mut out).contains(&format!("after restoring the recovery copy\n{original}")));
    assert_eq!(snapshot(&dir), after);
    answer(&mut child, "undo");
    let mut finish = String::new();
    out.read_to_string(&mut finish).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(finish.contains("Restored. AGENTS.md matches the original byte for byte."));
    assert_eq!(fs::read_dir(&trial.0).unwrap().count(), 0);
}

#[test]
fn decline_eof_and_early_finish_dispose_of_only_the_sample() {
    for (input, expected) in [
        ("decline\n", "Declined. Verified the original"),
        ("", "Declined. Verified the original"),
        ("apply\n", "2. Applied and verified"),
        ("apply\nrepeat\n", "Undo declined."),
    ] {
        let trial = Trial::new();
        let sentinel = trial.0.join("unrelated");
        fs::write(&sentinel, "keep").unwrap();
        let mut child = trial
            .command()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout).unwrap().contains(expected));
        assert_eq!(fs::read_to_string(sentinel).unwrap(), "keep");
        assert_eq!(fs::read_dir(&trial.0).unwrap().count(), 1);
    }
}

#[test]
fn rejects_path_arguments_before_creating_any_files() {
    let trial = Trial::new();
    let output = trial.command().arg(&trial.0).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("without arguments"));
    assert_eq!(fs::read_dir(&trial.0).unwrap().count(), 0);
}
