//! End-to-end tests of `contextdiet hook session-start` and `config`.
#[path = "common/mod.rs"]
mod common;

use common::{Fx, add_plugin};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Env {
    fx: Fx,
    data: PathBuf,
}

impl Env {
    /// Rust project with an enabled rust plugin (kept) and php plugin (disabled).
    fn new() -> Env {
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
        let data = fx.root().join("plugin-data");
        Env { fx, data }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_contextdiet"));
        c.args(args)
            .env("CLAUDE_CONFIG_DIR", &self.fx.user_dir)
            .env("CONTEXTDIET_DATA_DIR", &self.data)
            .env("HOME", self.fx.root())
            .env("USERPROFILE", self.fx.root())
            .env("CONTEXTDIET_LANG", "en")
            .env_remove("CONTEXTDIET_TODAY")
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG");
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    fn hook(&self, day: &str, stdin: &str) -> Output {
        let mut child = self
            .cmd(&["hook", "session-start"])
            .env("CONTEXTDIET_TODAY", day)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn start_json(&self) -> String {
        serde_json::json!({
            "session_id": "s", "hook_event_name": "SessionStart", "source": "startup",
            "cwd": self.fx.project_dir.to_string_lossy()
        })
        .to_string()
    }

    fn set_min(&self, v: &str) {
        let o = self.run(&["config", "set", "warn_min_savings", v]);
        assert!(o.status.success());
    }
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn message(o: &Output) -> String {
    let s = out(o);
    assert_eq!(s.lines().count(), 1, "exactly one line: {s:?}");
    let v: serde_json::Value = serde_json::from_str(s.trim()).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 1);
    v["systemMessage"].as_str().unwrap().to_string()
}

const WARN: &str =
    "ContextDiet: turning off 1 unused items here would save ≈11 tokens every turn — /contextdiet";

#[test]
fn first_run_above_threshold_prints_one_line_then_silent_same_day() {
    let e = Env::new();
    e.set_min("5");
    let a = e.hook("2026-12-04", &e.start_json());
    assert_eq!(a.status.code(), Some(0));
    assert_eq!(message(&a), WARN);
    let b = e.hook("2026-12-04", &e.start_json());
    assert_eq!(b.status.code(), Some(0));
    assert_eq!(out(&b), "");
}

#[test]
fn next_day_warns_again_and_changed_set_warns_same_day() {
    let e = Env::new();
    e.set_min("5");
    assert_eq!(message(&e.hook("2026-12-04", &e.start_json())), WARN);
    assert_eq!(out(&e.hook("2026-12-04", &e.start_json())), "");
    // A second unused plugin changes the recommendation set; one new item.
    add_plugin(
        &e.fx,
        "go-helper@mk",
        &[("go-style", "Write Go with goroutines")],
    );
    e.fx.write_user(
        "settings.json",
        r#"{"enabledPlugins":{"rust-helper@mk":true,"php-helper@mk":true,"go-helper@mk":true}}"#,
    );
    let m = message(&e.hook("2026-12-04", &e.start_json()));
    assert!(m.contains("turning off 2 unused items"), "{m}");
    assert!(m.ends_with("(1 new item)"), "{m}");
    assert_eq!(out(&e.hook("2026-12-04", &e.start_json())), "");
    // Next day, same set: warned again, without the new-items note.
    let m = message(&e.hook("2026-12-05", &e.start_json()));
    assert!(m.contains("turning off 2 unused items"), "{m}");
    assert!(!m.contains("new items"), "{m}");
}

#[test]
fn first_ever_run_has_no_new_items_note() {
    let e = Env::new();
    e.set_min("5");
    assert!(!message(&e.hook("2026-12-04", &e.start_json())).contains("new items"));
}

#[test]
fn below_threshold_prints_nothing() {
    let e = Env::new();
    // Default threshold is 2000, savings are about 11.
    let o = e.hook("2026-12-04", &e.start_json());
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(out(&o), "");
}

#[test]
fn empty_and_garbage_stdin_exit_zero_silently() {
    let e = Env::new();
    e.set_min("0");
    for input in ["", "{not json", "null", r#"{"cwd":""}"#] {
        let o = e.hook("2026-12-04", input);
        assert_eq!(o.status.code(), Some(0), "{input}");
        assert!(o.stderr.is_empty(), "{input}");
        // Falls back to the current dir (the crate dir): output is empty or one JSON line.
        let s = out(&o);
        assert!(s.is_empty() || s.lines().count() == 1);
    }
}

#[test]
fn config_get_does_not_create_data_dir() {
    let e = Env::new();
    assert!(e.run(&["config", "get"]).status.success());
    assert!(!e.data.exists());
}

#[test]
fn config_get_set() {
    let e = Env::new();
    let all = out(&e.run(&["config", "get"]));
    assert_eq!(
        all,
        "compact_threshold = 60\ntask_done_min = 25\nwarn_min_savings = 2000\ncontext_window = 200000\nprofile_model = sonnet\nlang = auto\n"
    );
    assert!(
        e.run(&["config", "set", "compact_threshold", "70"])
            .status
            .success()
    );
    assert_eq!(out(&e.run(&["config", "get", "compact_threshold"])), "70\n");
    assert!(e.run(&["config", "set", "lang", "tr"]).status.success());
    assert_eq!(out(&e.run(&["config", "get", "lang"])), "tr\n");
    assert!(e.run(&["config", "set", "lang", "auto"]).status.success());
    assert_eq!(out(&e.run(&["config", "get", "lang"])), "auto\n");
}

#[test]
fn invalid_config_values_exit_2_with_valid_values() {
    let e = Env::new();
    for (k, v, hint) in [
        ("compact_threshold", "5", "10 to 95"),
        ("compact_threshold", "x", "10 to 95"),
        ("task_done_min", "96", "0 to 95"),
        ("warn_min_savings", "-3", "non-negative"),
        ("profile_model", "gpt", "haiku, sonnet, opus, fable"),
        ("lang", "de", "en, tr, auto"),
        ("bogus", "1", "Valid keys"),
    ] {
        let o = e.run(&["config", "set", k, v]);
        assert_eq!(o.status.code(), Some(2), "{k}={v}");
        let err = String::from_utf8(o.stderr).unwrap();
        assert!(err.contains(hint), "{err}");
    }
    assert_eq!(e.run(&["config", "get", "bogus"]).status.code(), Some(2));
    assert!(!e.data.exists());
}

#[test]
fn configured_lang_drives_hook_unless_env_overrides() {
    let e = Env::new();
    e.set_min("5");
    assert!(e.run(&["config", "set", "lang", "tr"]).status.success());
    let o = e
        .cmd(&["hook", "session-start"])
        .env_remove("CONTEXTDIET_LANG")
        .env("CONTEXTDIET_TODAY", "2026-12-04")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map(|mut c| {
            c.stdin
                .take()
                .unwrap()
                .write_all(e.start_json().as_bytes())
                .unwrap();
            c.wait_with_output().unwrap()
        })
        .unwrap();
    assert!(message(&o).contains("kapatmak"));
    // CONTEXTDIET_LANG=en wins over config.
    let o = e.hook("2026-12-05", &e.start_json());
    assert!(message(&o).starts_with("ContextDiet: turning off"));
    // Scan honours the configured language too.
    let scan = e
        .cmd(&["scan", "--project", &e.fx.project_dir.to_string_lossy()])
        .env_remove("CONTEXTDIET_LANG")
        .output()
        .unwrap();
    let tr = e
        .cmd(&["scan", "--project", &e.fx.project_dir.to_string_lossy()])
        .env("CONTEXTDIET_LANG", "tr")
        .output()
        .unwrap();
    let en = e.run(&["scan", "--project", &e.fx.project_dir.to_string_lossy()]);
    assert_eq!(out(&scan), out(&tr));
    assert_ne!(out(&scan), out(&en));
}
