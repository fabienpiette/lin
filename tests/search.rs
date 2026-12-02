mod common;

use common::*;
use mockito::Matcher;
use serde_json::{Value, json};

fn node(id: &str, title: &str, assignee: Option<&str>, labels: &[&str]) -> Value {
    json!({
        "identifier": id, "title": title,
        "state": {"name": "In Progress"},
        "assignee": assignee.map(|a| json!({"displayName": a})),
        "labels": {"nodes": labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()}
    })
}

fn search_body(nodes: Vec<Value>) -> Value {
    json!({"data": {"searchIssues": {"nodes": nodes}}})
}

fn two_results() -> Value {
    search_body(vec![
        node("ENG-1", "Fix login", Some("Jane"), &["backend", "bug"]),
        node("ENG-2", "Dedupe workspaces", None, &[]),
    ])
}

#[test]
fn search_rows_tab_separated() {
    let (mut server, home) = setup();
    mock_op(&mut server, "SearchIssues", 200, two_results());
    let out = lin(&server, &home)
        .args(["search", "login"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines.len(), 2, "{s}");
    assert_eq!(lines[0], "ENG-1\tIn Progress\tFix login\tJane\tbackend,bug");
    assert_eq!(lines[1], "ENG-2\tIn Progress\tDedupe workspaces\t-\t-");
}

#[test]
fn search_sends_term_and_team_filter() {
    let (mut server, home) = setup();
    let m = server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({
            "operationName": "SearchIssues",
            "variables": {"term": "dup ws", "filter": {"team": {"key": {"eq": "ENG"}}}}
        })))
        .with_body(two_results().to_string())
        .create();
    let out = lin(&server, &home)
        .args(["search", "dup ws", "--team", "eng"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn search_uses_default_team_from_config() {
    let (mut server, home) = setup();
    let dir = home.path().join(".config/lin");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "default_team = \"ENG\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let m = server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({
            "variables": {"filter": {"team": {"key": {"eq": "ENG"}}}}
        })))
        .with_body(two_results().to_string())
        .create();
    let out = lin(&server, &home).args(["search", "x"]).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn search_trims_to_limit_and_asks_for_more() {
    let (mut server, home) = setup();
    let nodes = (1..=30)
        .map(|i| node(&format!("ENG-{i}"), "t", None, &[]))
        .collect();
    let m = server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({"variables": {"first": 15}})))
        .with_body(search_body(nodes).to_string())
        .create();
    let out = lin(&server, &home)
        .args(["search", "t", "--limit", "5"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).lines().count(), 5);
    m.assert();
}

#[test]
fn list_default_is_my_open_issues() {
    let (mut server, home) = setup();
    let m = server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({
            "operationName": "ListIssues",
            "variables": {"filter": {
                "assignee": {"isMe": {"eq": true}},
                "state": {"type": {"nin": ["completed", "canceled"]}}
            }}
        })))
        .with_body(
            json!({"data": {"issues": {"nodes": [node("ENG-1", "Fix login", Some("Jane"), &[])]}}})
                .to_string(),
        )
        .create();
    let out = lin(&server, &home).arg("list").output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).starts_with("ENG-1\t"));
    m.assert();
}

#[test]
fn list_filters() {
    let (mut server, home) = setup();
    let m = server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({
            "variables": {"filter": {
                "assignee": {"displayName": {"eqIgnoreCase": "bob"}},
                "state": {"name": {"eqIgnoreCase": "In Review"}},
                "labels": {"some": {"name": {"eqIgnoreCase": "bug"}}}
            }}
        })))
        .with_body(json!({"data": {"issues": {"nodes": []}}}).to_string())
        .create();
    let out = lin(&server, &home)
        .args([
            "list",
            "--assignee",
            "bob",
            "--state",
            "In Review",
            "--label",
            "bug",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn piped_output_has_no_escape_codes() {
    let (mut server, home) = setup();
    mock_op(&mut server, "SearchIssues", 200, two_results());
    let out = lin(&server, &home)
        .env_remove("NO_COLOR")
        .args(["search", "login"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!stdout(&out).contains('\x1b'));
}

#[test]
fn search_json() {
    let (mut server, home) = setup();
    mock_op(&mut server, "SearchIssues", 200, two_results());
    let out = lin(&server, &home)
        .args(["search", "login", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(v.as_array().unwrap().len(), 2);
    assert_eq!(v[0]["identifier"], "ENG-1");
}

#[test]
fn id_text_single_match() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "SearchIssues",
        200,
        search_body(vec![node("ENG-1", "Fix login", None, &[])]),
    );
    let out = lin(&server, &home).args(["id", "login"]).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "ENG-1\n");
}

#[test]
fn id_text_ambiguous() {
    let (mut server, home) = setup();
    let nodes = (1..=3)
        .map(|i| node(&format!("ENG-{i}"), "login", None, &[]))
        .collect();
    mock_op(&mut server, "SearchIssues", 200, search_body(nodes));
    let out = lin(&server, &home)
        .args(["id", "login", "-c"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out).lines().count(), 3);
    assert!(
        stderr(&out).contains("3 issues match; nothing copied"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn id_text_no_match() {
    let (mut server, home) = setup();
    mock_op(&mut server, "SearchIssues", 200, search_body(vec![]));
    let out = lin(&server, &home).args(["id", "zzz"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("no issue matches \"zzz\""),
        "{}",
        stderr(&out)
    );
}
