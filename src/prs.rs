//! Pull requests linked to an issue. Linear has no typed PR field: PRs are attachments, and
//! their status lives in free-form `metadata`. This is the one place the schema check can't
//! cover, so a missing key shows `unknown`, never a blank.

use serde::Serialize;
use serde_json::Value;

pub type Attachment = crate::queries::issue_detail::IssueDetailIssueAttachmentsNodes;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pr {
    pub title: String,
    pub url: String,
    pub number: u64,
    pub state: String,
}

/// `https://github.com/<owner>/<repo>/pull/<n>[/...]` → `n`.
pub fn pr_number(url: &str) -> Option<u64> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut parts = rest.split('/');
    let (owner, repo, kind, num) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if owner.is_empty() || repo.is_empty() || kind != "pull" {
        return None;
    }
    num.parse().ok()
}

/// Keeps the attachments that are GitHub pull requests, whatever their `sourceType`.
pub fn pull_requests(attachments: &[Attachment]) -> Vec<Pr> {
    attachments
        .iter()
        .filter_map(|a| {
            Some(Pr {
                number: pr_number(&a.url)?,
                title: crate::render::clean(&a.title).replace(['\n', '\t'], " "),
                url: crate::render::clean(&a.url),
                state: pr_state(&a.metadata),
            })
        })
        .collect()
}

/// The PR status from attachment metadata, lowercased, or `unknown`.
/// Keys tried in order; the GitHub integration's real key is checked against the live API.
pub fn pr_state(metadata: &Value) -> String {
    for key in ["status", "state"] {
        if let Some(s) = metadata.get(key).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return crate::render::clean(s.trim()).to_ascii_lowercase();
        }
    }
    if metadata.get("merged").and_then(Value::as_bool) == Some(true) {
        return "merged".to_string();
    }
    if metadata.get("draft").and_then(Value::as_bool) == Some(true) {
        return "draft".to_string();
    }
    "unknown".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/github_pr_attachment.json")).unwrap()
    }

    #[test]
    fn fixture_state() {
        assert_eq!(pr_state(&fixture()["metadata"]), "merged");
    }

    #[test]
    fn missing_key() {
        assert_eq!(pr_state(&json!({})), "unknown");
        assert_eq!(pr_state(&json!(null)), "unknown");
        assert_eq!(pr_state(&json!({"status": ""})), "unknown");
    }

    #[test]
    fn other_keys() {
        assert_eq!(pr_state(&json!({"state": "OPEN"})), "open");
        assert_eq!(pr_state(&json!({"merged": true})), "merged");
        assert_eq!(pr_state(&json!({"draft": true})), "draft");
    }

    #[test]
    fn numbers() {
        assert_eq!(
            pr_number("https://github.com/acme/app/pull/19079"),
            Some(19079)
        );
        assert_eq!(pr_number("https://github.com/o/r/pull/7/files"), Some(7));
        assert_eq!(pr_number("https://github.com/o/r/issues/5"), None);
        assert_eq!(pr_number("https://acme.slack.com/archives/C1/p1"), None);
        assert_eq!(pr_number("https://github.com/o/r/pull/abc"), None);
        assert_eq!(pr_number("https://evil.com/github.com/o/r/pull/1"), None);
    }
}
