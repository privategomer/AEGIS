//! Test-only request and policy for a repository immediately after seeding.
//! Its read-only profile exercises preservation and drift in a synthetic home.
//! It defines no system setup defaults or production policy format.
use super::*;

const TARGET_FIELDS: &[&str] = &[
    "visibility",
    "profile",
    "id",
    "workflow",
    "sha256",
    "checks",
    "rulesets",
];
static REPOSITORY_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._-]{0,99}\z").unwrap());
static ACTOR_LOGIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9-]{0,38}\z").unwrap());
static WORKFLOW_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9_-][A-Za-z0-9._-]*\.ya?ml\z").unwrap());
static WORKFLOW_DIGEST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[a-f0-9]{64}\z").unwrap());
pub(crate) fn validate_name(name: &str) -> Result<()> {
    let lower = name.to_ascii_lowercase();
    ensure!(
        REPOSITORY_NAME.is_match(name)
            && !lower.ends_with(".git")
            && !name.contains("..")
            && !name.ends_with('.'),
        "name={name:?}, expected a simple repository name without traversal or a .git suffix"
    );
    Ok(())
}

fn validate_profile(object: &Map<String, Value>) -> Result<()> {
    ensure!(
        matches!(object["visibility"].as_str(), Some("private" | "public")),
        "visibility must be public or private"
    );
    ensure!(
        object["profile"].as_str() == Some("existing"),
        "profile={}, expected existing in the post-seed fixture",
        object["profile"]
    );
    Ok(())
}

/// Validate the strict version 1 schema for a single existing repository request.
pub fn validate_request(raw: &Value) -> Result<()> {
    let request = exact(raw, "request", &["version", "repositories"])?;
    ensure!(
        request["version"].as_u64() == Some(1),
        "Expected request version 1"
    );
    let items = request["repositories"]
        .as_array()
        .context("Expected one existing repository")?;
    ensure!(items.len() == 1, "Expected one existing repository");
    let item = exact(
        &items[0],
        "repositories[]",
        &["name", "visibility", "profile"],
    )?;
    validate_name(
        item["name"]
            .as_str()
            .context("Repository name must be a string")?,
    )?;
    validate_profile(item)
}

fn validate_project(raw: &Value) -> Result<()> {
    const EXPECTED: &str = "project must be a canonical absolute directory outside Git";
    let path = raw.as_str().context(EXPECTED)?;
    // The policy checks path spelling. Filesystem and Git boundaries belong to local setup.
    let relative = path
        .strip_prefix("//")
        .or_else(|| path.strip_prefix('/'))
        .context(EXPECTED)?;
    ensure!(
        !NONPRINTABLE.is_match(path)
            && (relative.is_empty()
                || relative
                    .split('/')
                    .all(|part| !matches!(part, "" | "." | ".."))),
        EXPECTED
    );
    Ok(())
}

pub(crate) fn validate_settings(raw: &Value) -> Result<()> {
    let settings = exact(raw, "codex", &["sandbox_mode", "approval_policy"])?;
    for (field, choices) in [
        ("sandbox_mode", &["read-only"][..]),
        ("approval_policy", &["on-request", "untrusted"][..]),
    ] {
        ensure!(
            settings[field]
                .as_str()
                .is_some_and(|value| choices.contains(&value)),
            "codex.{field}={}, expected one of {}",
            settings[field],
            choices.join(", ")
        );
    }
    Ok(())
}

fn actor<'a>(raw: &'a Value, field: &str) -> Result<(&'a str, u64)> {
    let object = exact(raw, field, &["login", "id"])?;
    let login = object["login"]
        .as_str()
        .filter(|login| ACTOR_LOGIN.is_match(login))
        .with_context(|| format!("{field}.login must be a valid GitHub account login"))?;
    Ok((login, positive_id(&object["id"], &format!("{field}.id"))?))
}

