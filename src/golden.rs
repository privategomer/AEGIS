//! Exercise the real planner and apply path against a freshly seeded repository.
//! No tokens, current time or online services are used.
use crate::{engine, NotFound, ReadApi};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const NOW: i64 = 1_736_294_401; // One second after the synthetic run.
const RULES: &str = "rulesets";
const ACTIVE: &str = "rules/branches/main";

struct Seed {
    repo: String,
    policy: Value,
    request: Value,
    routes: BTreeMap<String, Value>,
    writes: Vec<Value>,
    journal: Vec<String>,
}

impl ReadApi for Seed {
    fn get(&mut self, path: &str) -> Result<Value> {
        if path == "users/Builder" {
            return Ok(self.routes["machine"].clone());
        }
        let route = path
            .strip_prefix(&format!("repos/{}/", self.repo))
            .or_else(|| (path == format!("repos/{}", self.repo)).then_some(""))
            .with_context(|| format!("Unexpected target {path}"))?;
        if route == "branches/main/protection" {
            return Err(NotFound.into());
        }
        self.routes
            .get(route)
            .cloned()
            .with_context(|| format!("Unexpected route {path}"))
    }
}

impl Seed {
    fn new(name: &str, id: u64) -> Self {
        let repo = format!("Example/{name}");
        let head = "b".repeat(64);
        let pin = format!("example/build@{}", "c".repeat(40));
        let project = json!({"id": id, "full_name": repo});
        let policy = json!({
            "version":2,"owner":{"login":"Example","id":11},"machine":{"login":"Builder","id":12},
            "project":format!("/work/{name}"),
            "codex":{"sandbox_mode":"read-only","approval_policy":"on-request"},
            "actions":[pin],"targets":{(name):{
                "profile":"existing","visibility":"public","id":id,"workflow":"ci.yml",
                "sha256":format!("{:x}",Sha256::digest(b"ci\n")),
                "checks":[{"context":"Tests","integration_id":801}],"rulesets":{}
            }}
        });
        let request = json!({"version":1,"repositories":[{"name":name,"profile":"existing","visibility":"public"}]});
        let mut routes = BTreeMap::new();
        let mut add = |route: &str, data: Value| {
            routes.insert(route.to_owned(), data);
        };
        add(
            "",
            json!({
                "id":id,"full_name":repo,"owner":{"login":"Example","type":"User","id":11},
                "permissions":{"admin":true},"visibility":"public","default_branch":"main",
                "fork":false,"archived":false,"disabled":false
            }),
        );
        add("branches/main", json!({"commit":{"sha":head}}));
        add("machine", json!({"id":12,"type":"User","login":"Builder"}));
        add(
            "collaborators",
            json!([{"id":11,"login":"Example","role_name":"admin","permissions":{"admin":true}}]),
        );
        for route in ["invitations", "keys", RULES, ACTIVE] {
            add(route, json!([]));
        }
        add(
            "actions/permissions",
            json!({"enabled":true,"allowed_actions":"selected","sha_pinning_required":true}),
        );
        add(
            "actions/permissions/workflow",
            json!({"default_workflow_permissions":"read","can_approve_pull_request_reviews":false}),
        );
        add(
            "actions/permissions/fork-pr-contributor-approval",
            json!({"approval_policy":"all_external_contributors"}),
        );
        add(
            "actions/permissions/selected-actions",
            json!({"github_owned_allowed":false,"verified_allowed":false,"patterns_allowed":[pin]}),
        );
        let file = ".github/workflows/ci.yml";
        add(
            &format!("contents/{file}?ref={head}"),
            json!({"type":"file","path":file,"encoding":"base64","content":"Y2kK"}),
        );
        add(
            &format!("actions/workflows/ci.yml/runs?head_sha={head}&per_page=100"),
            json!({
                "total_count":1,"workflow_runs":[{"id":51,"path":file,"event":"push","head_sha":head,
                "head_branch":"main","repository":project,"head_repository":project,
                "status":"completed","conclusion":"success","updated_at":"2025-01-08T00:00:00Z"}]
            }),
        );
        add(
            "actions/runs/51/jobs?per_page=100",
            json!({"total_count":1,"jobs":[{
                "name":"Tests","run_id":51,"head_sha":head,"status":"completed","conclusion":"success",
                "check_run_url":format!("https://api.github.com/repos/{repo}/check-runs/61")
            }]}),
        );
        add(
            "check-runs/61",
            json!({"id":61,"head_sha":head,"name":"Tests","status":"completed",
            "conclusion":"success","app":{"id":801,"slug":"github-actions"}}),
        );
        Self {
            repo,
            policy,
            request,
            routes,
            writes: vec![],
            journal: vec![],
        }
    }

