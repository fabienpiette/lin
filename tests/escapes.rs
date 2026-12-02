//! Text written by other Linear users must not reach the terminal as control sequences
//! (e.g. OSC 52 writes the clipboard, CSI 2J clears the screen).

mod common;

use common::*;
use serde_json::json;

const OSC52: &str = "\x1b]52;c;ZXZpbA==\x07";
const CLEAR: &str = "\x1b[2J";
const C1_CSI: &str = "\u{9b}2J";

fn hostile_issue() -> serde_json::Value {
    let mut issue = issue_json();
    issue["title"] = json!(format!("Fix{OSC52} login"));
    issue["description"] = json!(format!("desc{CLEAR}ription"));
    issue["labels"] = json!({"nodes": [{"name": format!("bug{C1_CSI}")}]});
    issue["assignee"] = json!({"displayName": format!("Ja{CLEAR}ne")});
    issue["comments"] = json!({"nodes": [{
        "body": format!("hi{OSC52}there"), "createdAt": "2026-11-17T09:00:00.000Z",
        "user": {"displayName": format!("Bo{C1_CSI}b")}, "botActor": null
    }]});
    issue["attachments"] = json!({"nodes": [{
        "title": format!("PR{CLEAR}"), "url": "https://github.com/o/r/pull/1",
        "sourceType": "github", "metadata": {"status": format!("open{CLEAR}")}
    }]});
    issue
}

fn assert_clean(s: &str) {
    assert!(!s.contains('\x1b'), "ESC in output: {s:?}");
    assert!(!s.contains('\u{9b}'), "C1 CSI in output: {s:?}");
    assert!(!s.contains('\x07'), "BEL in output: {s:?}");
}

#[test]
fn show_strips_control_sequences() {
    let (mut server, home) = setup();
    mock_issue(&mut server, hostile_issue());
    let out = lin(&server, &home)
        .args(["show", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert_clean(&s);
    assert!(s.contains("Fix]52;c;ZXZpbA== login"), "{s}");
    assert!(s.contains("hi") && s.contains("there"), "{s}");
}

#[test]
fn prs_strip_control_sequences() {
    let (mut server, home) = setup();
    mock_issue(&mut server, hostile_issue());
    let out = lin(&server, &home).args(["prs", "ENG-1"]).output().unwrap();
    assert_clean(&stdout(&out));
}

#[test]
fn search_rows_strip_control_sequences() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "SearchIssues",
        200,
        json!({"data": {"searchIssues": {"nodes": [{
            "identifier": "ENG-1", "title": format!("t{OSC52}"),
            "state": {"name": format!("Todo{CLEAR}")},
            "assignee": {"displayName": format!("J{C1_CSI}")},
            "labels": {"nodes": [{"name": format!("l{CLEAR}")}]}
        }]}}}),
    );
    let out = lin(&server, &home).args(["search", "x"]).output().unwrap();
    assert_clean(&stdout(&out));
}

#[test]
fn me_strips_control_sequences() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        200,
        json!({"data": {"viewer": {
            "name": format!("Jane{CLEAR}"), "displayName": format!("j{OSC52}"),
            "email": format!("j@x{C1_CSI}"),
            "teams": {"nodes": [{"key": "ENG", "name": format!("Team\x1b]0;pwn\x07{CLEAR}")}]}
        }}}),
    );
    let out = lin(&server, &home).arg("me").output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_clean(&stdout(&out));
}

#[test]
fn api_error_message_strips_control_sequences() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        200,
        json!({"errors": [{"message": format!("bad\x1b]0;pwn\x07{CLEAR}")}]}),
    );
    let out = lin(&server, &home).arg("me").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = stderr(&out);
    assert_clean(&e);
    assert!(e.contains("bad"), "{e}");
}

#[test]
fn open_url_strips_control_sequences() {
    let (mut server, home) = setup();
    let mut issue = issue_json();
    issue["url"] = json!(format!("https://linear.app/x{CLEAR}"));
    mock_issue(&mut server, issue);
    // An empty PATH apart from a fake xdg-open, so no browser opens during the test.
    let bin = tempfile::tempdir().unwrap();
    let fake = bin.path().join("xdg-open");
    std::fs::write(&fake, "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = lin(&server, &home)
        .env("PATH", bin.path())
        .args(["open", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_clean(&stdout(&out));
}
