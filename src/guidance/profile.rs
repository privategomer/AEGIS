//! Preview a narrow native configuration for trusted Linux workspace roots.
//! The owner reviews the complete proposed file. A file comparison cannot
//! establish effective permissions in a running client or after escalation.

use super::{inspect, Review};
use anyhow::{ensure, Context, Result};
use std::path::Path;

pub(super) const CONFIG: &str = "config.toml";

// Keep the native settings together. Prepend only missing root keys, so the
// original document (including comments and table boundaries) stays intact.
fn settings(checkout: &str, guide: &Path) -> Result<Vec<(&'static str, String)>> {
    // A relative name is used in a native rule, never as a glob or path expression.
    ensure!(
        (1..=100).contains(&checkout.len())
            && checkout.as_bytes()[0].is_ascii_alphanumeric()
            && checkout
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && !checkout.contains("..")
            && !checkout.ends_with('.')
            && !checkout.eq_ignore_ascii_case("AGENTS.md")
            && !checkout.to_ascii_lowercase().ends_with(".git"),
        "checkout={checkout:?}, expected a simple repository directory name"
    );
    let guide = guide.to_str().context("The guide path must be UTF-8")?;
    ensure!(
        !guide.contains(['*', '?', '[', ']', '{', '}', '\\']) && !guide.contains(char::is_control),
        "Use a guide path without pattern characters or controls"
    );
    let guide = serde_json::to_string(guide)?;
    let permissions = format!(
        r#"permissions.aegis.network.enabled = false
permissions.aegis.filesystem.":minimal" = "read"
permissions.aegis.filesystem."/usr" = "read"
permissions.aegis.filesystem."/bin" = "read"
permissions.aegis.filesystem."/lib" = "read"
permissions.aegis.filesystem."/lib64" = "read"
permissions.aegis.filesystem.{guide} = "read"
permissions.aegis.filesystem.":workspace_roots"."AGENTS.md" = "read"
permissions.aegis.filesystem.":workspace_roots"."{checkout}" = "write"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.git" = "read"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.agents" = "read"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.codex" = "deny"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.aws" = "deny"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.ssh" = "deny"
permissions.aegis.filesystem.":workspace_roots"."{checkout}/.env" = "deny"
permissions.aegis.filesystem.":workspace_roots"."**/*.env" = "deny""#
    );
    Ok([
        ("approval_policy", r#"approval_policy = "on-request""#),
        ("allow_login_shell", "allow_login_shell = false"),
        ("web_search", r#"web_search = "disabled""#),
        (
            "shell_environment_policy",
            r#"shell_environment_policy.inherit = "none""#,
        ),
        ("default_permissions", r#"default_permissions = "aegis""#),
        ("permissions", permissions.as_str()),
    ]
    .into_iter()
    .map(|(k, v)| (k, v.to_owned()))
    .collect())
}

/// Additional layers and custom permissions need independent review. Never
/// echo arbitrary TOML values or parser excerpts that might contain secrets.
fn parse(source: &str) -> Result<toml::Table> {
    ensure!(
        !source.starts_with('\u{feff}'),
        "Remove the byte order mark from config.toml before review"
    );
    toml::from_str(source)
        .ok()
        .context("Review malformed or duplicate settings in config.toml")
}

pub(super) fn propose(source: &str, checkout: &str, guide: &Path) -> Result<String> {
    let settings = settings(checkout, guide)?;
    let current = parse(source)?;
    for (key, value) in &current {
        if let Some((_, setting)) = settings.iter().find(|(name, _)| *name == key) {
            if key == "approval_policy" && value.as_str() == Some("never") {
                continue;
            }
            let expected = parse(setting)?;
            ensure!(expected.get(key) == Some(value),
                "config.toml {key} differs from the proposed setting. Preserve it for review. Expected {setting} or a separate owner decision");
        } else {
            ensure!(matches!(key.as_str(), "model" | "model_reasoning_effort" | "model_reasoning_summary" | "model_verbosity" | "personality" | "service_tier" | "review_model") && value.is_str(),
                "Unsupported config.toml key {key:?} or value type. Review it separately before setup");
        }
    }
    let mut result = String::new();
    for (key, setting) in &settings {
        if !current.contains_key(*key) {
            result.push_str(setting);
            result.push('\n');
        }
    }
    result.push_str(source);
    parse(&result)?;
    Ok(result)
}

/// Each runtime workspace root must be trusted by the caller. The checkout
/// must be its direct, non-linked child. The same name applies to every root.
/// Preserve supported preference strings without claiming client validation.
pub fn preview(directory: &Path, checkout: &str) -> Result<Review> {
    inspect(directory, Some(checkout), None)
}

/// Restore only the named configuration backup while the active bytes match.
pub fn preview_restore(directory: &Path, checkout: &str, archive: &str) -> Result<Review> {
    inspect(directory, Some(checkout), Some(archive))
}