    fn preview(&mut self) -> Result<Value> {
        let (policy, request) = (self.policy.clone(), self.request.clone());
        engine::plan(self, &policy, &request, NOW)
    }

    fn mutate(&mut self, change: &Value) {
        assert_eq!(change["method"], "POST");
        assert_eq!(change["path"], format!("repos/{}/rulesets", self.repo));
        let id = 101 + self.writes.len();
        let mut saved = change["body"].clone();
        saved["id"] = json!(id);
        saved["source"] = json!(self.repo);
        saved["source_type"] = json!("Repository");
        for mut rule in saved["rules"].as_array().unwrap().clone() {
            rule["ruleset_source"] = json!(self.repo);
            rule["ruleset_source_type"] = json!("Repository");
            rule["ruleset_id"] = json!(id);
            self.routes
                .get_mut(ACTIVE)
                .unwrap()
                .as_array_mut()
                .unwrap()
                .push(rule);
        }
        self.routes
            .get_mut(RULES)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"name":saved["name"]}));
        self.routes.insert(format!("rulesets/{id}"), saved);
        self.writes.push(change.clone());
    }

    fn apply(&mut self, preview: &Value, interrupt_after: Option<usize>) -> Result<Value> {
        let mut events = vec![];
        let result = engine::apply(
            self,
            &self.policy.clone(),
            &self.request.clone(),
            preview,
            || NOW,
            || Ok(()),
            |event, _| {
                events.push(event.to_owned());
                Ok(())
            },
            |host, change| {
                host.mutate(change);
                if Some(host.writes.len()) == interrupt_after {
                    bail!("lost response");
                }
                Ok(())
            },
        );
        self.journal.extend(events);
        result
    }

    fn complete(&mut self) -> Result<Value> {
        let plan = self.preview()?;
        self.apply(&plan, None)
    }
}

#[test]
fn g01_g02_protect_a_seed_in_order_then_repeat_without_writes() -> Result<()> {
    let mut host = Seed::new("FieldNotes", 21);
    let before = host.routes.clone();
    let preview = host.preview()?;
    assert_eq!(host.preview()?, preview);
    assert_eq!(host.routes, before);
    assert!(host.writes.is_empty());
    let done = host.apply(&preview, None)?;
    assert_eq!(done["changes"], json!([]));
    assert_eq!(done["access"]["granted"], false);
    assert_eq!(host.writes.len(), 3);
    let pr = &host.writes[0]["body"];
    let ci = &host.writes[1]["body"];
    let owner = &host.writes[2]["body"];
    for layer in [pr, ci, owner] {
        assert_eq!(
            layer["conditions"],
            json!({"ref_name":{"include":["refs/heads/main"],"exclude":[]}})
        );
        assert_eq!(layer["enforcement"], "active");
    }
    assert_eq!(pr["bypass_actors"], json!([]));
    assert_eq!(pr["rules"][0]["type"], "pull_request");
    assert_eq!(
        pr["rules"][0]["parameters"]["required_approving_review_count"],
        1
    );
    assert_eq!(
        pr["rules"][0]["parameters"]["dismiss_stale_reviews_on_push"],
        true
    );
    assert_eq!(pr["rules"][1]["type"], "deletion");
    assert_eq!(pr["rules"][2]["type"], "non_fast_forward");
    assert_eq!(ci["bypass_actors"], json!([]));
    assert_eq!(ci["rules"][0]["type"], "required_status_checks");
    assert_eq!(
        ci["rules"][0]["parameters"]["required_status_checks"],
        json!([{"context":"Tests","integration_id":801}])
    );
    assert_eq!(
        ci["rules"][0]["parameters"]["strict_required_status_checks_policy"],
        true
    );
    assert_eq!(
        owner["rules"],
        json!([{"type":"update","parameters":{"update_allows_fetch_and_merge":false}}])
    );
    assert_eq!(
        owner["bypass_actors"],
        json!([{"actor_id":11,"actor_type":"User","bypass_mode":"exempt"}])
    );
    let saved = host.routes.clone();
    assert_eq!(host.complete()?, done);
    assert_eq!(host.routes, saved);
    assert_eq!(host.writes.len(), 3);
    assert_eq!(host.journal, ["attempt", "verified"].repeat(3));
    Ok(())
}