fn validate_target(raw: &Value) -> Result<()> {
    let mut keys = TARGET_FIELDS.to_vec();
    if let Some(source_pr) = raw.get("source_pr") {
        positive_id(source_pr, "source_pr")?;
        keys.push("source_pr");
        if let Some(source_run) = raw.get("source_run") {
            positive_id(source_run, "source_run")?;
            keys.push("source_run");
        }
    }
    let target = exact(raw, "targets[]", &keys)?;
    validate_profile(target)?;
    positive_id(&target["id"], "targets[].id")?;
    ensure!(
        target["workflow"]
            .as_str()
            .is_some_and(|name| WORKFLOW_NAME.is_match(name))
            && target["sha256"]
                .as_str()
                .is_some_and(|digest| WORKFLOW_DIGEST.is_match(digest)),
        "Pin the reviewed workflow filename and lowercase SHA-256 digest"
    );
    validate_rulesets(&target["rulesets"])?;
    validate_checks(&target["checks"])
}

/// Validate the strict version 2 schema for an independently trusted adoption policy.
pub fn validate_policy(raw: &Value) -> Result<()> {
    let policy = exact(
        raw,
        "policy",
        &[
            "version", "owner", "machine", "targets", "project", "codex", "actions",
        ],
    )?;
    ensure!(
        policy["version"].as_u64() == Some(2),
        "Expected Setup policy version 2. Review older provisioning policies separately"
    );
    validate_project(&policy["project"])?;
    validate_settings(&policy["codex"])?;
    validate_actions(&policy["actions"])?;
    let (owner, owner_id) = actor(&policy["owner"], "owner")?;
    let (machine, machine_id) = actor(&policy["machine"], "machine")?;
    ensure!(
        owner_id != machine_id && !owner.eq_ignore_ascii_case(machine),
        "Owner and machine must be different accounts"
    );
    let targets = policy["targets"]
        .as_object()
        .context("Approve exactly one existing target")?;
    ensure!(targets.len() == 1, "Approve exactly one existing target");
    for (name, target) in targets {
        validate_name(name)?;
        validate_target(target)?;
    }
    Ok(())
}

