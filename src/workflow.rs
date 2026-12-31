//! Inspect the pinned workflow and check results for the approved revision.

use std::{fmt, sync::LazyLock};

use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, TimeDelta, Timelike};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{config::validate_checks, ReadApi};

static REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}\z").unwrap()
});
static WORKFLOW_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9_-][A-Za-z0-9._-]*\.ya?ml\z").unwrap());
static COMMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[a-f0-9]{40}(?:[a-f0-9]{24})?\z").unwrap());

/// The selected workflow run is still waiting to complete.
#[derive(Debug)]
pub struct PendingCI;

impl fmt::Display for PendingCI {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Waiting for CI on the reviewed revision")
    }
}

impl std::error::Error for PendingCI {}

fn id(raw: &Value) -> Option<u64> {
    raw.as_u64().filter(|id| *id > 0)
}

fn repository_matches(raw: &Value, repo: &str, repository_id: u64) -> bool {
    id(&raw["id"]) == Some(repository_id) && raw["full_name"] == repo
}

fn complete_list<'a>(raw: &'a Value, key: &str, message: &'static str) -> Result<&'a [Value]> {
    let rows = raw[key].as_array().context(message)?;
    ensure!(
        raw["total_count"].as_u64() == Some(rows.len() as u64),
        "{message}"
    );
    Ok(rows)
}

fn verify_file(
    api: &mut dyn ReadApi,
    base: &str,
    sha: &str,
    path: &str,
    digest: &Value,
) -> Result<()> {
    const DRIFT: &str = "Workflow differs from the approved content";
    let raw = api.get(&format!("{base}/contents/{path}?ref={sha}"))?;
    ensure!(
        raw["type"] == "file" && raw["path"] == path && raw["encoding"] == "base64",
        "{DRIFT}"
    );
    let encoded = raw["content"].as_str().context(DRIFT)?.replace('\n', "");
    let bytes = STANDARD.decode(encoded).context(DRIFT)?;
    ensure!(*digest == format!("{:x}", Sha256::digest(bytes)), "{DRIFT}");
    Ok(())
}

fn pr_matches(run: &Value, number: u64, source_run: Option<u64>, run_id: u64) -> Result<bool> {
    if source_run.is_some_and(|pin| pin != run_id) {
        return Ok(false);
    }
    if run.get("pull_requests").is_some_and(Value::is_null) {
        return Ok(source_run == Some(run_id));
    }
    let pulls = run["pull_requests"]
        .as_array()
        .context("Incomplete workflow PR association")?;
    if pulls.is_empty() {
        return Ok(source_run == Some(run_id));
    }
    Ok(pulls.iter().any(|pr| id(&pr["number"]) == Some(number)))
}

