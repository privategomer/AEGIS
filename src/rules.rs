//! Read-only planning and verification of the three main branch protection layers.

use crate::config::{validate_checks, validate_rulesets};
use crate::{NotFound, ReadApi};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const LAYERS: [&str; 3] = ["pr", "ci", "updates"];
const MAIN: &str = "refs/heads/main";

fn equal(key: &str, actual: &Value, expected: &Value) -> Result<()> {
    ensure!(actual == expected, "{key}={actual}, expected {expected}");
    Ok(())
}

fn records<'a>(key: &str, raw: &'a Value) -> Result<&'a Vec<Value>> {
    raw.as_array()
        .filter(|rows| rows.iter().all(Value::is_object))
        .with_context(|| format!("{key}={raw}, expected an array of objects"))
}

fn sorted_checks(raw: &Value) -> Result<Value> {
    validate_checks(raw)?;
    let mut rows = records("checks", raw)?.clone();
    rows.sort_by(|a, b| a["context"].as_str().cmp(&b["context"].as_str()));
    Ok(Value::Array(rows))
}

pub fn desired_rules(owner_id: u64, checks: &Value) -> Result<Value> {
    ensure!(
        owner_id > 0,
        "owner_id={owner_id}, expected a positive integer"
    );
    let layer = |name: &str, rules: Value, actors: Value| {
        json!({
            "name":name, "target":"branch", "enforcement":"active",
            "conditions":{"ref_name":{"include":[MAIN],"exclude":[]}},
            "rules":rules, "bypass_actors":actors
        })
    };
    Ok(json!({
        "pr":layer("Main pull requests and integrity",json!([
            {"type":"pull_request","parameters":{
                "required_approving_review_count":1, "dismiss_stale_reviews_on_push":true,
                "require_code_owner_review":false,"require_last_push_approval":false,
                "required_review_thread_resolution":false,"allowed_merge_methods":["merge","squash","rebase"]
            }},{"type":"deletion"},{"type":"non_fast_forward"}
        ]),json!([])),
        "ci":layer("Main required CI",json!([{"type":"required_status_checks","parameters":{
            "required_status_checks": sorted_checks(checks)?, "strict_required_status_checks_policy":true,
            "do_not_enforce_on_create":false
        }}]),json!([])),
        "updates":layer("Main owner updates",json!([{"type":"update","parameters":{"update_allows_fetch_and_merge":false}}]),
            json!([{"actor_type":"User","actor_id":owner_id,"bypass_mode":"exempt"}]))
    }))
}

fn kind(rule: &Value) -> Result<&str> {
    rule["type"]
        .as_str()
        .with_context(|| format!("type={}, expected a rule type", rule["type"]))
}

// Only normalize omitted GitHub defaults for comparison. Approved writes preserve the saved spelling.
fn parameters(rule: &Value) -> Result<Map<String, Value>> {
    let mut fields = match rule.get("parameters") {
        None => Map::new(),
        Some(raw) => raw
            .as_object()
            .with_context(|| format!("parameters={raw}, expected an object"))?
            .clone(),
    };
    match kind(rule)? {
        "pull_request" => {
            fields.entry("required_reviewers").or_insert(json!([]));
            fields
                .entry("require_extra_approval_for_unattributed_changes")
                .or_insert(json!(true));
            if let Some(raw) = fields.get_mut("allowed_merge_methods") {
                let mut methods = BTreeSet::new();
                for method in raw
                    .as_array()
                    .context("allowed_merge_methods must be an array")?
                {
                    let name = method.as_str().unwrap_or("");
                    ensure!(
                        matches!(name, "merge" | "squash" | "rebase")
                            && methods.insert(name.to_owned()),
                        "allowed_merge_methods={raw}, expected distinct merge methods"
                    );
                }
                ensure!(
                    !methods.is_empty(),
                    "allowed_merge_methods=[], expected one or more merge methods"
                );
                *raw = json!(methods);
            }
        }
        "required_status_checks" => {
            fields
                .entry("do_not_enforce_on_create")
                .or_insert(json!(false));
            let checks =
                sorted_checks(fields.get("required_status_checks").unwrap_or(&Value::Null))?;
            fields.insert("required_status_checks".into(), checks);
        }
        "update" => {
            fields
                .entry("update_allows_fetch_and_merge")
                .or_insert(json!(false));
        }
        _ => {}
    }
    Ok(fields)
}

