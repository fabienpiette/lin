//! Turns the names a user typed (`--status "in review"`, `--assignee me`) into Linear ids.
//! Pure: the caller fetches the `Context`; nothing here talks to the network.

use std::fmt;

/// One value a property can take.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    /// Matchable only by an exact name or alias, never by prefix, never offered in a picker
    /// (past cycles).
    pub hidden: bool,
    /// Shown instead of `name` when listing ambiguous candidates (a user's full name, a
    /// label's team).
    pub detail: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Pick<'a> {
    One(&'a Choice),
    Ambiguous(Vec<&'a Choice>),
    Unknown,
}

/// Exact case-insensitive match on the name or an alias first; otherwise a unique
/// case-insensitive prefix among the choices that are not hidden.
pub fn match_name<'a>(input: &str, choices: &'a [Choice]) -> Pick<'a> {
    let needle = input.trim().to_lowercase();
    let keys = |c: &'a Choice| {
        std::iter::once(&c.name)
            .chain(c.aliases.iter())
            .chain(c.detail.iter())
            .map(|k| k.to_lowercase())
    };
    let exact: Vec<&Choice> = choices
        .iter()
        .filter(|c| keys(c).any(|k| k == needle))
        .collect();
    let found = if exact.is_empty() {
        choices
            .iter()
            .filter(|c| !c.hidden && keys(c).any(|k| k.starts_with(&needle)))
            .collect()
    } else {
        exact
    };
    match found.len() {
        0 => Pick::Unknown,
        1 => Pick::One(found[0]),
        _ => Pick::Ambiguous(found),
    }
}

const PRIORITIES: [&str; 5] = ["none", "urgent", "high", "medium", "low"];

/// `none`/`urgent`/`high`/`medium`/`low` (any case) or `0`-`4`.
pub fn parse_priority(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    if let Some(i) = PRIORITIES.iter().position(|p| *p == s) {
        return Some(i as i64);
    }
    s.parse::<i64>().ok().filter(|n| (0..=4).contains(n))
}

/// Linear's `priorityLabel` for a priority number.
pub fn priority_label(p: i64) -> &'static str {
    match p {
        1 => "Urgent",
        2 => "High",
        3 => "Medium",
        4 => "Low",
        _ => "No priority",
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Current {
    pub state_id: String,
    pub priority: i64,
    pub assignee_id: Option<String>,
    pub project_id: Option<String>,
    pub cycle_id: Option<String>,
    pub label_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Context {
    pub issue_id: String,
    pub identifier: String,
    pub team_key: String,
    pub team_id: String,
    pub viewer_id: String,
    pub viewer_name: String,
    pub current: Current,
    pub states: Vec<Choice>,
    pub users: Vec<Choice>,
    pub labels: Vec<Choice>,
    pub projects: Vec<Choice>,
    pub cycles: Vec<Choice>,
    pub active_cycle_id: Option<String>,
    pub next_cycle_id: Option<String>,
}

/// Raw flag values.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wanted {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub add_labels: Vec<String>,
    pub remove_labels: Vec<String>,
    pub project: Option<String>,
    pub cycle: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Set { id: String, name: String },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Request {
    pub status: Option<Target>,
    pub priority: Option<i64>,
    pub assignee: Option<Target>,
    pub add_labels: Vec<Target>,
    pub remove_labels: Vec<Target>,
    pub project: Option<Target>,
    pub cycle: Option<Target>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolveError {
    Ambiguous {
        flag: &'static str,
        input: String,
        candidates: Vec<String>,
    },
    Unknown {
        flag: &'static str,
        input: String,
        team: String,
        choices: Vec<String>,
    },
    BadPriority(String),
}

/// What a flag names, for messages.
fn noun(flag: &str) -> &'static str {
    match flag {
        "--status" => "status",
        "--assignee" => "user",
        "--add-label" | "--remove-label" => "label",
        "--project" => "project",
        _ => "cycle",
    }
}

const MAX_LISTED: usize = 20;

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::Ambiguous {
                flag,
                input,
                candidates,
            } => write!(f, "{flag} {input} is ambiguous: {}", candidates.join(", ")),
            ResolveError::Unknown {
                flag,
                input,
                team,
                choices,
            } => {
                write!(f, "no {} named \"{input}\" in {team}", noun(flag))?;
                if choices.is_empty() {
                    return Ok(());
                }
                let mut listed = choices
                    .iter()
                    .take(MAX_LISTED)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                if choices.len() > MAX_LISTED {
                    listed.push_str(", ...");
                }
                write!(f, ", choose from: {listed}")
            }
            ResolveError::BadPriority(input) => write!(
                f,
                "--priority \"{input}\": use none, urgent, high, medium, low or 0-4"
            ),
        }
    }
}

