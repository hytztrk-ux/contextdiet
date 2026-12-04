// Library-style modules are consumed by later tasks.
#[allow(dead_code)]
mod estimate;
#[allow(dead_code)]
mod inventory;
#[allow(dead_code)]
mod jsonfile;
#[allow(dead_code)]
mod paths;
#[allow(dead_code)]
mod settings;

use clap::{Parser, Subcommand};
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
    Scan,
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

fn main() -> ExitCode {
    let _cli = Cli::parse();
    eprintln!("contextdiet: not implemented");
    ExitCode::from(2)
}