/// Verify that both documents are valid and the request matches the policy's exact target.
pub fn validate_pair(request: &Value, policy: &Value) -> Result<()> {
    validate_policy(policy)?;
    validate_request(request)?;
    let item = &request["repositories"][0];
    let name = item["name"]
        .as_str()
        .context("Repository name must be a string")?;
    ensure!(
        policy["targets"].get(name).is_some_and(|target| {
            target["profile"] == item["profile"] && target["visibility"] == item["visibility"]
        }),
        "Request does not match the approved target, profile and visibility"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NAME: &str = "FieldNotes";

    fn request_fixture() -> Value {
        json!({"version": 1, "repositories": [{"name": NAME, "visibility": "private", "profile": "existing"}]})
    }

    fn policy_fixture() -> Value {
        json!({
            "version": 2,
            "owner": {"login": "SampleOwner", "id": 11},
            "machine": {"login": "sample-machine", "id": 12},
            "project": "/home/example/Field Notes",
            "codex": {"sandbox_mode": "read-only", "approval_policy": "on-request"},
            "actions": [format!("example/build@{}", "a".repeat(40))],
            "targets": {NAME: {
                "id": 101, "visibility": "private", "profile": "existing", "workflow": "ci.yml",
                "sha256": "a".repeat(64), "rulesets": {},
                "checks": [{"context": "Tests", "integration_id": 801}]
            }}
        })
    }

    fn change(raw: &mut Value, pointer: &str, value: Value) {
        *raw.pointer_mut(pointer).unwrap() = value;
    }

    #[test]
    fn real_json_pair_passes_and_target_or_visibility_drift_fails() {
        let request = decode_json(&serde_json::to_vec(&request_fixture()).unwrap()).unwrap();
        let mut policy = decode_json(&serde_json::to_vec(&policy_fixture()).unwrap()).unwrap();
        validate_pair(&request, &policy).unwrap();

        for (pointer, value) in [
            ("/repositories/0/name", json!("Other")),
            ("/repositories/0/name", json!("fieldnotes")),
            ("/repositories/0/visibility", json!("public")),
            ("/repositories/0/profile", json!("python")),
        ] {
            let mut changed = request.clone();
            change(&mut changed, pointer, value);
            assert!(validate_pair(&changed, &policy).is_err(), "{changed}");
        }

        let mut public = request.clone();
        public["repositories"][0]["visibility"] = json!("public");
        policy["targets"][NAME]["visibility"] = json!("public");
        validate_pair(&public, &policy).unwrap();
        assert!(validate_pair(&request, &policy).is_err());
    }

    #[test]
    fn duplicate_keys_are_rejected_at_every_depth_and_after_unescaping() {
        for bad in [
            r#"{"version":1,"version":1}"#,
            r#"{"repositories":[{"name":"Other","name":"FieldNotes"}]}"#,
            r#"{"targets":{"FieldNotes":{"checks":[[{"integration_id":1,"integration_id":2}]]}}}"#,
            r#"{"id":1,"\u0069d":2}"#,
        ] {
            let error = decode_json(bad.as_bytes()).unwrap_err();
            assert!(error.to_string().contains("duplicate"), "{error}");
        }
        let disjoint = br#"[{"id": 1}, {"id": 2, "nested": {"id": 3}}]"#;
        assert!(decode_json(disjoint).is_ok());
    }

    #[test]
    fn json_decoding_bounds_size_and_rejects_trailing_or_invalid_data() {
        let mut bytes = b"{}".to_vec();
        bytes.resize(JSON_LIMIT, b' ');
        assert_eq!(decode_json(&bytes).unwrap(), json!({}));
        bytes.push(b' ');
        assert!(decode_json(&bytes)
            .unwrap_err()
            .to_string()
            .contains("1 MiB"));
        assert_eq!(decode_json(b"\xef\xbb\xbf{}").unwrap(), json!({}));
        for bad in [
            b"".as_slice(),
            b"{} {}",
            b"{}\ntrue",
            b"[NaN]",
            b"{\"x\":\"\xff\"}",
            b"\xff\xfe{\0}\0",
            b"{\"x\":true,}",
            b"{\"x\":}",
        ] {
            assert!(decode_json(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn request_can_only_define_one_named_existing_target() {
        let request = request_fixture();
        let item = request["repositories"][0].clone();
        for (pointer, values) in [
            (
                "/version",
                vec![
                    json!(0),
                    json!(2),
                    json!(1.0),
                    json!(true),
                    json!("1"),
                    Value::Null,
                ],
            ),
            (
                "/repositories",
                vec![
                    json!([]),
                    json!([&item, &item]),
                    item.clone(),
                    json!([null]),
                    json!(["FieldNotes"]),
                ],
            ),
            (
                "/repositories/0/name",
                vec![
                    Value::Null,
                    json!(42),
                    json!(""),
                    json!("."),
                    json!(".."),
                    json!("org/repo"),
                    json!("../other"),
                    json!(r"..\other"),
                    json!("a%2Fb"),
                    json!("name?ref=other"),
                    json!("a#b"),
                    json!("name\n"),
                    json!("a\0b"),
                    json!("--help"),
                    json!("FieldNotes.GIT"),
                    json!("a."),
                    json!("a".repeat(101)),
                ],
            ),
            (
                "/repositories/0/visibility",
                vec![json!("internal"), Value::Null, json!([])],
            ),
            (
                "/repositories/0/profile",
                vec![json!("python"), Value::Null, json!(false)],
            ),
        ] {
            for rejected in values {
                let mut changed = request.clone();
                change(&mut changed, pointer, rejected);
                assert!(validate_request(&changed).is_err(), "{changed}");
            }
        }
        for key in ["name", "visibility", "profile"] {
            let mut changed = request.clone();
            changed["repositories"][0]
                .as_object_mut()
                .unwrap()
                .remove(key);
            assert!(validate_request(&changed).is_err(), "missing {key}");
        }
        for key in [
            "owner",
            "owner_id",
            "machine",
            "selector",
            "token",
            "host",
            "template",
            "workflow",
            "checks",
            "bypass_actors",
            "policy",
            "apply",
            "command",
        ] {
            let mut changed = request.clone();
            changed[key] = json!("unexpected");
            assert!(validate_request(&changed).is_err(), "root {key}");
            let mut changed = request.clone();
            changed["repositories"][0][key] = json!("unexpected");
            assert!(validate_request(&changed).is_err(), "repository {key}");
        }
        let mut max_name = request;
        max_name["repositories"][0]["name"] = json!("a".repeat(100));
        validate_request(&max_name).unwrap();
    }

    #[test]
    fn policy_requires_strict_versions_independent_actors_and_numeric_ids() {
        let fixture = policy_fixture();
        for version in [json!(1), json!(2.0), json!("2"), json!(true), Value::Null] {
            let mut policy = fixture.clone();
            policy["version"] = version;
            assert!(validate_policy(&policy).is_err());
        }
        for (key, value) in [
            ("login", json!("SAMPLEOWNER")),
            ("login", json!("-machine")),
            ("login", json!("a".repeat(40))),
            ("id", json!(11)),
            ("selector", json!("other")),
        ] {
            let mut policy = fixture.clone();
            policy["machine"][key] = value;
            assert!(validate_policy(&policy).is_err(), "{}", policy["machine"]);
        }
        for pointer in [
            "/owner/id",
            "/machine/id",
            "/targets/FieldNotes/id",
            "/targets/FieldNotes/checks/0/integration_id",
        ] {
            for value in [
                b"18446744073709551616".as_slice(),
                b"true",
                b"0",
                b"-1",
                b"1.0",
                b"1e0",
                b"\"77\"",
                b"null",
            ] {
                let mut policy = fixture.clone();
                change(&mut policy, pointer, decode_json(value).unwrap());
                assert!(
                    validate_policy(&policy).is_err(),
                    "{pointer} accepted {value:?}"
                );
            }
        }
        let mut max_id = fixture.clone();
        max_id["targets"][NAME]["id"] = decode_json(b"18446744073709551615").unwrap();
        validate_policy(&max_id).unwrap();
        let mut wrong = fixture.clone();
        wrong["targets"]["Another"] = wrong["targets"][NAME].clone();
        assert!(validate_policy(&wrong).is_err());
        let mut wrong = fixture.clone();
        wrong["unexpected"] = json!(true);
        assert!(validate_policy(&wrong).is_err());
        let mut wrong = fixture;
        wrong["targets"][NAME]["unexpected"] = json!(true);
        assert!(validate_policy(&wrong).is_err());
    }

    #[test]
    fn source_run_requires_source_pr_and_both_require_positive_integer_ids() {
        let mut policy = policy_fixture();
        policy["targets"][NAME]["source_pr"] = json!(7);
        validate_policy(&policy).unwrap();
        policy["targets"][NAME]["source_run"] = json!(70);
        validate_policy(&policy).unwrap();
        for key in ["source_pr", "source_run"] {
            for value in [json!(true), json!(7.0), json!(0), Value::Null] {
                let mut bad = policy.clone();
                bad["targets"][NAME][key] = value;
                assert!(validate_policy(&bad).is_err(), "{key}");
            }
        }
        policy["targets"][NAME]
            .as_object_mut()
            .unwrap()
            .remove("source_pr");
        assert!(validate_policy(&policy).is_err());
    }

    #[test]
    fn project_path_spelling_and_local_preferences_keep_the_policy_boundary() {
        let fixture = policy_fixture();
        for path in [
            "/",
            "//",
            "/home/example/Field Notes",
            "//another/path",
            "/home/example/Équipe",
        ] {
            let mut policy = fixture.clone();
            policy["project"] = json!(path);
            policy["codex"]["approval_policy"] = json!("untrusted");
            validate_policy(&policy).unwrap();
        }
        for path in [
            "relative",
            "/home//example",
            "/home/./example",
            "/home/../example",
            "/home/example/",
            "///home",
            "/home/ex\n",
            "/home/ex\u{200d}",
            "/home/ex\u{00a0}",
        ] {
            let mut policy = fixture.clone();
            policy["project"] = json!(path);
            assert!(validate_policy(&policy).is_err(), "{path:?}");
        }
        for (key, value) in [
            ("sandbox_mode", "workspace-write"),
            ("approval_policy", "never"),
            ("web_search", "disabled"),
        ] {
            let mut policy = fixture.clone();
            policy["codex"][key] = json!(value);
            assert!(validate_policy(&policy).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn action_references_must_have_unique_full_commit_pins() {
        let fixture = policy_fixture();
        let commit = "a".repeat(40);
        let mut valid = fixture.clone();
        valid["actions"] = json!([format!("Example/Build/.github/workflows/ci.yaml@{commit}")]);
        validate_policy(&valid).unwrap();
        for actions in [
            json!([]),
            json!("example/build@v1"),
            json!([null]),
            json!(["example/build@v1"]),
            json!([format!("example/*@{commit}")]),
            json!([format!("example/repo/../ci@{commit}")]),
            json!([format!("example/./ci@{commit}")]),
            json!([format!("example/build@{commit}\n")]),
            json!([format!("example/build@{}", "a".repeat(39))]),
            json!([format!("example/build@{}", "A".repeat(40))]),
            json!([
                format!("example/build@{commit}"),
                format!("Example/BUILD@{commit}")
            ]),
        ] {
            let mut policy = fixture.clone();
            policy["actions"] = actions;
            assert!(validate_policy(&policy).is_err(), "{}", policy["actions"]);
        }
    }

    #[test]
    fn policy_rejects_unpinned_checks_and_invalid_workflow_or_ruleset_records() {
        let fixture = policy_fixture();
        let mut valid = fixture.clone();
        valid["targets"][NAME]["workflow"] = json!("review.ci.yaml");
        valid["targets"][NAME]["rulesets"] = json!({"ci": 78, "updates": 79});
        validate_policy(&valid).unwrap();
        for (key, value) in [
            ("rulesets", json!({"pr": 11, "ci": 12, "updates": 12})),
            ("rulesets", json!({"required": 11})),
            ("rulesets", json!({"pr": true})),
            ("workflow", json!("../ci.yml")),
            ("workflow", json!("ci.yml\n")),
            ("sha256", json!("")),
            ("sha256", json!("A".repeat(64))),
            ("checks", json!([])),
            ("checks", json!([{"context":"Tests"}])),
            (
                "checks",
                json!([{"context":"Tests","integration_id":801,"provider":"fallback"}]),
            ),
        ] {
            let mut policy = fixture.clone();
            policy["targets"][NAME][key] = value;
            assert!(
                validate_policy(&policy).is_err(),
                "{}",
                policy["targets"][NAME]
            );
        }
        for name in [
            "",
            " Tests",
            "Test\n",
            "Test\u{200b}",
            "Tests\u{00a0}",
            "Test\u{e000}",
        ] {
            let mut policy = fixture.clone();
            policy["targets"][NAME]["checks"][0]["context"] = json!(name);
            assert!(validate_policy(&policy).is_err(), "{name:?}");
        }
    }

    #[test]
    fn casefolded_duplicate_check_names_cannot_disagree_on_the_pinned_app() {
        let fixture = policy_fixture();
        for (left, right) in [
            ("Tests", "tests"),
            ("Straße", "STRASSE"),
            ("Σ", "ς"),
            ("Ꭰ", "ꭰ"),
        ] {
            let mut policy = fixture.clone();
            policy["targets"][NAME]["checks"] = json!([
                {"context": left, "integration_id": 801},
                {"context": right, "integration_id": 802}
            ]);
            assert!(validate_policy(&policy).is_err(), "{left:?}, {right:?}");
        }
        let mut valid = fixture;
        valid["targets"][NAME]["checks"] = json!([
            {"context": "I", "integration_id": 801}, {"context": "ı", "integration_id": 801}
        ]);
        validate_policy(&valid).unwrap();
    }
}
