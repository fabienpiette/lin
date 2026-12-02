//! Turns a command's optional issue argument into a fetched issue.

use std::process::Command;

use anyhow::{Result, anyhow, bail};

use crate::client::{Client, LinError};
use crate::queries::{IssueByBranch, IssueDetail, issue_by_branch, issue_detail};

pub type Issue = issue_detail::IssueDetailIssue;

/// `eng-123` → `ENG-123`; anything that is not `<TEAM>-<number>` → None.
pub fn parse_identifier(s: &str) -> Option<String> {
    let s = s.trim();
    let (team, num) = s.split_once('-')?;
    let mut team_chars = team.chars();
    let team_ok = team_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && team_chars.all(|c| c.is_ascii_alphanumeric());
    let num_ok = !num.is_empty() && num.chars().all(|c| c.is_ascii_digit());
    (team_ok && num_ok).then(|| s.to_ascii_uppercase())
}

/// Fetches an issue by identifier, mapping Linear's "not found" error to `NotFound`.
pub fn fetch(client: &Client, identifier: &str) -> Result<Issue> {
    let vars = issue_detail::Variables {
        id: identifier.to_string(),
    };
    match client.query::<IssueDetail>(vars) {
        Ok(data) => Ok(data.issue),
        Err(LinError::Api(msg)) if msg.to_ascii_lowercase().contains("not found") => {
            Err(LinError::NotFound(identifier.to_string()).into())
        }
        Err(e) => Err(e.into()),
    }
}

/// With an argument: that issue. Without: the issue Linear links to the current git branch.
pub fn resolve(client: &Client, arg: Option<&str>) -> Result<Issue> {
    let identifier = match arg {
        Some(a) => parse_identifier(a).ok_or_else(|| anyhow!("\"{a}\" is not an issue ID"))?,
        None => {
            let branch = current_branch()?;
            let vars = issue_by_branch::Variables {
                branch: branch.clone(),
            };
            client
                .query::<IssueByBranch>(vars)?
                .issue_vcs_branch_search
                .map(|i| i.identifier)
                .ok_or_else(|| anyhow!("no Linear issue for branch {branch}"))?
        }
    };
    fetch(client, &identifier)
}

fn current_branch() -> Result<String> {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .map_err(|_| anyhow!("git is not installed; pass an issue ID"))
    };
    // `symbolic-ref` also works on a branch with no commits yet, unlike `rev-parse --abbrev-ref`.
    let out = git(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    if out.status.success() {
        let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !branch.is_empty() {
            return Ok(branch);
        }
    }
    if !git(&["rev-parse", "--git-dir"])?.status.success() {
        bail!("not a git repository; pass an issue ID");
    }
    bail!("not on a branch (detached HEAD); pass an issue ID")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers() {
        assert_eq!(parse_identifier("eng-123").as_deref(), Some("ENG-123"));
        assert_eq!(parse_identifier("ENG-123").as_deref(), Some("ENG-123"));
        assert_eq!(parse_identifier(" SUP-9 ").as_deref(), Some("SUP-9"));
        assert_eq!(parse_identifier("foo"), None);
        assert_eq!(parse_identifier("ENG-"), None);
        assert_eq!(parse_identifier("-12"), None);
        assert_eq!(parse_identifier("ENG-12a"), None);
        assert_eq!(parse_identifier("1ENG-2"), None);
    }
}
