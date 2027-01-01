//! Preview repository Actions controls and reconcile one approved change at a time.

use std::sync::LazyLock;

use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::{config::validate_actions, NotFound, ReadApi};

static REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}\z").unwrap()
});
static NONPRINTABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[[\p{C}\p{Z}]--[ ]]").unwrap());

const PERMISSIONS: Route = Route("permissions", "");
const WORKFLOW: Route = Route("workflow", "/workflow");
const APPROVAL: Route = Route("approval", "/fork-pr-contributor-approval");
const PRIVATE_FORKS: Route = Route("private_forks", "/fork-pr-workflows-private-repos");
const SELECTED: Route = Route("selected", "/selected-actions");
const ROUTES: [Route; 5] = [PRIVATE_FORKS, WORKFLOW, APPROVAL, PERMISSIONS, SELECTED];

#[derive(Clone, Copy)]
struct Route(&'static str, &'static str);

impl Route {
    fn path(self, repo: &str) -> String {
        format!("repos/{repo}/actions/permissions{}", self.1)
    }
}

enum Field {
    Boolean,
    Choice(&'static [&'static str]),
    Patterns,
}

fn read(
    api: &mut dyn ReadApi,
    repo: &str,
    route: Route,
    fields: &[(&str, Field)],
) -> Result<Value> {
    let path = route.path(repo);
    let raw = match api.get(&path) {
        Err(error) if error.is::<NotFound>() => {
            bail!("Cannot read {path}. Check support and repository permissions")
        }
        response => response?,
    };
    let Value::Object(mut row) = raw else {
        bail!("Expected an Actions settings object from {path}")
    };
    if route.0 == PERMISSIONS.0 {
        // Repository routes come from the reviewed target and fixed suffixes.
        row.remove("selected_actions_url");
    }
    ensure!(
        row.len() == fields.len() && fields.iter().all(|(key, _)| row.contains_key(*key)),
        "Unsupported fields on {path}. Received {:?}, expected {:?}",
        row.keys().collect::<Vec<_>>(),
        fields.iter().map(|(key, _)| key).collect::<Vec<_>>()
    );
    for (key, field) in fields {
        let value = row.get_mut(*key).context("Missing Actions setting")?;
        match field {
            Field::Boolean => ensure!(value.is_boolean(), "{key}={value}, expected true or false"),
            Field::Choice(choices) => ensure!(
                value.as_str().is_some_and(|value| choices.contains(&value)),
                "{key}={value}, expected one of {choices:?}"
            ),
            Field::Patterns => {
                let mut patterns = printable_patterns(value).with_context(|| {
                    format!("{key}={value}, expected a list of nonempty patterns")
                })?;
                patterns.sort_unstable();
                *value = json!(patterns);
            }
        }
    }
    Ok(Value::Object(row))
}

fn printable_patterns(value: &Value) -> Option<Vec<&str>> {
    value
        .as_array()?
        .iter()
        .map(|pattern| {
            pattern
                .as_str()
                .filter(|text| !text.is_empty() && !NONPRINTABLE.is_match(text))
        })
        .collect()
}

