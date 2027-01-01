//! Read-only checks for an owner-approved personal repository.
//!
//! Supply a pinned machine session with fresh github.com reads, no redirects,
//! cached responses or credential fallback. These checks observe that API
//! session and a PR's recorded author. They cannot establish who pushed a
//! commit or isolate other clients running under a shared OS login.

use crate::ReadApi;
use anyhow::{ensure, Context, Result};
use serde_json::Value;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug)]
pub struct Actor {
    pub login: String,
    pub id: u64,
}

/// The caller supplies the owner's reviewed values independently of API replies.
#[derive(Clone, Debug)]
pub struct Target {
    pub owner: Actor,
    pub machine: Actor,
    pub name: String,
    pub repository_id: u64,
}

#[derive(Clone, Debug)]
pub struct PullRequest {
    pub number: u64,
    pub base: String,
    pub head: String,
    pub head_sha: String,
}

impl Actor {
    fn verify(&self, actor: &Value) -> Result<()> {
        ensure!(
            actor["type"] == "User" && actor["login"] == self.login && actor["id"] == self.id,
            "Expected user {} ({})",
            self.login,
            self.id
        );
        Ok(())
    }
}

impl Target {
    fn validate(&self) -> Result<()> {
        for (key, actor) in [("owner", &self.owner), ("machine", &self.machine)] {
            let login = &actor.login;
            ensure!(
                actor.id > 0
                    && (1..=39).contains(&login.len())
                    && !login.starts_with('-')
                    && !login.ends_with('-')
                    && !login.contains("--")
                    && login
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                "{key}={actor:?}, expected a GitHub login and positive ID"
            );
        }
        ensure!(
            self.owner.id != self.machine.id
                && !self.owner.login.eq_ignore_ascii_case(&self.machine.login),
            "owner={:?}, machine={:?}, expected distinct accounts",
            self.owner,
            self.machine
        );
        let name = &self.name;
        ensure!(
            self.repository_id > 0
                && (1..=100).contains(&name.len())
                && name.as_bytes()[0].is_ascii_alphanumeric()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                && !name.contains("..")
                && !name.ends_with('.')
                && !name.to_ascii_lowercase().ends_with(".git"),
            "name={name:?}, repository_id={}, expected a simple repository name and positive ID",
            self.repository_id
        );
        Ok(())
    }

    fn full_name(&self) -> String {
        format!("{}/{}", self.owner.login, self.name)
    }

    fn repository(&self, repo: &Value) -> Result<()> {
        ensure!(
            repo["id"] == self.repository_id && repo["full_name"] == self.full_name(),
            "Expected repository {} ({})",
            self.full_name(),
            self.repository_id
        );
        self.owner
            .verify(&repo["owner"])
            .context("Review repository owner")
    }

    /// Check the authenticated machine and its current repository permissions.
    /// A successful observation is not a reusable grant for a later operation.
    pub fn verify_access(&self, api: &mut dyn ReadApi) -> Result<()> {
        self.validate()?;
        self.machine
            .verify(&api.get("user")?)
            .context("Check machine authentication")?;
        let repo = api.get(&format!("repos/{}", self.full_name()))?;
        self.repository(&repo)?;
        let permissions = &repo["permissions"];
        ensure!(
            permissions["push"] == true
                && permissions["maintain"] == false
                && permissions["admin"] == false,
            "Expected ordinary machine write access to {}",
            self.full_name()
        );
        Ok(())
    }

    /// Read the open PR independently of its creation response. This does not
    /// check merge authorization, approvals, or CI.
    pub fn verify_pull_request(&self, api: &mut dyn ReadApi, expected: &PullRequest) -> Result<()> {
        ensure!(
            expected.number > 0
                && !expected.base.trim().is_empty()
                && !expected.head.trim().is_empty()
                && expected.base != expected.head
                && matches!(expected.head_sha.len(), 40 | 64)
                && expected.head_sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "pull_request={expected:?}, expected a positive number, distinct branches and a 40 or 64 digit lowercase hex head SHA"
        );
        self.verify_access(api)?;
        let pr = api.get(&format!(
            "repos/{}/pulls/{}",
            self.full_name(),
            expected.number
        ))?;
        self.machine
            .verify(&pr["user"])
            .context("Check pull request author")?;
        self.repository(&pr["base"]["repo"])
            .context("Check base repository")?;
        self.repository(&pr["head"]["repo"])
            .context("Check head repository")?;
        ensure!(
            pr["number"] == expected.number
                && pr["state"] == "open"
                && pr["base"]["ref"] == expected.base
                && pr["head"]["ref"] == expected.head
                && pr["head"]["sha"] == expected.head_sha,
            "Expected open pull request {expected:?}"
        );
        Ok(())
    }
}
