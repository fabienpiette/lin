mod common;

use common::*;
use serde_json::{Value, json};

/// `issue_json()` with fields replaced.
fn issue_with(changes: Value) -> Value {
    let mut i = issue_json();
    for (k, v) in changes.as_object().unwrap() {
        i[k] = v.clone();
    }
    i
}

#[test]
fn set_flags_send_one_mutation() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_labels(&mut server);
    let after = issue_with(json!({
        "state": {"name": "In Review", "type": "started"},
        "priorityLabel": "Urgent",
        "assignee": {"displayName": "sam"},
        "labels": {"nodes": [{"name": "backend"}, {"name": "ux"}]}
    }));
    mock_issue_seq(&mut server, vec![issue_json(), after]);
    let m = mock_set_issue(
        &mut server,
        json!({"id": "ENG-1", "input": {
            "stateId": "s-review", "priority": 1, "assigneeId": "u-me",
            "addedLabelIds": ["l-ux"], "removedLabelIds": ["l-bug"]
        }}),
        true,
    )
    .expect(1);
    let out = lin(&server, &home)
        .args([
            "set",
            "ENG-1",
            "--status",
            "in review",
            "--priority",
            "urgent",
            "--assignee",
            "me",
            "--add-label",
            "ux",
            "--remove-label",
            "bug",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    let s = stdout(&out);
    for want in [
        "status: In Progress → In Review",
        "priority: High → Urgent",
        "assignee: Jane → sam",
        "labels: backend, bug → backend, ux",
    ] {
        assert!(s.contains(want), "missing {want:?} in:\n{s}");
    }
    assert!(!s.contains("by Linear"), "{s}");
}

#[test]
fn set_none_sends_null() {
    let (mut server, home) = setup();
    let mut ctx = set_context_json();
    ctx["issue"]["project"] = json!({"id": "p-multi"});
    mock_set_context(&mut server, ctx);
    let before = issue_with(json!({"project": {"name": "Multi-workspace"}}));
    mock_issue_seq(&mut server, vec![before, issue_json()]);
    let m = mock_set_issue(
        &mut server,
        json!({"id": "ENG-1", "input": {"projectId": null}}),
        true,
    )
    .expect(1);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--project", "none"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    assert!(
        stdout(&out).contains("project: Multi-workspace → -"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn set_already_sends_nothing() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_labels(&mut server);
    mock_issue_seq(&mut server, vec![issue_json()]);
    let m = mock_no_set_issue(&mut server);
    let out = lin(&server, &home)
        .args([
            "set",
            "ENG-1",
            "--status",
            "in progress",
            "--add-label",
            "bug",
            "--remove-label",
            "ux",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    let s = stdout(&out);
    for want in [
        "status: already In Progress",
        "label bug: already on the issue",
        "label ux: already absent",
    ] {
        assert!(s.contains(want), "missing {want:?} in:\n{s}");
    }
}

#[test]
fn set_unknown_status_exits_1() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_issue_seq(&mut server, vec![issue_json()]);
    let m = mock_no_set_issue(&mut server);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "Nope", "--priority", "9"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    m.assert();
    let e = stderr(&out);
    assert!(e.contains("no status named \"Nope\" in ENG"), "{e}");
    assert!(e.contains("--priority \"9\""), "both errors reported: {e}");
}

#[test]
fn set_ambiguous_assignee_exits_2() {
    let (mut server, home) = setup();
    let mut ctx = set_context_json();
    ctx["issue"]["team"]["members"]["nodes"] = json!([
        {"id": "u-am", "name": "Alex Martin", "displayName": "alex", "active": true},
        {"id": "u-amo", "name": "Alex Moreau", "displayName": "alex", "active": true}
    ]);
    mock_set_context(&mut server, ctx);
    mock_issue_seq(&mut server, vec![issue_json()]);
    let m = mock_no_set_issue(&mut server);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--assignee", "alex"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    m.assert();
    let e = stderr(&out);
    assert!(e.contains("Alex Martin, Alex Moreau"), "{e}");
}

#[test]
fn set_by_linear_line() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    let after = issue_with(json!({
        "state": {"name": "In Review", "type": "started"},
        "cycle": {"number": 42.0, "name": null}
    }));
    mock_issue_seq(&mut server, vec![issue_json(), after]);
    mock_set_issue(&mut server, json!({"input": {"stateId": "s-review"}}), true);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "in review"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("cycle: - → 42 (by Linear)"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn set_unmet_is_error() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_issue_seq(&mut server, vec![issue_json()]);
    mock_set_issue(&mut server, json!({"input": {"stateId": "s-review"}}), true);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "in review"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("Linear did not set: status"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn set_success_false_is_error() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_issue_seq(&mut server, vec![issue_json()]);
    mock_set_issue(&mut server, json!({"input": {"stateId": "s-done"}}), false);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "done"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("Linear did not apply the change"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn set_json_is_show_shape() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    let after = issue_with(json!({"state": {"name": "Done", "type": "completed"}}));
    mock_issue_seq(&mut server, vec![issue_json(), after]);
    mock_set_issue(&mut server, json!({"input": {"stateId": "s-done"}}), true);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "done", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON");
    assert_eq!(v["state"]["name"], "Done");
    for key in ["identifier", "comments", "attachments"] {
        assert!(v.get(key).is_some(), "missing {key}: {v}");
    }
}

#[test]
fn set_json_nothing_sent_prints_current() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_issue_seq(&mut server, vec![issue_json()]);
    let m = mock_no_set_issue(&mut server);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "in progress", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is only JSON");
    assert_eq!(v["state"]["name"], "In Progress");
}

#[test]
fn set_escapes_cleaned() {
    let (mut server, home) = setup();
    let mut ctx = set_context_json();
    ctx["issue"]["team"]["states"]["nodes"][3]["name"] = json!("Done\u{1b}[31m");
    mock_set_context(&mut server, ctx);
    let after = issue_with(json!({"state": {"name": "Done\u{1b}[31m", "type": "completed"}}));
    mock_issue_seq(&mut server, vec![issue_json(), after]);
    mock_set_issue(&mut server, json!({"input": {"stateId": "s-done"}}), true);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "done"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("→ Done"), "{}", stdout(&out));
    assert!(!stdout(&out).contains('\u{1b}'), "{:?}", stdout(&out));
    assert!(!stderr(&out).contains('\u{1b}'), "{:?}", stderr(&out));
}

#[test]
fn set_without_flags_not_a_terminal() {
    let (mut server, home) = setup();
    mock_issue_seq(&mut server, vec![issue_json()]);
    let m = mock_no_set_issue(&mut server);
    let out = lin(&server, &home).args(["set", "ENG-1"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    m.assert();
    assert!(
        stderr(&out).contains("nothing to change; pass a flag or run in a terminal"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn set_label_flags_query_labels_by_name() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    let labels = server
        .mock("POST", "/")
        .match_body(mockito::Matcher::AllOf(vec![
            mockito::Matcher::Regex("IssueLabels".into()),
            mockito::Matcher::PartialJson(json!({"variables": {"filter": {"or": [
                {"name": {"startsWithIgnoreCase": "ux"}},
                {"name": {"startsWithIgnoreCase": "bug"}}
            ]}}})),
        ]))
        .with_header("content-type", "application/json")
        .with_body(
            json!({"data": {"issueLabels": {
                "nodes": [
                    {"id": "l-bug", "name": "bug", "team": null},
                    {"id": "l-ux", "name": "ux", "team": {"id": "t-eng", "key": "ENG"}}
                ],
                "pageInfo": {"hasNextPage": false, "endCursor": null}
            }}})
            .to_string(),
        )
        .expect(1)
        .create();
    mock_issue_seq(&mut server, vec![issue_json()]);
    mock_no_set_issue(&mut server);
    // Only the label query is checked; the run ends without a mutation mock.
    lin(&server, &home)
        .args([
            "set",
            "ENG-1",
            "--add-label",
            "ux",
            "--remove-label",
            "bug (workspace)",
        ])
        .output()
        .unwrap();
    labels.assert();
}

#[test]
fn set_past_cycle_by_number_is_looked_up() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_cycle_by_number(
        &mut server,
        json!([{"id": "c-7", "number": 7.0, "name": null, "isPast": true}]),
    );
    let after = issue_with(json!({"cycle": {"number": 7.0, "name": null}}));
    mock_issue_seq(&mut server, vec![issue_json(), after]);
    let m = mock_set_issue(&mut server, json!({"input": {"cycleId": "c-7"}}), true).expect(1);
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--cycle", "7"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    assert!(stdout(&out).contains("cycle: - → 7"), "{}", stdout(&out));
}

#[test]
fn set_read_only_key_explains_the_fix() {
    let (mut server, home) = setup();
    mock_set_context(&mut server, set_context_json());
    mock_issue_seq(&mut server, vec![issue_json()]);
    mock_op(
        &mut server,
        "SetIssue",
        200,
        json!({"errors": [{"message": "Invalid scope: `write` or `issues:create` required",
                            "extensions": {"code": "FORBIDDEN"}}]}),
    );
    let out = lin(&server, &home)
        .args(["set", "ENG-1", "--status", "done"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = stderr(&out);
    assert!(e.contains("read-only"), "{e}");
    assert!(e.contains("Personal API keys"), "{e}");
}
