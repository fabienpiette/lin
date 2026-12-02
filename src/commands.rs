//! One function per command.

use std::process::ExitCode;

use anyhow::Result;

use crate::cli::{GroupBy, Sort};
use crate::client::Client;
use crate::filter;
use crate::issue_ref;
use crate::prs;
use crate::queries::{ListIssues, SearchIssues, Viewer, list_issues, search_issues, viewer};
use crate::render::{self, Row, row_line, use_color};

pub fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub fn me(client: &Client, json: bool) -> Result<()> {
    let data = client.query::<Viewer>(viewer::Variables)?;
    if json {
        return print_json(&data);
    }
    let v = &data.viewer;
    let c = render::clean;
    println!("{} ({}) <{}>", c(&v.name), c(&v.display_name), c(&v.email));
    for t in &v.teams.nodes {
        println!("  {}\t{}", c(&t.key), c(&t.name));
    }
    Ok(())
}

/// Prints `value`; with `copy`, also copies it and says which tool did, on stderr.
fn emit(value: &str, copy: bool) -> Result<()> {
    let value = &render::clean(value);
    println!("{value}");
    if copy {
        let tool = crate::clipboard::copy(value)?;
        eprintln!("copied ({tool})");
    }
    Ok(())
}

pub fn branch(client: &Client, id: Option<&str>, copy: bool) -> Result<()> {
    let issue = issue_ref::resolve(client, id)?;
    emit(&issue.branch_name, copy)
}

/// `lin id ENG-1`: fetches the issue so a wrong ID fails here rather than after pasting.
pub fn id_exact(client: &Client, identifier: &str, copy: bool) -> Result<()> {
    let issue = issue_ref::fetch(client, identifier)?;
    emit(&issue.identifier, copy)
}

pub fn open(client: &Client, id: Option<&str>) -> Result<()> {
    let issue = issue_ref::resolve(client, id)?;
    let url = render::clean(&issue.url);
    std::process::Command::new("xdg-open")
        .arg(&url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("cannot run xdg-open: {e}"))?;
    println!("{url}");
    Ok(())
}

/// Converts a generated list node to a `Row`. Search and list nodes are distinct types with
/// the same fields.
macro_rules! to_row {
    ($n:expr) => {
        Row {
            id: $n.identifier.clone(),
            state: $n.state.name.clone(),
            title: $n.title.clone(),
            assignee: $n.assignee.as_ref().map(|a| a.display_name.clone()),
            labels: $n.labels.nodes.iter().map(|l| l.name.clone()).collect(),
        }
    };
}

fn print_rows(rows: &[Row]) {
    let color = use_color();
    for r in rows {
        println!("{}", row_line(r, color));
    }
}

/// Asks for more than `limit` because Linear applies the filter after picking candidates.
fn search_nodes(
    client: &Client,
    text: &str,
    spec: &filter::Spec,
    limit: u32,
) -> Result<Vec<search_issues::SearchIssuesSearchIssuesNodes>> {
    let first = (limit * 2).max(limit + 10).min(250);
    let vars = search_issues::Variables {
        term: text.to_string(),
        filter: filter::for_search(spec),
        first: Some(first as i64),
    };
    let mut nodes = client.query::<SearchIssues>(vars)?.search_issues.nodes;
    nodes.truncate(limit as usize);
    Ok(nodes)
}

pub fn search(
    client: &Client,
    text: &str,
    spec: &filter::Spec,
    limit: u32,
    json: bool,
) -> Result<()> {
    let nodes = search_nodes(client, text, spec, limit)?;
    if json {
        return print_json(&nodes);
    }
    print_rows(&nodes.iter().map(|n| to_row!(n)).collect::<Vec<_>>());
    Ok(())
}

pub struct ListOpts {
    pub limit: u32,
    pub json: bool,
    pub sort: Sort,
    pub group_by: Option<GroupBy>,
}

pub fn list(client: &Client, spec: &filter::Spec, opts: &ListOpts) -> Result<()> {
    let vars = list_issues::Variables {
        filter: filter::for_list(spec),
        first: Some(opts.limit as i64),
        order_by: Some(match opts.sort {
            Sort::Updated => list_issues::PaginationOrderBy::updatedAt,
            Sort::Created => list_issues::PaginationOrderBy::createdAt,
        }),
    };
    let nodes = client.query::<ListIssues>(vars)?.issues.nodes;
    if nodes.len() >= opts.limit as usize {
        eprintln!(
            "lin: showing the first {} issues; there may be more (--limit, up to 250)",
            opts.limit
        );
    }
    if opts.json {
        return print_json(&nodes);
    }
    match opts.group_by {
        None => print_rows(&nodes.iter().map(|n| to_row!(n)).collect::<Vec<_>>()),
        Some(GroupBy::Project) => {
            let groups = render::group(
                nodes
                    .iter()
                    .map(|n| (n.project.as_ref().map(|p| p.name.clone()), to_row!(n))),
            );
            let color = use_color();
            let blocks: Vec<String> = groups
                .iter()
                .map(|(name, rows)| {
                    let mut lines = vec![render::group_header(
                        name.as_deref().unwrap_or("No project"),
                        rows.len(),
                        color,
                    )];
                    lines.extend(rows.iter().map(|r| row_line(r, color)));
                    lines.join("\n")
                })
                .collect();
            if !blocks.is_empty() {
                println!("{}", blocks.join("\n\n"));
            }
        }
    }
    Ok(())
}

/// `lin id <text>`: the identifier only when exactly one issue matches.
/// Several matches: list them, copy nothing, exit 2.
pub fn id_text(client: &Client, text: &str, spec: &filter::Spec, copy: bool) -> Result<ExitCode> {
    let nodes = search_nodes(client, text, spec, 25)?;
    match nodes.len() {
        0 => anyhow::bail!("no issue matches \"{text}\""),
        1 => {
            emit(&nodes[0].identifier, copy)?;
            Ok(ExitCode::SUCCESS)
        }
        n => {
            print_rows(&nodes.iter().map(|n| to_row!(n)).collect::<Vec<_>>());
            eprintln!("{n} issues match; nothing copied");
            Ok(ExitCode::from(2))
        }
    }
}

pub fn show(client: &Client, id: Option<&str>, json: bool) -> Result<()> {
    let issue = issue_ref::resolve(client, id)?;
    if json {
        return print_json(&issue);
    }
    let prs = prs::pull_requests(&issue.attachments.nodes);
    let prs_line = if prs.is_empty() {
        "PRs: -".to_string()
    } else {
        let lines: Vec<String> = prs
            .iter()
            .map(|p| format!("  #{} {} {} {}", p.number, p.state, p.title, p.url))
            .collect();
        format!("PRs:\n{}", lines.join("\n"))
    };
    println!("{}", render::render_show(&issue, &prs_line, use_color()));
    Ok(())
}

pub fn comments(client: &Client, id: Option<&str>, json: bool) -> Result<()> {
    let issue = issue_ref::resolve(client, id)?;
    if json {
        return print_json(&issue.comments.nodes);
    }
    println!("{}", render::render_comments(&issue, use_color()));
    Ok(())
}

pub fn prs(client: &Client, id: Option<&str>, json: bool) -> Result<()> {
    let issue = issue_ref::resolve(client, id)?;
    let prs = prs::pull_requests(&issue.attachments.nodes);
    if json {
        return print_json(&prs);
    }
    for p in prs {
        println!("#{}\t{}\t{}\t{}", p.number, p.state, p.title, p.url);
    }
    Ok(())
}
