//! `lin set`: change an issue's properties in one `issueUpdate` mutation.

use std::io::IsTerminal;
use std::process::ExitCode;

use anyhow::{Result, bail};
use serde_json::{Value, json};

use crate::cli::SetArgs;
use crate::client::Client;
use crate::commands::print_json;
use crate::issue_ref::{self, Issue};
use crate::queries::{
    CycleByNumber, IssueLabels, SetContext, SetIssue, cycle_by_number, issue_labels, set_context,
};
use crate::render::clean;
use crate::resolve::{self, Asked, Context, Request, ResolveError};

/// Workspace label pages fetched at most (250 labels each).
const MAX_LABEL_PAGES: usize = 4;

pub fn run(client: &Client, id: Option<&str>, args: &SetArgs, json: bool) -> Result<ExitCode> {
    let before = issue_ref::resolve(client, id)?;
    if args.is_empty() {
        if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
            bail!("nothing to change; pass a flag or run in a terminal");
        }
        let ctx = load_context(client, &before.identifier, Labels::All)?;
        return crate::pick::run(client, &ctx, &before, json);
    }
    let names: Vec<String> = args
        .add_label
        .iter()
        .chain(&args.remove_label)
        .cloned()
        .collect();
    let labels = if names.is_empty() {
        Labels::None
    } else {
        Labels::Named(names)
    };
    let mut ctx = load_context(client, &before.identifier, labels)?;
    if let Some(n) = args
        .cycle
        .as_deref()
        .map(str::trim)
        .filter(|n| resolve::is_number(n))
    {
        add_cycle_by_number(client, &mut ctx, n)?;
    }
    match resolve::resolve(&args.wanted(), &ctx) {
        Ok(req) => apply(client, &ctx, &before, &req, json),
        Err(errs) => {
            for e in &errs {
                eprintln!("lin: {}", clean(&e.to_string()));
            }
            let ambiguous = errs
                .iter()
                .any(|e| matches!(e, ResolveError::Ambiguous { .. }));
            Ok(ExitCode::from(if ambiguous { 2 } else { 1 }))
        }
    }
}

/// Which workspace labels to fetch.
pub enum Labels {
    None,
    /// Every label, for the menu (capped at `MAX_LABEL_PAGES` pages).
    All,
    /// Labels whose name starts with one of these flag values, for flags.
    Named(Vec<String>),
}

/// Fetches the issue's ids and its team's options, and the workspace labels asked for.
pub fn load_context(client: &Client, identifier: &str, labels: Labels) -> Result<Context> {
    let data = client.query::<SetContext>(set_context::Variables {
        id: identifier.to_string(),
    })?;
    let nodes = match labels {
        Labels::None => Vec::new(),
        Labels::All => fetch_labels(client, label_filter(&[]))?,
        Labels::Named(names) => fetch_labels(client, label_filter(&names))?,
    };
    Ok(resolve::context_from(data, nodes))
}

/// Leaf labels; with names, only those starting with one of them. A value like
/// `bug (ENG)`, which picks one of two same-name labels, is searched as `bug`.
fn label_filter(names: &[String]) -> issue_labels::IssueLabelFilter {
    use issue_labels as m;
    let by_name = |n: &String| {
        let base = match n.trim().rsplit_once(" (") {
            Some((base, rest)) if rest.ends_with(')') => base,
            _ => n.trim(),
        };
        m::IssueLabelFilter {
            name: Some(m::StringComparator {
                starts_with_ignore_case: Some(base.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }
    };
    m::IssueLabelFilter {
        is_group: Some(m::BooleanComparator {
            eq: Some(false),
            ..Default::default()
        }),
        or: Box::new((!names.is_empty()).then(|| names.iter().map(by_name).collect())),
        ..Default::default()
    }
}

fn fetch_labels(
    client: &Client,
    filter: issue_labels::IssueLabelFilter,
) -> Result<Vec<issue_labels::IssueLabelsIssueLabelsNodes>> {
    let mut nodes = Vec::new();
    let mut after = None;
    for _ in 0..MAX_LABEL_PAGES {
        let page = client
            .query::<IssueLabels>(issue_labels::Variables {
                filter: Some(filter.clone()),
                after,
            })?
            .issue_labels;
        nodes.extend(page.nodes);
        if !page.page_info.has_next_page {
            return Ok(nodes);
        }
        after = page.page_info.end_cursor;
    }
    eprintln!(
        "lin: more than {} labels; only the newest are offered",
        MAX_LABEL_PAGES * 250
    );
    Ok(nodes)
}

/// `--cycle N` for a cycle not fetched (a past one): looks it up by number.
fn add_cycle_by_number(client: &Client, ctx: &mut Context, n: &str) -> Result<()> {
    if ctx.cycles.iter().any(|c| c.aliases.iter().any(|a| a == n)) {
        return Ok(());
    }
    let vars = cycle_by_number::Variables {
        team: ctx.team_id.clone(),
        number: n.parse()?,
    };
    for c in client.query::<CycleByNumber>(vars)?.team.cycles.nodes {
        ctx.cycles
            .push(resolve::cycle_choice(c.id, c.number, c.name, c.is_past));
    }
    Ok(())
}

/// Sends the changes in `req`, then prints what changed from a fresh read of the issue.
pub fn apply(
    client: &Client,
    ctx: &Context,
    before: &Issue,
    req: &Request,
    json: bool,
) -> Result<ExitCode> {
    let (input, already) = resolve::to_input(req, ctx);
    if !json {
        for line in &already {
            println!("{}", clean(line));
        }
    }
    if input.is_empty() {
        if json {
            print_json(before)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let vars = json!({"id": ctx.identifier, "input": Value::Object(input)});
    if !client.query_json::<SetIssue>(vars)?.issue_update.success {
        bail!("Linear did not apply the change");
    }
    let after = issue_ref::fetch(client, &ctx.identifier)?;
    if json {
        print_json(&after)?;
    } else {
        for line in resolve::diff(before, &after, &Asked::from(req)) {
            println!("{}", clean(&line));
        }
    }
    let missing = resolve::unmet(&after, req);
    if !missing.is_empty() {
        bail!("Linear did not set: {}", missing.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}
