mod common;

use common::*;
use serde_json::json;

fn viewer() -> serde_json::Value {
    json!({"data": {"viewer": {
        "name": "Jane Doe", "displayName": "jane", "email": "jane@example.com",
        "teams": {"nodes": [{"key": "ENG", "name": "Engineering"}]}
    }}})
}

#[test]
fn me_prints_user_and_teams() {
    let (mut server, home) = setup();
    let m = mock_op(&mut server, "Viewer", 200, viewer());
    let out = lin(&server, &home).arg("me").output().unwrap();
    m.assert();
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(s.contains("Jane Doe"), "{s}");
    assert!(s.contains("ENG"), "{s}");
}

#[test]
fn me_json() {
    let (mut server, home) = setup();
    mock_op(&mut server, "Viewer", 200, viewer());
    let out = lin(&server, &home).args(["me", "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(v["viewer"]["name"], "Jane Doe");
}

fn assert_auth_message(out: &std::process::Output) {
    assert_eq!(out.status.code(), Some(1));
    let e = stderr(out);
    assert!(e.contains("Linear rejected the API key"), "{e}");
    assert!(!e.contains("SECRET123") && !stdout(out).contains("SECRET123"));
}

#[test]
fn auth_error() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        200,
        json!({"errors": [{
            "message": "Authentication required, not authenticated",
            "extensions": {"code": "AUTHENTICATION_ERROR"}
        }]}),
    );
    assert_auth_message(&lin(&server, &home).arg("me").output().unwrap());
}

#[test]
fn http_401() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        401,
        json!({"errors": [{"message": "nope"}]}),
    );
    assert_auth_message(&lin(&server, &home).arg("me").output().unwrap());
}

fn assert_rate_message(out: &std::process::Output) {
    assert_eq!(out.status.code(), Some(1));
    let e = stderr(out);
    assert!(
        e.contains("Linear rate limit reached, retry in a minute"),
        "{e}"
    );
}

#[test]
fn rate_limited_429() {
    let (mut server, home) = setup();
    mock_op(&mut server, "Viewer", 429, json!({}));
    assert_rate_message(&lin(&server, &home).arg("me").output().unwrap());
}

#[test]
fn rate_limited_graphql_code() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        200,
        json!({"errors": [{
            "message": "Rate limit exceeded", "extensions": {"code": "RATELIMITED"}
        }]}),
    );
    assert_rate_message(&lin(&server, &home).arg("me").output().unwrap());
}

#[test]
fn other_graphql_error() {
    let (mut server, home) = setup();
    mock_op(
        &mut server,
        "Viewer",
        200,
        json!({"errors": [{"message": "boom"}]}),
    );
    let out = lin(&server, &home).arg("me").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("boom"));
}

#[test]
fn missing_key_message() {
    let (server, home) = setup();
    let out = lin(&server, &home)
        .env_remove("LINEAR_API_KEY")
        .arg("me")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("LINEAR_API_KEY"));
}
