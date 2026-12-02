//! Typed GraphQL queries, generated at build time from `schema.graphql` and `queries/*.graphql`.
//! A field that does not exist in Linear's schema fails the build.

#![allow(clippy::upper_case_acronyms)]

use graphql_client::GraphQLQuery;

// Custom scalars used by the queries.
pub type DateTime = String;
// Only reachable through IssueFilter fields lin never sets.
pub type DateTimeOrDuration = String;
pub type Duration = String;
pub type TimelessDateOrDuration = String;
// Reachable through IssueUpdateInput fields lin never sets.
pub type TimelessDate = String;
#[allow(dead_code)]
pub type JSONObject = serde_json::Value;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/viewer.graphql",
    response_derives = "Debug, Serialize"
)]
pub struct Viewer;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/issue_detail.graphql",
    response_derives = "Debug, Serialize, Clone"
)]
pub struct IssueDetail;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/issue_by_branch.graphql",
    response_derives = "Debug, Serialize"
)]
pub struct IssueByBranch;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/search_issues.graphql",
    response_derives = "Debug, Serialize",
    variables_derives = "Debug, Default",
    skip_serializing_none
)]
pub struct SearchIssues;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/list_issues.graphql",
    response_derives = "Debug, Serialize",
    variables_derives = "Debug, Default",
    skip_serializing_none
)]
pub struct ListIssues;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/set_context.graphql",
    response_derives = "Debug, Deserialize"
)]
pub struct SetContext;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/issue_labels.graphql",
    response_derives = "Debug",
    variables_derives = "Debug, Default, Clone",
    skip_serializing_none
)]
pub struct IssueLabels;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/cycle_by_number.graphql",
    response_derives = "Debug"
)]
pub struct CycleByNumber;

/// Sent with `Client::query_json`: the generated `Variables` would serialize every unset
/// `IssueUpdateInput` field as `null` (clearing it), or drop them all with
/// `skip_serializing_none`, which cannot send the `null` that clears a field.
#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "schema.graphql",
    query_path = "queries/set_issue.graphql",
    response_derives = "Debug",
    variables_derives = "Default"
)]
pub struct SetIssue;
