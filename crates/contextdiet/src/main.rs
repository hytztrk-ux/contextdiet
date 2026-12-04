// Modules not yet used by a command keep `allow(dead_code)` until later tasks.
mod estimate;
mod inventory;
#[allow(dead_code)]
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
    Apply,
    /// Undo the last applied diet
    Undo,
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

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Scan { project, json } => scan(project, json),
        _ => {
            eprintln!("contextdiet: not implemented");
            ExitCode::from(2)
        }
    }
}
