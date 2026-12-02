//! Blocking GraphQL client for Linear, with the API's failures mapped to short messages.

use std::fmt;
use std::time::Duration;

use graphql_client::GraphQLQuery;
use serde_json::Value;

const DEFAULT_URL: &str = "https://api.linear.app/graphql";

#[derive(Debug, PartialEq)]
pub enum LinError {
    Auth,
    /// The key has no write scope (`lin set`).
    ReadOnlyKey,
    RateLimited,
    NotFound(String),
    Api(String),
    Http(String),
}

impl fmt::Display for LinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinError::Auth => f.write_str(
                "Linear rejected the API key (check LINEAR_API_KEY or ~/.config/lin/config.toml)",
            ),
            LinError::ReadOnlyKey => f.write_str(
                "the API key is read-only: create one with write access in Linear \
                 (Settings → Security & access → Personal API keys) to change issues",
            ),
            LinError::RateLimited => f.write_str("Linear rate limit reached, retry in a minute"),
            LinError::NotFound(id) => write!(f, "{id} not found"),
            LinError::Api(msg) => write!(f, "Linear API error: {msg}"),
            LinError::Http(msg) => write!(f, "cannot reach Linear: {msg}"),
        }
    }
}

impl std::error::Error for LinError {}

pub struct Client {
    http: reqwest::blocking::Client,
    url: String,
    api_key: String,
}

impl Client {
    pub fn new(api_key: String) -> Client {
        let url = std::env::var("LIN_API_URL")
            .ok()
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| DEFAULT_URL.to_string());
        Client::with_url(api_key, url)
    }

    pub fn with_url(api_key: String, url: String) -> Client {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("lin/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        Client { http, url, api_key }
    }

    /// Sends one typed query and returns its `data`. A response with `errors` is an error,
    /// even with HTTP 200.
    pub fn query<Q: GraphQLQuery>(&self, vars: Q::Variables) -> Result<Q::ResponseData, LinError> {
        self.send::<Q, _>(&Q::build_query(vars))
    }

    /// Like `query`, with variables built by hand: needed when a field must be sent as an
    /// explicit `null` and the others left out.
    pub fn query_json<Q: GraphQLQuery>(&self, variables: Value) -> Result<Q::ResponseData, LinError>
    where
        Q::Variables: Default,
    {
        let typed = Q::build_query(Q::Variables::default());
        let body = graphql_client::QueryBody {
            variables,
            query: typed.query,
            operation_name: typed.operation_name,
        };
        self.send::<Q, _>(&body)
    }

    fn send<Q: GraphQLQuery, B: serde::Serialize>(
        &self,
        body: &B,
    ) -> Result<Q::ResponseData, LinError> {
        let resp = self
            .http
            .post(&self.url)
            .header("Authorization", &self.api_key)
            .json(body)
            .send()
            // reqwest errors carry the URL, never the headers, so the key cannot leak here.
            .map_err(|e| LinError::Http(e.without_url().to_string()))?;
        let status = resp.status();
        match status.as_u16() {
            401 | 403 => return Err(LinError::Auth),
            429 => return Err(LinError::RateLimited),
            _ => {}
        }
        let text = resp.text().map_err(|e| LinError::Http(e.to_string()))?;
        let json: Value = serde_json::from_str(&text)
            .map_err(|_| LinError::Http(format!("HTTP {status}, response is not JSON")))?;
        if let Some(err) = errors_to_lin(&json) {
            return Err(err);
        }
        if !status.is_success() {
            return Err(LinError::Http(format!("HTTP {status}")));
        }
        let data = json.get("data").cloned().unwrap_or(Value::Null);
        serde_json::from_value(data).map_err(|e| LinError::Api(format!("unexpected response: {e}")))
    }
}

/// Maps a GraphQL `errors` array to a `LinError`, or `None` when there is none.
fn errors_to_lin(json: &Value) -> Option<LinError> {
    let errors = json.get("errors")?.as_array()?;
    let first = errors.first()?;
    let code = first
        .pointer("/extensions/code")
        .and_then(Value::as_str)
        .unwrap_or("");
    let message = first
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown error")
        .to_string();
    Some(match code {
        "AUTHENTICATION_ERROR" => LinError::Auth,
        "RATELIMITED" => LinError::RateLimited,
        _ if message.starts_with("Invalid scope") => LinError::ReadOnlyKey,
        // The message is server text printed to the terminal: strip control characters.
        _ => LinError::Api(crate::render::clean(&message)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queries::SetIssue;
    use mockito::Matcher;
    use serde_json::json;

    #[test]
    fn query_json_sends_explicit_null() {
        let mut server = mockito::Server::new();
        let m = server
            .mock("POST", "/")
            .match_header("authorization", "k")
            .match_body(Matcher::PartialJson(json!({
                "operationName": "SetIssue",
                "variables": {"id": "ENG-1", "input": {"assigneeId": null}}
            })))
            .with_body(r#"{"data":{"issueUpdate":{"success":true}}}"#)
            .expect(1)
            .create();
        let c = Client::with_url("k".into(), server.url());
        let data = c
            .query_json::<SetIssue>(json!({"id": "ENG-1", "input": {"assigneeId": null}}))
            .unwrap();
        assert!(data.issue_update.success);
        m.assert();
    }

    #[test]
    fn query_json_maps_graphql_errors() {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/")
            .with_body(r#"{"errors":[{"message":"Entity not found"}]}"#)
            .create();
        let c = Client::with_url("k".into(), server.url());
        let err = c
            .query_json::<SetIssue>(json!({"id": "X-1", "input": {}}))
            .unwrap_err();
        assert_eq!(err, LinError::Api("Entity not found".into()));
    }
}