fn normalized_rules(fields: &Value) -> Result<Vec<(String, Map<String, Value>)>> {
    let mut result = Vec::new();
    for rule in records("rules", &fields["rules"])? {
        result.push((kind(rule)?.to_owned(), parameters(rule)?));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}

pub fn verify_body(detail: &Value, body: &Value) -> Result<()> {
    for (key, expected) in body
        .as_object()
        .context("expected an approved ruleset body")?
    {
        if key == "rules" {
            ensure!(
                normalized_rules(detail)? == normalized_rules(body)?,
                "saved rules differ from approved rules"
            );
        } else {
            equal(key, &detail[key], expected)?;
        }
    }
    Ok(())
}

fn strengthened(layer: &str, detail: &Value, template: &Value) -> Result<Value> {
    let mut body = json!({});
    for key in template
        .as_object()
        .context("expected a ruleset template")?
        .keys()
    {
        body[key] = detail[key].clone();
    }
    let actors = &template["bypass_actors"];
    if layer == "updates" {
        let mut legacy = actors.clone();
        legacy[0]["bypass_mode"] = json!("always");
        if body["bypass_actors"] == legacy {
            body["bypass_actors"] = actors.clone();
        }
    }
    equal(
        &format!("{layer}.bypass_actors"),
        &body["bypass_actors"],
        actors,
    )?;
    let mut expected = BTreeMap::new();
    for rule in records("template rules", &template["rules"])? {
        expected.insert(kind(rule)?, rule);
    }
    let rules = body["rules"]
        .as_array_mut()
        .with_context(|| format!("{layer}.rules must be an array"))?;
    for rule in rules {
        let name = kind(rule)?.to_owned();
        let template_rule = expected.remove(name.as_str()).with_context(|| {
            format!("{layer}.rules contains unexpected or duplicate rule {name}")
        })?;
        ensure!(
            rule.as_object().is_some_and(|fields| fields
                .keys()
                .all(|k| matches!(k.as_str(), "type" | "parameters"))),
            "{layer}.rules[]={rule}, expected only type and parameters"
        );
        let params = parameters(rule)?;
        let defaults = parameters(template_rule)?;
        for key in params.keys() {
            ensure!(
                defaults.contains_key(key),
                "{layer}.{name}.{key} is unsupported"
            );
        }
        for (key, default) in &defaults {
            if default.is_boolean() {
                ensure!(
                    params.get(key).is_some_and(Value::is_boolean),
                    "{key}={:?}, expected true or false",
                    params.get(key)
                );
            }
        }
        match name.as_str() {
            "pull_request" => {
                for key in [
                    "required_reviewers",
                    "require_extra_approval_for_unattributed_changes",
                ] {
                    equal(key, &params[key], &defaults[key])?;
                }
                let count = &rule["parameters"]["required_approving_review_count"];
                ensure!(matches!(count.as_u64(),Some(0|1)),"required_approving_review_count={count}, expected 0 or 1; review stronger protections separately");
                rule["parameters"]["required_approving_review_count"] = json!(1);
                rule["parameters"]["dismiss_stale_reviews_on_push"] = json!(true);
            }
            "required_status_checks" => {
                for key in ["required_status_checks", "do_not_enforce_on_create"] {
                    equal(key, &params[key], &defaults[key])?;
                }
                rule["parameters"]["strict_required_status_checks_policy"] = json!(true);
            }
            "update" => equal(
                "update_allows_fetch_and_merge",
                &params["update_allows_fetch_and_merge"],
                &json!(false),
            )?,
            _ => {}
        }
    }
    ensure!(
        expected.is_empty(),
        "{layer}.rules missing required types {:?}",
        expected.keys()
    );
    Ok(body)
}

fn unrelated(api: &mut dyn ReadApi, base: &str, detail: &Value) -> Result<bool> {
    if detail["target"] == "tag" {
        return Ok(true);
    }
    if detail["target"] != "branch" {
        return Ok(false);
    }
    let selector = &detail["conditions"]["ref_name"];
    let (Some(includes), Some(excludes)) = (
        selector["include"].as_array(),
        selector["exclude"].as_array(),
    ) else {
        return Ok(false);
    };
    if includes.is_empty() {
        return Ok(false);
    }
    if excludes.iter().any(|v| v == MAIN) {
        return Ok(true);
    }
    for value in includes {
        if value == "~DEFAULT_BRANCH" {
            let info = api.get(base)?;
            if !info["default_branch"]
                .as_str()
                .is_some_and(|b| !b.is_empty() && b != "main")
            {
                return Ok(false);
            }
        } else {
            let literal = value.as_str().and_then(|s| s.strip_prefix("refs/heads/"));
            if value == MAIN
                || !literal.is_some_and(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
                })
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn inventory(
    api: &mut dyn ReadApi,
    repo: &str,
    base: &str,
    ids: &Value,
    desired: &Value,
) -> Result<(Vec<Value>, Value)> {
    let path = format!("{base}/rulesets");
    let raw = api.get(&path)?;
    let mut rows = records("rulesets", &raw)?.clone();
    let mut observed = json!({});
    let mut seen = BTreeSet::new();
    for summary in &rows {
        let rid = summary["id"].as_u64().filter(|v| *v > 0).with_context(|| {
            format!(
                "rulesets[].id={}, expected a positive integer",
                summary["id"]
            )
        })?;
        ensure!(
            seen.insert(rid),
            "rulesets[].id={rid}, expected a unique ruleset ID"
        );
        let detail = api.get(&format!("{path}/{rid}"))?;
        equal("id", &detail["id"], &summary["id"])?;
        for key in ["name", "target", "source_type", "source", "enforcement"] {
            if let Some(value) = summary.get(key) {
                equal(key, &detail[key], value)?;
            }
        }
        let pinned = LAYERS.into_iter().find(|layer| ids[*layer] == rid);
        if pinned.is_none() && unrelated(api, base, &detail)? {
            continue;
        }
        let name = detail["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .context("expected a nonempty ruleset name")?;
        let layer = pinned
            .or_else(|| {
                LAYERS
                    .into_iter()
                    .find(|layer| desired[*layer]["name"] == name)
            })
            .with_context(|| format!("main ruleset overlap: unreviewed ruleset {rid} {name}"))?;
        ensure!(
            observed.get(layer).is_none(),
            "main ruleset overlap: duplicate layer {layer}"
        );
        if let Some(id) = ids.get(layer) {
            equal(&format!("{layer}.id"), &detail["id"], id)?;
        }
        equal("source_type", &detail["source_type"], &json!("Repository"))?;
        equal("source", &detail["source"], &json!(repo))?;
        for key in ["target", "enforcement", "conditions"] {
            equal(key, &detail[key], &desired[layer][key])?;
        }
        observed[layer] = detail;
    }
    for layer in LAYERS {
        if let Some(id) = ids.get(layer) {
            equal(&format!("{layer}.id"), &observed[layer]["id"], id)?;
        }
    }
    rows.sort_by_key(|row| row["id"].as_u64());
    Ok((rows, observed))
}

fn effective(
    api: &mut dyn ReadApi,
    repo: &str,
    base: &str,
    observed: &Value,
) -> Result<Vec<Value>> {
    let mut expected = BTreeMap::new();
    for detail in observed
        .as_object()
        .context("expected observed layers")?
        .values()
    {
        let rid = detail["id"].as_u64().context("expected saved ruleset ID")?;
        for rule in records("rules", &detail["rules"])? {
            expected.insert((rid, kind(rule)?.to_owned()), parameters(rule)?);
        }
    }
    let raw = api.get(&format!("{base}/rules/branches/main"))?;
    let mut rows = records("effective rules", &raw)?.clone();
    for row in &rows {
        equal(
            "ruleset_source_type",
            &row["ruleset_source_type"],
            &json!("Repository"),
        )?;
        equal("ruleset_source", &row["ruleset_source"], &json!(repo))?;
        let rid = row["ruleset_id"]
            .as_u64()
            .context("expected effective ruleset ID")?;
        let name = kind(row)?;
        let saved = expected
            .remove(&(rid, name.to_owned()))
            .with_context(|| format!("unknown or duplicate effective rule {rid} {name}"))?;
        equal(
            &format!("effective {rid} {name}"),
            &Value::Object(parameters(row)?),
            &Value::Object(saved),
        )?;
    }
    ensure!(
        expected.is_empty(),
        "missing effective rules {:?}",
        expected.keys()
    );
    rows.sort_by(|a, b| {
        (a["ruleset_id"].as_u64(), a["type"].as_str())
            .cmp(&(b["ruleset_id"].as_u64(), b["type"].as_str()))
    });
    Ok(rows)
}

pub fn inspect_rules(
    api: &mut dyn ReadApi,
    repo: &str,
    owner_id: u64,
    checks: &Value,
    ids: &Value,
) -> Result<Value> {
    let (owner, name) = repo.split_once('/').context("repo must be Owner/Name")?;
    ensure!(
        !owner.is_empty()
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !matches!(name, "" | "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)),
        "repo={repo}, expected Owner/Name"
    );
    validate_rulesets(ids)?;
    let desired = desired_rules(owner_id, checks)?;
    let base = format!("repos/{repo}");
    match api.get(&format!("{base}/branches/main/protection")) {
        Ok(_) => bail!("Classic main protection overlaps rulesets, review it before setup"),
        Err(error) if error.is::<NotFound>() => {}
        Err(error) => return Err(error),
    }
    let (rows, observed) = inventory(api, repo, &base, ids, &desired)?;
    let mut changes = Vec::new();
    let mut observed_ids = json!({});
    for layer in LAYERS {
        let path = format!("{base}/rulesets");
        let Some(detail) = observed.get(layer) else {
            changes.push(json!({"method":"POST","path":path,"body":desired[layer]}));
            continue;
        };
        let body = strengthened(layer, detail, &desired[layer])?;
        if body
            .as_object()
            .context("expected writable fields")?
            .iter()
            .any(|(k, v)| detail.get(k) != Some(v))
        {
            equal(
                &format!("{layer}.id (explicit reviewed ID required)"),
                &ids[layer],
                &detail["id"],
            )?;
            changes
                .push(json!({"method":"PUT","path":format!("{path}/{}",detail["id"]),"body":body}));
        }
        observed_ids[layer] = detail["id"].clone();
    }
    let effective = effective(api, repo, &base, &observed)?;
    Ok(
        json!({"ids":observed_ids,"inventory":rows,"observed":observed,"effective":effective,"changes":changes}),
    )
}

pub fn verify_effective(
    api: &mut dyn ReadApi,
    repo: &str,
    owner_id: u64,
    checks: &Value,
    ids: &Value,
) -> Result<()> {
    let plan = inspect_rules(api, repo, owner_id, checks, ids)?;
    ensure!(
        plan["changes"] == json!([]),
        "Incomplete main protections on {repo}, inspect pending changes"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "Example/FieldNotes";
    const PATH: &str = "repos/Example/FieldNotes/rulesets";
    const ACTIVE: &str = "repos/Example/FieldNotes/rules/branches/main";

    struct Fixture(BTreeMap<String, Value>);
    impl ReadApi for Fixture {
        fn get(&mut self, path: &str) -> Result<Value> {
            self.0.get(path).cloned().ok_or_else(|| NotFound.into())
        }
    }
    fn checks() -> Value {
        json!([{"context":"Unit tests","integration_id":801}])
    }
    fn ids() -> Value {
        json!({"pr":101,"ci":102,"updates":103})
    }
    fn fixture(layers: &[Value]) -> Fixture {
        let mut data = BTreeMap::new();
        let mut inventory = Vec::new();
        let mut active = Vec::new();
        for (index, layer) in layers.iter().enumerate() {
            let id = 101 + index;
            let mut saved = layer.clone();
            saved["source"] = json!(REPO);
            saved["source_type"] = json!("Repository");
            saved["id"] = json!(id);
            inventory.push(json!({"id":id,"name":saved["name"]}));
            for rule in saved["rules"].as_array().unwrap() {
                let mut row = rule.clone();
                row["ruleset_id"] = json!(id);
                row["ruleset_source"] = json!(REPO);
                row["ruleset_source_type"] = json!("Repository");
                active.push(row);
            }
            data.insert(format!("{PATH}/{id}"), saved);
        }
        data.insert(PATH.into(), json!(inventory));
        data.insert(ACTIVE.into(), json!(active));
        Fixture(data)
    }
    fn layers() -> Vec<Value> {
        let desired = desired_rules(9, &checks()).unwrap();
        LAYERS.iter().map(|layer| desired[*layer].clone()).collect()
    }
    fn plan(api: &mut Fixture, pins: &Value) -> Result<Value> {
        inspect_rules(api, REPO, 9, &checks(), pins)
    }

    #[test]
    fn recovery_only_plans_missing_layers_in_dependency_order() {
        let expected = layers();
        let mut saved = vec![];
        for remaining in (0..=3).rev() {
            let mut api = fixture(&saved);
            let inspected = plan(&mut api, &json!({})).unwrap();
            assert_eq!(inspected["changes"].as_array().unwrap().len(), remaining);
            assert_eq!(
                verify_effective(&mut api, REPO, 9, &checks(), &json!({})).is_ok(),
                remaining == 0
            );
            if remaining > 0 {
                let change = &inspected["changes"][0];
                assert_eq!(change["path"], PATH);
                assert_eq!(change["method"], "POST");
                assert_eq!(change["body"], expected[saved.len()]);
                saved.push(change["body"].clone());
            } else {
                assert_eq!(inspected["ids"], ids());
                assert_eq!(plan(&mut api, &ids()).unwrap(), inspected);
            }
        }
    }

    #[test]
    fn migration_requires_exact_id_and_preserves_extra_review_preferences() {
        let mut layers = layers();
        let review = &mut layers[0]["rules"][0]["parameters"];
        review["required_approving_review_count"] = json!(0);
        review["require_code_owner_review"] = json!(true);
        review["allowed_merge_methods"] = json!(["squash"]);
        layers[2]["bypass_actors"][0]["bypass_mode"] = json!("always");
        assert!(plan(&mut fixture(&layers), &json!({})).is_err());
        let result = plan(&mut fixture(&layers), &ids()).unwrap();
        let changes = result["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0]["method"], "PUT");
        assert_eq!(changes[0]["path"], format!("{PATH}/101"));
        let body = &changes[0]["body"];
        layers[0]["rules"][0]["parameters"]["required_approving_review_count"] = json!(1);
        assert_eq!(body, &layers[0]);
        assert_eq!(changes[1]["path"], format!("{PATH}/103"));
        assert_eq!(
            changes[1]["body"]["bypass_actors"][0],
            json!({"actor_type":"User","actor_id":9,"bypass_mode":"exempt"})
        );
    }

    #[test]
    fn weaker_inherited_conflicting_or_ambiguous_definitions_block_planning() {
        for (layer, pointer, value) in [
            (
                0,
                "/rules/0/parameters/required_approving_review_count",
                json!(2),
            ),
            (
                0,
                "/rules/0/parameters/required_approving_review_count",
                json!(true),
            ),
            (
                0,
                "/rules/0/parameters/required_approving_review_count",
                json!(1.0),
            ),
            (
                0,
                "/rules/0/parameters/allowed_merge_methods",
                json!(["squash", "squash"]),
            ),
            (0, "/bypass_actors", json!(null)),
            (0, "/conditions/ref_name/include", json!(["~ALL"])),
            (
                1,
                "/rules/0/parameters/required_status_checks/0/integration_id",
                json!(802),
            ),
            (
                1,
                "/rules/0/parameters/do_not_enforce_on_create",
                json!(true),
            ),
            (
                2,
                "/rules/0/parameters/update_allows_fetch_and_merge",
                json!(true),
            ),
            (2, "/bypass_actors/0/actor_id", json!(true)),
            (2, "/bypass_actors/0/actor_id", json!(8)),
            (2, "/bypass_actors/0/bypass_mode", json!("pull_request")),
        ] {
            let mut layers = layers();
            *layers[layer].pointer_mut(pointer).unwrap() = value;
            assert!(plan(&mut fixture(&layers), &ids()).is_err(), "{pointer}");
        }
        for (key, value) in [
            ("source_type", json!("Organization")),
            ("source", json!("Other/Notes")),
            ("id", json!(102)),
            ("enforcement", json!("evaluate")),
        ] {
            let mut api = fixture(&layers());
            api.0.get_mut(&format!("{PATH}/101")).unwrap()[key] = value;
            assert!(plan(&mut api, &ids()).is_err(), "{key}");
        }
    }

    #[test]
    fn effective_output_must_cover_every_saved_rule_and_match_its_parameters() {
        for index in 0..5 {
            let mut api = fixture(&layers());
            api.0
                .get_mut(ACTIVE)
                .unwrap()
                .as_array_mut()
                .unwrap()
                .remove(index);
            assert!(plan(&mut api, &ids()).is_err());
        }
        for (key, value) in [
            ("ruleset_id", json!(109)),
            ("ruleset_source", json!("Other/Notes")),
            ("ruleset_source_type", json!("Organization")),
            ("parameters", json!({})),
            ("type", json!("update")),
        ] {
            let mut api = fixture(&layers());
            api.0.get_mut(ACTIVE).unwrap()[0][key] = value;
            assert!(plan(&mut api, &ids()).is_err(), "{key}");
        }
        let mut api = fixture(&layers());
        let rows = api.0.get_mut(ACTIVE).unwrap().as_array_mut().unwrap();
        rows.push(rows[0].clone());
        assert!(plan(&mut api, &ids()).is_err());
    }

    #[test]
    fn saved_default_expansion_and_rule_order_compare_equal_but_drift_fails() {
        let body = &layers()[0];
        let mut saved = body.clone();
        let fields = &mut saved["rules"][0]["parameters"];
        fields["required_reviewers"] = json!([]);
        fields["require_extra_approval_for_unattributed_changes"] = json!(true);
        fields["allowed_merge_methods"]
            .as_array_mut()
            .unwrap()
            .reverse();
        saved["rules"].as_array_mut().unwrap().reverse();
        verify_body(&saved, body).unwrap();
        saved["rules"][2]["parameters"]["require_code_owner_review"] = json!(true);
        assert!(verify_body(&saved, body).is_err());
    }

    #[test]
    fn only_an_authenticated_classic_absence_allows_inspection() {
        struct Denied;
        impl ReadApi for Denied {
            fn get(&mut self, _: &str) -> Result<Value> {
                bail!("access denied")
            }
        }
        assert!(inspect_rules(&mut Denied, REPO, 9, &checks(), &ids())
            .unwrap_err()
            .to_string()
            .contains("denied"));
        let mut api = fixture(&layers());
        api.0
            .insert(format!("repos/{REPO}/branches/main/protection"), json!({}));
        assert!(plan(&mut api, &ids()).is_err());
    }
}