/// Produce a reviewable plan from current settings on the fixed repository routes.
pub fn inspect_actions(
    api: &mut dyn ReadApi,
    repo: &str,
    patterns: &Value,
    visibility: &str,
) -> Result<Value> {
    use Field::{Boolean, Choice, Patterns};

    ensure!(
        REPOSITORY.is_match(repo)
            && repo
                .split_once('/')
                .is_some_and(|(_, name)| !matches!(name, "." | "..")),
        "repo={repo:?}, expected Owner/Name"
    );
    validate_actions(patterns).with_context(|| format!("Invalid patterns_allowed={patterns}"))?;
    let mut pins = printable_patterns(patterns).context("Expected validated action pins")?;
    pins.sort_unstable();
    ensure!(
        matches!(visibility, "public" | "private"),
        "visibility={visibility:?}, expected public or private"
    );
    let permissions = read(
        api,
        repo,
        PERMISSIONS,
        &[
            ("enabled", Boolean),
            ("allowed_actions", Choice(&["selected", "all"])),
            ("sha_pinning_required", Boolean),
        ],
    )?;
    ensure!(
        permissions["enabled"] == true,
        "enabled=false. Review disabled Actions before setup"
    );
    let mut observed = Map::new();
    observed.insert(
        WORKFLOW.0.into(),
        read(
            api,
            repo,
            WORKFLOW,
            &[
                ("default_workflow_permissions", Choice(&["read", "write"])),
                ("can_approve_pull_request_reviews", Boolean),
            ],
        )?,
    );
    observed.insert(APPROVAL.0.into(), Value::Null);
    if visibility == "public" {
        observed.insert(
            APPROVAL.0.into(),
            read(
                api,
                repo,
                APPROVAL,
                &[(
                    "approval_policy",
                    Choice(&[
                        "first_time_contributors_new_to_github",
                        "first_time_contributors",
                        "all_external_contributors",
                    ]),
                )],
            )?,
        );
    } else {
        observed.insert(
            PRIVATE_FORKS.0.into(),
            read(
                api,
                repo,
                PRIVATE_FORKS,
                &[
                    ("run_workflows_from_fork_pull_requests", Boolean),
                    ("send_write_tokens_to_workflows", Boolean),
                    ("send_secrets_and_variables", Boolean),
                    ("require_approval_for_fork_pr_workflows", Boolean),
                ],
            )?,
        );
    }
    let selected = if permissions["allowed_actions"] == "selected" {
        read(
            api,
            repo,
            SELECTED,
            &[
                ("github_owned_allowed", Boolean),
                ("verified_allowed", Boolean),
                ("patterns_allowed", Patterns),
            ],
        )?
    } else {
        Value::Null
    };
    observed.insert(PERMISSIONS.0.into(), permissions);
    observed.insert(SELECTED.0.into(), selected);

    let mut desired = Map::new();
    desired.insert(
        WORKFLOW.0.into(),
        json!({
            "default_workflow_permissions": "read",
            "can_approve_pull_request_reviews": false,
        }),
    );
    desired.insert(
        APPROVAL.0.into(),
        json!({"approval_policy": "all_external_contributors"}),
    );
    desired.insert(
        PERMISSIONS.0.into(),
        json!({
            "enabled": true, "allowed_actions": "selected", "sha_pinning_required": true,
        }),
    );
    desired.insert(
        SELECTED.0.into(),
        json!({
            "github_owned_allowed": false, "verified_allowed": false, "patterns_allowed": pins,
        }),
    );
    // For active private forks, require approval and remove secret and write-token access.
    if observed
        .get(PRIVATE_FORKS.0)
        .is_some_and(|row| row["run_workflows_from_fork_pull_requests"] == true)
    {
        desired.insert(
            PRIVATE_FORKS.0.into(),
            json!({
                "run_workflows_from_fork_pull_requests": true,
                "send_write_tokens_to_workflows": false,
                "send_secrets_and_variables": false,
                "require_approval_for_fork_pr_workflows": true,
            }),
        );
    }
    let changes: Vec<_> = ROUTES
        .into_iter()
        .filter_map(|route| {
            let current = observed.get(route.0)?;
            let body = desired.get(route.0)?;
            (!current.is_null() && current != body).then(|| {
                json!({
                    "method": "PUT", "path": route.path(repo), "body": body,
                })
            })
        })
        .collect();
    Ok(json!({"observed": observed, "changes": changes}))
}

