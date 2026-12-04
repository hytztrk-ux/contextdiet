//! `contextdiet profile candidates|save` and profile-driven scan results.
#[path = "common/mod.rs"]
mod common;

use common::{Fx, skill_md};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(fx: &Fx, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_contextdiet"))
        .args(args)
        .env("CLAUDE_CONFIG_DIR", &fx.user_dir)
        .env_remove("CONTEXTDIET_DATA_DIR")
        .env("HOME", fx.root())
        .env("USERPROFILE", fx.root())
        .env("CONTEXTDIET_LANG", "en")
        .env("CONTEXTDIET_TODAY", "2026-12-04")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    child.wait_with_output().unwrap()
}

fn proj(fx: &Fx) -> String {
    fx.project_dir.to_string_lossy().into_owned()
}

fn fixture() -> Fx {
    let fx = Fx::new();
    fx.write_user("skills/alpha/SKILL.md", skill_md("alpha", "Does something"));
    fx.write_user(
        "skills/beta/SKILL.md",
        skill_md("beta", "Does another thing"),
    );
    fx.write_user("skills/php-tips/SKILL.md", skill_md("php-tips", "PHP tips"));
    fx.write_project("Cargo.toml", "[package]\nname=\"x\"\n");
    fx
}

fn json_out(o: &Output) -> Value {
    assert!(o.status.success(), "{o:?}");
    serde_json::from_slice(&o.stdout).unwrap()
}

fn scan_json(fx: &Fx) -> Value {
    json_out(&run(fx, &["scan", "--json", "--project", &proj(fx)], None))
}

fn rec_ids(v: &Value) -> Vec<String> {
    v["recommendations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn candidates_lists_only_unsure_items_with_traits_and_model() {
    let fx = fixture();
    let v = json_out(&run(
        &fx,
        &["profile", "candidates", "--project", &proj(&fx)],
        None,
    ));
    let ids: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "{v}");
    assert!(ids.contains(&"skill:alpha") && ids.contains(&"skill:beta"));
    let alpha = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "skill:alpha")
        .unwrap();
    assert_eq!(alpha["name"], "alpha");
    assert_eq!(alpha["kind"], "skill");
    assert_eq!(alpha["description"], "Does something");
    assert!(alpha["fixed_tokens"].as_u64().unwrap() > 0);
    assert_eq!(v["traits"]["languages"], json!(["rust"]));
    assert_eq!(v["profile_model"], "sonnet");
    assert!(v["profile"].is_null());
}

