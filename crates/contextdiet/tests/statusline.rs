//! End-to-end tests of `contextdiet statusline`.
#[path = "common/mod.rs"]
mod common;

use common::{Fx, add_plugin};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(fx: &Fx, stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_contextdiet"))
        .arg("statusline")
        .env("CLAUDE_CONFIG_DIR", &fx.user_dir)
        .env("CONTEXTDIET_DATA_DIR", fx.root().join("plugin-data"))
        .env("HOME", fx.root())
        .env("USERPROFILE", fx.root())
        .env("CONTEXTDIET_LANG", "en")
        .current_dir(fx.root())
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

fn fixture() -> Fx {
    let fx = Fx::new();
    add_plugin(
        &fx,
        "rust-helper@mk",
        &[("rust-style", "Write idiomatic Rust")],
    );
    fx.write_user(
        "settings.json",
        r#"{"enabledPlugins":{"rust-helper@mk":true}}"#,
    );
    fx
}

fn stdin_json(fx: &Fx, used: u64) -> String {
    serde_json::json!({
        "cwd": fx.project_dir.to_string_lossy(),
        "context_window": {"context_window_size": 200000, "total_input_tokens": used}
    })
    .to_string()
}

fn text(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn prints_fill_and_fixed_cost_in_one_line() {
    let fx = fixture();
    let o = run(&fx, &stdin_json(&fx, 86_000));
    assert_eq!(o.status.code(), Some(0));
    let s = text(&o);
    assert_eq!(s.lines().count(), 1, "{s:?}");
    assert!(s.starts_with("ctx 43% · fixed ≈"), "{s:?}");
    assert!(!s.contains("/compact"), "{s:?}");
}

#[test]
fn appends_compact_at_the_configured_threshold() {
    let fx = fixture();
    let o = run(&fx, &stdin_json(&fx, 120_000));
    assert!(
        text(&o).trim_end().ends_with(" · /compact"),
        "{:?}",
        text(&o)
    );
    let o = run(&fx, &stdin_json(&fx, 119_999));
    assert!(!text(&o).contains("/compact"));
}

#[test]
fn garbage_stdin_never_fails() {
    let fx = fixture();
    for input in ["", "not json", "[]", "{\"context_window\":{}}"] {
        let o = run(&fx, input);
        assert_eq!(o.status.code(), Some(0), "{input:?}");
        assert_eq!(text(&o).lines().count(), 1, "{input:?}");
        assert!(!text(&o).contains("ctx"), "{input:?}");
        assert!(o.stderr.is_empty(), "{input:?}");
    }
}

#[test]
fn remembers_window_size_in_the_data_dir() {
    let fx = fixture();
    let data = fx.root().join("plugin-data");
    assert!(!data.join("window.json").exists());
    run(&fx, &stdin_json(&fx, 1000));
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("window.json")).unwrap()).unwrap();
    assert_eq!(v["context_window_size"], 200_000);
    // No size in the input leaves the saved value alone.
    run(&fx, "{}");
    assert!(data.join("window.json").exists());
}
