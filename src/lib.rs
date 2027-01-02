//! Repository protections, workflow evidence and Actions settings.
pub mod actions;
pub mod config;
pub mod guidance;
pub mod hook_review;
pub mod identity;
pub mod rules;
pub mod workflow;

// Keep the seeded scenario and its local settings outside the production API.
#[cfg(test)]
mod engine;
#[cfg(test)]
mod golden;
#[cfg(test)]
mod local;

/// Read-only access to the verified repository. Only a confirmed HTTP 404 may
/// produce NotFound. A failed or incomplete response must stop the review.
pub trait ReadApi {
    fn get(&mut self, path: &str) -> anyhow::Result<serde_json::Value>;
}

#[derive(Debug)]
pub struct NotFound;

impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("repository resource not found")
    }
}
impl std::error::Error for NotFound {}