/// Get read-only CI evidence for the protected commit or an explicitly pinned merged PR.
pub fn evidence(api: &mut dyn ReadApi, repo: &str, sha: &str, target: &Value) -> Result<Value> {
    ensure!(
        REPOSITORY.is_match(repo)
            && repo
                .split_once('/')
                .is_some_and(|(_, name)| !matches!(name, "." | "..")),
        "repo={repo:?}, expected Owner/Name"
    );
    ensure!(COMMIT.is_match(sha), "Unexpected main commit");
    let filename = target["workflow"]
        .as_str()
        .filter(|name| WORKFLOW_NAME.is_match(name))
        .context("Pin the reviewed workflow filename")?;
    let repository_id = id(&target["id"]).context("Expected an approved repository ID")?;
    let source_pr = target
        .get("source_pr")
        .map(|pin| id(pin).context("Expected a positive integer source_pr"))
        .transpose()?;
    let source_run = target
        .get("source_run")
        .map(|pin| id(pin).context("Expected a positive integer source_run"))
        .transpose()?;
    ensure!(
        source_run.is_none() || source_pr.is_some(),
        "source_run requires source_pr"
    );
    let checks = &target["checks"];
    validate_checks(checks)?;
    let path = format!(".github/workflows/{filename}");
    let base = format!("repos/{repo}");
    let digest = &target["sha256"];
    verify_file(api, &base, sha, &path, digest)?;

    // A merged PR can publish a different job from a push to main.
    let pr;
    let (sha, branch, events): (&str, &str, &[&str]) = if let Some(number) = source_pr {
        const UNEXPECTED: &str = "Expected a merged same-repository main PR";
        pr = api.get(&format!("{base}/pulls/{number}"))?;
        let head = &pr["head"];
        let base_branch = &pr["base"];
        let sha = head["sha"]
            .as_str()
            .filter(|sha| COMMIT.is_match(sha))
            .context(UNEXPECTED)?;
        let branch = head["ref"]
            .as_str()
            .filter(|branch| !branch.is_empty())
            .context(UNEXPECTED)?;
        ensure!(
            id(&pr["number"]) == Some(number)
                && pr["merged"].as_bool() == Some(true)
                && base_branch["ref"] == "main"
                && repository_matches(&head["repo"], repo, repository_id)
                && repository_matches(&base_branch["repo"], repo, repository_id),
            "{UNEXPECTED}"
        );
        verify_file(api, &base, sha, &path, digest)?;
        (sha, branch, &["pull_request"])
    } else {
        (sha, "main", &["push", "workflow_dispatch"])
    };

    let runs = api.get(&format!(
        "{base}/actions/workflows/{filename}/runs?head_sha={sha}&per_page=100"
    ))?;
    let runs = complete_list(&runs, "workflow_runs", "Incomplete workflow run list")?;
    let mut selected = None;
    for run in runs {
        let run_id = id(&run["id"]).context("Incomplete workflow run list")?;
        if run["head_sha"] == sha
            && run["head_branch"] == branch
            && run["path"] == path
            && run["event"]
                .as_str()
                .is_some_and(|event| events.contains(&event))
            && repository_matches(&run["repository"], repo, repository_id)
            && repository_matches(&run["head_repository"], repo, repository_id)
            && match source_pr {
                Some(number) => pr_matches(run, number, source_run, run_id)?,
                None => true,
            }
            && selected.is_none_or(|(selected_id, _)| run_id > selected_id)
        {
            selected = Some((run_id, run));
        }
    }
    let (run_id, run) =
        selected.context("No matching workflow. Check CI and PR association before retrying")?;
    if matches!(
        run["status"].as_str(),
        Some("queued" | "pending" | "requested" | "in_progress" | "waiting")
    ) {
        return Err(PendingCI.into());
    }
    ensure!(
        succeeded(run),
        "Required main workflow pending or failed. Resolve CI and repeat preview"
    );
    let updated = run["updated_at"]
        .as_str()
        .context("Missing workflow update timestamp")?;
    let jobs = api.get(&format!("{base}/actions/runs/{run_id}/jobs?per_page=100"))?;
    let jobs = complete_list(&jobs, "jobs", "Incomplete workflow job list")?;
    let check_url_prefix = format!("https://api.github.com/{base}/check-runs/");
    let mut results = Vec::new();
    for pin in checks.as_array().context("Expected approved checks")? {
        let name = &pin["context"];
        let mut hits = jobs.iter().filter(|job| job["name"] == *name);
        let job = hits.next().context("Missing or ambiguous CI job")?;
        ensure!(hits.next().is_none(), "Missing or ambiguous CI job");
        ensure!(
            id(&job["run_id"]) == Some(run_id) && job["head_sha"] == sha && succeeded(job),
            "Job did not pass for this commit"
        );

        // Validate the URL as evidence and reconstruct a fixed repository route.
        let check_id: u64 = job["check_run_url"]
            .as_str()
            .and_then(|url| url.strip_prefix(&check_url_prefix))
            .filter(|suffix| {
                !suffix.starts_with('0') && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
            .and_then(|suffix| suffix.parse().ok())
            .context("Unexpected job check URL")?;
        let check = api.get(&format!("{base}/check-runs/{check_id}"))?;
        let app = &check["app"];
        ensure!(
            id(&check["id"]) == Some(check_id)
                && check["head_sha"] == sha
                && check["name"] == *name
                && succeeded(&check)
                && app["slug"] == "github-actions"
                && id(&app["id"]).is_some()
                && app["id"] == pin["integration_id"],
            "Check source or result does not match the approved job"
        );
        results.push(json!({"context": name, "integration_id": app["id"]}));
    }
    Ok(json!({
        "sha": sha, "workflow": path, "run": run_id, "source_pr": source_pr,
        "checks": results, "updated": updated
    }))
}

fn succeeded(raw: &Value) -> bool {
    raw["status"] == "completed" && raw["conclusion"] == "success"
}

/// Require evidence from the last seven days, using an injected Unix timestamp in seconds.
pub fn recent(ci: &Value, now: i64) -> Result<()> {
    let updated = ci["updated"]
        .as_str()
        .context("Missing workflow update timestamp")?;
    let updated =
        DateTime::parse_from_rfc3339(updated).context("Invalid workflow update timestamp")?;
    ensure!(
        updated.nanosecond() < 1_000_000_000,
        "Invalid workflow update timestamp"
    );
    let now = DateTime::from_timestamp(now, 0).context("Invalid current timestamp")?;
    let age = now.signed_duration_since(updated);
    ensure!(
        (TimeDelta::zero()..TimeDelta::days(7)).contains(&age),
        "Refresh the approved check before requiring it"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const REPO: &str = "SampleOwner/FieldNotes";
    const BASE: &str = "repos/SampleOwner/FieldNotes";
    const FILE: &str = ".github/workflows/ci.yml";
    const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const JOBS: &str = "repos/SampleOwner/FieldNotes/actions/runs/51/jobs?per_page=100";
    const CHECK: &str = "repos/SampleOwner/FieldNotes/check-runs/61";
    const PR: &str = "repos/SampleOwner/FieldNotes/pulls/7";

    #[derive(Clone)]
    struct Fixture {
        target: Value,
        rows: HashMap<String, Value>,
        reads: Vec<String>,
    }

    impl ReadApi for Fixture {
        fn get(&mut self, path: &str) -> Result<Value> {
            self.reads.push(path.to_owned());
            self.rows
                .get(path)
                .cloned()
                .with_context(|| format!("Unexpected API route {path}"))
        }
    }

    impl Fixture {
        fn new() -> Self {
            let repo = json!({"id": 21, "full_name": REPO});
            let rows = HashMap::from([
                (
                    contents_route(MAIN),
                    json!({"type": "file", "path": FILE, "encoding": "base64", "content": "Y2k\nK\n"}),
                ),
                (
                    runs_route(MAIN),
                    json!({"total_count": 1, "workflow_runs": [{
                        "id": 51, "path": FILE, "event": "push",
                        "head_sha": MAIN, "head_branch": "main",
                        "repository": repo, "head_repository": repo,
                        "status": "completed", "conclusion": "success",
                        "updated_at": "2025-01-08T00:00:00Z"
                    }]}),
                ),
                (
                    JOBS.to_owned(),
                    json!({"total_count": 1, "jobs": [{
                        "name": "Tests", "run_id": 51, "head_sha": MAIN,
                        "status": "completed", "conclusion": "success",
                        "check_run_url": "https://api.github.com/repos/SampleOwner/FieldNotes/check-runs/61"
                    }]}),
                ),
                (
                    CHECK.to_owned(),
                    json!({
                        "id": 61, "head_sha": MAIN, "name": "Tests",
                        "status": "completed", "conclusion": "success",
                        "app": {"slug": "github-actions", "id": 801}
                    }),
                ),
            ]);
            Self {
                target: json!({
                    "id": 21, "workflow": "ci.yml",
                    "sha256": format!("{:x}", Sha256::digest(b"ci\n")),
                    "checks": [{"context": "Tests", "integration_id": 801}]
                }),
                rows,
                reads: Vec::new(),
            }
        }

        fn with_pr(mut self) -> Self {
            self.target["source_pr"] = json!(7);
            let repo = json!({"id": 21, "full_name": REPO});
            self.rows.insert(
                PR.to_owned(),
                json!({
                    "number": 7, "merged": true,
                    "base": {"ref": "main", "repo": repo},
                    "head": {"ref": "sample-topic", "sha": HEAD, "repo": repo}
                }),
            );
            self.rows.insert(
                contents_route(HEAD),
                self.rows[&contents_route(MAIN)].clone(),
            );
            let mut runs = self.rows.remove(&runs_route(MAIN)).unwrap();
            let run = &mut runs["workflow_runs"][0];
            run["event"] = json!("pull_request");
            run["head_branch"] = json!("sample-topic");
            run["head_sha"] = json!(HEAD);
            run["pull_requests"] = json!([{"number": 7}]);
            self.rows.insert(runs_route(HEAD), runs);
            self.set(JOBS, "/jobs/0/head_sha", json!(HEAD));
            self.set(CHECK, "/head_sha", json!(HEAD));
            self
        }

        fn set(&mut self, route: &str, pointer: &str, value: Value) {
            *self
                .rows
                .get_mut(route)
                .unwrap()
                .pointer_mut(pointer)
                .unwrap() = value;
        }

        fn inspect(&mut self) -> Result<Value> {
            let target = self.target.clone();
            evidence(self, REPO, MAIN, &target)
        }
    }

    fn contents_route(sha: &str) -> String {
        format!("{BASE}/contents/{FILE}?ref={sha}")
    }

    fn runs_route(sha: &str) -> String {
        format!("{BASE}/actions/workflows/ci.yml/runs?head_sha={sha}&per_page=100")
    }

    #[test]
    fn push_and_dispatch_return_the_exact_check_and_revision() {
        for event in ["push", "workflow_dispatch"] {
            let mut fixture = Fixture::new();
            fixture.set(&runs_route(MAIN), "/workflow_runs/0/event", json!(event));
            assert_eq!(
                fixture.inspect().unwrap(),
                json!({
                    "sha": MAIN, "workflow": FILE, "run": 51, "source_pr": null,
                    "checks": fixture.target["checks"], "updated": "2025-01-08T00:00:00Z"
                })
            );
            assert_eq!(
                fixture.reads,
                [
                    contents_route(MAIN),
                    runs_route(MAIN),
                    JOBS.to_owned(),
                    CHECK.to_owned()
                ]
            );
        }
    }

    #[test]
    fn merged_pr_requires_approved_contents_at_both_revisions_and_matching_run() {
        let fixture = Fixture::new().with_pr();
        let value = fixture.clone().inspect().unwrap();
        assert_eq!(value["sha"], HEAD);
        assert_eq!(value["source_pr"], 7);
        for (route, pointer, replacement) in [
            (contents_route(MAIN), "/content", json!("eA==")),
            (contents_route(HEAD), "/content", json!("eA==")),
            (PR.to_owned(), "/merged", json!(false)),
            (PR.to_owned(), "/number", json!(7.0)),
            (PR.to_owned(), "/base/ref", json!("topic")),
            (PR.to_owned(), "/head/repo/id", json!(22)),
            (PR.to_owned(), "/head/sha", json!("a?ref=main")),
            (
                runs_route(HEAD),
                "/workflow_runs/0/head_branch",
                json!("other"),
            ),
            (runs_route(HEAD), "/workflow_runs/0/event", json!("push")),
            (
                runs_route(HEAD),
                "/workflow_runs/0/pull_requests",
                json!([{"number": 7.0}]),
            ),
        ] {
            let mut changed = fixture.clone();
            changed.set(&route, pointer, replacement);
            assert!(changed.inspect().is_err(), "{route}{pointer}");
            assert!(!changed.reads.iter().any(|path| path == JOBS));
        }
    }

    #[test]
    fn only_the_approved_run_pin_can_resolve_empty_pr_association() {
        let mut fixture = Fixture::new().with_pr();
        fixture.set(
            &runs_route(HEAD),
            "/workflow_runs/0/pull_requests",
            json!([]),
        );
        assert!(fixture.inspect().is_err());
        fixture.target["source_run"] = json!(52);
        assert!(fixture.inspect().is_err());
        fixture.target["source_run"] = json!(51);
        assert_eq!(fixture.inspect().unwrap()["run"], 51);
        fixture.set(
            &runs_route(HEAD),
            "/workflow_runs/0/pull_requests",
            json!([{"number": 70}]),
        );
        assert!(fixture.inspect().is_err());
    }

    #[test]
    fn newest_matching_run_controls_waiting_and_failed_states() {
        let mut fixture = Fixture::new();
        let route = runs_route(MAIN);
        let older = fixture.rows[&route]["workflow_runs"][0].clone();
        let mut newer = older.clone();
        newer["id"] = json!(52);
        newer["status"] = json!("queued");
        fixture.rows.insert(
            route.clone(),
            json!({"total_count": 2, "workflow_runs": [older, newer]}),
        );
        assert!(fixture.inspect().unwrap_err().is::<PendingCI>());
        assert!(!fixture.reads.iter().any(|path| path.contains("/jobs")));
        fixture.set(&route, "/workflow_runs/1/status", json!("completed"));
        fixture.set(&route, "/workflow_runs/1/conclusion", json!("failure"));
        assert!(!fixture.inspect().unwrap_err().is::<PendingCI>());
        fixture.set(&route, "/workflow_runs/1/head_sha", json!(HEAD));
        assert_eq!(fixture.inspect().unwrap()["run"], 51);
    }

    #[test]
    fn incomplete_or_substituted_run_job_and_check_evidence_fails_closed() {
        let fixture = Fixture::new();
        for (route, pointer, replacement) in [
            (runs_route(MAIN), "/total_count", json!(2)),
            (runs_route(MAIN), "/total_count", json!(1.0)),
            (runs_route(MAIN), "/workflow_runs/0/id", json!(51.0)),
            (
                runs_route(MAIN),
                "/workflow_runs/0/path",
                json!(".github/workflows/other.yml"),
            ),
            (
                runs_route(MAIN),
                "/workflow_runs/0/head_repository/id",
                json!(21.0),
            ),
            (JOBS.to_owned(), "/total_count", json!(2)),
            (JOBS.to_owned(), "/jobs/0/name", json!("Other")),
            (JOBS.to_owned(), "/jobs/0/run_id", json!(51.0)),
            (JOBS.to_owned(), "/jobs/0/head_sha", json!(HEAD)),
            (JOBS.to_owned(), "/jobs/0/conclusion", json!("skipped")),
            (CHECK.to_owned(), "/id", json!(61.0)),
            (CHECK.to_owned(), "/name", json!("Other")),
            (CHECK.to_owned(), "/head_sha", json!(HEAD)),
            (CHECK.to_owned(), "/status", json!("in_progress")),
            (CHECK.to_owned(), "/app/id", json!(802)),
            (CHECK.to_owned(), "/app/slug", json!("other-actions")),
        ] {
            let mut changed = fixture.clone();
            changed.set(&route, pointer, replacement);
            assert!(changed.inspect().is_err(), "{route}{pointer}");
        }
        let mut ambiguous = fixture;
        let job = ambiguous.rows[JOBS]["jobs"][0].clone();
        ambiguous.rows.insert(
            JOBS.to_owned(),
            json!({"total_count": 2, "jobs": [job, job]}),
        );
        assert!(ambiguous.inspect().is_err());
    }

    #[test]
    fn route_inputs_are_validated_before_api_use() {
        let mut fixture = Fixture::new();
        let target = fixture.target.clone();
        for (repo, sha) in [
            ("SampleOwner/../FieldNotes", MAIN),
            ("SampleOwner/..", MAIN),
            ("SampleOwner/FieldNotes?ref=main", MAIN),
            (REPO, "HEAD&per_page=1"),
        ] {
            assert!(evidence(&mut fixture, repo, sha, &target).is_err());
        }
        fixture.target["workflow"] = json!("../ci.yml");
        assert!(fixture.inspect().is_err());
        assert!(fixture.reads.is_empty());
    }

    #[test]
    fn job_urls_cannot_redirect_the_check_request() {
        for url in [
            "https://api.github.com/repos/Other/Name/check-runs/61",
            "https://api.github.com/repos/SampleOwner/FieldNotes/check-runs/61?x=1",
            "https://api.github.com/repos/SampleOwner/FieldNotes/check-runs/61/../62",
            "https://api.github.com/repos/SampleOwner/FieldNotes/check-runs/061",
            "https://api.github.com/repos/SampleOwner/FieldNotes/check-runs/18446744073709551616",
        ] {
            let mut fixture = Fixture::new();
            fixture.set(JOBS, "/jobs/0/check_run_url", json!(url));
            assert!(fixture.inspect().is_err(), "{url}");
            assert_eq!(fixture.reads.len(), 3);
        }
    }

    #[test]
    fn recency_accepts_zero_age_and_excludes_seven_days_and_future_updates() {
        let stamp = json!({"updated": "1970-01-01T01:00:00+01:00"});
        assert!(recent(&stamp, 0).is_ok());
        assert!(recent(&stamp, -1).is_err());
        assert!(recent(&stamp, 604_799).is_ok());
        assert!(recent(&stamp, 604_800).is_err());
        assert!(recent(&stamp, i64::MAX).is_err());
        let fractional = json!({"updated": "1970-01-01T00:00:00.001Z"});
        assert!(recent(&fractional, 0).is_err());
        assert!(recent(&fractional, 604_800).is_ok());
        assert!(recent(&json!({"updated": "1970-01-01T00:00:00"}), 0).is_err());
    }
}
