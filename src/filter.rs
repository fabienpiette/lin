//! Builds Linear's `IssueFilter` from the command-line filters.
//!
//! Each query module gets its own generated `IssueFilter` type with identical fields, so one
//! macro builds both. Field names are checked by the compiler against the schema.

/// The filters a user asked for, after defaults are applied.
#[derive(Debug, Default, Clone)]
pub struct Spec {
    pub team: Option<String>,
    /// Workflow state names; several match any of them.
    pub state: Vec<String>,
    pub assignee: Option<String>,
    pub label: Option<String>,
    pub cycle: Option<Cycle>,
    /// `lin list` with no filter: assigned to me and not completed or canceled.
    pub mine_open: bool,
}

/// `--cycle`: the team's active cycle, or a cycle number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cycle {
    Current,
    Number(u32),
}

impl std::str::FromStr for Cycle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        if s.eq_ignore_ascii_case("current") {
            return Ok(Cycle::Current);
        }
        s.parse()
            .map(Cycle::Number)
            .map_err(|_| format!("expected `current` or a cycle number, got `{s}`"))
    }
}

macro_rules! issue_filter_builder {
    ($fn_name:ident, $m:ident) => {
        pub fn $fn_name(spec: &Spec) -> Option<$m::IssueFilter> {
            use $m as m;
            let mut f = m::IssueFilter::default();
            let mut any = false;
            if let Some(team) = &spec.team {
                f.team = Box::new(Some(m::TeamFilter {
                    key: Some(m::StringComparator {
                        eq: Some(team.to_ascii_uppercase()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
                any = true;
            }
            let by_name = |name: &String| m::WorkflowStateFilter {
                name: Some(m::StringComparator {
                    eq_ignore_case: Some(name.clone()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            match spec.state.as_slice() {
                [] => {}
                [one] => {
                    f.state = Box::new(Some(by_name(one)));
                    any = true;
                }
                several => {
                    f.state = Box::new(Some(m::WorkflowStateFilter {
                        or: Box::new(Some(several.iter().map(by_name).collect())),
                        ..Default::default()
                    }));
                    any = true;
                }
            }
            if let Some(cycle) = spec.cycle {
                let mut c = m::NullableCycleFilter::default();
                match cycle {
                    Cycle::Current => {
                        c.is_active = Some(m::BooleanComparator {
                            eq: Some(true),
                            ..Default::default()
                        })
                    }
                    Cycle::Number(n) => {
                        c.number = Some(m::NumberComparator {
                            eq: Some(n as f64),
                            ..Default::default()
                        })
                    }
                }
                f.cycle = Box::new(Some(c));
                any = true;
            }
            if let Some(who) = &spec.assignee {
                let mut user = m::NullableUserFilter::default();
                if who.eq_ignore_ascii_case("me") {
                    user.is_me = Some(m::BooleanComparator {
                        eq: Some(true),
                        ..Default::default()
                    });
                } else {
                    user.display_name = Some(m::StringComparator {
                        eq_ignore_case: Some(who.clone()),
                        ..Default::default()
                    });
                }
                f.assignee = Box::new(Some(user));
                any = true;
            }
            if let Some(label) = &spec.label {
                f.labels = Box::new(Some(m::IssueLabelCollectionFilter {
                    some: Box::new(Some(m::IssueLabelFilter {
                        name: Some(m::StringComparator {
                            eq_ignore_case: Some(label.clone()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    })),
                    ..Default::default()
                }));
                any = true;
            }
            if spec.mine_open {
                f.assignee = Box::new(Some(m::NullableUserFilter {
                    is_me: Some(m::BooleanComparator {
                        eq: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
                f.state = Box::new(Some(m::WorkflowStateFilter {
                    type_: Some(m::StringComparator {
                        nin: Some(vec!["completed".into(), "canceled".into()]),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
                any = true;
            }
            any.then_some(f)
        }
    };
}

use crate::queries::{list_issues, search_issues};

issue_filter_builder!(for_search, search_issues);
issue_filter_builder!(for_list, list_issues);