#[test]
fn save_writes_local_profile_and_scan_uses_it() {
    let fx = fixture();
    let before = scan_json(&fx);
    assert_eq!(rec_ids(&before), ["skill:php-tips"]);
    assert_eq!(before["unsure"], 2);
    assert!(before["profile"].is_null());

    let decisions = json!([
        {"id": "skill:alpha", "keep": false, "reason": "not used here"},
        {"id": "skill:beta", "keep": true, "reason": "generic"}
    ]);
    let out = run(
        &fx,
        &[
            "profile",
            "save",
            "--project",
            &proj(&fx),
            "--model",
            "haiku",
        ],
        Some(&decisions.to_string()),
    );
    assert!(out.status.success(), "{out:?}");
    let file = fx.project_dir.join(".claude/contextdiet.local.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["model"], "haiku");
    assert_eq!(saved["date"], "2026-12-04");
    assert_eq!(saved["decisions"], decisions);
    let names: Vec<String> = std::fs::read_dir(fx.project_dir.join(".claude"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["contextdiet.local.json"], "no temp files left");

    let after = scan_json(&fx);
    let mut got = rec_ids(&after);
    got.sort();
    assert_eq!(got, ["skill:alpha", "skill:php-tips"]);
    assert_eq!(after["unsure"], 0);
    assert_eq!(
        after["profile"],
        json!({"model": "haiku", "date": "2026-12-04"})
    );
    let text = run(&fx, &["scan", "--project", &proj(&fx)], None);
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(
        text.contains("profile decided by haiku on 2026-12-04"),
        "{text}"
    );
}

#[test]
fn recommended_set_does_not_depend_on_configured_profile_model() {
    let fx = fixture();
    let decisions = json!([
        {"id": "skill:alpha", "keep": false, "reason": "r"},
        {"id": "skill:beta", "keep": true, "reason": "r"}
    ]);
    let save = run(
        &fx,
        &[
            "profile",
            "save",
            "--project",
            &proj(&fx),
            "--model",
            "sonnet",
        ],
        Some(&decisions.to_string()),
    );
    assert!(save.status.success(), "{save:?}");
    let a = scan_json(&fx);
    assert!(
        run(&fx, &["config", "set", "profile_model", "opus"], None)
            .status
            .success()
    );
    let b = scan_json(&fx);
    assert!(
        run(&fx, &["config", "set", "profile_model", "haiku"], None)
            .status
            .success()
    );
    let c = scan_json(&fx);
    assert_eq!(a, b);
    assert_eq!(a, c);
    assert!(rec_ids(&a).contains(&"skill:alpha".to_string()));
    assert!(!rec_ids(&a).contains(&"skill:beta".to_string()));
}

#[test]
fn local_profile_wins_over_shared_and_share_flag_writes_shared_file() {
    let fx = fixture();
    let off = json!([{"id": "skill:alpha", "keep": false, "reason": "r"}]).to_string();
    let keep = json!([{"id": "skill:alpha", "keep": true, "reason": "r"}]).to_string();
    let p = proj(&fx);
    let out = run(
        &fx,
        &[
            "profile",
            "save",
            "--project",
            &p,
            "--share",
            "--model",
            "opus",
        ],
        Some(&off),
    );
    assert!(out.status.success(), "{out:?}");
    assert!(fx.project_dir.join(".claude/contextdiet.json").is_file());
    assert!(rec_ids(&scan_json(&fx)).contains(&"skill:alpha".to_string()));
    let out = run(
        &fx,
        &["profile", "save", "--project", &p, "--model", "haiku"],
        Some(&keep),
    );
    assert!(out.status.success(), "{out:?}");
    let v = scan_json(&fx);
    assert!(!rec_ids(&v).contains(&"skill:alpha".to_string()));
    assert_eq!(v["profile"]["model"], "haiku");
}

#[test]
fn save_rejects_bad_input_and_writes_nothing() {
    let fx = fixture();
    let p = proj(&fx);
    for bad in [
        "not json",
        r#"{"id":"skill:alpha"}"#,
        r#"[{"id":"skill:nope","keep":true,"reason":"r"}]"#,
        r#"[{"id":"skill:php-tips","keep":false,"reason":"r"}]"#,
        r#"[{"id":"skill:alpha","keep":"yes","reason":"r"}]"#,
        r#"[{"id":"skill:alpha","keep":true},{"id":"skill:alpha","keep":false}]"#,
    ] {
        let out = run(
            &fx,
            &["profile", "save", "--project", &p, "--model", "sonnet"],
            Some(bad),
        );
        assert_eq!(out.status.code(), Some(2), "{bad}: {out:?}");
        assert!(!out.stderr.is_empty());
        assert!(!fx.project_dir.join(".claude").exists(), "{bad}");
    }
}

#[test]
fn candidates_still_lists_items_when_a_profile_exists_and_reports_it() {
    let fx = fixture();
    let p = proj(&fx);
    let d = json!([{"id": "skill:alpha", "keep": false, "reason": "r"}]).to_string();
    assert!(
        run(
            &fx,
            &["profile", "save", "--project", &p, "--model", "sonnet"],
            Some(&d)
        )
        .status
        .success()
    );
    let v = json_out(&run(&fx, &["profile", "candidates", "--project", &p], None));
    assert_eq!(v["items"].as_array().unwrap().len(), 2);
    assert_eq!(v["profile"]["model"], "sonnet");
    assert_eq!(v["profile"]["date"], "2026-12-04");
    assert_eq!(v["profile"]["decisions"][0]["id"], "skill:alpha");
}

#[test]
fn malformed_profile_file_is_ignored_by_scan() {
    let fx = fixture();
    fx.write_project(".claude/contextdiet.local.json", "{oops");
    let v = scan_json(&fx);
    assert!(v["profile"].is_null());
    assert_eq!(v["unsure"], 2);
}
