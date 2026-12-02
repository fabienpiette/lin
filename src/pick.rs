//! `lin set` with no flag: a menu to pick each property's new value, then one save.

use std::process::ExitCode;

use anyhow::Result;
use inquire::{InquireError, MultiSelect, Select};

use crate::client::Client;
use crate::issue_ref::Issue;
use crate::render::clean;
use crate::resolve::{self, Choice, Context, Request, Target};
use crate::set;

/// The changes picked so far.
#[derive(Debug, Default, Clone)]
pub struct Draft {
    pub req: Request,
}

const PROPS: [&str; 6] = [
    "status", "priority", "assignee", "labels", "project", "cycle",
];
const PRIORITY_WORDS: [&str; 5] = ["none", "urgent", "high", "medium", "low"];

impl Draft {
    /// One line per property (`status     Todo` or `status     Todo → In Review`), then
    /// `Save (N changes)` and `Cancel`.
    pub fn menu(&self, before: &Issue) -> Vec<String> {
        let now = resolve::shown(before);
        let target = |t: &Option<Target>| {
            t.as_ref().map(|t| match t {
                Target::Set { name, .. } => name.clone(),
                Target::Clear => "-".to_string(),
            })
        };
        let pending = [
            target(&self.req.status),
            self.req
                .priority
                .map(|p| resolve::priority_label(p).to_string()),
            target(&self.req.assignee),
            self.pending_labels(before),
            target(&self.req.project),
            target(&self.req.cycle),
        ];
        let mut lines: Vec<String> = PROPS
            .iter()
            .zip(now.iter().zip(pending))
            .map(|(prop, (cur, new))| match new {
                Some(new) => clean(&format!("{prop:<10} {cur} → {new}")),
                None => clean(&format!("{prop:<10} {cur}")),
            })
            .collect();
        let n = self.changes();
        lines.push(format!(
            "Save ({n} change{})",
            if n == 1 { "" } else { "s" }
        ));
        lines.push("Cancel".into());
        lines
    }

    /// The label list after the pending adds and removes, or None when there are none.
    fn pending_labels(&self, before: &Issue) -> Option<String> {
        if self.req.add_labels.is_empty() && self.req.remove_labels.is_empty() {
            return None;
        }
        let name = |t: &Target| match t {
            Target::Set { name, .. } => name.clone(),
            Target::Clear => String::new(),
        };
        let removed: Vec<String> = self.req.remove_labels.iter().map(name).collect();
        let mut names: Vec<String> = before
            .labels
            .nodes
            .iter()
            .map(|l| l.name.clone())
            .filter(|n| !removed.contains(n))
            .chain(self.req.add_labels.iter().map(name))
            .collect();
        names.sort();
        names.dedup();
        Some(if names.is_empty() {
            "-".into()
        } else {
            names.join(", ")
        })
    }

    /// Turns the labels ticked in the multi-select into adds and removes. Only labels the
    /// picker offered (`ctx.labels`) can be removed.
    pub fn set_labels(&mut self, ctx: &Context, selected_ids: &[String]) {
        let current = &ctx.current.label_ids;
        let target = |c: &Choice| Target::Set {
            id: c.id.clone(),
            name: c.name.clone(),
        };
        self.req.add_labels = ctx
            .labels
            .iter()
            .filter(|c| selected_ids.contains(&c.id) && !current.contains(&c.id))
            .map(target)
            .collect();
        self.req.remove_labels = ctx
            .labels
            .iter()
            .filter(|c| current.contains(&c.id) && !selected_ids.contains(&c.id))
            .map(target)
            .collect();
    }

