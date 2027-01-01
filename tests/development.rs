//! Integration probes for Git operations used by the development journeys.
//! Run explicitly with a private TMPDIR. Only disposable local repositories are used.
use std::{
    fs,
    os::unix::{fs::symlink, fs::DirBuilderExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Fixture(PathBuf);

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new("/usr/bin/git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_AUTHOR_DATE", "2000-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2000-01-01T00:00:00Z")
        .env("TMPDIR", std::env::temp_dir())
        .args([
            "-c",
            "user.name=Builder",
            "-c",
            "user.email=builder@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

impl Fixture {
    fn new(label: &str) -> Self {
        let outer = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("aegis-{label}-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&outer).unwrap();
        let f = Self(outer);
        for dir in ["planning", "evidence", "scratch"] {
            fs::create_dir(f.0.join(dir)).unwrap();
        }
        fs::write(f.0.join("AGENTS.md"), "Synthetic project instructions").unwrap();
        git(&f.0, &["init", "--bare", "-b", "main", "remote.git"]);
        git(&f.0, &["init", "-b", "main", "Sample"]);
        let primary = f.repo();
        fs::write(primary.join(".git/info/exclude"), "/AGENTS.override.md\n").unwrap();
        f.wire(&primary);
        fs::write(primary.join("sample"), "seed").unwrap();
        git(&primary, &["add", "sample"]);
        git(&primary, &["commit", "-m", "Seed"]);
        git(
            &primary,
            &[
                "remote",
                "add",
                "origin",
                f.0.join("remote.git").to_str().unwrap(),
            ],
        );
        git(&primary, &["push", "origin", "main"]);
        f
    }
    fn repo(&self) -> PathBuf {
        self.0.join("Sample")
    }
    fn wire(&self, dir: &Path) {
        let marker = "AGENTS.override.md";
        symlink(self.0.join("AGENTS.md"), dir.join(marker)).unwrap();
        assert_eq!(git(dir, &["check-ignore", marker]), marker);
        assert_eq!(
            fs::canonicalize(dir.join(marker)).unwrap(),
            self.0.join("AGENTS.md")
        );
    }
    fn task(&self, milestone: &str, name: &str, branch: &str, base: &str) -> PathBuf {
        let dir = self
            .0
            .join("worktrees")
            .join(milestone)
            .join("Sample")
            .join(name);
        git(
            &self.repo(),
            &["worktree", "add", "-b", branch, dir.to_str().unwrap(), base],
        );
        self.wire(&dir);
        assert_eq!(git(&dir, &["branch", "--show-current"]), branch);
        assert_eq!(
            git(&dir, &["rev-parse", "HEAD"]),
            git(&self.repo(), &["rev-parse", base])
        );
        dir
    }
    fn remote(&self, branch: &str) -> String {
        git(
            &self.0.join("remote.git"),
            &["rev-parse", &format!("refs/heads/{branch}")],
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
#[ignore = "requires Git and local file transport"]
fn g09_g12_standalone_follow_up_updates_only_its_own_remote_head() {
    let f = Fixture::new("standalone");
    let primary = f.remote("main");
    let branch = "standalone/correct";
    let task = f.task("standalone", "correct", branch, "main");
    let mut previous = primary.clone();
    for revision in ["first", "second"] {
        fs::write(task.join("sample"), revision).unwrap();
        git(&task, &["add", "--all"]);
        assert_eq!(git(&task, &["diff", "--cached", "--name-only"]), "sample");
        assert_eq!(git(&task, &["show", ":sample"]), revision);
        git(&task, &["commit", "-m", revision]);
        let tested = git(&task, &["rev-parse", "HEAD"]);
        assert_ne!(previous, tested);
        git(&task, &["push", "origin", branch]);
        assert_eq!(f.remote(branch), tested);
        assert_eq!(f.remote("main"), primary);
        previous = tested;
    }
    assert_eq!(fs::read_to_string(f.repo().join("sample")).unwrap(), "seed");
    assert_eq!(
        git(&task, &["ls-tree", "-r", "--name-only", "HEAD"]),
        "sample"
    );
}

#[test]
#[ignore = "requires Git and local file transport"]
fn g10_g13_g15_milestone_shares_a_plan_and_preserves_unfinished_work() {
    let f = Fixture::new("milestone");
    let primary = f.remote("main");
    let milestone = "worktree-m1";
    let lead = f.task("m1", "milestone", milestone, "main");
    let branch = "sub/worktree-m1/alpha";
    let first = f.task("m1", "alpha", branch, milestone);
    let second = f.task("m1", "beta", "sub/worktree-m1/beta", milestone);
    let plan = f.0.join("planning/progress.md");
    fs::write(&plan, "Alpha ready").unwrap();
    fs::write(first.join("sample"), "alpha").unwrap();
    fs::write(second.join("unfinished"), "beta").unwrap();
    assert_eq!(fs::read_to_string(second.join("sample")).unwrap(), "seed");
    assert_eq!(
        fs::read_to_string(second.join("../../../../planning/progress.md")).unwrap(),
        "Alpha ready"
    );
    git(&first, &["commit", "-am", "Alpha"]);
    let reviewed = git(&first, &["rev-parse", "HEAD"]);
    git(&first, &["push", "origin", branch]);
    assert_eq!(f.remote(branch), reviewed);
    let merged = || {
        run(&lead, &["merge-base", "--is-ancestor", &reviewed, "HEAD"])
            .status
            .code()
    };
    assert_eq!(merged(), Some(1));
    git(&lead, &["merge", "--ff-only", &reviewed]);
    assert_eq!(merged(), Some(0));
    git(&lead, &["push", "origin", milestone]);
    assert_eq!(f.remote(milestone), reviewed);
    assert_eq!(f.remote("main"), primary);

    // A dirty checkout must be retained even when its base is already integrated.
    let remove = |task: &Path| run(&f.repo(), &["worktree", "remove", task.to_str().unwrap()]);
    assert!(!remove(&second).status.success());
    assert_eq!(
        fs::read_to_string(second.join("unfinished")).unwrap(),
        "beta"
    );
    assert_eq!(
        git(&first, &["status", "--porcelain", "--ignored"]),
        "!! AGENTS.override.md"
    );
    assert!(remove(&first).status.success());
    for _ in 0..2 {
        let registered = git(&f.repo(), &["worktree", "list", "--porcelain"]);
        assert!(!first.exists() && !registered.contains(first.to_str().unwrap()));
        assert!(registered.contains(second.to_str().unwrap()));
        assert_eq!(fs::read_to_string(&plan).unwrap(), "Alpha ready");
    }
}
