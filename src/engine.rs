//! Exercise the library after seeding, using an injected host and synthetic policy.
use std::collections::BTreeSet;

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

use crate::{actions, config, rules, workflow, ReadApi};

fn id(row: &Value) -> Result<u64> {
    row["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("Expected a positive integer ID")
}

fn identity(actor: &Value, expected: &Value) -> Result<()> {
    ensure!(
        id(actor)? == id(expected)? && actor["login"] == expected["login"],
        "Account identity mismatch"
    );
    Ok(())
}

fn resembles(actor: &Value, expected: &Value) -> bool {
    actor["id"] == expected["id"]
        || actor["login"]
            .as_str()
            .zip(expected["login"].as_str())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn repository(data: &Value, full: &str, owner: &Value, target: &Value) -> Result<()> {
    identity(&data["owner"], owner)?;
    ensure!(
        data["owner"]["type"] == "User"
            && data["full_name"] == full
            && id(data)? == id(target)?
            && data["permissions"]["admin"] == true
            && data["visibility"] == target["visibility"]
            && data["default_branch"] == "main"
            && ["fork", "archived", "disabled"]
                .iter()
                .all(|k| data[*k] == false),
        "Expected the approved personal repository, visibility, ID and main default"
    );
    Ok(())
}

fn invitation(row: &Value, full: &str, rid: u64, machine: &Value) -> Result<u64> {
    identity(&row["invitee"], machine)?;
    ensure!(
        id(&row["repository"])? == rid
            && row["repository"]["full_name"] == full
            && row["permissions"] == "write"
            && row.get("expired").is_none_or(|v| v == false),
        "Invitation identity, target or role mismatch"
    );
    id(row)
}

fn access(api: &mut dyn ReadApi, full: &str, rid: u64, policy: &Value) -> Result<Value> {
    let machine = &policy["machine"];
    let owner = &policy["owner"];
    let login = machine["login"].as_str().context("Missing machine login")?;
    let user = api.get(&format!("users/{login}"))?;
    identity(&user, machine)?;
    ensure!(user["type"] == "User", "Expected a machine user");

    let base = format!("repos/{full}");
    let actors = api.get(&format!("{base}/collaborators"))?;
    let mut seen = BTreeSet::new();
    let mut roles = Vec::new();
    let mut granted = false;
    for actor in actors
        .as_array()
        .context("Cannot verify repository collaborators")?
    {
        let actor_id = id(actor)?;
        ensure!(seen.insert(actor_id), "Ambiguous collaborator ID");
        let login = actor["login"]
            .as_str()
            .filter(|v| !v.is_empty())
            .context("Missing collaborator login")?;
        let role = actor["role_name"]
            .as_str()
            .context("Missing collaborator role")?;
        let perms = &actor["permissions"];
        if resembles(actor, owner) {
            identity(actor, owner)?;
            ensure!(
                perms["admin"] == true,
                "Cannot confirm owner administration"
            );
        } else if resembles(actor, machine) {
            identity(actor, machine)?;
            ensure!(
                !granted
                    && role == "write"
                    && perms["push"] == true
                    && perms["admin"] == false
                    && perms["maintain"] == false,
                "Machine must have ordinary write access only"
            );
            granted = true;
        } else {
            ensure!(
                matches!(role, "read" | "triage")
                    && ["push", "admin", "maintain"]
                        .iter()
                        .all(|k| perms[*k] == false),
                "Unexpected additional writer. Review access first"
            );
        }
        roles.push((actor_id, login, role));
    }
    roles.sort_unstable();
    let invites = api.get(&format!("{base}/invitations"))?;
    let mut pending = Vec::new();
    for row in invites
        .as_array()
        .context("Cannot verify repository invitations")?
    {
        if resembles(&row["invitee"], machine) {
            pending.push(invitation(row, full, rid, machine)?);
        } else {
            ensure!(
                matches!(row["permissions"].as_str(), Some("read" | "triage")),
                "Unreviewed pending writer"
            );
        }
    }
    ensure!(
        pending.len() <= 1 && (pending.is_empty() || !granted),
        "Conflicting machine invitations"
    );
    let keys = api.get(&format!("{base}/keys"))?;
    let mut key_ids = Vec::new();
    for key in keys.as_array().context("Cannot verify deploy keys")? {
        ensure!(
            key["read_only"] == true,
            "Review Settings > Deploy keys. Expected read-only keys"
        );
        key_ids.push(id(key)?);
    }
    key_ids.sort_unstable();
    Ok(
        json!({"collaborators":roles,"pending":pending,"granted":granted,"read_only_deploy_key_ids":key_ids}),
    )
}

pub fn plan(api: &mut dyn ReadApi, policy: &Value, request: &Value, now: i64) -> Result<Value> {
    config::seed::validate_pair(request, policy)?;
    let item = &request["repositories"][0];
    let name = item["name"].as_str().context("Missing repository name")?;
    let target = &policy["targets"][name];
    let owner = &policy["owner"];
    let full = format!(
        "{}/{name}",
        owner["login"].as_str().context("Missing owner login")?
    );
    let base = format!("repos/{full}");
    let data = api
        .get(&base)
        .with_context(|| format!("Cannot inspect the approved repository {full}"))?;
    repository(&data, &full, owner, target)?;
    let branch = api.get(&format!("{base}/branches/main"))?;
    let sha = branch["commit"]["sha"]
        .as_str()
        .filter(|s| {
            matches!(s.len(), 40 | 64)
                && s.bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
        .context("Unexpected main commit")?;
    let rights = access(api, &full, id(target)?, policy)?;
    let visibility = item["visibility"].as_str().context("Missing visibility")?;
    let controls = actions::inspect_actions(api, &full, &policy["actions"], visibility)?;
    let ci = workflow::evidence(api, &full, sha, target)?;
    let mut layers =
        rules::inspect_rules(api, &full, id(owner)?, &ci["checks"], &target["rulesets"])?;
    let changes = layers
        .as_object_mut()
        .and_then(|o| o.remove("changes"))
        .context("Missing ruleset changes")?;
    if changes
        .as_array()
        .context("Invalid ruleset changes")?
        .iter()
        .any(|change| {
            change["body"]["rules"]
                .as_array()
                .is_some_and(|rs| rs.iter().any(|r| r["type"] == "required_status_checks"))
        })
    {
        workflow::recent(&ci, now)?;
    }
    Ok(
        json!({"repository":full,"id":id(target)?,"head":sha,"visibility":visibility,"access":rights,
        "actions":controls,"rules":layers,"ci":ci,"changes":changes}),
    )
}

fn same(actual: &Value, expected: &Value) -> Result<()> {
    ensure!(actual == expected, "State changed. Review a fresh preview");
    Ok(())
}

fn unrelated(state: &Value, rid: u64) -> Result<Value> {
    let inventory = state["inventory"].as_array().context("Missing inventory")?;
    let observed = state["observed"]
        .as_object()
        .context("Missing observed rules")?;
    let others = |v: &&Value| v["id"].as_u64() != Some(rid);
    Ok(json!([
        inventory.iter().filter(others).collect::<Vec<_>>(),
        observed.values().filter(others).collect::<Vec<_>>()
    ]))
}

fn validate_transition(old: &Value, new: &Value, change: &Value) -> Result<()> {
    let remaining = old["changes"]
        .as_array()
        .and_then(|cs| cs.get(1..))
        .context("Missing approved change")?;
    same(&new["changes"], &json!(remaining))?;
    let mut expected = old.clone();
    expected["rules"] = new["rules"].clone();
    expected["changes"] = new["changes"].clone();
    same(new, &expected)?;
    let body = &change["body"];
    let mut matches = new["rules"]["observed"]
        .as_object()
        .context("Missing observed rules")?
        .values()
        .filter(|v| v["name"] == body["name"]);
    let detail = matches
        .next()
        .context("Changed rule cannot be identified")?;
    ensure!(matches.next().is_none(), "Changed rule is ambiguous");
    rules::verify_body(detail, body)?;
    let rid = id(detail)?;
    if change["method"] == "PUT" {
        ensure!(
            change["path"]
                .as_str()
                .is_some_and(|s| s.ends_with(&format!("/{rid}"))),
            "Ruleset ID changed"
        );
    }
    same(
        &unrelated(&old["rules"], rid)?,
        &unrelated(&new["rules"], rid)?,
    )
}

/// Mutation receives a live-verified change after the identity, head and guard checks.
/// On an ambiguous response the caller must inspect a fresh plan before retrying.
#[allow(clippy::too_many_arguments)]
pub fn apply<A: ReadApi>(
    api: &mut A,
    policy: &Value,
    request: &Value,
    preview: &Value,
    mut now: impl FnMut() -> i64,
    mut guard: impl FnMut() -> Result<()>,
    mut record: impl FnMut(&str, &Value) -> Result<()>,
    mut mutate: impl FnMut(&mut A, &Value) -> Result<()>,
) -> Result<Value> {
    let mut current = preview.clone();
    let recheck = |api: &mut A,
                   expected: &Value,
                   guard: &mut dyn FnMut() -> Result<()>,
                   now: i64|
     -> Result<()> {
        guard()?;
        same(&plan(api, policy, request, now)?, expected)?;
        guard()
    };
    recheck(api, &current, &mut guard, now())?;
    let full = preview["repository"]
        .as_str()
        .context("Missing reviewed repository")?;
    let visibility = preview["visibility"]
        .as_str()
        .context("Missing reviewed visibility")?;
    let name = request["repositories"][0]["name"]
        .as_str()
        .context("Missing repository name")?;
    let target = &policy["targets"][name];
    let base = format!("repos/{full}");
    let mut checked_write = |api: &mut A, change: &Value, guard: &mut dyn FnMut() -> Result<()>| {
        repository(&api.get(&base)?, full, &policy["owner"], target)?;
        same(
            &api.get(&format!("{base}/branches/main"))?["commit"]["sha"],
            &preview["head"],
        )?;
        guard()?;
        mutate(api, change)
    };
    for change in preview["actions"]["changes"]
        .as_array()
        .context("Missing reviewed Actions changes")?
    {
        same(&current["actions"]["changes"][0], change)?;
        record("attempt", change)?;
        current["actions"] = actions::apply_one(
            api,
            full,
            &policy["actions"],
            visibility,
            &current["actions"],
            |api, approved| checked_write(api, approved, &mut guard),
        )?;
        recheck(api, &current, &mut guard, now())?;
        record("verified", change)?;
    }
    if current["actions"]["changes"].get(0).is_some() {
        return Ok(current);
    }
    while let Some(change) = current["changes"].get(0) {
        record("attempt", change)?;
        checked_write(api, change, &mut guard)?;
        let after = plan(api, policy, request, now())?;
        validate_transition(&current, &after, change)?;
        guard()?;
        record("verified", change)?;
        current = after;
        if current["changes"].get(0).is_some() {
            recheck(api, &current, &mut guard, now())?;
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct Fixture(BTreeMap<String, Value>);
    impl ReadApi for Fixture {
        fn get(&mut self, path: &str) -> Result<Value> {
            self.0
                .get(path)
                .cloned()
                .with_context(|| format!("Unexpected read {path}"))
        }
    }

    fn access_fixture() -> (Fixture, Value) {
        let policy =
            json!({"owner":{"login":"Example","id":11},"machine":{"login":"Builder","id":12}});
        let mut host = BTreeMap::new();
        host.insert(
            "users/Builder".into(),
            json!({"login":"Builder","id":12,"type":"User"}),
        );
        for route in ["collaborators", "invitations", "keys"] {
            host.insert(format!("repos/Example/Notes/{route}"), json!([]));
        }
        (Fixture(host), policy)
    }

    #[test]
    fn exact_invitation_and_only_deploy_key_ids_are_recorded() {
        let (mut api, policy) = access_fixture();
        let invitations = "repos/Example/Notes/invitations";
        let invite = json!({"invitee":policy["machine"],"repository":{"id":21,"full_name":"Example/Notes"},
            "permissions":"write","id":51});
        api.0.insert(invitations.into(), json!([invite]));
        api.0.insert(
            "repos/Example/Notes/keys".into(),
            json!([{"id":71,"read_only":true,"key":"fixture"}]),
        );
        let rights = access(&mut api, "Example/Notes", 21, &policy).unwrap();
        assert_eq!(
            rights,
            json!({"collaborators":[],"granted":false,"pending":[51],"read_only_deploy_key_ids":[71]})
        );
        for (field, bad) in [
            ("id", json!(51.0)),
            ("repository", json!({"id":22,"full_name":"Example/Notes"})),
            ("expired", Value::Null),
            ("permissions", json!("admin")),
        ] {
            let mut changed = invite.clone();
            changed[field] = bad;
            api.0.insert(invitations.into(), json!([changed]));
            assert!(
                access(&mut api, "Example/Notes", 21, &policy).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn collaborator_alias_and_machine_elevation_fail_closed() {
        let (mut api, policy) = access_fixture();
        let route = "repos/Example/Notes/collaborators";
        let actor = json!({"id":12,"login":"Builder","role_name":"write","permissions":{"admin":false,"push":true,"maintain":false}});
        api.0.insert(route.into(), json!([actor]));
        assert_eq!(
            access(&mut api, "Example/Notes", 21, &policy).unwrap()["granted"],
            true
        );
        for other in [
            json!({"id":13,"login":"builder","role_name":"read","permissions":{"admin":false,"push":false,"maintain":false}}),
            json!({"id":12,"login":"Builder","role_name":"write","permissions":{"admin":false,"push":true,"maintain":true}}),
        ] {
            api.0.insert(route.into(), json!([other]));
            assert!(access(&mut api, "Example/Notes", 21, &policy).is_err());
        }
    }

    #[test]
    fn transition_accepts_readback_and_rejects_unrelated_drift_or_id_substitution() {
        let change = json!({"method":"PUT","path":"repos/Example/Notes/rulesets/103","body":{"name":"Updates","rules":[{"type":"update"}]}});
        let pr = json!({"id":101,"name":"Reviews","version":1});
        let updates = json!({"id":103,"name":"Updates","rules":[{"type":"update"}]});
        let mut old = json!({"head":"abc","changes":[change],
            "rules":{"inventory":[{"id":101},{"id":103}],"observed":{"pr":pr,"updates":updates}}});
        old["rules"]["observed"]["updates"]["rules"] = json!([]);
        let mut new = old.clone();
        new["changes"] = json!([]);
        new["rules"]["observed"]["updates"] = updates;
        validate_transition(&old, &new, &change).unwrap();
        for (pointer, bad) in [
            ("/head", json!("def")),
            ("/rules/observed/pr/version", json!(2)),
            ("/rules/observed/updates/id", json!(104)),
            ("/rules/observed/updates/rules", json!([])),
        ] {
            let mut drift = new.clone();
            *drift.pointer_mut(pointer).unwrap() = bad;
            assert!(
                validate_transition(&old, &drift, &change).is_err(),
                "{pointer}"
            );
        }
    }

    #[test]
    fn invalid_policy_fails_before_records_writes_or_host_reads() {
        struct NoReads;
        impl ReadApi for NoReads {
            fn get(&mut self, path: &str) -> Result<Value> {
                panic!("unexpected read {path}")
            }
        }
        let mut api = NoReads;
        assert!(apply(
            &mut api,
            &Value::Null,
            &Value::Null,
            &json!({}),
            || 1,
            || Ok(()),
            |_, _| panic!("unexpected record"),
            |_, _| panic!("unexpected mutation")
        )
        .is_err());
    }
}
