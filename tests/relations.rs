mod common;

use common::*;
use serde_json::json;

#[test]
fn show_parent_and_sub_issues() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["parent"] = json!({"identifier": "ENG-100", "title": "Login epic",
                             "state": {"name": "In Progress"}});
    issue["children"] = json!({"nodes": [
        {"identifier": "ENG-2", "title": "Safari fix", "state": {"name": "Done"}},
        {"identifier": "ENG-3", "title": "Add test\u{1b}[31m", "state": {"name": "Todo"}}
    ]});
    mock_issue(&mut server, issue);
    let out = lin(&server, &home)
        .args(["show", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(
        s.contains("Parent: ENG-100 [In Progress] Login epic"),
        "{s}"
    );
    assert!(
        s.contains("Sub-issues:\n  ENG-2 [Done] Safari fix\n  ENG-3 [Todo] Add test"),
        "{s}"
    );
    assert!(!s.contains('\u{1b}'), "{s:?}");
}

#[test]
fn show_without_relations() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let s = stdout(
        &lin(&server, &home)
            .args(["show", "ENG-1"])
            .output()
            .unwrap(),
    );
    assert!(s.contains("Parent: -"), "{s}");
    assert!(s.contains("Sub-issues: -"), "{s}");
}

#[test]
fn show_json_has_relations() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["parent"] = json!({"identifier": "ENG-100", "title": "Login epic",
                             "state": {"name": "In Progress"}});
    mock_issue(&mut server, issue);
    let out = lin(&server, &home)
        .args(["show", "ENG-1", "--json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["parent"]["identifier"], "ENG-100");
    assert_eq!(v["children"]["nodes"], json!([]));
}