#[test]
fn g03_lost_responses_resume_at_the_first_unfinished_step() -> Result<()> {
    for index in 1..=3 {
        let mut host = Seed::new("Sample", 22);
        let start = host.preview()?;
        assert_eq!(
            host.apply(&start, Some(index)).unwrap_err().to_string(),
            "lost response"
        );
        assert_eq!(host.writes.len(), index);
        assert_eq!(host.journal.last().unwrap(), "attempt");
        assert!(host.apply(&start, None).is_err());
        assert_eq!(host.writes.len(), index);
        let next = host.preview()?;
        assert_eq!(next["changes"].as_array().unwrap().len(), 3 - index);
        assert_eq!(host.complete()?["changes"], json!([]));
        assert_eq!(host.writes.len(), 3);
        assert_eq!(host.journal.iter().filter(|s| *s == "verified").count(), 2);
    }
    Ok(())
}

#[test]
fn g07_substituted_identity_and_elevated_access_block_apply() -> Result<()> {
    for (route, field, bad) in [
        ("machine", "/id", json!(11)),
        ("machine", "/login", json!("Other")),
        ("", "/owner/id", json!(12)),
        ("", "/permissions/admin", json!(false)),
    ] {
        let mut host = Seed::new("Sample", 22);
        let start = host.preview()?;
        *host
            .routes
            .get_mut(route)
            .unwrap()
            .pointer_mut(field)
            .unwrap() = bad;
        assert!(host.apply(&start, None).is_err());
        assert!(host.writes.is_empty() && host.journal.is_empty());
    }
    let mut host = Seed::new("Sample", 22);
    let mut writer = json!({"id":12,"login":"Builder","role_name":"write","permissions":{"push":true,"admin":false,"maintain":false}});
    host.routes.insert("collaborators".into(), json!([writer]));
    assert_eq!(host.preview()?["access"]["granted"], true);
    writer["permissions"]["admin"] = json!(true);
    host.routes.insert("collaborators".into(), json!([writer]));
    assert!(host.preview().is_err());
    Ok(())
}

#[test]
fn g14_incomplete_rules_unknown_bypass_and_spoofed_ci_cannot_pass() -> Result<()> {
    for (route, field, bad) in [
        ("rulesets/101", "/bypass_actors", json!(null)),
        (
            "rulesets/102",
            "/bypass_actors",
            json!([{"actor_type":"User","actor_id":11,"bypass_mode":"exempt"}]),
        ),
        ("rulesets/103", "/bypass_actors/0/actor_id", json!(12)),
        (
            ACTIVE,
            "/0/parameters/dismiss_stale_reviews_on_push",
            json!(false),
        ),
        (
            ACTIVE,
            "/0/parameters/required_approving_review_count",
            json!(0),
        ),
        ("check-runs/61", "/app/id", json!(802)),
        ("check-runs/61", "/conclusion", json!("failure")),
        ("check-runs/61", "/head_sha", json!("1".repeat(64))),
    ] {
        let mut host = Seed::new("Sample", 22);
        host.complete()?;
        *host
            .routes
            .get_mut(route)
            .unwrap()
            .pointer_mut(field)
            .unwrap() = bad;
        assert!(host.preview().is_err(), "{route}{field}");
    }
    for i in 0..5 {
        let mut host = Seed::new("Sample", 22);
        host.complete()?;
        host.routes
            .get_mut(ACTIVE)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .remove(i);
        assert!(host.preview().is_err(), "missing rule {i}");
    }
    Ok(())
}

#[test]
fn g16_two_seeds_never_share_an_approval() -> Result<()> {
    let mut a = Seed::new("First", 23);
    let mut b = Seed::new("Second", 24);
    let first = a.preview()?;
    assert!(b.apply(&first, None).is_err());
    assert!(b.writes.is_empty() && b.journal.is_empty());
    let first = a.complete()?;
    let second = b.complete()?;
    assert_ne!(first["id"], second["id"]);
    assert_eq!(a.complete()?, first);
    assert_eq!(b.complete()?, second);
    assert_eq!((a.writes.len(), b.writes.len()), (3, 3));
    Ok(())
}
