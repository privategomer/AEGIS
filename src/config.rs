//! Decode bounded JSON and validate inputs shared by the repository checks.

#[cfg(test)]
#[path = "seed.rs"]
pub(crate) mod seed;

use std::{collections::HashSet, fmt, sync::LazyLock};

use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

const JSON_LIMIT: usize = 1024 * 1024;
const RULESET_LAYERS: &[&str] = &["pr", "ci", "updates"];

static ACTION_PIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}(?:/[A-Za-z0-9._-]+)*@[0-9a-f]{40}\z")
        .unwrap()
});
static NONPRINTABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[[\p{C}\p{Z}]--[ ]]").unwrap());

/// Decode one UTF-8 document of at most 1 MiB and reject duplicate keys at every depth.
pub fn decode_json(bytes: &[u8]) -> Result<Value> {
    ensure!(bytes.len() <= JSON_LIMIT, "Request or policy exceeds 1 MiB");
    let document = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut deserializer = serde_json::Deserializer::from_slice(document);
    let value = UniqueJson.deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(value)
}

// A normal Value deserialization overwrites duplicate keys before validation can see them.
struct UniqueJson;

impl<'de> DeserializeSeed<'de> for UniqueJson {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for UniqueJson {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON with unique object keys")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Value, M::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(de::Error::custom("JSON contains a duplicate field"));
            }
            object.insert(key, map.next_value_seed(UniqueJson)?);
        }
        Ok(Value::Object(object))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Value, S::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(UniqueJson)? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        serde_json::Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("JSON number is outside the supported range"))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}

fn exact<'a>(raw: &'a Value, field: &str, keys: &[&str]) -> Result<&'a Map<String, Value>> {
    let object = raw
        .as_object()
        .with_context(|| format!("{field} must be an object"))?;
    ensure!(
        object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key)),
        "{field} must contain exactly these fields: {}",
        keys.join(", ")
    );
    Ok(object)
}

fn positive_id(raw: &Value, field: &str) -> Result<u64> {
    raw.as_u64()
        .filter(|value| *value > 0)
        .with_context(|| format!("{field} must be a positive integer up to {}", u64::MAX))
}

pub(crate) fn validate_actions(raw: &Value) -> Result<()> {
    let pins = raw
        .as_array()
        .context("actions must be a nonempty list of pinned actions")?;
    ensure!(
        !pins.is_empty(),
        "actions must be a nonempty list of pinned actions"
    );
    let mut seen = HashSet::new();
    const EXPECTED: &str = "actions[] must be a unique owner/repo[/path]@40-digit lowercase SHA";
    for value in pins {
        let pin = value.as_str().context(EXPECTED)?;
        let (path, _) = pin.split_once('@').context(EXPECTED)?;
        ensure!(
            ACTION_PIN.is_match(pin)
                && !path.split('/').any(|part| matches!(part, "." | ".."))
                && seen.insert(pin.to_ascii_lowercase()),
            EXPECTED
        );
    }
    Ok(())
}

pub(crate) fn validate_rulesets(raw: &Value) -> Result<()> {
    let rulesets = raw
        .as_object()
        .context("Expected a mapping of reviewed pr, ci or updates IDs")?;
    let mut seen = HashSet::new();
    for (layer, value) in rulesets {
        ensure!(
            RULESET_LAYERS.contains(&layer.as_str()),
            "Expected a mapping of reviewed pr, ci or updates IDs"
        );
        let id = positive_id(value, &format!("rulesets.{layer}"))?;
        ensure!(seen.insert(id), "Expected distinct ruleset IDs");
    }
    Ok(())
}

fn fold_check_name(name: &str) -> String {
    let mut folded = String::new();
    for ch in name.chars() {
        // Preserve default Unicode caseless matching for check names from existing policies.
        match ch {
            '\u{0131}' => folded.push(ch),
            '\u{13a0}'..='\u{13f5}' | '\u{13f8}'..='\u{13fd}' | '\u{ab70}'..='\u{abbf}' => {
                folded.extend(ch.to_uppercase());
            }
            _ => folded.extend(
                ch.to_lowercase()
                    .flat_map(char::to_uppercase)
                    .flat_map(char::to_lowercase)
                    .map(|lower| if lower == 'ς' { 'σ' } else { lower }),
            ),
        }
    }
    folded
}

pub(crate) fn validate_checks(raw: &Value) -> Result<()> {
    let checks = raw
        .as_array()
        .context("checks must be an array of app-pinned checks")?;
    ensure!(
        !checks.is_empty(),
        "checks must contain one or more app-pinned checks"
    );
    let mut seen = HashSet::new();
    const EXPECTED: &str =
        "checks[].context must be a unique, trimmed, nonempty printable check name";
    for row in checks {
        let row = exact(row, "checks[]", &["context", "integration_id"])?;
        let name = row["context"].as_str().context(EXPECTED)?;
        ensure!(
            !name.is_empty()
                && name.trim() == name
                && !NONPRINTABLE.is_match(name)
                && seen.insert(fold_check_name(name)),
            EXPECTED
        );
        positive_id(&row["integration_id"], "checks[].integration_id")?;
    }
    Ok(())
}
