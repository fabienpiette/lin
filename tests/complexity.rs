//! Linear rejects a query over 10,000 complexity points, and a connection without `first`
//! counts as 50 items. List queries must bound their nested connections so `--limit 250` fits.

mod common;

use common::*;
use mockito::Matcher;
use serde_json::json;

fn bounded_labels() -> Matcher {
    Matcher::Regex(r"labels\(first: ?\d+\)".to_string())
}

#[test]
fn search_bounds_labels() {
    let (mut server, home) = setup();
    let m = server
        .mock("POST", "/")
        .match_body(bounded_labels())
        .with_body(json!({"data": {"searchIssues": {"nodes": []}}}).to_string())
        .create();
    let out = lin(&server, &home)
        .args(["search", "x", "--limit", "250"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}

#[test]
fn list_bounds_labels() {
    let (mut server, home) = setup();
    let m = server
        .mock("POST", "/")
        .match_body(bounded_labels())
        .with_body(json!({"data": {"issues": {"nodes": []}}}).to_string())
        .create();
    let out = lin(&server, &home)
        .args(["list", "--limit", "250"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    m.assert();
}
