//! Command-line arguments.

use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "lin",
    version,
    about = "Read and update Linear issues from the terminal"
)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Cmd,
}

/// Filters shared by `search` and `list`.
#[derive(Args, Debug, Default)]
pub struct Filters {
    /// Team key, e.g. ENG (defaults to `default_team` in the config)
    #[arg(long)]
    pub team: Option<String>,
    /// Workflow state name, e.g. "In Progress". Repeat it or separate names with commas to
    /// match any of them
    #[arg(long, value_delimiter = ',')]
    pub state: Vec<String>,
    /// `me` or a user's display name
    #[arg(long)]
    pub assignee: Option<String>,
    /// Maximum number of issues
    #[arg(long, default_value_t = 25, value_parser = clap::value_parser!(u32).range(1..=250))]
    pub limit: u32,
    /// Print raw JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    Updated,
    Created,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
pub enum GroupBy {
    Project,
}

/// The properties `lin set` can change. Values are names, matched case-insensitively,
/// exactly first, then by a unique prefix.
#[derive(Args, Debug, Default)]
pub struct SetArgs {
    /// Workflow state of the issue's team, e.g. "In Review"
    #[arg(long)]
    pub status: Option<String>,
    /// none, urgent, high, medium, low, or 0-4
    #[arg(long)]
    pub priority: Option<String>,
    /// `me`, a member's name, or `none`
    #[arg(long)]
    pub assignee: Option<String>,
    /// Label to add (repeatable)
    #[arg(long = "add-label", value_name = "LABEL")]
    pub add_label: Vec<String>,
    /// Label to remove (repeatable)
    #[arg(long = "remove-label", value_name = "LABEL")]
    pub remove_label: Vec<String>,
    /// Project name, or `none`
    #[arg(long)]
    pub project: Option<String>,
    /// `current`, `next`, a cycle number or name, or `none`
    #[arg(long)]
    pub cycle: Option<String>,
}

impl SetArgs {
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.priority.is_none()
            && self.assignee.is_none()
            && self.add_label.is_empty()
            && self.remove_label.is_empty()
            && self.project.is_none()
            && self.cycle.is_none()
    }

    pub fn wanted(&self) -> crate::resolve::Wanted {
        crate::resolve::Wanted {
            status: self.status.clone(),
            priority: self.priority.clone(),
            assignee: self.assignee.clone(),
            add_labels: self.add_label.clone(),
            remove_labels: self.remove_label.clone(),
            project: self.project.clone(),
            cycle: self.cycle.clone(),
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Search issues by text
    Search {
        /// Text to search for
        text: String,
        #[command(flatten)]
        filters: Filters,
    },
    /// List issues by filter (no options: your open issues)
    List {
        #[command(flatten)]
        filters: Filters,
        /// Label name
        #[arg(long)]
        label: Option<String>,
        /// `current` (the active cycle) or a cycle number
        #[arg(long)]
        cycle: Option<crate::filter::Cycle>,
        /// Order: `updated` or `created` (newest first)
        #[arg(long, value_enum, default_value_t = Sort::Updated)]
        sort: Sort,
        /// Group the issues under a heading per project, "No project" last
        #[arg(long, value_enum)]
        group_by: Option<GroupBy>,
    },
    /// Show an issue with its comments and PRs (no ID: the current git branch's issue)
    Show {
        id: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show only an issue's comments
    Comments {
        id: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Print Linear's git branch name for an issue
    Branch {
        id: Option<String>,
        /// Copy to the clipboard
        #[arg(short, long)]
        copy: bool,
    },
    /// Print an issue's identifier, given an ID or search text
    Id {
        /// An identifier (ENG-123) or text to search for
        query: String,
        /// Copy to the clipboard
        #[arg(short, long)]
        copy: bool,
    },
    /// List an issue's linked pull requests
    Prs {
        id: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Change an issue's status, priority, assignee, labels, project or cycle (no ID: the
    /// current git branch's issue; no flag: an interactive menu)
    Set {
        id: Option<String>,
        #[command(flatten)]
        args: SetArgs,
        /// Print the updated issue as JSON (same shape as `show --json`)
        #[arg(long)]
        json: bool,
    },
    /// Open an issue in the browser
    Open { id: Option<String> },
    /// Show who the API key belongs to
    Me {
        #[arg(long)]
        json: bool,
    },
}