/// Resolves every flag; all errors are returned together, in flag order.
pub fn resolve(w: &Wanted, ctx: &Context) -> Result<Request, Vec<ResolveError>> {
    let mut errs = Vec::new();
    let mut keep = |r: Result<Target, ResolveError>| r.map_err(|e| errs.push(e)).ok();
    let one =
        |flag, input: &str, choices, clearable| resolve_one(flag, input, choices, clearable, ctx);

    let status = w
        .status
        .as_deref()
        .and_then(|s| keep(one("--status", s, &ctx.states, false)));
    let priority = match w.priority.as_deref() {
        Some(p) => match parse_priority(p) {
            Some(n) => Some(n),
            None => {
                keep(Err(ResolveError::BadPriority(p.to_string())));
                None
            }
        },
        None => None,
    };
    let assignee = w
        .assignee
        .as_deref()
        .and_then(|s| keep(one("--assignee", s, &ctx.users, true)));
    let add_labels = w
        .add_labels
        .iter()
        .filter_map(|s| keep(one("--add-label", s, &ctx.labels, false)))
        .collect();
    let remove_labels = w
        .remove_labels
        .iter()
        .filter_map(|s| keep(one("--remove-label", s, &ctx.labels, false)))
        .collect();
    let project = w
        .project
        .as_deref()
        .and_then(|s| keep(one("--project", s, &ctx.projects, true)));
    let cycle = w
        .cycle
        .as_deref()
        .and_then(|s| keep(one("--cycle", s, &ctx.cycles, true)));

    if !errs.is_empty() {
        return Err(errs);
    }
    Ok(Request {
        status,
        priority,
        assignee,
        add_labels,
        remove_labels,
        project,
        cycle,
    })
}

fn resolve_one(
    flag: &'static str,
    input: &str,
    choices: &[Choice],
    clearable: bool,
    ctx: &Context,
) -> Result<Target, ResolveError> {
    let lower = input.trim().to_lowercase();
    if clearable && lower == "none" {
        return Ok(Target::Clear);
    }
    let by_id = |id: &Option<String>| {
        id.as_ref()
            .and_then(|id| choices.iter().find(|c| &c.id == id))
    };
    let special = match (flag, lower.as_str()) {
        ("--assignee", "me") => {
            // The viewer may not be a member of the issue's team.
            let name = by_id(&Some(ctx.viewer_id.clone()))
                .map_or(ctx.viewer_name.clone(), |c| c.name.clone());
            return Ok(Target::Set {
                id: ctx.viewer_id.clone(),
                name,
            });
        }
        ("--cycle", "current") => Some(by_id(&ctx.active_cycle_id)),
        ("--cycle", "next") => Some(by_id(&ctx.next_cycle_id)),
        _ => None,
    };
    let pick = match special {
        Some(Some(c)) => Pick::One(c),
        Some(None) => Pick::Unknown,
        // A cycle number is matched exactly: `10` must never pick cycle 105.
        None if flag == "--cycle" && is_number(&lower) => {
            let exact: Vec<&Choice> = choices
                .iter()
                .filter(|c| c.aliases.contains(&lower))
                .collect();
            match exact.as_slice() {
                [] => Pick::Unknown,
                [one] => Pick::One(one),
                _ => Pick::Ambiguous(exact),
            }
        }
        None => match_name(input, choices),
    };
    match pick {
        Pick::One(c) => Ok(Target::Set {
            id: c.id.clone(),
            name: c.name.clone(),
        }),
        Pick::Ambiguous(cs) => Err(ResolveError::Ambiguous {
            flag,
            input: input.to_string(),
            candidates: cs
                .iter()
                .map(|c| c.detail.clone().unwrap_or_else(|| c.name.clone()))
                .collect(),
        }),
        Pick::Unknown => Err(ResolveError::Unknown {
            flag,
            input: input.to_string(),
            team: ctx.team_key.clone(),
            choices: choices
                .iter()
                .filter(|c| !c.hidden)
                .map(|c| c.name.clone())
                .collect(),
        }),
    }
}

/// A cycle as `lin show` prints it: `42` or `42 (Name)`.
pub fn cycle_label(number: f64, name: Option<&str>) -> String {
    match name {
        Some(n) if !n.is_empty() => format!("{number} ({n})"),
        _ => format!("{number}"),
    }
}

/// A cycle: named as `lin show` prints it, matchable by number or name; past cycles are
/// hidden (exact number only, never offered in the menu).
pub fn cycle_choice(id: String, number: f64, name: Option<String>, is_past: bool) -> Choice {
    let mut aliases = vec![format!("{number}")];
    aliases.extend(name.clone().filter(|n| !n.is_empty()));
    Choice {
        name: cycle_label(number, name.as_deref()),
        id,
        aliases,
        hidden: is_past,
        detail: None,
    }
}

