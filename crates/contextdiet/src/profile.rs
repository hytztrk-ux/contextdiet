//! `contextdiet profile candidates|save`: the deterministic half of the
//! profile flow. A model only proposes decisions; they are validated here and
//! stored in the project, so later scans never depend on which model ran.

use crate::config::Config;
use crate::paths::ClaudePaths;
use crate::rules::{self, Decision, Profile};
use crate::settings::Settings;
use crate::{hook, inventory, jsonfile, report};
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

/// Largest decisions document accepted on stdin.
const MAX_STDIN: u64 = 1024 * 1024;

fn load(paths: &ClaudePaths) -> (Vec<inventory::Item>, rules::ProjectTraits) {
    let settings = Settings::load(paths);
    (
        inventory::collect(paths, &settings),
        rules::detect(&paths.project_dir),
    )
}

pub fn candidates_cmd(project: Option<PathBuf>) -> ExitCode {
    let paths = ClaudePaths::discover(project.as_deref());
    let (items, traits) = load(&paths);
    let cfg = Config::load(&paths.data_dir());
    let existing = rules::load_profile(&paths.project_dir);
    let out = json!({
        "traits": {"languages": traits.languages, "markers": traits.markers},
        "items": report::unsure_items(&items, &traits).iter().map(|i| json!({
            "id": i.id,
            "name": i.name,
            "kind": report::kind_key(i.kind),
            "description": i.description,
            "fixed_tokens": i.fixed_tokens,
        })).collect::<Vec<_>>(),
        "profile_model": cfg.profile_model,
        "profile": existing.map(|p| serde_json::to_value(p).expect("profile serializes")),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&out).expect("serializes")
    );
    ExitCode::SUCCESS
}

/// Parse and check decisions against the candidate ids.
fn validate(input: &str, valid_ids: &[String]) -> Result<Vec<Decision>, String> {
    let decisions: Vec<Decision> = serde_json::from_str(input).map_err(|e| {
        format!(
            "decisions must be a JSON array of {{\"id\", \"keep\": true|false, \"reason\"}}: {e}"
        )
    })?;
    let mut seen: Vec<&str> = Vec::new();
    for d in &decisions {
        if !valid_ids.contains(&d.id) {
            let list = if valid_ids.is_empty() {
                "(none)".to_string()
            } else {
                valid_ids.join(", ")
            };
            return Err(format!("unknown item id {}. Valid ids: {list}", d.id));
        }
        if seen.contains(&d.id.as_str()) {
            return Err(format!("item id {} appears twice", d.id));
        }
        seen.push(&d.id);
    }
    Ok(decisions)
}

pub fn save_cmd(project: Option<PathBuf>, share: bool, model: &str) -> ExitCode {
    let model = model.trim();
    if model.is_empty() || model.chars().any(char::is_control) {
        eprintln!("contextdiet: --model must be a non-empty model name");
        return ExitCode::from(2);
    }
    let mut input = String::new();
    if let Err(e) = std::io::stdin().take(MAX_STDIN).read_to_string(&mut input) {
        eprintln!("contextdiet: cannot read decisions from stdin: {e}");
        return ExitCode::from(2);
    }
    let paths = ClaudePaths::discover(project.as_deref());
    let (items, traits) = load(&paths);
    let valid: Vec<String> = report::unsure_items(&items, &traits)
        .iter()
        .map(|i| i.id.clone())
        .collect();
    let decisions = match validate(&input, &valid) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("contextdiet: {e}");
            return ExitCode::from(2);
        }
    };
    let profile = Profile {
        model: model.to_string(),
        date: hook::today(),
        decisions,
    };
    let file = rules::profile_path(&paths.project_dir, share);
    let value: Value = serde_json::to_value(&profile).expect("profile serializes");
    match jsonfile::write_atomic(&file, &value) {
        Ok(()) => {
            println!(
                "Saved profile ({} decisions, decided by {} on {}) to {}",
                profile.decisions.len(),
                profile.model,
                profile.date,
                file.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("contextdiet: cannot write {}: {e}", file.display());
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> Vec<String> {
        vec!["a".into(), "b".into()]
    }

    #[test]
    fn validate_accepts_known_ids_and_defaults_reason() {
        let d = validate(r#"[{"id":"a","keep":true}]"#, &ids()).unwrap();
        assert_eq!(d[0].reason, "");
        assert!(validate("[]", &ids()).unwrap().is_empty());
    }

    #[test]
    fn validate_rejects_unknown_duplicate_and_malformed() {
        assert!(validate(r#"[{"id":"z","keep":true}]"#, &ids()).is_err());
        assert!(
            validate(
                r#"[{"id":"a","keep":true},{"id":"a","keep":false}]"#,
                &ids()
            )
            .is_err()
        );
        assert!(validate(r#"[{"id":"a","keep":"yes"}]"#, &ids()).is_err());
        assert!(validate("nope", &ids()).is_err());
    }
}
