mod common;

use common::*;
use serde_json::{Value, json};

fn issue_with_attachments() -> Value {
    let pr: Value =
        serde_json::from_str(include_str!("fixtures/github_pr_attachment.json")).unwrap();
    let mut issue = issue_json();
    issue["attachments"] = json!({"nodes": [
        pr,
        {"title": "Slack thread", "url": "https://acme.slack.com/archives/C1/p1",
         "sourceType": "slack", "metadata": {}},
        {"title": "Open PR", "url": "https://github.com/acme/app/pull/19079",
         "sourceType": "github", "metadata": {}}
    ]});
    issue
}

#[test]
fn prs_lists_pull_requests_only() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_with_attachments());
    let out = lin(&server, &home).args(["prs", "ENG-1"]).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines.len(), 2, "{s}");
    assert_eq!(
        lines[0],
        "#19021\tmerged\tfix(api): validate webhook URLs, eng-42\thttps://github.com/acme/app/pull/19021"
    );
    assert!(lines[1].starts_with("#19079\tunknown\t"), "{s}");
}

#[test]
fn prs_none_is_empty() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home).args(["prs", "ENG-1"]).output().unwrap();
    assert!(out.status.success());
    assert_eq!(stdout(&out), "");
}

#[test]
fn prs_json() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_with_attachments());
    let out = lin(&server, &home)
        .args(["prs", "ENG-1", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(v[0]["number"], 19021);
    assert_eq!(v[0]["state"], "merged");
}

#[test]
fn show_lists_prs() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_with_attachments());
    let s = stdout(
        &lin(&server, &home)
            .args(["show", "ENG-1"])
            .output()
            .unwrap(),
    );
    assert!(s.contains("PRs:\n  #19021 merged"), "{s}");
    assert!(s.contains("  #19079 unknown"), "{s}");
}

#[test]
fn show_without_prs() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let s = stdout(
        &lin(&server, &home)
            .args(["show", "ENG-1"])
            .output()
            .unwrap(),
    );
    assert!(s.contains("PRs: -"), "{s}");
}
