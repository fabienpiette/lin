//! Terminal output: list rows, the issue view and Markdown.

use std::io::IsTerminal;

use crate::issue_ref::Issue;

/// One issue in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub state: String,
    pub title: String,
    pub assignee: Option<String>,
    pub labels: Vec<String>,
}

/// Removes control characters (C0, DEL, C1) except newline and tab. Text from Linear is
/// written by other people; an escape sequence in it must not reach the terminal.
pub fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}

/// Colors only on a terminal, and never with `NO_COLOR` set.
pub fn use_color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// Tab-separated so `cut -f1` gives the ID. Missing values print `-`, never a blank.
pub fn row_line(r: &Row, color: bool) -> String {
    let state = if color {
        format!("\x1b[36m{}\x1b[0m", one_line(&r.state))
    } else {
        one_line(&r.state)
    };
    let labels = if r.labels.is_empty() {
        "-".to_string()
    } else {
        one_line(&r.labels.join(","))
    };
    format!(
        "{}\t{}\t{}\t{}\t{}",
        one_line(&r.id),
        state,
        one_line(&r.title),
        r.assignee
            .as_deref()
            .map(one_line)
            .unwrap_or_else(|| "-".to_string()),
        labels
    )
}

/// Groups rows by key, keeping each group's rows in their original order. Groups are sorted
/// by key, case-insensitively, and the rows with no key come last.
pub fn group(
    rows: impl IntoIterator<Item = (Option<String>, Row)>,
) -> Vec<(Option<String>, Vec<Row>)> {
    let mut groups: Vec<(Option<String>, Vec<Row>)> = Vec::new();
    for (key, row) in rows {
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    groups.sort_by_cached_key(|(k, _)| (k.is_none(), k.as_deref().map(str::to_lowercase)));
    groups
}

/// `Name (count)`, bold on a terminal.
pub fn group_header(name: &str, count: usize, color: bool) -> String {
    let text = format!("{} ({count})", one_line(name));
    if color {
        format!("\x1b[1m{text}\x1b[0m")
    } else {
        text
    }
}

/// Tabs or newlines inside a title would break the columns.
fn one_line(s: &str) -> String {
    clean(&s.replace(['\t', '\n', '\r'], " "))
}

/// Markdown for the terminal; without color, the raw text unchanged.
fn markdown(md: &str, color: bool) -> String {
    let md = &clean(md);
    if !color {
        return md.trim_end().to_string();
    }
    let width = termimad::terminal_size().0.clamp(40, 120) as usize;
    termimad::MadSkin::default()
        .text(md, Some(width))
        .to_string()
        .trim_end()
        .to_string()
}

/// `2026-11-17T09:00:00.000Z` → `2026-11-17 09:00`.
fn short_date(iso: &str) -> String {
    match (iso.get(0..10), iso.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {t}"),
        _ => iso.to_string(),
    }
}

fn bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn render_comments(issue: &Issue, color: bool) -> String {
    let mut comments: Vec<_> = issue.comments.nodes.iter().collect();
    if comments.is_empty() {
        return "No comments.".to_string();
    }
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    let mut out = Vec::new();
    for c in comments {
        let author = c
            .user
            .as_ref()
            .map(|u| u.display_name.clone())
            .or_else(|| c.bot_actor.as_ref().and_then(|b| b.name.clone()))
            .unwrap_or_else(|| "-".to_string());
        let header = clean(&format!("── {author} · {}", short_date(&c.created_at)));
        out.push(bold(&header, color));
        out.push(markdown(&c.body, color));
        out.push(String::new());
    }
    out.join("\n").trim_end().to_string()
}

/// `Sub-issues: -`, or one indented `ID [Status] Title` line per sub-issue.
fn sub_issues(issue: &Issue) -> String {
    let lines: Vec<String> = issue
        .children
        .nodes
        .iter()
        .map(|c| {
            one_line(&format!(
                "  {} [{}] {}",
                c.identifier, c.state.name, c.title
            ))
        })
        .collect();
    if lines.is_empty() {
        "Sub-issues: -".to_string()
    } else {
        format!("Sub-issues:\n{}", lines.join("\n"))
    }
}

pub fn render_show(issue: &Issue, prs_line: &str, color: bool) -> String {
    let dash = |o: Option<String>| {
        o.filter(|s| !s.is_empty())
            .unwrap_or_else(|| "-".to_string())
    };
    let labels: Vec<_> = issue.labels.nodes.iter().map(|l| l.name.clone()).collect();
    let cycle = issue.cycle.as_ref().map(|c| match &c.name {
        Some(n) if !n.is_empty() => format!("{} ({n})", c.number),
        _ => format!("{}", c.number),
    });
    let mut out = vec![
        bold(
            &one_line(&format!("{}  {}", issue.identifier, issue.title)),
            color,
        ),
        String::new(),
        format!("Status: {}", issue.state.name),
        format!("Priority: {}", issue.priority_label),
        format!(
            "Assignee: {}",
            dash(issue.assignee.as_ref().map(|a| a.display_name.clone()))
        ),
        format!(
            "Labels: {}",
            if labels.is_empty() {
                "-".to_string()
            } else {
                labels.join(", ")
            }
        ),
        format!("Team: {}", issue.team.key),
        format!(
            "Project: {}",
            dash(issue.project.as_ref().map(|p| p.name.clone()))
        ),
        format!("Cycle: {}", dash(cycle)),
        format!(
            "Parent: {}",
            dash(issue.parent.as_ref().map(|p| {
                one_line(&format!("{} [{}] {}", p.identifier, p.state.name, p.title))
            }))
        ),
        sub_issues(issue),
        format!("URL: {}", issue.url),
        format!("Branch: {}", issue.branch_name),
        prs_line.to_string(),
        String::new(),
    ];
    // Header fields come from Linear; strip control characters (titles were cleaned above,
    // and no header line holds the ANSI codes added by bold()).
    for line in out.iter_mut().skip(1) {
        *line = clean(line);
    }
    match issue.description.as_deref().map(str::trim) {
        Some(d) if !d.is_empty() => out.push(markdown(d, color)),
        _ => out.push("(no description)".to_string()),
    }
    out.push(String::new());
    out.push(bold("Comments", color));
    out.push(render_comments(issue, color));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_with_tab_stays_one_column() {
        let r = Row {
            id: "ENG-1".into(),
            state: "Todo".into(),
            title: "a\tb\nc".into(),
            assignee: None,
            labels: vec![],
        };
        assert_eq!(row_line(&r, false), "ENG-1\tTodo\ta b c\t-\t-");
    }

    fn issue() -> Issue {
        serde_json::from_value(serde_json::json!({
            "identifier": "ENG-1", "title": "Fix login", "url": "u", "branchName": "b",
            "priorityLabel": "High", "description": "Login **fails** on Safari.",
            "state": {"name": "Todo", "type": "unstarted"}, "assignee": null,
            "team": {"key": "ENG"}, "project": null, "cycle": null,
            "labels": {"nodes": []}, "comments": {"nodes": []}, "attachments": {"nodes": []},
            "parent": null, "children": {"nodes": []}
        }))
        .unwrap()
    }

    #[test]
    fn colored_show_renders_markdown() {
        let s = render_show(&issue(), "PRs: -", true);
        assert!(s.contains('\x1b'), "{s}");
        assert!(s.contains("Safari"), "{s}");
        assert!(!s.contains("**fails**"), "markdown not rendered: {s}");
    }
}
