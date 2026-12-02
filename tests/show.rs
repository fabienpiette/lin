mod common;

use common::*;
use serde_json::json;

#[test]
fn show_has_all_fields() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home)
        .args(["show", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    for want in [
        "ENG-1",
        "Fix login",
        "Status: In Progress",
        "Priority: High",
        "Assignee: Jane",
        "Labels: backend, bug",
        "Team: ENG",
        "Project: -",
        "Cycle: -",
        "https://linear.app/acme/issue/ENG-1/fix-login",
        "Branch: sam/eng-1-fix-login",
        "fails** on Safari",
        "Jane · 2026-11-17 09:00",
        "Bob · 2026-11-18 10:05",
    ] {
        assert!(s.contains(want), "missing {want:?} in:\n{s}");
    }
    let first = s.find("First comment").unwrap();
    let second = s.find("Second comment").unwrap();
    assert!(first < second, "comments not oldest first:\n{s}");
}

#[test]
fn show_bot_comment_and_empty_issue() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["description"] = json!(null);
    issue["assignee"] = json!(null);
    issue["labels"] = json!({"nodes": []});
    issue["comments"] = json!({"nodes": [{
        "body": "PR merged", "createdAt": "2026-11-18T10:05:00.000Z",
        "user": null, "botActor": {"name": "GitHub"}
    }]});
    mock_issue(&mut server, issue);
    let out = lin(&server, &home)
        .args(["show", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(s.contains("Assignee: -"), "{s}");
    assert!(s.contains("Labels: -"), "{s}");
    assert!(s.contains("GitHub · 2026-11-18 10:05"), "{s}");
}

#[test]
fn show_cycle_and_project() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["project"] = json!({"name": "Multi-workspace"});
    issue["cycle"] = json!({"number": 42, "name": null});
    mock_issue(&mut server, issue);
    let s = stdout(
        &lin(&server, &home)
            .args(["show", "ENG-1"])
            .output()
            .unwrap(),
    );
    assert!(s.contains("Project: Multi-workspace"), "{s}");
    assert!(s.contains("Cycle: 42"), "{s}");
}

#[test]
fn comments_only() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home)
        .args(["comments", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(
        s.contains("First comment") && s.contains("Second comment"),
        "{s}"
    );
    assert!(!s.contains("Status:"), "{s}");
}

#[test]
fn comments_none() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["comments"] = json!({"nodes": []});
    mock_issue(&mut server, issue);
    let out = lin(&server, &home)
        .args(["comments", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(stdout(&out).trim(), "No comments.");
}

#[test]
fn show_json() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home)
        .args(["show", "ENG-1", "--json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(v["identifier"], "ENG-1");
}

#[test]
fn show_piped_has_no_escape_codes() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home)
        .env_remove("NO_COLOR")
        .args(["show", "ENG-1"])
        .output()
        .unwrap();
    assert!(!stdout(&out).contains('\x1b'));
}
