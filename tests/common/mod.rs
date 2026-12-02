#![allow(dead_code)]

use assert_cmd::Command;
use mockito::{Matcher, Mock, Server, ServerGuard};
use serde_json::Value;

pub const KEY: &str = "lin_api_SECRET123";

/// The `lin` binary pointed at a mock server, with a fake key, no color and an empty HOME
/// (so the real `~/.config/lin/config.toml` is never read).
pub fn lin(server: &ServerGuard, home: &tempfile::TempDir) -> Command {
    let mut cmd = Command::cargo_bin("lin").unwrap();
    cmd.env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("LIN_API_URL", server.url())
        .env("LINEAR_API_KEY", KEY)
        .env("NO_COLOR", "1");
    cmd
}

pub fn setup() -> (ServerGuard, tempfile::TempDir) {
    (Server::new(), tempfile::tempdir().unwrap())
}

/// A mock answering any GraphQL POST whose body contains `needle` (e.g. an operation name).
pub fn mock_op(server: &mut ServerGuard, needle: &str, status: usize, body: Value) -> Mock {
    server
        .mock("POST", "/")
        .match_header("authorization", KEY)
        .match_body(Matcher::Regex(regex_escape(needle)))
        .with_status(status)
        .with_header("content-type", "application/json")
        .with_body(body.to_string())
        .create()
}

pub fn regex_escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if "\\.+*?()|[]{}^$".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}

pub fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A full issue as `issue(id:)` returns it, for ENG-1.
pub fn issue_json() -> Value {
    serde_json::json!({
        "identifier": "ENG-1",
        "title": "Fix login",
        "url": "https://linear.app/acme/issue/ENG-1/fix-login",
        "branchName": "sam/eng-1-fix-login",
        "priorityLabel": "High",
        "description": "Login **fails** on Safari.",
        "state": {"name": "In Progress", "type": "started"},
        "assignee": {"displayName": "Jane"},
        "team": {"key": "ENG"},
        "project": null,
        "cycle": null,
        "labels": {"nodes": [{"name": "backend"}, {"name": "bug"}]},
        "comments": {"nodes": [
            {"body": "Second comment", "createdAt": "2026-11-18T10:05:00.000Z",
             "user": {"displayName": "Bob"}, "botActor": null},
            {"body": "First comment", "createdAt": "2026-11-17T09:00:00.000Z",
             "user": {"displayName": "Jane"}, "botActor": null}
        ]},
        "attachments": {"nodes": []},
        "parent": null,
        "children": {"nodes": []}
    })
}

/// Mocks `IssueDetail` returning `issue`.
pub fn mock_issue(server: &mut ServerGuard, issue: Value) -> Mock {
    mock_op(
        server,
        "IssueDetail",
        200,
        serde_json::json!({"data": {"issue": issue}}),
    )
}

/// `SetContext` data for ENG-1: In Progress, priority High, assigned to jane, labels
/// backend + bug, no project, no cycle.
pub fn set_context_json() -> Value {
    serde_json::json!({
        "viewer": {"id": "u-me", "displayName": "sam"},
        "issue": {
            "id": "i-1", "identifier": "ENG-1", "priority": 2.0,
            "state": {"id": "s-prog"}, "assignee": {"id": "u-jane"},
            "project": null, "cycle": null,
            "labels": {"nodes": [{"id": "l-backend"}, {"id": "l-bug"}]},
            "team": {
                "id": "t-eng", "key": "ENG", "parent": null,
                "states": {"nodes": [
                    {"id": "s-todo", "name": "Todo"},
                    {"id": "s-prog", "name": "In Progress"},
                    {"id": "s-review", "name": "In Review"},
                    {"id": "s-done", "name": "Done"}
                ]},
                "members": {"nodes": [
                    {"id": "u-jane", "name": "Jane Doe", "displayName": "Jane", "active": true},
                    {"id": "u-me", "name": "Sam P", "displayName": "sam", "active": true}
                ]},
                "projects": {"nodes": [
                    {"id": "p-multi", "name": "Multi-workspace", "completedAt": null,
                     "canceledAt": null, "archivedAt": null}
                ]},
                "cycles": {"nodes": [
                    {"id": "c-42", "number": 42.0, "name": null, "isPast": false, "isNext": false},
                    {"id": "c-43", "number": 43.0, "name": null, "isPast": false, "isNext": true}
                ]},
                "activeCycle": {"id": "c-42"}
            }
        }
    })
}

pub fn mock_set_context(server: &mut ServerGuard, data: Value) -> Mock {
    mock_op(
        server,
        "SetContext",
        200,
        serde_json::json!({ "data": data }),
    )
}

/// Workspace labels: bug (workspace), backend (ENG), ux (ENG); one page.
pub fn mock_labels(server: &mut ServerGuard) -> Mock {
    mock_op(
        server,
        "IssueLabels",
        200,
        serde_json::json!({"data": {"issueLabels": {
            "nodes": [
                {"id": "l-bug", "name": "bug", "team": null},
                {"id": "l-backend", "name": "backend", "team": {"id": "t-eng", "key": "ENG"}},
                {"id": "l-ux", "name": "ux", "team": {"id": "t-eng", "key": "ENG"}}
            ],
            "pageInfo": {"hasNextPage": false, "endCursor": null}
        }}}),
    )
}

/// Mocks `IssueDetail` answering each body in turn (the last one repeats): the issue before
/// and after a change.
pub fn mock_issue_seq(server: &mut ServerGuard, issues: Vec<Value>) -> Mock {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let n = Arc::new(AtomicUsize::new(0));
    server
        .mock("POST", "/")
        .match_header("authorization", KEY)
        .match_body(Matcher::Regex("IssueDetail".into()))
        .with_header("content-type", "application/json")
        .with_body_from_request(move |_| {
            let i = n.fetch_add(1, Ordering::SeqCst).min(issues.len() - 1);
            serde_json::json!({"data": {"issue": issues[i]}})
                .to_string()
                .into_bytes()
        })
        .create()
}

/// Mocks the `SetIssue` mutation; `variables` must be part of the request body.
pub fn mock_set_issue(server: &mut ServerGuard, variables: Value, success: bool) -> Mock {
    server
        .mock("POST", "/")
        .match_header("authorization", KEY)
        .match_body(Matcher::AllOf(vec![
            Matcher::Regex("SetIssue".into()),
            Matcher::PartialJson(serde_json::json!({ "variables": variables })),
        ]))
        .with_header("content-type", "application/json")
        .with_body(serde_json::json!({"data": {"issueUpdate": {"success": success}}}).to_string())
        .create()
}

/// A `SetIssue` mock that must never be hit.
pub fn mock_no_set_issue(server: &mut ServerGuard) -> Mock {
    server
        .mock("POST", "/")
        .match_body(Matcher::Regex("SetIssue".into()))
        .expect(0)
        .create()
}

/// Mocks `CycleByNumber` returning `nodes` for the team's cycles.
pub fn mock_cycle_by_number(server: &mut ServerGuard, nodes: Value) -> Mock {
    mock_op(
        server,
        "CycleByNumber",
        200,
        serde_json::json!({"data": {"team": {"cycles": {"nodes": nodes}}}}),
    )
}
