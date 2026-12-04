//! End-to-end tests of `contextdiet scan` against fixture homes.
#[path = "common/mod.rs"]
mod common;

use common::{Fx, add_plugin, skill_md};
use serde_json::Value;
use std::process::{Command, Output};

/// Run the real binary with every location pointed into the fixture.
pub fn run_bin(fx: &Fx, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_contextdiet"))
        .args(args)
        .env("CLAUDE_CONFIG_DIR", &fx.user_dir)
        .env("HOME", fx.root())
        .env("USERPROFILE", fx.root())
        .env("CONTEXTDIET_LANG", "en")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .output()
        .unwrap()
}

/// `contextdiet scan --project <fx project> [extra...]`, stdout as a String.
pub fn scan(fx: &Fx, extra: &[&str]) -> (Output, String) {
    let project = fx.project_dir.to_string_lossy().into_owned();
    let mut args = vec!["scan", "--project", project.as_str()];
    args.extend_from_slice(extra);
    let out = run_bin(fx, &args);
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    (out, text)
}

fn estimate(text: &str) -> u64 {
    (text.chars().count() as f64 / 3.5).ceil() as u64
}

fn rust_php_fixture() -> Fx {
    let fx = Fx::new();
    add_plugin(
        &fx,
        "rust-helper@mk",
        &[("rust-style", "Write idiomatic Rust")],
    );
    add_plugin(
        &fx,
        "php-helper@mk",
        &[("php-style", "Write clean PHP with Laravel")],
    );
    fx.write_user(
        "settings.json",
        r#"{"enabledPlugins":{"rust-helper@mk":true,"php-helper@mk":true}}"#,
    );
    fx.write_project("Cargo.toml", "[package]\nname=\"x\"\n");
    fx
}

fn json(fx: &Fx) -> Value {
    let (out, text) = scan(fx, &["--json"]);
    assert!(out.status.success());
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad json {e}: {text}"))
}

#[test]
fn php_plugin_disabled_rust_kept_savings_match() {
    let fx = rust_php_fixture();
    let v = json(&fx);
    let recs = v["recommendations"].as_array().unwrap();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0]["id"], "plugin:php-helper@mk");
    assert_eq!(recs[0]["verdict"], "disable");
    assert_eq!(recs[0]["kind"], "plugin");
    assert_eq!(recs[0]["toggle"], "plugin_setting");
    let expect = estimate("php-styleWrite clean PHP with Laravel");
    assert_eq!(recs[0]["fixed_tokens"], expect);
    assert_eq!(v["savings"], expect);
    let rust = estimate("rust-styleWrite idiomatic Rust");
    assert_eq!(v["total_fixed"], expect + rust);
    assert_eq!(v["traits"]["languages"][0], "rust");
}

#[test]
fn text_report_has_approx_and_at_most_five_top() {
    let fx = Fx::new();
    for i in 0..8 {
        fx.write_user(
            &format!("skills/s{i}/SKILL.md"),
            skill_md(&format!("s{i}"), &"word ".repeat(10 * (i + 1))),
        );
    }
    let (out, text) = scan(&fx, &[]);
    assert!(out.status.success());
    assert!(text.contains('≈'));
    // Every number directly followed by " tokens" must be preceded by ≈.
    for (i, _) in text.match_indices(" tokens") {
        let before = &text[..i];
        let start = before
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |p| p + before[p..].chars().next().unwrap().len_utf8());
        assert!(start < i, "no number before tokens: {text}");
        assert!(
            before[..start].ends_with('≈'),
            "token number without ≈ at {start}: {text}"
        );
    }
    let top = text
        .lines()
        .skip_while(|l| !l.starts_with("Top 5"))
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .count();
    assert_eq!(top, 5, "{text}");
    assert!(text.contains("s7"));
    assert!(!text.contains("s0 "), "smallest skill must not be in top 5");
}

#[test]
fn json_has_documented_fields() {
    let v = json(&rust_php_fixture());
    for k in [
        "total_fixed",
        "savings",
        "by_kind",
        "top",
        "recommendations",
        "cannot_disable",
        "unsure",
        "problems",
        "traits",
    ] {
        assert!(v.get(k).is_some(), "missing {k}");
    }
    assert!(v["top"].as_array().unwrap().len() <= 5);
}

#[test]
fn toggle_none_item_listed_as_cannot_disable_and_not_in_savings() {
    let fx = Fx::new();
    fx.write_project("Cargo.toml", "[package]\n");
    // A user-scope skill is fine to disable, but an MCP server in ~/.claude.json
    // naming php has Toggle::None.
    fx.write_root(
        ".claude.json",
        r#"{"mcpServers":{"php-docs":{"command":"x"}}}"#,
    );
    let v = json(&fx);
    assert_eq!(v["savings"], 0);
    let cannot = v["cannot_disable"].as_array().unwrap();
    assert_eq!(cannot.len(), 1);
    assert_eq!(cannot[0]["id"], "mcp:php-docs");
    assert!(v["recommendations"].as_array().unwrap().is_empty());
    let (_, text) = scan(&fx, &[]);
    assert!(
        text.contains("cannot be disabled in this project"),
        "{text}"
    );
    assert!(text.contains("php-docs"));
}

#[test]
fn malformed_settings_listed_under_problems() {
    let fx = rust_php_fixture();
    fx.write_project(".claude/settings.local.json", "{ nope");
    let v = json(&fx);
    let probs = v["problems"].as_array().unwrap();
    assert_eq!(probs.len(), 1);
    assert!(probs[0].as_str().unwrap().contains("settings.local.json"));
    let (out, text) = scan(&fx, &[]);
    assert!(out.status.success());
    assert!(text.contains("Problems"), "{text}");
    assert!(text.contains("settings.local.json"));
}

#[test]
fn empty_home_gives_friendly_report_exit_zero() {
    let fx = Fx::new();
    let (out, text) = scan(&fx, &[]);
    assert!(out.status.success());
    assert!(text.contains("Nothing"), "{text}");
    let v = json(&fx);
    assert_eq!(v["total_fixed"], 0);
    assert_eq!(v["savings"], 0);
}

#[test]
fn plugin_children_are_not_double_counted() {
    let fx = rust_php_fixture();
    let v = json(&fx);
    let by_kind = &v["by_kind"];
    assert_eq!(by_kind["plugin"]["count"], 2);
    assert_eq!(by_kind["skill"]["count"], 0);
}

#[test]
fn turkish_when_requested() {
    let fx = rust_php_fixture();
    let project = fx.project_dir.to_string_lossy().into_owned();
    let out = Command::new(env!("CARGO_BIN_EXE_contextdiet"))
        .args(["scan", "--project", &project])
        .env("CLAUDE_CONFIG_DIR", &fx.user_dir)
        .env("HOME", fx.root())
        .env("USERPROFILE", fx.root())
        .env("CONTEXTDIET_LANG", "tr")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("/contextdiet apply"));
    assert!(text.contains("jeton"), "{text}");
}