/// All digits: a cycle number.
pub fn is_number(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// Builds a `Context` from the `SetContext` response and the workspace labels.
pub fn context_from(
    data: crate::queries::set_context::ResponseData,
    labels: Vec<crate::queries::issue_labels::IssueLabelsIssueLabelsNodes>,
) -> Context {
    let issue = data.issue;
    let team = issue.team;
    // The issue's team and up to three ancestors: their labels apply to the issue.
    let mut team_ids = vec![team.id.clone()];
    if let Some(p) = &team.parent {
        team_ids.push(p.id.clone());
        if let Some(p) = &p.parent {
            team_ids.push(p.id.clone());
            if let Some(p) = &p.parent {
                team_ids.push(p.id.clone());
            }
        }
    }
    let choice = |id: String, name: String| Choice {
        id,
        name,
        ..Default::default()
    };
    Context {
        issue_id: issue.id,
        identifier: issue.identifier,
        team_id: team.id.clone(),
        team_key: team.key,
        viewer_id: data.viewer.id,
        viewer_name: data.viewer.display_name,
        current: Current {
            state_id: issue.state.id,
            priority: issue.priority as i64,
            assignee_id: issue.assignee.map(|a| a.id),
            project_id: issue.project.map(|p| p.id),
            cycle_id: issue.cycle.map(|c| c.id),
            label_ids: issue.labels.nodes.into_iter().map(|l| l.id).collect(),
        },
        states: team
            .states
            .nodes
            .into_iter()
            .map(|n| choice(n.id, n.name))
            .collect(),
        users: team
            .members
            .nodes
            .into_iter()
            .filter(|u| u.active)
            .map(|u| Choice {
                id: u.id,
                name: u.display_name,
                aliases: vec![u.name.clone()],
                detail: Some(u.name),
                hidden: false,
            })
            .collect(),
        labels: labels
            .into_iter()
            .filter(|l| l.team.as_ref().is_none_or(|t| team_ids.contains(&t.id)))
            .map(|l| {
                let owner = l
                    .team
                    .as_ref()
                    .map_or("workspace".to_string(), |t| t.key.clone());
                Choice {
                    detail: Some(format!("{} ({owner})", l.name)),
                    ..choice(l.id, l.name)
                }
            })
            .collect(),
        projects: team
            .projects
            .nodes
            .into_iter()
            .filter(|p| {
                p.completed_at.is_none() && p.canceled_at.is_none() && p.archived_at.is_none()
            })
            .map(|p| choice(p.id, p.name))
            .collect(),
        next_cycle_id: team
            .cycles
            .nodes
            .iter()
            .find(|c| c.is_next)
            .map(|c| c.id.clone()),
        cycles: team
            .cycles
            .nodes
            .into_iter()
            .map(|c| cycle_choice(c.id, c.number, c.name, c.is_past))
            .collect(),
        active_cycle_id: team.active_cycle.map(|c| c.id),
    }
}

/// The `IssueUpdateInput` for `req`, leaving out values equal to the current ones; those
/// become "already" lines.
pub fn to_input(
    req: &Request,
    ctx: &Context,
) -> (serde_json::Map<String, serde_json::Value>, Vec<String>) {
    let cur = &ctx.current;
    let mut out = Input::default();
    out.single("status", "stateId", &req.status, Some(&cur.state_id));
    if let Some(p) = req.priority {
        if p == cur.priority {
            out.already
                .push(format!("priority: already {}", priority_label(p)));
        } else {
            out.input.insert("priority".into(), p.into());
        }
    }
    out.single(
        "assignee",
        "assigneeId",
        &req.assignee,
        cur.assignee_id.as_ref(),
    );
    out.labels(
        "addedLabelIds",
        &req.add_labels,
        &cur.label_ids,
        true,
        "already on the issue",
    );
    out.labels(
        "removedLabelIds",
        &req.remove_labels,
        &cur.label_ids,
        false,
        "already absent",
    );
    out.single(
        "project",
        "projectId",
        &req.project,
        cur.project_id.as_ref(),
    );
    out.single("cycle", "cycleId", &req.cycle, cur.cycle_id.as_ref());
    (out.input, out.already)
}

#[derive(Default)]
struct Input {
    input: serde_json::Map<String, serde_json::Value>,
    already: Vec<String>,
}

impl Input {
    /// A nullable id property, left out when equal to the current value.
    fn single(&mut self, prop: &str, key: &str, t: &Option<Target>, current: Option<&String>) {
        let (value, name) = match t {
            None => return,
            Some(Target::Set { id, name }) => (Some(id), name.as_str()),
            Some(Target::Clear) => (None, "none"),
        };
        if value == current {
            self.already.push(format!("{prop}: already {name}"));
        } else {
            let v = value.map_or(serde_json::Value::Null, |v| v.clone().into());
            self.input.insert(key.into(), v);
        }
    }

    /// Label adds (`skip_if_present`) or removes; labels already in the wanted state are left out.
    fn labels(
        &mut self,
        key: &str,
        ts: &[Target],
        current: &[String],
        skip_if_present: bool,
        msg: &str,
    ) {
        let mut ids: Vec<String> = Vec::new();
        for t in ts {
            if let Target::Set { id, name } = t {
                if current.contains(id) == skip_if_present {
                    self.already.push(format!("label {name}: {msg}"));
                } else if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
        if !ids.is_empty() {
            self.input.insert(key.into(), ids.into());
        }
    }
}

/// Which properties the user asked to change.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Asked {
    pub status: bool,
    pub priority: bool,
    pub assignee: bool,
    pub labels: bool,
    pub project: bool,
    pub cycle: bool,
}

impl From<&Request> for Asked {
    fn from(r: &Request) -> Asked {
        Asked {
            status: r.status.is_some(),
            priority: r.priority.is_some(),
            assignee: r.assignee.is_some(),
            labels: !r.add_labels.is_empty() || !r.remove_labels.is_empty(),
            project: r.project.is_some(),
            cycle: r.cycle.is_some(),
        }
    }
}

/// One line per property that differs between `before` and `after`; changes nobody asked
/// for end with ` (by Linear)`.
pub fn diff(
    before: &crate::issue_ref::Issue,
    after: &crate::issue_ref::Issue,
    asked: &Asked,
) -> Vec<String> {
    let (b, a) = (shown(before), shown(after));
    let flags = [
        asked.status,
        asked.priority,
        asked.assignee,
        asked.labels,
        asked.project,
        asked.cycle,
    ];
    PROPS
        .iter()
        .zip(b.iter().zip(a.iter()))
        .zip(flags)
        .filter(|((_, (from, to)), _)| from != to)
        .map(|((prop, (from, to)), was_asked)| {
            let tail = if was_asked { "" } else { " (by Linear)" };
            format!("{prop}: {from} → {to}{tail}")
        })
        .collect()
}

const PROPS: [&str; 6] = [
    "status", "priority", "assignee", "labels", "project", "cycle",
];

/// The six properties as printed, in `PROPS` order; a missing value is `-`.
pub(crate) fn shown(i: &crate::issue_ref::Issue) -> [String; 6] {
    let or_dash = |o: Option<String>| o.filter(|s| !s.is_empty()).unwrap_or_else(|| "-".into());
    let mut labels: Vec<_> = i.labels.nodes.iter().map(|l| l.name.clone()).collect();
    labels.sort();
    [
        i.state.name.clone(),
        i.priority_label.clone(),
        or_dash(i.assignee.as_ref().map(|a| a.display_name.clone())),
        or_dash(Some(labels.join(", "))),
        or_dash(i.project.as_ref().map(|p| p.name.clone())),
        or_dash(
            i.cycle
                .as_ref()
                .map(|c| cycle_label(c.number, c.name.as_deref())),
        ),
    ]
}

/// Properties whose requested value is not in `after`.
pub fn unmet(after: &crate::issue_ref::Issue, req: &Request) -> Vec<&'static str> {
    let now = shown(after);
    let is = |t: &Option<Target>, cur: &str| match t {
        None => true,
        Some(Target::Set { name, .. }) => name == cur,
        Some(Target::Clear) => cur == "-",
    };
    let names: Vec<&str> = after.labels.nodes.iter().map(|l| l.name.as_str()).collect();
    let has = |t: &Target| matches!(t, Target::Set { name, .. } if names.contains(&name.as_str()));
    let ok = [
        is(&req.status, &now[0]),
        req.priority.is_none_or(|p| priority_label(p) == now[1]),
        is(&req.assignee, &now[2]),
        req.add_labels.iter().all(has) && !req.remove_labels.iter().any(has),
        is(&req.project, &now[4]),
        is(&req.cycle, &now[5]),
    ];
    PROPS
        .iter()
        .zip(ok)
        .filter(|(_, ok)| !ok)
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, name: &str) -> Choice {
        Choice {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        }
    }

    fn ctx() -> Context {
        let user = |id: &str, display: &str, full: &str| Choice {
            id: id.into(),
            name: display.into(),
            aliases: vec![full.into()],
            detail: Some(full.into()),
            hidden: false,
        };
        let label = |id: &str, name: &str, team: &str| Choice {
            id: id.into(),
            name: name.into(),
            detail: Some(format!("{name} ({team})")),
            ..Default::default()
        };
        let cycle = |n: u32, hidden: bool| Choice {
            id: format!("c-{n}"),
            name: n.to_string(),
            aliases: vec![n.to_string()],
            hidden,
            detail: None,
        };
        Context {
            issue_id: "i-1".into(),
            identifier: "ENG-1".into(),
            team_id: "t-eng".into(),
            team_key: "ENG".into(),
            viewer_id: "u-me".into(),
            viewer_name: "sam".into(),
            current: Current {
                state_id: "s-todo".into(),
                priority: 2,
                ..Default::default()
            },
            states: vec![
                c("s-todo", "Todo"),
                c("s-prog", "In Progress"),
                c("s-review", "In Review"),
                c("s-done", "Done"),
            ],
            users: vec![
                user("u-am", "alex", "Alex Martin"),
                user("u-amo", "alex", "Alex Moreau"),
                user("u-jane", "jane", "Jane Doe"),
                user("u-me", "sam", "Sam P"),
            ],
            labels: vec![
                label("l-bug-ws", "bug", "workspace"),
                label("l-bug-eng", "bug", "ENG"),
                label("l-backend", "backend", "ENG"),
                label("l-frontend", "frontend", "ENG"),
            ],
            projects: vec![c("p-multi", "Multi-workspace"), c("p-mobile", "Mobile")],
            cycles: vec![cycle(41, true), cycle(42, false), cycle(43, false)],
            active_cycle_id: Some("c-42".into()),
            next_cycle_id: Some("c-43".into()),
        }
    }

    fn one_name(p: Pick) -> String {
        match p {
            Pick::One(c) => c.name.clone(),
            other => panic!("expected one match, got {other:?}"),
        }
    }

    #[test]
    fn exact_beats_prefix() {
        let ctx = ctx();
        assert_eq!(
            one_name(match_name("in progress", &ctx.states)),
            "In Progress"
        );
        match match_name("In", &ctx.states) {
            Pick::Ambiguous(v) => assert_eq!(v.len(), 2),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unique_prefix() {
        assert_eq!(one_name(match_name("don", &ctx().states)), "Done");
        assert_eq!(match_name("zzz", &ctx().states), Pick::Unknown);
    }

    #[test]
    fn duplicate_display_name_is_ambiguous() {
        let w = Wanted {
            assignee: Some("alex".into()),
            ..Default::default()
        };
        let errs = resolve(&w, &ctx()).unwrap_err();
        assert_eq!(
            errs,
            vec![ResolveError::Ambiguous {
                flag: "--assignee",
                input: "alex".into(),
                candidates: vec!["Alex Martin".into(), "Alex Moreau".into()],
            }]
        );
        assert_eq!(
            errs[0].to_string(),
            "--assignee alex is ambiguous: Alex Martin, Alex Moreau"
        );
    }

    #[test]
    fn full_name_alias() {
        let w = Wanted {
            assignee: Some("jane doe".into()),
            ..Default::default()
        };
        let req = resolve(&w, &ctx()).unwrap();
        assert_eq!(
            req.assignee,
            Some(Target::Set {
                id: "u-jane".into(),
                name: "jane".into()
            })
        );
    }

    #[test]
    fn me_and_none() {
        let w = Wanted {
            assignee: Some("Me".into()),
            project: Some("NONE".into()),
            cycle: Some("none".into()),
            ..Default::default()
        };
        let req = resolve(&w, &ctx()).unwrap();
        assert_eq!(
            req.assignee,
            Some(Target::Set {
                id: "u-me".into(),
                name: "sam".into()
            })
        );
        assert_eq!(req.project, Some(Target::Clear));
        assert_eq!(req.cycle, Some(Target::Clear));
    }

    #[test]
    fn none_is_not_a_status() {
        let w = Wanted {
            status: Some("none".into()),
            ..Default::default()
        };
        assert!(matches!(
            resolve(&w, &ctx()).unwrap_err()[0],
            ResolveError::Unknown {
                flag: "--status",
                ..
            }
        ));
    }

    #[test]
    fn same_label_twice_is_ambiguous() {
        let w = Wanted {
            add_labels: vec!["bug".into()],
            ..Default::default()
        };
        let errs = resolve(&w, &ctx()).unwrap_err();
        assert_eq!(
            errs,
            vec![ResolveError::Ambiguous {
                flag: "--add-label",
                input: "bug".into(),
                candidates: vec!["bug (workspace)".into(), "bug (ENG)".into()],
            }]
        );
    }

    #[test]
    fn labels_resolve_both_ways() {
        let w = Wanted {
            add_labels: vec!["BACK".into()],
            remove_labels: vec!["frontend".into()],
            ..Default::default()
        };
        let req = resolve(&w, &ctx()).unwrap();
        assert_eq!(
            req.add_labels,
            vec![Target::Set {
                id: "l-backend".into(),
                name: "backend".into()
            }]
        );
        assert_eq!(
            req.remove_labels,
            vec![Target::Set {
                id: "l-frontend".into(),
                name: "frontend".into()
            }]
        );
    }

    #[test]
    fn past_cycle_by_exact_number_only() {
        let ctx = ctx();
        let cyc = |s: &str| {
            resolve(
                &Wanted {
                    cycle: Some(s.into()),
                    ..Default::default()
                },
                &ctx,
            )
        };
        assert_eq!(
            cyc("41").unwrap().cycle,
            Some(Target::Set {
                id: "c-41".into(),
                name: "41".into()
            })
        );
        // Numbers never prefix-match: `4` is neither 41 nor 42/43.
        assert!(matches!(
            cyc("4").unwrap_err()[0],
            ResolveError::Unknown {
                flag: "--cycle",
                ..
            }
        ));
    }

    #[test]
    fn current_and_next() {
        let ctx = ctx();
        let cyc = |s: &str| {
            resolve(
                &Wanted {
                    cycle: Some(s.into()),
                    ..Default::default()
                },
                &ctx,
            )
            .unwrap()
            .cycle
        };
        assert_eq!(
            cyc("current"),
            Some(Target::Set {
                id: "c-42".into(),
                name: "42".into()
            })
        );
        assert_eq!(
            cyc("Next"),
            Some(Target::Set {
                id: "c-43".into(),
                name: "43".into()
            })
        );
    }

    #[test]
    fn current_without_active_cycle_is_unknown() {
        let mut ctx = ctx();
        ctx.active_cycle_id = None;
        let w = Wanted {
            cycle: Some("current".into()),
            ..Default::default()
        };
        assert!(matches!(
            resolve(&w, &ctx).unwrap_err()[0],
            ResolveError::Unknown {
                flag: "--cycle",
                ..
            }
        ));
    }

    #[test]
    fn label_detail_picks_one_of_two_same_names() {
        let w = Wanted {
            add_labels: vec!["bug (ENG)".into()],
            ..Default::default()
        };
        assert_eq!(
            resolve(&w, &ctx()).unwrap().add_labels,
            vec![Target::Set {
                id: "l-bug-eng".into(),
                name: "bug".into()
            }]
        );
    }

    #[test]
    fn cycle_number_never_prefix_matches() {
        let mut ctx = ctx();
        ctx.cycles = vec![Choice {
            id: "c-105".into(),
            name: "105".into(),
            aliases: vec!["105".into()],
            ..Default::default()
        }];
        let w = Wanted {
            cycle: Some("10".into()),
            ..Default::default()
        };
        assert!(matches!(
            resolve(&w, &ctx).unwrap_err()[0],
            ResolveError::Unknown {
                flag: "--cycle",
                ..
            }
        ));
    }

    #[test]
    fn me_outside_the_team_uses_viewer_name() {
        let mut ctx = ctx();
        ctx.users.retain(|u| u.id != "u-me");
        ctx.viewer_name = "Fab".into();
        let w = Wanted {
            assignee: Some("me".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve(&w, &ctx).unwrap().assignee,
            Some(Target::Set {
                id: "u-me".into(),
                name: "Fab".into()
            })
        );
    }

    #[test]
    fn priority_words_and_digits() {
        assert_eq!(parse_priority("High"), Some(2));
        assert_eq!(parse_priority("none"), Some(0));
        assert_eq!(parse_priority("urgent"), Some(1));
        assert_eq!(parse_priority("medium"), Some(3));
        assert_eq!(parse_priority("low"), Some(4));
        assert_eq!(parse_priority("0"), Some(0));
        assert_eq!(parse_priority("4"), Some(4));
        assert_eq!(parse_priority("5"), None);
        assert_eq!(parse_priority("urgentt"), None);
        assert_eq!(priority_label(0), "No priority");
        assert_eq!(priority_label(3), "Medium");
    }

    #[test]
    fn unknown_lists_choices() {
        let w = Wanted {
            status: Some("Nope".into()),
            ..Default::default()
        };
        let e = &resolve(&w, &ctx()).unwrap_err()[0];
        assert_eq!(
            e.to_string(),
            "no status named \"Nope\" in ENG, choose from: Todo, In Progress, In Review, Done"
        );
    }

    #[test]
    fn unknown_caps_choices_at_20() {
        let e = ResolveError::Unknown {
            flag: "--project",
            input: "x".into(),
            team: "ENG".into(),
            choices: (1..=25).map(|i| format!("p{i}")).collect(),
        };
        let s = e.to_string();
        assert!(s.contains("p20, ..."), "{s}");
        assert!(!s.contains("p21"), "{s}");
    }

    #[test]
    fn all_errors_reported() {
        let w = Wanted {
            status: Some("Nope".into()),
            priority: Some("9".into()),
            project: Some("M".into()),
            ..Default::default()
        };
        let errs = resolve(&w, &ctx()).unwrap_err();
        assert_eq!(errs.len(), 3, "{errs:?}");
        assert!(matches!(errs[0], ResolveError::Unknown { .. }));
        assert_eq!(errs[1], ResolveError::BadPriority("9".into()));
        assert!(matches!(errs[2], ResolveError::Ambiguous { .. }));
    }

    fn set(id: &str, name: &str) -> Target {
        Target::Set {
            id: id.into(),
            name: name.into(),
        }
    }

    fn issue(v: serde_json::Value) -> crate::issue_ref::Issue {
        let mut base = serde_json::json!({
            "identifier": "ENG-1", "title": "t", "url": "u", "branchName": "b",
            "priorityLabel": "High", "description": null,
            "state": {"name": "Todo", "type": "unstarted"},
            "assignee": null, "team": {"key": "ENG"}, "project": null, "cycle": null,
            "labels": {"nodes": [{"name": "bug"}]},
            "comments": {"nodes": []}, "attachments": {"nodes": []},
            "parent": null, "children": {"nodes": []}
        });
        for (k, val) in v.as_object().unwrap() {
            base[k] = val.clone();
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn cycle_label_matches_show() {
        assert_eq!(cycle_label(42.0, None), "42");
        assert_eq!(cycle_label(42.0, Some("")), "42");
        assert_eq!(cycle_label(42.0, Some("Sprint")), "42 (Sprint)");
    }

    #[test]
    fn context_filters() {
        let data: crate::queries::set_context::ResponseData = serde_json::from_value(serde_json::json!({
            "viewer": {"id": "u-me", "displayName": "sam"},
            "issue": {
                "id": "i-1", "identifier": "ENG-1", "priority": 2.0,
                "state": {"id": "s-todo"}, "assignee": null, "project": {"id": "p-multi"},
                "cycle": null, "labels": {"nodes": [{"id": "l-bug"}]},
                "team": {
                    "id": "t-eng", "key": "ENG",
                    "parent": {"id": "t-eng", "parent": null},
                    "states": {"nodes": [{"id": "s-todo", "name": "Todo"}]},
                    "members": {"nodes": [
                        {"id": "u-me", "name": "Sam P", "displayName": "sam", "active": true},
                        {"id": "u-old", "name": "Old One", "displayName": "old", "active": false}
                    ]},
                    "projects": {"nodes": [
                        {"id": "p-multi", "name": "Multi", "completedAt": null, "canceledAt": null, "archivedAt": null},
                        {"id": "p-done", "name": "Done one", "completedAt": "2026-01-01T00:00:00Z", "canceledAt": null, "archivedAt": null}
                    ]},
                    "cycles": {"nodes": [
                        {"id": "c-41", "number": 41.0, "name": null, "isPast": true, "isNext": false},
                        {"id": "c-42", "number": 42.0, "name": "Sprint", "isPast": false, "isNext": false},
                        {"id": "c-43", "number": 43.0, "name": null, "isPast": false, "isNext": true}
                    ]},
                    "activeCycle": {"id": "c-42"}
                }
            }
        })).unwrap();
        let labels = serde_json::from_value(serde_json::json!([
            {"id": "l-bug", "name": "bug", "team": null},
            {"id": "l-be", "name": "backend", "team": {"id": "t-eng", "key": "ENG"}},
            {"id": "l-eng", "name": "infra", "team": {"id": "t-eng", "key": "ENG"}},
            {"id": "l-ops", "name": "oncall", "team": {"id": "t-ops", "key": "OPS"}}
        ]))
        .unwrap();
        let ctx = context_from(data, labels);
        assert_eq!(ctx.issue_id, "i-1");
        assert_eq!(ctx.team_key, "ENG");
        assert_eq!(ctx.viewer_id, "u-me");
        assert_eq!(ctx.current.priority, 2);
        assert_eq!(ctx.current.project_id.as_deref(), Some("p-multi"));
        assert_eq!(ctx.current.label_ids, vec!["l-bug".to_string()]);
        let names = |v: &[Choice]| v.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&ctx.users), vec!["sam"]);
        assert_eq!(ctx.users[0].aliases, vec!["Sam P".to_string()]);
        assert_eq!(names(&ctx.projects), vec!["Multi"]);
        assert_eq!(names(&ctx.labels), vec!["bug", "backend", "infra"]);
        assert_eq!(ctx.labels[0].detail.as_deref(), Some("bug (workspace)"));
        assert_eq!(ctx.labels[2].detail.as_deref(), Some("infra (ENG)"));
        assert_eq!(names(&ctx.cycles), vec!["41", "42 (Sprint)", "43"]);
        assert!(ctx.cycles[0].hidden && !ctx.cycles[1].hidden);
        assert!(ctx.cycles[1].aliases.contains(&"42".to_string()));
        assert!(ctx.cycles[1].aliases.contains(&"Sprint".to_string()));
        assert_eq!(ctx.active_cycle_id.as_deref(), Some("c-42"));
        assert_eq!(ctx.next_cycle_id.as_deref(), Some("c-43"));
    }

    #[test]
    fn to_input_skips_current_and_nulls_clear() {
        let mut ctx = ctx();
        ctx.current.label_ids = vec!["l-backend".into()];
        ctx.current.assignee_id = Some("u-jane".into());
        let req = Request {
            status: Some(set("s-todo", "Todo")),
            assignee: Some(Target::Clear),
            add_labels: vec![set("l-backend", "backend")],
            ..Default::default()
        };
        let (input, already) = to_input(&req, &ctx);
        assert_eq!(
            serde_json::Value::Object(input),
            serde_json::json!({"assigneeId": null})
        );
        assert_eq!(
            already,
            vec![
                "status: already Todo",
                "label backend: already on the issue"
            ]
        );
    }

    #[test]
    fn to_input_sends_changes() {
        let mut ctx = ctx();
        ctx.current.label_ids = vec!["l-backend".into()];
        ctx.current.assignee_id = Some("u-jane".into());
        let req = Request {
            status: Some(set("s-done", "Done")),
            priority: Some(1),
            assignee: Some(set("u-jane", "jane")),
            add_labels: vec![set("l-frontend", "frontend")],
            remove_labels: vec![set("l-backend", "backend"), set("l-bug-ws", "bug")],
            project: Some(set("p-mobile", "Mobile")),
            cycle: Some(Target::Clear),
        };
        let (input, already) = to_input(&req, &ctx);
        assert_eq!(
            serde_json::Value::Object(input),
            serde_json::json!({
                "stateId": "s-done", "priority": 1,
                "addedLabelIds": ["l-frontend"], "removedLabelIds": ["l-backend"],
                "projectId": "p-mobile"
            })
        );
        assert_eq!(
            already,
            vec![
                "assignee: already jane",
                "label bug: already absent",
                "cycle: already none"
            ]
        );
    }

    #[test]
    fn diff_marks_unasked() {
        let before = issue(serde_json::json!({}));
        let after = issue(serde_json::json!({
            "state": {"name": "In Progress", "type": "started"},
            "cycle": {"number": 42.0, "name": null}
        }));
        let asked = Asked {
            status: true,
            ..Default::default()
        };
        assert_eq!(
            diff(&before, &after, &asked),
            vec!["status: Todo → In Progress", "cycle: - → 42 (by Linear)"]
        );
    }

    #[test]
    fn diff_labels_and_assignee() {
        let before =
            issue(serde_json::json!({"labels": {"nodes": [{"name": "ux"}, {"name": "bug"}]}}));
        let after = issue(serde_json::json!({
            "labels": {"nodes": [{"name": "backend"}, {"name": "bug"}]},
            "assignee": {"displayName": "jane"},
            "priorityLabel": "Urgent"
        }));
        let asked = Asked {
            labels: true,
            assignee: true,
            priority: true,
            ..Default::default()
        };
        assert_eq!(
            diff(&before, &after, &asked),
            vec![
                "priority: High → Urgent",
                "assignee: - → jane",
                "labels: bug, ux → backend, bug"
            ]
        );
    }

    #[test]
    fn unmet_detects_ignored_value() {
        let after = issue(serde_json::json!({"assignee": {"displayName": "jane"}}));
        let req = Request {
            status: Some(set("s-done", "Done")),
            priority: Some(2),
            assignee: Some(Target::Clear),
            add_labels: vec![set("l-x", "bug")],
            remove_labels: vec![set("l-y", "bug")],
            cycle: Some(set("c-42", "42")),
            ..Default::default()
        };
        assert_eq!(
            unmet(&after, &req),
            vec!["status", "assignee", "labels", "cycle"]
        );
        let ok = Request {
            status: Some(set("s-todo", "Todo")),
            project: Some(Target::Clear),
            ..Default::default()
        };
        assert!(unmet(&after, &ok).is_empty());
    }

    #[test]
    fn asked_from_request() {
        let req = Request {
            remove_labels: vec![Target::Clear],
            cycle: Some(Target::Clear),
            ..Default::default()
        };
        assert_eq!(
            Asked::from(&req),
            Asked {
                labels: true,
                cycle: true,
                ..Default::default()
            }
        );
    }
}
