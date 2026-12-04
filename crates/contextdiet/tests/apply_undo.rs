//! End-to-end tests of `contextdiet apply` and `contextdiet undo`.
#[path = "common/mod.rs"]
mod common;

use common::{Fx, add_plugin, skill_md};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::{Command, Output};

fn run_lang(fx: &Fx, lang: &str, args: &[&str]) -> Output {
    let project = fx.project_dir.to_string_lossy().into_owned();
    let mut full = vec![args[0], "--project", project.as_str()];
    full.extend_from_slice(&args[1..]);
    Command::new(env!("CARGO_BIN_EXE_contextdiet"))
        .args(&full)
        .env("CLAUDE_CONFIG_DIR", &fx.user_dir)
        .env("HOME", fx.root())
        .env("USERPROFILE", fx.root())
        .env("CONTEXTDIET_LANG", lang)
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .output()
        .unwrap()
}

fn run(fx: &Fx, args: &[&str]) -> Output {
    run_lang(fx, "en", args)
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn scan_json(fx: &Fx) -> Value {
    let o = run(fx, &["scan", "--json"]);
    assert!(o.status.success());
    serde_json::from_str(&out(&o)).unwrap()
}

fn local(fx: &Fx) -> PathBuf {
    fx.project_dir.join(".claude").join("settings.local.json")
}

fn backups(fx: &Fx) -> PathBuf {
    fx.project_dir.join(".claude").join("contextdiet-backups")
}

fn bak_files(fx: &Fx) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(backups(fx)) else {
        return Vec::new();
    };
    let mut v: Vec<_> = rd
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bak"))
        .collect();
    v.sort();
    v
}

fn last_apply(fx: &Fx) -> Value {
    serde_json::from_slice(&std::fs::read(backups(fx).join("last-apply.json")).unwrap()).unwrap()
}