    pub fn changes(&self) -> usize {
        let r = &self.req;
        [
            r.status.is_some(),
            r.priority.is_some(),
            r.assignee.is_some(),
            r.project.is_some(),
            r.cycle.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count()
            + r.add_labels.len()
            + r.remove_labels.len()
    }
}

/// The menu loop. Esc on a value goes back to the menu; Esc, Ctrl-C or Cancel on the menu
/// sends nothing.
pub fn run(client: &Client, ctx: &Context, before: &Issue, json: bool) -> Result<ExitCode> {
    // The title is printed once: as the prompt message, inquire would echo it (wrapped) after
    // every pick.
    eprintln!(
        "{}",
        clean(&format!("{}  {}", before.identifier, before.title))
    );
    let mut draft = Draft::default();
    let mut cursor = 0;
    loop {
        let items = draft.menu(before);
        let picked = Select::new("change:", items.clone())
            .with_page_size(items.len())
            .with_starting_cursor(cursor)
            .raw_prompt();
        let idx = match picked {
            Ok(o) => o.index,
            Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => usize::MAX,
            Err(e) => return Err(e.into()),
        };
        cursor = idx.min(items.len() - 1);
        let cur = &ctx.current;
        match idx {
            0 => {
                if let Some(t) = pick_one("status", &ctx.states, Some(&cur.state_id), false)? {
                    draft.req.status = t;
                }
            }
            1 => {
                if let Some(p) = pick_priority(cur.priority)? {
                    draft.req.priority = p;
                }
            }
            2 => {
                if let Some(t) = pick_one("assignee", &ctx.users, cur.assignee_id.as_ref(), true)? {
                    draft.req.assignee = t;
                }
            }
            3 => {
                if let Some(ids) = pick_labels(ctx)? {
                    draft.set_labels(ctx, &ids);
                }
            }
            4 => {
                if let Some(t) = pick_one("project", &ctx.projects, cur.project_id.as_ref(), true)?
                {
                    draft.req.project = t;
                }
            }
            5 => {
                if let Some(t) = pick_one("cycle", &ctx.cycles, cur.cycle_id.as_ref(), true)? {
                    draft.req.cycle = t;
                }
            }
            6 => {
                if draft.changes() == 0 {
                    eprintln!("nothing to change");
                    return Ok(ExitCode::SUCCESS);
                }
                return set::apply(client, ctx, before, &draft.req, json);
            }
            _ => {
                eprintln!("canceled, nothing sent");
                return Ok(ExitCode::SUCCESS);
            }
        }
    }
}

/// `Ok(None)`: Esc, back to the menu. `Ok(Some(None))`: the current value, no change.
fn pick_one(
    prop: &str,
    choices: &[Choice],
    current: Option<&String>,
    clearable: bool,
) -> Result<Option<Option<Target>>> {
    let mut options: Vec<(Option<&Choice>, String)> = Vec::new();
    if clearable {
        options.push((None, "none".into()));
    }
    options.extend(
        choices
            .iter()
            .filter(|c| !c.hidden || current == Some(&c.id))
            .map(|c| (Some(c), clean(c.detail.as_deref().unwrap_or(&c.name)))),
    );
    let start = options
        .iter()
        .position(|(c, _)| c.map(|c| &c.id) == current)
        .unwrap_or(0);
    let labels: Vec<String> = options.iter().map(|(_, l)| l.clone()).collect();
    let msg = format!("{prop}:");
    let idx = match Select::new(&msg, labels)
        .with_starting_cursor(start)
        .raw_prompt()
    {
        Ok(o) => o.index,
        Err(InquireError::OperationCanceled) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let chosen = options[idx].0;
    if chosen.map(|c| &c.id) == current {
        return Ok(Some(None));
    }
    Ok(Some(Some(match chosen {
        Some(c) => Target::Set {
            id: c.id.clone(),
            name: c.name.clone(),
        },
        None => Target::Clear,
    })))
}

fn pick_priority(current: i64) -> Result<Option<Option<i64>>> {
    let options: Vec<String> = PRIORITY_WORDS.iter().map(|w| w.to_string()).collect();
    let start = usize::try_from(current).unwrap_or(0).min(4);
    match Select::new("priority:", options)
        .with_starting_cursor(start)
        .raw_prompt()
    {
        Ok(o) if o.index as i64 == current => Ok(Some(None)),
        Ok(o) => Ok(Some(Some(o.index as i64))),
        Err(InquireError::OperationCanceled) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The ids ticked, or None on Esc.
fn pick_labels(ctx: &Context) -> Result<Option<Vec<String>>> {
    let labels: Vec<String> = ctx
        .labels
        .iter()
        .map(|c| clean(c.detail.as_deref().unwrap_or(&c.name)))
        .collect();
    let ticked: Vec<usize> = ctx
        .labels
        .iter()
        .enumerate()
        .filter(|(_, c)| ctx.current.label_ids.contains(&c.id))
        .map(|(i, _)| i)
        .collect();
    match MultiSelect::new("labels:", labels)
        .with_default(&ticked)
        .raw_prompt()
    {
        Ok(opts) => Ok(Some(
            opts.iter()
                .map(|o| ctx.labels[o.index].id.clone())
                .collect(),
        )),
        Err(InquireError::OperationCanceled) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::Current;

    fn ctx() -> Context {
        let c = |id: &str, name: &str| Choice {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        };
        Context {
            identifier: "ENG-1".into(),
            team_key: "ENG".into(),
            current: Current {
                state_id: "s-prog".into(),
                priority: 2,
                label_ids: vec!["l-backend".into(), "l-bug".into()],
                ..Default::default()
            },
            states: vec![c("s-prog", "In Progress"), c("s-review", "In Review")],
            labels: vec![
                c("l-backend", "backend"),
                c("l-bug", "bug"),
                c("l-ux", "ux"),
            ],
            ..Default::default()
        }
    }

    fn before() -> Issue {
        serde_json::from_value(serde_json::json!({
            "identifier": "ENG-1", "title": "Fix login", "url": "u", "branchName": "b",
            "priorityLabel": "High", "description": null,
            "state": {"name": "In Progress", "type": "started"},
            "assignee": {"displayName": "Jane"}, "team": {"key": "ENG"},
            "project": null, "cycle": null,
            "labels": {"nodes": [{"name": "backend"}, {"name": "bug"}]},
            "comments": {"nodes": []}, "attachments": {"nodes": []},
            "parent": null, "children": {"nodes": []}
        }))
        .unwrap()
    }

    #[test]
    fn menu_shows_current_values() {
        let m = Draft::default().menu(&before());
        assert_eq!(
            m,
            vec![
                "status     In Progress",
                "priority   High",
                "assignee   Jane",
                "labels     backend, bug",
                "project    -",
                "cycle      -",
                "Save (0 changes)",
                "Cancel",
            ]
        );
    }

    #[test]
    fn menu_shows_pending() {
        let mut d = Draft::default();
        d.req.status = Some(Target::Set {
            id: "s-review".into(),
            name: "In Review".into(),
        });
        d.req.priority = Some(1);
        d.req.assignee = Some(Target::Clear);
        let m = d.menu(&before());
        assert_eq!(m[0], "status     In Progress → In Review");
        assert_eq!(m[1], "priority   High → Urgent");
        assert_eq!(m[2], "assignee   Jane → -");
        assert_eq!(m[6], "Save (3 changes)");
        d.req.priority = None;
        d.req.assignee = None;
        assert_eq!(d.menu(&before())[6], "Save (1 change)");
    }

    #[test]
    fn label_multiselect_diff() {
        let mut d = Draft::default();
        d.set_labels(&ctx(), &["l-backend".into(), "l-ux".into()]);
        assert_eq!(
            d.req.add_labels,
            vec![Target::Set {
                id: "l-ux".into(),
                name: "ux".into()
            }]
        );
        assert_eq!(
            d.req.remove_labels,
            vec![Target::Set {
                id: "l-bug".into(),
                name: "bug".into()
            }]
        );
        assert_eq!(d.changes(), 2);
        assert_eq!(
            d.menu(&before())[3],
            "labels     backend, bug → backend, ux"
        );
    }

    #[test]
    fn label_not_offered_is_never_removed() {
        let mut c = ctx();
        c.current.label_ids.push("l-other-team".into());
        let mut d = Draft::default();
        d.set_labels(&c, &["l-backend".into(), "l-bug".into()]);
        assert!(d.req.remove_labels.is_empty());
        assert_eq!(d.changes(), 0);
    }

    #[test]
    fn reselecting_current_labels_clears_pending() {
        let mut d = Draft::default();
        d.set_labels(&ctx(), &["l-ux".into()]);
        d.set_labels(&ctx(), &["l-backend".into(), "l-bug".into()]);
        assert_eq!(d.changes(), 0);
    }
}
