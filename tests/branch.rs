mod common;

use common::*;
use serde_json::json;
use std::process::Command as Std;

#[test]
fn branch_prints_branch_name() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let out = lin(&server, &home)
        .args(["branch", "ENG-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "sam/eng-1-fix-login\n");
}

#[test]
fn id_with_identifier_does_not_search() {
    let (mut server, home) = setup();
    mock_issue(&mut server, issue_json());
    let search = mock_op(&mut server, "SearchIssues", 200, json!({})).expect(0);
    let out = lin(&server, &home).args(["id", "eng-1"]).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "ENG-1\n");
    search.assert();
}

#[test]
fn lowercase_identifier_is_sent_uppercased() {
    let (mut server, home) = setup();
    let m = mock_op(
        &mut server,
        "\"id\":\"ENG-1\"",
        200,
        json!({"data": {"issue": issue_json()}}),
    );
    let out = lin(&server, &home)
        .args(["branch", "eng-1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn not_found() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "IssueDetail",
        200,
        json!({"errors": [{
            "message": "Entity not found: Issue", "extensions": {"code": "INVALID_INPUT"}
        }]}),
    );
    let out = lin(&server, &home)
        .args(["branch", "ENG-999"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stderr(&out).trim(), "lin: ENG-999 not found");
}

#[test]
fn non_identifier_argument_refused() {
    let (server, home) = setup();
    let out = lin(&server, &home)
        .args(["branch", "login"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("\"login\" is not an issue ID"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn no_id_outside_git() {
    let (server, home) = setup();
    let dir = tempfile::tempdir().unwrap();
    let out = lin(&server, &home)
        .current_dir(dir.path())
        .arg("show")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("not a git repository"),
        "{}",
        stderr(&out)
    );
}

fn git_repo_on(branch: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        assert!(
            Std::new("git")
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    git(&["init", "-q"]);
    git(&["checkout", "-q", "-b", branch]);
    dir
}

#[test]
fn no_id_unknown_branch() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "IssueByBranch",
        200,
        json!({"data": {"issueVcsBranchSearch": null}}),
    );
    let repo = git_repo_on("main");
    let out = lin(&server, &home)
        .current_dir(repo.path())
        .args(["branch"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("no Linear issue for branch main"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn no_id_uses_git_branch() {
    let (mut server, home) = setup();
    let by_branch = mock_op(
        &mut server,
        "sam/eng-1-fix-login",
        200,
        json!({"data": {"issueVcsBranchSearch": {"identifier": "ENG-1"}}}),
    );
    mock_issue(&mut server, issue_json());
    let repo = git_repo_on("sam/eng-1-fix-login");
    let out = lin(&server, &home)
        .current_dir(repo.path())
        .arg("branch")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "sam/eng-1-fix-login\n");
    by_branch.assert();
}