/// Recheck a caller-approved plan, pass one verified change to the mutation
/// callback, and reconcile readback. The caller owns identity and approval.
pub fn apply_one<A: ReadApi>(
    api: &mut A,
    repo: &str,
    patterns: &Value,
    visibility: &str,
    approved: &Value,
    mutate: impl FnOnce(&mut A, &Value) -> Result<()>,
) -> Result<Value> {
    let live = inspect_actions(api, repo, patterns, visibility)?;
    ensure!(
        live == *approved,
        "Actions settings changed. Review a fresh preview"
    );
    let Some(change) = live["changes"].get(0) else {
        return Ok(live);
    };
    let path = change["path"]
        .as_str()
        .context("Missing planned Actions route")?;
    let route = ROUTES
        .into_iter()
        .find(|route| route.path(repo) == path)
        .context("Unknown planned Actions route")?;
    mutate(api, change)?;
    let after = inspect_actions(api, repo, patterns, visibility)?;
    let mut expected = live["observed"].clone();
    expected[route.0] = change["body"].clone();
    if route.0 == PERMISSIONS.0 && expected[SELECTED.0].is_null() {
        // The selection route becomes readable on the first switch to selected.
        expected[SELECTED.0] = after["observed"][SELECTED.0].clone();
    }
    ensure!(
        after["observed"] == expected,
        "Actions readback after {path} differs. Review a fresh preview"
    );
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "Example/FieldNotes";

    fn pins() -> Value {
        json!([
            format!("example/action@{}", "a".repeat(40)),
            format!("sample/build/.github/workflows/job.yml@{}", "b".repeat(40)),
        ])
    }

    struct Host {
        rows: Map<String, Value>,
        reads: Vec<String>,
        writes: Vec<Value>,
    }

    impl Host {
        fn new() -> Self {
            let rows = [
                (PERMISSIONS, json!({
                    "enabled": true, "allowed_actions": "selected", "sha_pinning_required": true,
                    "selected_actions_url": "https://example.invalid/untrusted",
                })),
                (WORKFLOW, json!({
                    "default_workflow_permissions": "read", "can_approve_pull_request_reviews": false,
                })),
                (APPROVAL, json!({"approval_policy": "all_external_contributors"})),
                (SELECTED, json!({
                    "github_owned_allowed": false, "verified_allowed": false,
                    "patterns_allowed": [pins()[1], pins()[0]],
                })),
                (PRIVATE_FORKS, json!({
                    "run_workflows_from_fork_pull_requests": false, "send_write_tokens_to_workflows": false,
                    "send_secrets_and_variables": false, "require_approval_for_fork_pr_workflows": false,
                })),
            ].into_iter().map(|(route, row)| (route.path(REPO), row)).collect();
            Self {
                rows,
                reads: Vec::new(),
                writes: Vec::new(),
            }
        }

        fn row(&mut self, route: Route) -> &mut Value {
            self.rows.get_mut(&route.path(REPO)).unwrap()
        }

        fn preview(&mut self, visibility: &str) -> Result<Value> {
            inspect_actions(self, REPO, &pins(), visibility)
        }

        fn write(&mut self, change: &Value) -> Result<()> {
            assert_eq!(change["method"], "PUT");
            let path = change["path"].as_str().unwrap();
            self.rows
                .get_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .extend(change["body"].as_object().unwrap().clone());
            self.writes.push(change.clone());
            Ok(())
        }
    }

    impl ReadApi for Host {
        fn get(&mut self, path: &str) -> Result<Value> {
            if path == SELECTED.path(REPO) {
                assert_eq!(self.row(PERMISSIONS)["allowed_actions"], "selected");
            }
            self.reads.push(path.to_owned());
            Ok(self.rows.get(path).ok_or(NotFound)?.clone())
        }
    }

    #[test]
    fn public_writes_follow_fixed_routes_and_second_run_is_a_noop() {
        let mut host = Host::new();
        host.row(WORKFLOW)["default_workflow_permissions"] = json!("write");
        host.row(APPROVAL)["approval_policy"] = json!("first_time_contributors");
        host.row(PERMISSIONS)["sha_pinning_required"] = json!(false);
        host.row(SELECTED)["patterns_allowed"] = json!(["*"]);
        let baseline = host.rows.clone();
        let mut plan = host.preview("public").unwrap();
        let expected = plan["changes"].as_array().unwrap().clone();
        assert_eq!(host.rows, baseline);
        assert_eq!(
            host.reads,
            [PERMISSIONS, WORKFLOW, APPROVAL, SELECTED].map(|route| route.path(REPO))
        );
        assert_eq!(expected.len(), 4);
        assert!(plan["observed"]["permissions"]
            .get("selected_actions_url")
            .is_none());
        for (index, route) in [WORKFLOW, APPROVAL, PERMISSIONS, SELECTED]
            .into_iter()
            .enumerate()
        {
            assert_eq!(expected[index]["path"], route.path(REPO));
            plan = apply_one(&mut host, REPO, &pins(), "public", &plan, Host::write).unwrap();
            assert_eq!(host.writes, expected[..=index]);
            assert_eq!(plan["changes"].as_array().unwrap(), &expected[index + 1..]);
        }
        let repeated = apply_one(&mut host, REPO, &pins(), "public", &plan, |_, _| {
            panic!("An empty approved plan must not invoke the writer")
        })
        .unwrap();
        assert_eq!(repeated, plan);
        assert_eq!(host.writes, expected);
    }

    #[test]
    fn switching_to_selected_requires_a_new_preview_for_selection() {
        let mut host = Host::new();
        host.row(PERMISSIONS)["allowed_actions"] = json!("all");
        host.row(SELECTED)["patterns_allowed"] = json!([]);
        let first = host.preview("public").unwrap();
        assert_eq!(first["observed"]["selected"], Value::Null);
        assert!(!host.reads.contains(&SELECTED.path(REPO)));
        assert_eq!(first["changes"].as_array().unwrap().len(), 1);
        assert_eq!(first["changes"][0]["path"], PERMISSIONS.path(REPO));
        let second = apply_one(&mut host, REPO, &pins(), "public", &first, Host::write).unwrap();
        assert_eq!(second["changes"].as_array().unwrap().len(), 1);
        assert_eq!(second["changes"][0]["path"], SELECTED.path(REPO));
        assert_eq!(
            second["observed"]["selected"]["patterns_allowed"],
            json!([])
        );
        assert!(apply_one(&mut host, REPO, &pins(), "public", &first, Host::write).is_err());
        assert_eq!(host.writes, [first["changes"][0].clone()]);
        let done = apply_one(&mut host, REPO, &pins(), "public", &second, Host::write).unwrap();
        assert_eq!(done["changes"], json!([]));
        assert_eq!(done["observed"]["selected"]["patterns_allowed"], pins());
    }

    #[test]
    fn private_forks_stay_disabled_and_active_forks_are_hardened_first() {
        let mut host = Host::new();
        host.rows.remove(&APPROVAL.path(REPO));
        let disabled = host.preview("private").unwrap();
        assert_eq!(disabled["observed"]["approval"], Value::Null);
        assert_eq!(disabled["observed"]["selected"]["patterns_allowed"], pins());
        assert_eq!(disabled["changes"], json!([]));
        assert_eq!(
            host.reads,
            [PERMISSIONS, WORKFLOW, PRIVATE_FORKS, SELECTED].map(|route| route.path(REPO))
        );
        host.row(PRIVATE_FORKS)["run_workflows_from_fork_pull_requests"] = json!(true);
        host.row(PRIVATE_FORKS)["send_write_tokens_to_workflows"] = json!(true);
        host.row(PRIVATE_FORKS)["send_secrets_and_variables"] = json!(true);
        host.row(WORKFLOW)["default_workflow_permissions"] = json!("write");
        let plan = host.preview("private").unwrap();
        assert_eq!(
            plan["changes"][0],
            json!({
                "method": "PUT", "path": PRIVATE_FORKS.path(REPO), "body": {
                    "run_workflows_from_fork_pull_requests": true,
                    "send_write_tokens_to_workflows": false,
                    "send_secrets_and_variables": false,
                    "require_approval_for_fork_pr_workflows": true,
                },
            })
        );
        let pending = apply_one(&mut host, REPO, &pins(), "private", &plan, Host::write).unwrap();
        assert_eq!(pending["changes"].as_array().unwrap().len(), 1);
        assert_eq!(pending["changes"][0]["path"], WORKFLOW.path(REPO));
    }

    #[test]
    fn invalid_inputs_fail_before_reading_the_host() {
        let mut host = Host::new();
        let valid = pins();
        for patterns in [
            Value::Null,
            json!([]),
            json!([null]),
            json!(["example/action@main"]),
            json!([format!("example/*@{}", "a".repeat(40))]),
            json!([format!("example/action/../bad@{}", "a".repeat(40))]),
            json!([format!("example/action@{}\n", "a".repeat(40))]),
            json!([
                valid[0],
                valid[0].as_str().unwrap().replacen("example", "Example", 1)
            ]),
        ] {
            let error = inspect_actions(&mut host, REPO, &patterns, "public").unwrap_err();
            assert!(error.to_string().contains("patterns_allowed"));
        }
        for (repo, visibility) in [
            ("other/..", "public"),
            ("example/notes?x", "private"),
            (REPO, "internal"),
        ] {
            assert!(inspect_actions(&mut host, repo, &valid, visibility).is_err());
        }
        assert!(host.reads.is_empty());
        let reversed = json!([valid[1], valid[0]]);
        let supplied = inspect_actions(&mut host, REPO, &reversed, "public").unwrap();
        assert_eq!(supplied["changes"], json!([]));
    }

    #[test]
    fn missing_or_malformed_settings_fail_closed() {
        for (route, key, value) in [
            (PERMISSIONS, "enabled", json!(false)),
            (PERMISSIONS, "allowed_actions", json!("local_only")),
            (PERMISSIONS, "sha_pinning_required", json!(1)),
            (SELECTED, "patterns_allowed", json!([""])),
            (SELECTED, "patterns_allowed", json!(["hidden\u{200b}"])),
            (SELECTED, "unknown", json!(false)),
            (WORKFLOW, "can_approve_pull_request_reviews", json!("false")),
            (APPROVAL, "approval_policy", json!("never")),
        ] {
            let mut host = Host::new();
            host.row(route)[key] = value;
            let error = host.preview("public").unwrap_err();
            assert!(error.to_string().contains(key), "{error:#}");
        }
        for route in [PERMISSIONS, WORKFLOW, APPROVAL, SELECTED, PRIVATE_FORKS] {
            let mut host = Host::new();
            let path = route.path(REPO);
            host.rows.remove(&path);
            let visibility = if route.0 == PRIVATE_FORKS.0 {
                "private"
            } else {
                "public"
            };
            assert!(host
                .preview(visibility)
                .unwrap_err()
                .to_string()
                .contains(&path));
        }
    }

    #[test]
    fn stale_or_tampered_approval_does_not_invoke_mutation() {
        for scenario in ["drift", "route", "boolean", "patterns"] {
            let mut host = Host::new();
            host.row(SELECTED)["patterns_allowed"] = json!([]);
            let mut plan = host.preview("public").unwrap();
            match scenario {
                "drift" => host.row(SELECTED)["patterns_allowed"] = json!([pins()[0]]),
                "route" => plan["changes"][0]["path"] = json!("user/repos"),
                "boolean" => plan["changes"][0]["body"]["github_owned_allowed"] = json!(0),
                "patterns" => plan["changes"][0]["body"]["patterns_allowed"] = json!(["*"]),
                _ => unreachable!(),
            }
            let error =
                apply_one(&mut host, REPO, &pins(), "public", &plan, Host::write).unwrap_err();
            assert!(error.to_string().contains("fresh preview"), "{scenario}");
            assert!(host.writes.is_empty(), "{scenario}");
        }
    }

    #[test]
    fn ignored_write_or_unrelated_drift_fails_readback() {
        for drift in [WORKFLOW, SELECTED] {
            let mut host = Host::new();
            host.row(WORKFLOW)["default_workflow_permissions"] = json!("write");
            host.row(SELECTED)["patterns_allowed"] = json!([]);
            let plan = host.preview("private").unwrap();
            let error = apply_one(
                &mut host,
                REPO,
                &pins(),
                "private",
                &plan,
                |host, change| {
                    host.write(change)?;
                    if drift.0 == WORKFLOW.0 {
                        host.row(WORKFLOW)["default_workflow_permissions"] = json!("write");
                    } else {
                        host.row(SELECTED)["patterns_allowed"] = json!([pins()[0]]);
                    }
                    Ok(())
                },
            )
            .unwrap_err();
            assert!(error.to_string().contains("readback"), "{error:#}");
            assert_eq!(host.writes, [plan["changes"][0].clone()]);
        }
    }

    #[test]
    fn lost_response_requires_observation_before_retry() {
        let mut host = Host::new();
        host.row(APPROVAL)["approval_policy"] = json!("first_time_contributors");
        let plan = host.preview("public").unwrap();
        let error = apply_one(&mut host, REPO, &pins(), "public", &plan, |host, change| {
            host.write(change)?;
            bail!("Lost response")
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "Lost response");
        assert!(apply_one(&mut host, REPO, &pins(), "public", &plan, Host::write).is_err());
        assert_eq!(host.preview("public").unwrap()["changes"], json!([]));
        assert_eq!(host.writes, [plan["changes"][0].clone()]);
    }
}