/// Rust project with a rust plugin (kept) and a php plugin (recommended off).
fn php_fixture() -> Fx {
    let fx = Fx::new();
    add_plugin(&fx, "rust-helper@mk", &[("rust-style", "Idiomatic Rust")]);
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

#[test]
fn dry_run_prints_plan_and_writes_nothing() {
    let fx = php_fixture();
    let o = run(&fx, &["apply", "--dry-run"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let t = out(&o);
    assert!(t.contains("php-helper"), "{t}");
    assert!(t.contains('≈'), "{t}");
    assert!(t.contains("settings.local.json"), "{t}");
    assert!(t.contains("contextdiet-backups"), "{t}");
    assert!(!fx.project_dir.join(".claude").exists());
}

#[test]
fn without_yes_prints_plan_and_exits_3_writing_nothing() {
    let fx = php_fixture();
    let o = run(&fx, &["apply"]);
    assert_eq!(code(&o), 3, "{}", err(&o));
    assert!(out(&o).contains("php-helper"));
    assert!(out(&o).contains("--yes"));
    assert!(!fx.project_dir.join(".claude").exists());
}

#[test]
fn apply_on_project_without_claude_dir_writes_only_planned_keys() {
    let fx = php_fixture();
    let o = run(&fx, &["apply", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(v, json!({"enabledPlugins": {"php-helper@mk": false}}));
    // Nothing existed before, so there is no .bak, and last-apply says so.
    assert!(bak_files(&fx).is_empty());
    assert_eq!(last_apply(&fx)["backup"], Value::Null);
    // The user-level settings were not touched.
    let user = std::fs::read_to_string(fx.user_dir.join("settings.json")).unwrap();
    assert!(user.contains(r#""php-helper@mk":true"#));
}

#[test]
fn apply_keeps_unrelated_keys_order_and_backs_up_exact_bytes() {
    let fx = php_fixture();
    let before = br#"{"zeta":1,"enabledPlugins":{"other@mk":true},"alpha":{"b":1,"a":2}}"#;
    fx.write_project(".claude/settings.local.json", before);
    let scan_before = scan_json(&fx);
    let o = run(&fx, &["apply", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));

    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["zeta", "enabledPlugins", "alpha"]);
    let inner: Vec<_> = v["alpha"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(inner, ["b", "a"]);
    assert_eq!(
        v["enabledPlugins"],
        json!({"other@mk": true, "php-helper@mk": false})
    );

    let baks = bak_files(&fx);
    assert_eq!(baks.len(), 1);
    assert_eq!(std::fs::read(&baks[0]).unwrap(), before);

    // before - after == savings, with "after" measured by a fresh scan.
    let scan_after = scan_json(&fx);
    let b = scan_before["total_fixed"].as_u64().unwrap();
    let a = scan_after["total_fixed"].as_u64().unwrap();
    assert!(a < b);
    assert_eq!(b - a, scan_before["savings"].as_u64().unwrap());
    let la = last_apply(&fx);
    assert_eq!(la["before"].as_u64().unwrap(), b);
    assert_eq!(la["after"].as_u64().unwrap(), a);
    assert_eq!(
        la["backup"].as_str().unwrap(),
        baks[0].file_name().unwrap().to_str().unwrap()
    );
    assert!(la["timestamp"].is_string());
    assert_eq!(la["changes"].as_array().unwrap().len(), 1);

    let t = out(&o);
    assert!(t.contains(&format!("≈{b} tokens")), "{t}");
    assert!(t.contains(&format!("≈{a} tokens")), "{t}");
    assert!(t.contains(&format!("≈{} tokens", b - a)), "{t}");
    assert!(t.contains("/reload-plugins"), "{t}");
    assert!(t.contains("/contextdiet undo"), "{t}");
}

#[test]
fn undo_restores_byte_identical_content() {
    let fx = php_fixture();
    // Odd formatting, CRLF and a BOM must all survive.
    let before = b"\xEF\xBB\xBF{ \"k\" :  1,\r\n  \"enabledPlugins\" : {} }\r\n";
    fx.write_project(".claude/settings.local.json", before);
    assert_eq!(code(&run(&fx, &["apply", "--yes"])), 0);
    assert_ne!(std::fs::read(local(&fx)).unwrap(), before);
    let o = run(&fx, &["undo"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(std::fs::read(local(&fx)).unwrap(), before);
    assert!(!backups(&fx).join("last-apply.json").exists());
    // Backups themselves are kept.
    assert_eq!(bak_files(&fx).len(), 1);
}

#[test]
fn undo_after_first_ever_apply_leaves_no_settings_file() {
    let fx = php_fixture();
    assert_eq!(code(&run(&fx, &["apply", "--yes"])), 0);
    assert!(local(&fx).exists());
    let o = run(&fx, &["undo"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(!local(&fx).exists());
    // Second undo: nothing to do, still success.
    let o2 = run(&fx, &["undo"]);
    assert_eq!(code(&o2), 0);
    assert!(
        out(&o2).to_lowercase().contains("nothing to undo"),
        "{}",
        out(&o2)
    );
}

#[test]
fn undo_without_backup_keeps_keys_added_later_by_the_user() {
    let fx = php_fixture();
    assert_eq!(code(&run(&fx, &["apply", "--yes"])), 0);
    std::fs::write(
        local(&fx),
        r#"{"enabledPlugins":{"php-helper@mk":false},"mine":true}"#,
    )
    .unwrap();
    assert_eq!(code(&run(&fx, &["undo"])), 0);
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(v, json!({"mine": true}));
}

#[test]
fn malformed_target_is_refused_and_untouched() {
    let fx = php_fixture();
    let bad = b"{ \"enabledPlugins\": ";
    fx.write_project(".claude/settings.local.json", bad);
    for args in [&["apply", "--yes"][..], &["apply", "--dry-run"], &["apply"]] {
        let o = run(&fx, args);
        assert_ne!(code(&o), 0);
        assert_ne!(code(&o), 3);
        assert!(err(&o).contains("settings.local.json"), "{}", err(&o));
        assert_eq!(std::fs::read(local(&fx)).unwrap(), bad);
    }
    assert!(!backups(&fx).exists());
}

#[test]
fn non_object_target_is_refused_and_untouched() {
    let fx = php_fixture();
    fx.write_project(".claude/settings.local.json", b"[1,2]");
    let o = run(&fx, &["apply", "--yes"]);
    assert_ne!(code(&o), 0);
    assert_eq!(std::fs::read(local(&fx)).unwrap(), b"[1,2]");
}

#[test]
fn wrong_shaped_enabled_plugins_is_refused_and_untouched() {
    let fx = php_fixture();
    fx.write_project(
        ".claude/settings.local.json",
        br#"{"enabledPlugins":["a"]}"#,
    );
    for args in [&["apply", "--yes"][..], &["apply", "--dry-run"], &["apply"]] {
        let o = run(&fx, args);
        assert_eq!(code(&o), 1, "{args:?}: {}", out(&o));
        assert!(err(&o).contains("enabledPlugins"), "{}", err(&o));
        assert_eq!(
            std::fs::read(local(&fx)).unwrap(),
            br#"{"enabledPlugins":["a"]}"#
        );
        assert!(!backups(&fx).exists());
    }
}

#[test]
fn malformed_other_source_is_only_a_warning() {
    let fx = php_fixture();
    fx.write_project(".claude/settings.json", b"{ nope");
    let o = run(&fx, &["apply", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(
        std::fs::read(fx.project_dir.join(".claude/settings.json")).unwrap(),
        b"{ nope"
    );
    assert!(local(&fx).exists());
}

#[test]
fn nothing_to_change_exits_zero_and_creates_nothing() {
    let fx = Fx::new();
    add_plugin(&fx, "rust-helper@mk", &[("rust-style", "Idiomatic Rust")]);
    fx.write_user(
        "settings.json",
        r#"{"enabledPlugins":{"rust-helper@mk":true}}"#,
    );
    fx.write_project("Cargo.toml", "[package]\n");
    for args in [&["apply", "--yes"][..], &["apply"], &["apply", "--dry-run"]] {
        let o = run(&fx, args);
        assert_eq!(code(&o), 0, "{}", err(&o));
        assert!(!out(&o).trim().is_empty());
    }
    assert!(!fx.project_dir.join(".claude").exists());
}

#[test]
fn applying_twice_is_a_no_op_the_second_time() {
    let fx = php_fixture();
    assert_eq!(code(&run(&fx, &["apply", "--yes"])), 0);
    let after_first = std::fs::read(local(&fx)).unwrap();
    let o = run(&fx, &["apply", "--yes"]);
    assert_eq!(code(&o), 0);
    assert_eq!(std::fs::read(local(&fx)).unwrap(), after_first);
    assert_eq!(bak_files(&fx).len(), 0);
}

#[test]
fn skill_and_mcp_toggles_are_written_without_duplicates() {
    let fx = Fx::new();
    fx.write_project("Cargo.toml", "[package]\n");
    fx.write_user(
        "skills/php-tips/SKILL.md",
        skill_md("php-tips", "PHP tips for Laravel"),
    );
    fx.write_project(
        ".mcp.json",
        r#"{"mcpServers":{"php-docs":{"command":"x"}}}"#,
    );
    fx.write_project(
        ".claude/settings.local.json",
        r#"{"disabledMcpjsonServers":["other"],"skillOverrides":{"keep":"on"}}"#,
    );
    let o = run(&fx, &["apply", "--yes"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(v["disabledMcpjsonServers"], json!(["other", "php-docs"]));
    assert_eq!(
        v["skillOverrides"],
        json!({"keep": "on", "php-tips": "off"})
    );
    // Undo puts the original back.
    assert_eq!(code(&run(&fx, &["undo"])), 0);
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(
        v,
        json!({"disabledMcpjsonServers":["other"],"skillOverrides":{"keep":"on"}})
    );
}

#[test]
fn undo_of_first_apply_removes_added_array_elements_and_empty_containers() {
    let fx = Fx::new();
    fx.write_project("Cargo.toml", "[package]\n");
    fx.write_project(
        ".mcp.json",
        r#"{"mcpServers":{"php-docs":{"command":"x"}}}"#,
    );
    assert_eq!(code(&run(&fx, &["apply", "--yes"])), 0);
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(v, json!({"disabledMcpjsonServers": ["php-docs"]}));
    assert_eq!(code(&run(&fx, &["undo"])), 0);
    assert!(!local(&fx).exists());
}

#[test]
fn only_restricts_and_unknown_ids_are_exit_2() {
    let fx = Fx::new();
    fx.write_project("Cargo.toml", "[package]\n");
    fx.write_user("skills/php-tips/SKILL.md", skill_md("php-tips", "PHP tips"));
    fx.write_project(
        ".mcp.json",
        r#"{"mcpServers":{"php-docs":{"command":"x"}}}"#,
    );
    let o = run(&fx, &["apply", "--yes", "--only", "nope:1"]);
    assert_eq!(code(&o), 2);
    let e = err(&o);
    assert!(e.contains("nope:1") && e.contains("skill:php-tips") && e.contains("mcp:php-docs"));
    assert!(!fx.project_dir.join(".claude").exists());

    let o = run(&fx, &["apply", "--yes", "--only", "skill:php-tips"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let v: Value = serde_json::from_slice(&std::fs::read(local(&fx)).unwrap()).unwrap();
    assert_eq!(v, json!({"skillOverrides": {"php-tips": "off"}}));
}

#[test]
fn turkish_output_is_used_when_requested() {
    let fx = php_fixture();
    let o = run_lang(&fx, "tr", &["apply", "--dry-run"]);
    assert_eq!(code(&o), 0);
    let t = out(&o);
    assert!(t.contains("jeton") && t.contains('≈'), "{t}");
    assert!(!t.contains("tokens"), "{t}");
    let o = run_lang(&fx, "tr", &["apply", "--yes"]);
    let t = out(&o);
    assert!(
        t.contains("/reload-plugins") && t.contains("/contextdiet undo"),
        "{t}"
    );
    let o = run_lang(&fx, "tr", &["undo"]);
    assert_eq!(code(&o), 0);
    let o = run_lang(&fx, "tr", &["undo"]);
    assert!(out(&o).contains("alınacak bir şey yok"), "{}", out(&o));
}
