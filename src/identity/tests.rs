use super::*;
use serde_json::json;

const REPO: &str = "repos/Example/FieldNotes";
const PR: &str = "repos/Example/FieldNotes/pulls/7";

struct Host {
    replies: Value,
    reads: Vec<String>,
}

impl ReadApi for Host {
    fn get(&mut self, path: &str) -> Result<Value> {
        self.reads.push(path.into());
        self.replies.get(path).cloned().context("Unavailable")
    }
}

fn fixture() -> (Target, PullRequest, Host) {
    let target = Target {
        owner: Actor {
            login: "Example".into(),
            id: 11,
        },
        machine: Actor {
            login: "Builder".into(),
            id: 12,
        },
        name: "FieldNotes".into(),
        repository_id: 24,
    };
    let expected = PullRequest {
        number: 7,
        base: "main".into(),
        head: "sub/topic".into(),
        head_sha: "a".repeat(40),
    };
    let machine = json!({"login":"Builder","id":12,"type":"User"});
    let repo = json!({"full_name":"Example/FieldNotes","id":24,
        "owner":{"login":"Example","id":11,"type":"User"},
        "permissions":{"push":true,"admin":false,"maintain":false}});
    let replies = json!({"user":machine, (REPO):repo, (PR):{
        "number":7,"state":"open","user":machine,
        "base":{"ref":"main","repo":repo},
        "head":{"ref":"sub/topic","sha":"a".repeat(40),"repo":repo}
    }});
    (
        target,
        expected,
        Host {
            replies,
            reads: vec![],
        },
    )
}

#[test]
fn independent_reads_stop_on_fallback_or_missing_authentication() {
    let (target, pr, mut host) = fixture();
    target.verify_access(&mut host).unwrap();
    target.verify_pull_request(&mut host, &pr).unwrap();
    assert_eq!(host.reads, ["user", REPO, "user", REPO, PR]);
    host.replies["user"] = host.replies[REPO]["owner"].clone();
    for _ in 0..2 {
        host.reads.clear();
        assert!(target.verify_pull_request(&mut host, &pr).is_err());
        assert_eq!(host.reads, ["user"]);
        host.replies.as_object_mut().unwrap().remove("user");
    }
}

#[test]
fn reject_changed_or_incomplete_host_evidence() {
    let (target, pr, mut host) = fixture();
    for (path, pointer, replacement) in [
        ("user", "/id", json!(11)),
        ("user", "/login", json!("Example")),
        ("user", "/type", json!("Bot")),
        (REPO, "/id", json!(25)),
        (REPO, "/full_name", json!("Example/Other")),
        (REPO, "/owner/id", json!(12)),
        (REPO, "/owner/login", json!("Other")),
        (REPO, "/owner/type", json!("Organization")),
        (REPO, "/permissions/push", json!(false)),
        (REPO, "/permissions/maintain", json!(true)),
        (REPO, "/permissions/admin", json!(true)),
        (PR, "/user/id", json!(11)),
        (PR, "/user/login", json!("Example")),
        (PR, "/number", json!(8)),
        (PR, "/state", json!("closed")),
        (PR, "/base/ref", json!("other")),
        (PR, "/base/repo/id", json!(25)),
        (PR, "/head/ref", json!("other")),
        (PR, "/head/repo/full_name", json!("Fork/FieldNotes")),
        (PR, "/head/sha", json!("b".repeat(40))),
    ] {
        let original = host.replies[path].clone();
        for change in [replacement, Value::Null] {
            *host.replies[path].pointer_mut(pointer).unwrap() = change;
            assert!(
                target.verify_pull_request(&mut host, &pr).is_err(),
                "{path}{pointer}"
            );
        }
        host.replies[path] = original;
    }
    target.verify_pull_request(&mut host, &pr).unwrap();
}

#[test]
fn invalid_approvals_stop_before_any_api_read() {
    let (target, pr, mut host) = fixture();
    for change in [
        |t: &mut Target| t.machine.id = t.owner.id,
        |t: &mut Target| t.machine.login = "example".into(),
        |t: &mut Target| t.owner.login = "a/b".into(),
        |t: &mut Target| t.machine.login = "a--b".into(),
        |t: &mut Target| t.name = "../other".into(),
        |t: &mut Target| t.repository_id = 0,
        |t: &mut Target| t.owner.id = 0,
    ] {
        let mut invalid = target.clone();
        change(&mut invalid);
        assert!(invalid.verify_access(&mut host).is_err());
    }
    for invalid in [
        PullRequest {
            number: 0,
            ..pr.clone()
        },
        PullRequest {
            head: pr.base.clone(),
            ..pr.clone()
        },
        PullRequest {
            head_sha: "A".repeat(40),
            ..pr
        },
    ] {
        assert!(target.verify_pull_request(&mut host, &invalid).is_err());
    }
    assert!(host.reads.is_empty());
}
