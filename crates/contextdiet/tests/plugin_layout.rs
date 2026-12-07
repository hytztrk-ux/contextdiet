//! Plugin packaging: manifests, command, agent, hooks and the launcher script.
use serde_json::Value;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn json(rel: &str) -> Value {
    let p = repo().join(rel);
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Frontmatter lines (between the first two `---` lines) of a markdown file.
fn frontmatter(rel: &str) -> Vec<String> {
    let text = std::fs::read_to_string(repo().join(rel)).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("---"), "{rel} must start with ---");
    lines
        .take_while(|l| *l != "---")
        .map(str::to_string)
        .collect()
}

fn fm_value(fm: &[String], key: &str) -> Option<String> {
    fm.iter()
        .find_map(|l| l.strip_prefix(&format!("{key}:")))
        .map(|v| v.trim().to_string())
}

#[test]
fn plugin_manifest_has_name_and_no_pinned_version() {
    let m = json("plugin/.claude-plugin/plugin.json");
    assert_eq!(m["name"], "contextdiet");
    assert!(m.get("version").is_none(), "version must not be pinned");
    assert!(m["description"].as_str().is_some_and(|d| !d.is_empty()));
    assert!(m["author"]["name"].as_str().is_some());
}

#[test]
fn marketplace_points_at_release_branch_subdir() {
    let m = json(".claude-plugin/marketplace.json");
    assert_eq!(m["name"], "contextdiet");
    assert!(m["name"].as_str().unwrap().is_ascii());
    assert!(m["owner"]["name"].as_str().is_some_and(|n| !n.is_empty()));
    let plugins = m["plugins"].as_array().unwrap();
    let names: Vec<_> = plugins
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["contextdiet", "contextdiet-app"]);
    let p = &plugins[0];
    assert_eq!(p["source"]["source"], "git-subdir");
    assert_eq!(
        p["source"]["url"],
        "https://github.com/hytztrk-ux/contextdiet.git"
    );
    assert_eq!(p["source"]["path"], "plugin");
    assert_eq!(p["source"]["ref"], "release");
    assert!(p.get("version").is_none());
}

#[test]
fn app_companion_is_a_local_skill_only_plugin() {
    let m = json(".claude-plugin/marketplace.json");
    let p = m["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "contextdiet-app")
        .expect("contextdiet-app listed in the marketplace");
    assert_eq!(p["source"], "./app");
    assert!(p.get("version").is_none());

    let a = json("app/.claude-plugin/plugin.json");
    assert_eq!(a["name"], "contextdiet-app");
    assert!(a.get("version").is_none(), "version must not be pinned");
    assert!(a["description"].as_str().is_some_and(|d| !d.is_empty()));
    let fm = frontmatter("app/skills/context-diet/SKILL.md");
    assert_eq!(fm_value(&fm, "name").as_deref(), Some("context-diet"));
    assert!(fm_value(&fm, "description").is_some());
}

#[test]
fn command_is_hidden_from_the_model_listing() {
    let fm = frontmatter("plugin/commands/contextdiet.md");
    assert_eq!(
        fm_value(&fm, "disable-model-invocation").as_deref(),
        Some("true")
    );
    assert!(fm_value(&fm, "description").is_some());
    assert!(fm_value(&fm, "argument-hint").is_some());
}

#[test]
fn agent_has_name_description_and_model() {
    let fm = frontmatter("plugin/agents/profile-advisor.md");
    assert_eq!(fm_value(&fm, "name").as_deref(), Some("profile-advisor"));
    assert!(fm_value(&fm, "description").is_some());
    assert!(fm_value(&fm, "model").is_some());
}

#[test]
fn hooks_json_shape_and_referenced_paths_exist() {
    let h = json("plugin/hooks/hooks.json");
    let events = h["hooks"].as_object().expect("hooks wrapper");
    for (event, sub) in [("SessionStart", "session-start"), ("Stop", "stop")] {
        let cmd = events[event][0]["hooks"][0]["command"].as_str().unwrap();
        assert_eq!(events[event][0]["hooks"][0]["type"], "command");
        assert_eq!(
            cmd,
            format!("sh \"${{CLAUDE_PLUGIN_ROOT}}/bin/cdiet\" hook {sub}")
        );
        let marker = "${CLAUDE_PLUGIN_ROOT}/";
        let start = cmd.find(marker).unwrap() + marker.len();
        let rel = &cmd[start..cmd[start..].find('"').unwrap() + start];
        assert!(repo().join("plugin").join(rel).is_file(), "{rel} missing");
    }
}

#[test]
fn gitattributes_force_lf_for_launcher() {
    let text = std::fs::read_to_string(repo().join(".gitattributes")).unwrap();
    assert!(
        text.lines()
            .any(|l| l.trim() == "plugin/bin/cdiet text eol=lf")
    );
    assert!(text.lines().any(|l| l.trim() == "*.md text eol=lf"));
}

#[cfg(unix)]
mod launcher {
    use super::*;
    use std::process::{Command, Output};

    fn target() -> &'static str {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => "linux-x64",
            ("linux", "aarch64") => "linux-arm64",
            ("macos", "x86_64") => "macos-x64",
            ("macos", "aarch64") => "macos-arm64",
            other => panic!("unsupported test host {other:?}"),
        }
    }

    /// Copy the launcher under a path with spaces and non-ASCII characters.
    fn staged(with_binary: bool) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("Proje Öztürk").join("oyun x").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("cdiet");
        std::fs::copy(repo().join("plugin/bin/cdiet"), &script).unwrap();
        if with_binary {
            let dir = bin.join(target());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(env!("CARGO_BIN_EXE_contextdiet"), dir.join("contextdiet")).unwrap();
        }
        (tmp, script)
    }

    fn run(script: &Path, args: &[&str]) -> Output {
        Command::new("sh")
            .arg(script)
            .args(args)
            .current_dir(std::env::temp_dir())
            .output()
            .unwrap()
    }

    #[test]
    fn runs_the_binary_from_a_path_with_spaces_and_non_ascii() {
        let (_tmp, script) = staged(true);
        let out = run(&script, &["--version"]);
        assert!(out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("contextdiet "));
    }

    #[test]
    fn missing_binary_is_silent_for_hooks() {
        let (_tmp, script) = staged(false);
        let out = run(&script, &["hook", "stop"]);
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    }

    #[test]
    fn missing_binary_is_one_stderr_line_and_exit_1_for_commands() {
        let (_tmp, script) = staged(false);
        let out = run(&script, &["scan"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.contains(&format!("{}/contextdiet", target())), "{err}");
    }

    #[test]
    fn arguments_are_passed_through_untouched() {
        let (_tmp, script) = staged(true);
        let out = run(&script, &["config", "get", "no such key"]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("no such key"));
    }

    #[test]
    fn launcher_is_lf_only_with_shebang() {
        let text = std::fs::read(repo().join("plugin/bin/cdiet")).unwrap();
        assert!(!text.contains(&b'\r'));
        assert!(text.starts_with(b"#!/bin/sh\n"));
    }
}
