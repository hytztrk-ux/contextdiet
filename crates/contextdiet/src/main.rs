mod apply;
mod config;
mod estimate;
mod hook;
mod inventory;
mod jsonfile;
mod paths;
mod profile;
mod report;
mod rules;
mod settings;
mod state;
mod statusline;
mod transcript;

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
    /// Decide the items the rules are unsure about, once per project
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// One-line status for Claude Code's statusLine setting (JSON on stdin)
    Statusline,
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
    Set {
        key: String,
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    /// Print project traits and the undecided items as JSON
    Candidates {
        /// Project directory (default: current directory)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
    },
    /// Save decisions (JSON array on stdin) as the project profile
    Save {
        /// Project directory (default: current directory)
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
        /// Write the shared `.claude/contextdiet.json` instead of the local file
        #[arg(long)]
        share: bool,
        /// Name of the model that made the decisions
        #[arg(long, value_name = "NAME")]
        model: String,
    },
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
    let profile = rules::load_profile(&paths.project_dir);
    let report = report::build(&items, &traits, problems, profile.as_ref());
    if json {
        println!("{}", report::render_json(&report));
    } else {
        print!(
            "{}",
            report::render_text(&report, config::effective_lang(&paths.data_dir()))
        );
    }
    ExitCode::SUCCESS
}

fn apply_cmd(
    project: Option<PathBuf>,
    dry_run: bool,
    yes: bool,
    only: Option<Vec<String>>,
) -> ExitCode {
    let paths = paths::ClaudePaths::discover(project.as_deref());
    let lang = config::effective_lang(&paths.data_dir());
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
    // Plan and dry-run refuse exactly like a real apply would.
    if let Err(e) = apply::validate(&paths, &changes) {
        eprintln!("contextdiet: {e}");
        return ExitCode::from(1);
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
            print!("{}", apply::render_applied(&done, &paths, lang));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("contextdiet: {e}");
            ExitCode::from(1)
        }
    }
}

fn undo_cmd(project: Option<PathBuf>) -> ExitCode {
    let paths = paths::ClaudePaths::discover(project.as_deref());
    let lang = config::effective_lang(&paths.data_dir());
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

fn config_cmd(action: ConfigAction) -> ExitCode {
    let data_dir = paths::ClaudePaths::discover(None).data_dir();
    let mut cfg = config::Config::load(&data_dir);
    match action {
        ConfigAction::Get { key: None } => {
            for k in config::KEYS {
                println!("{k} = {}", cfg.get(k).unwrap_or_default());
            }
            ExitCode::SUCCESS
        }
        ConfigAction::Get { key: Some(k) } => match cfg.get(&k) {
            Some(v) => {
                println!("{v}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!(
                    "contextdiet: unknown key {k}. Valid keys: {}",
                    config::KEYS.join(", ")
                );
                ExitCode::from(2)
            }
        },
        ConfigAction::Set { key, value } => {
            if let Err(e) = cfg.set(&key, &value) {
                eprintln!("contextdiet: {e}");
                return ExitCode::from(2);
            }
            match cfg.save(&data_dir) {
                Ok(()) => {
                    println!("{key} = {}", cfg.get(&key).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("contextdiet: cannot write config: {e}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            // Hooks and the status line must never fail the host: exit 2 on
            // Stop would block the stop. Bad arguments there are silent.
            if e.use_stderr()
                && matches!(
                    std::env::args_os()
                        .nth(1)
                        .and_then(|a| a.into_string().ok())
                        .as_deref(),
                    Some("hook" | "statusline")
                )
            {
                return ExitCode::SUCCESS;
            }
            e.exit();
        }
    };
    match cli.command {
        Command::Scan { project, json } => scan(project, json),
        Command::Apply {
            project,
            dry_run,
            yes,
            only,
        } => apply_cmd(project, dry_run, yes, only),
        Command::Undo { project } => undo_cmd(project),
        Command::Config { action } => config_cmd(action),
        Command::Profile { action } => match action {
            ProfileAction::Candidates { project } => profile::candidates_cmd(project),
            ProfileAction::Save {
                project,
                share,
                model,
            } => profile::save_cmd(project, share, &model),
        },
        Command::Statusline => {
            statusline::run();
            ExitCode::SUCCESS
        }
        Command::Hook { event } => {
            match event {
                HookEvent::SessionStart => hook::session_start(),
                HookEvent::Stop => hook::stop(),
            }
            ExitCode::SUCCESS
        }
    }
}
