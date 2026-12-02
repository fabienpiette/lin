//! `lin list`: several states, cycle, sort order and grouping by project.

mod common;

use common::*;
use mockito::Matcher;
use serde_json::{Value, json};

fn node(id: &str, project: Option<&str>) -> Value {
    json!({
        "identifier": id, "title": format!("Title {id}"),
        "state": {"name": "Todo"},
        "assignee": {"displayName": "Sam"},
        "labels": {"nodes": []},
        "project": project.map(|p| json!({"name": p}))
    })
}

fn body(nodes: Vec<Value>) -> String {
    json!({"data": {"issues": {"nodes": nodes}}}).to_string()
}

fn expect_vars(server: &mut mockito::ServerGuard, vars: Value, nodes: Vec<Value>) -> mockito::Mock {
    server
        .mock("POST", "/")
        .match_body(Matcher::PartialJson(json!({
            "operationName": "ListIssues",
            "variables": vars
        })))
        .with_body(body(nodes))
        .create()
}

fn two_states() -> Value {
    json!({"or": [
        {"name": {"eqIgnoreCase": "Todo"}},
        {"name": {"eqIgnoreCase": "In Progress"}}
    ]})
}

#[test]
fn several_states_repeated_flag() {
    let (mut server, home) = setup();
    let m = expect_vars(
        &mut server,
        json!({"filter": {"state": two_states()}}),
        vec![],
    );
    let out = lin(&server, &home)
        .args(["list", "--state", "Todo", "--state", "In Progress"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn several_states_comma_separated() {
    let (mut server, home) = setup();
    let m = expect_vars(
        &mut server,
        json!({"filter": {"state": two_states()}}),
        vec![],
    );
    let out = lin(&server, &home)
        .args(["list", "--state", "Todo,In Progress"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn current_cycle() {
    let (mut server, home) = setup();
    let m = expect_vars(
        &mut server,
        json!({"filter": {"cycle": {"isActive": {"eq": true}}}}),
        vec![],
    );
    let out = lin(&server, &home)
        .args(["list", "--cycle", "current"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn cycle_by_number() {
    let (mut server, home) = setup();
    let m = expect_vars(
        &mut server,
        json!({"filter": {"cycle": {"number": {"eq": 12.0}}}}),
        vec![],
    );
    let out = lin(&server, &home)
        .args(["list", "--cycle", "12"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn bad_cycle_is_rejected() {
    let (server, home) = setup();
    let out = lin(&server, &home)
        .args(["list", "--cycle", "soon"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(stderr(&out).contains("current"), "{}", stderr(&out));
}

#[test]
fn default_order_is_updated() {
    let (mut server, home) = setup();
    let m = expect_vars(&mut server, json!({"orderBy": "updatedAt"}), vec![]);
    let out = lin(&server, &home).arg("list").output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn sort_by_created() {
    let (mut server, home) = setup();
    let m = expect_vars(&mut server, json!({"orderBy": "createdAt"}), vec![]);
    let out = lin(&server, &home)
        .args(["list", "--sort", "created"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn group_by_project_keeps_order_and_puts_no_project_last() {
    let (mut server, home) = setup();
    expect_vars(
        &mut server,
        json!({}),
        vec![
            node("ENG-5", None),
            node("ENG-4", Some("beta")),
            node("ENG-3", Some("Alpha")),
            node("ENG-2", Some("beta")),
            node("ENG-1", None),
        ],
    );
    let out = lin(&server, &home)
        .args(["list", "--group-by", "project"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let ids: Vec<String> = stdout(&out)
        .lines()
        .map(|l| l.split('\t').next().unwrap().to_string())
        .collect();
    assert_eq!(
        ids,
        [
            "Alpha (1)",
            "ENG-3",
            "",
            "beta (2)",
            "ENG-4",
            "ENG-2",
            "",
            "No project (2)",
            "ENG-5",
            "ENG-1"
        ]
    );
}

#[test]
fn group_header_strips_escapes() {
    let (mut server, home) = setup();
    expect_vars(
        &mut server,
        json!({}),
        vec![node("ENG-1", Some("Evil\x1b[2J"))],
    );
    let out = lin(&server, &home)
        .args(["list", "--group-by", "project"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stdout(&out).contains('\x1b'));
    assert!(stdout(&out).starts_with("Evil[2J (1)\n"));
}

#[test]
fn ungrouped_output_unchanged() {
    let (mut server, home) = setup();
    expect_vars(&mut server, json!({}), vec![node("ENG-1", Some("Alpha"))]);
    let out = lin(&server, &home).arg("list").output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "ENG-1\tTodo\tTitle ENG-1\tSam\t-\n");
}

#[test]
fn full_request_my_todo_and_in_progress_this_cycle() {
    let (mut server, home) = setup();
    let m = expect_vars(
        &mut server,
        json!({
            "orderBy": "createdAt",
            "filter": {
                "assignee": {"isMe": {"eq": true}},
                "state": two_states(),
                "cycle": {"isActive": {"eq": true}}
            }
        }),
        vec![node("ENG-2", Some("Alpha")), node("ENG-1", None)],
    );
    let out = lin(&server, &home)
        .args([
            "list",
            "--assignee",
            "me",
            "--state",
            "Todo,In Progress",
            "--cycle",
            "current",
            "--sort",
            "created",
            "--group-by",
            "project",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
    assert!(stdout(&out).contains("Alpha (1)\nENG-2\t"));
    assert!(stdout(&out).contains("No project (1)\nENG-1\t"));
}

#[test]
fn hint_when_limit_reached() {
    let (mut server, home) = setup();
    expect_vars(
        &mut server,
        json!({"first": 2}),
        vec![node("ENG-2", None), node("ENG-1", None)],
    );
    let out = lin(&server, &home)
        .args(["list", "--limit", "2"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stderr(&out).contains("--limit"), "{}", stderr(&out));
}
