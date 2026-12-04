mod apply;
mod estimate;
mod inventory;
mod jsonfile;
mod paths;
mod report;
mod rules;
mod settings;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "contextdiet", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan installed skills, plugins and MCP servers and estimate their token cost
    Scan {
        /// Project directory (default: current directory)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
        /// Print machine-readable JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Apply a diet to the project settings
    Apply {
        /// Project directory (default: current directory)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
        /// Show the plan and exit without writing anything
        #[arg(long)]
        dry_run: bool,
        /// Write the changes (without it the plan is shown and the exit code is 3)
        #[arg(long)]
        yes: bool,
        /// Only these item ids, comma separated
        #[arg(long, value_name = "ID,ID", value_delimiter = ',')]
        only: Option<Vec<String>>,
    },
    /// Undo the last applied diet
    Undo {
        /// Project directory (default: current directory)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
    },
    /// Read or change ContextDiet configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Claude Code hook entry points
    Hook {
        #[command(subcommand)]
        event: HookEvent,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print one key, or all keys when omitted
    Get { key: Option<String> },
    /// Set a key to a value
    Set { key: String, value: String },
}

#[derive(Subcommand)]
enum HookEvent {
    /// Runs when a Claude Code session starts
    SessionStart,
    /// Runs when Claude Code finishes responding
    Stop,
}

fn scan(project: Option<PathBuf>, json: bool) -> ExitCode {
    let paths = paths::ClaudePaths::discover(project.as_deref());
    let settings = settings::Settings::load(&paths);
    let items = inventory::collect(&paths, &settings);
    let traits = rules::detect(&paths.project_dir);
    let problems = settings
        .problems()
        .iter()
        .map(ToString::to_string)
        .collect();
    let report = report::build(&items, &traits, problems);
    if json {
        println!("{}", report::render_json(&report));
    } else {
        print!("{}", report::render_text(&report, report::Lang::from_env()));
    }
    ExitCode::SUCCESS
}

fn apply_cmd(
    project: Option<PathBuf>,
    dry_run: bool,
    yes: bool,
    only: Option<Vec<String>>,
) -> ExitCode {
    let lang = report::Lang::from_env();
    let paths = paths::ClaudePaths::discover(project.as_deref());
    // Refuse early (also for the plan) when the target file cannot be edited.
    if let Err(e) = apply::read_target(&paths) {
        eprintln!("contextdiet: {e}");
        return ExitCode::from(1);
    }
    let report = apply::current_report(&paths);
    if let Some(ids) = &only {
        let valid = apply::plannable_ids(&report);
        let unknown: Vec<&str> = ids
            .iter()
            .filter(|i| !valid.contains(i))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            let list = if valid.is_empty() {
                "(none)".to_string()
            } else {
                valid.join(", ")
            };
            eprintln!(
                "contextdiet: unknown item id(s): {}. Valid ids: {list}",
                unknown.join(", ")
            );
            return ExitCode::from(2);
        }
    }
    let changes = apply::plan(&report, only.as_deref());
    if changes.is_empty() {
        print!("{}", apply::nothing_to_change(lang));
        return ExitCode::SUCCESS;
    }
    for p in &report.problems {
        eprintln!("warning: {p}");
    }
    print!("{}", apply::render_plan(&report, &changes, &paths, lang));
    if dry_run {
        print!("{}", apply::render_dry_run(lang));
        return ExitCode::SUCCESS;
    }
    if !yes {
        print!("{}", apply::render_not_written(lang));
        return ExitCode::from(3);
    }
    match apply::execute(&paths, &changes) {
        Ok(done) => {
            println!();
            print!(
                "{}",
                apply::render_applied(&done, changes.len(), &paths, lang)
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("contextdiet: {e}");
            ExitCode::from(1)
        }
    }
}

fn undo_cmd(project: Option<PathBuf>) -> ExitCode {
    let lang = report::Lang::from_env();
    let paths = paths::ClaudePaths::discover(project.as_deref());
    match apply::undo(&paths) {
        Ok(r) => {
            print!("{}", apply::render_undo(&r, &paths, lang));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("contextdiet: {e}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Scan { project, json } => scan(project, json),
        Command::Apply {
            project,
            dry_run,
            yes,
            only,
        } => apply_cmd(project, dry_run, yes, only),
        Command::Undo { project } => undo_cmd(project),
        _ => {
            eprintln!("contextdiet: not implemented");
            ExitCode::from(2)
        }
    }
}
