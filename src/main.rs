mod cli;
mod client;
mod clipboard;
mod commands;
mod config;
mod filter;
mod issue_ref;
mod pick;
mod prs;
mod queries;
mod render;
mod resolve;
mod set;

use std::process::ExitCode;

use clap::Parser;

use cli::{Cli, Cmd};
use client::Client;

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let cfg = config::load(
        std::env::var("LINEAR_API_KEY").ok(),
        &config::default_path(),
    )?;
    let client = Client::new(cfg.api_key.clone());
    match cli.cmd {
        Cmd::Me { json } => commands::me(&client, json)?,
        Cmd::Branch { id, copy } => commands::branch(&client, id.as_deref(), copy)?,
        Cmd::Prs { id, json } => commands::prs(&client, id.as_deref(), json)?,
        Cmd::Open { id } => commands::open(&client, id.as_deref())?,
        Cmd::Id { query, copy } => match issue_ref::parse_identifier(&query) {
            Some(identifier) => commands::id_exact(&client, &identifier, copy)?,
            None => {
                let spec = filter::Spec {
                    team: cfg.default_team.clone(),
                    ..Default::default()
                };
                return commands::id_text(&client, &query, &spec, copy);
            }
        },
        Cmd::Search { text, filters } => {
            let spec = spec_from(&filters, None, &cfg);
            commands::search(&client, &text, &spec, filters.limit, filters.json)?
        }
        Cmd::List {
            filters,
            label,
            cycle,
            sort,
            group_by,
        } => {
            let mut spec = spec_from(&filters, label, &cfg);
            spec.cycle = cycle;
            if filters.team.is_none()
                && filters.state.is_empty()
                && filters.assignee.is_none()
                && spec.label.is_none()
                && spec.cycle.is_none()
            {
                spec.mine_open = true;
            }
            let opts = commands::ListOpts {
                limit: filters.limit,
                json: filters.json,
                sort,
                group_by,
            };
            commands::list(&client, &spec, &opts)?
        }
        Cmd::Show { id, json } => commands::show(&client, id.as_deref(), json)?,
        Cmd::Comments { id, json } => commands::comments(&client, id.as_deref(), json)?,
        Cmd::Set { id, args, json } => return set::run(&client, id.as_deref(), &args, json),
    }
    Ok(ExitCode::SUCCESS)
}

/// Command-line filters plus the config's `default_team` when `--team` is not given.
fn spec_from(f: &cli::Filters, label: Option<String>, cfg: &config::Config) -> filter::Spec {
    filter::Spec {
        team: f.team.clone().or_else(|| cfg.default_team.clone()),
        state: f.state.clone(),
        assignee: f.assignee.clone(),
        label,
        cycle: None,
        mine_open: false,
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("lin: {e:#}");
            ExitCode::from(1)
        }
    }
}
