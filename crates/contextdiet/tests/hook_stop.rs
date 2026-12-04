//! End-to-end tests of `contextdiet hook stop`.
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Env {
    root: tempfile::TempDir,
    lang: &'static str,
}

impl Env {
    fn new() -> Env {
        Env {
            root: tempfile::tempdir().unwrap(),
            lang: "en",
        }
    }

    fn data(&self) -> PathBuf {
        self.root.path().join("data")
    }

    fn transcript(&self) -> PathBuf {
        self.root.path().join("t.jsonl")
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_contextdiet"));
        c.args(args)
            .env("CLAUDE_CONFIG_DIR", self.root.path().join("claude"))
            .env("CONTEXTDIET_DATA_DIR", self.data())
            .env("HOME", self.root.path())
            .env("USERPROFILE", self.root.path())
            .env("CONTEXTDIET_LANG", self.lang)
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG");
        c
    }

    fn write(&self, lines: &[Value]) {
        let mut f = std::fs::File::create(self.transcript()).unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
    }

    /// Transcript whose latest turn is `pct`% of the default 200k window.
    fn at(&self, pct: u64, extra: &[Value]) {
        let mut l = vec![json!({"type":"user","message":{"content":"go"}})];
        l.extend(extra.iter().cloned());
        l.push(json!({"type":"assistant","message":{"usage":{
            "input_tokens": pct * 2000, "output_tokens": 0}, "content": []}}));
        self.write(&l);
    }

    fn stop_with(&self, stdin: &str) -> Output {
        let mut child = self
            .cmd(&["hook", "stop"])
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

    fn stop(&self, session: &str) -> Output {
        self.stop_with(
            &json!({"session_id": session, "hook_event_name": "Stop",
                "transcript_path": self.transcript(), "cwd": self.root.path()})
            .to_string(),
        )
    }
}

fn out(o: &Output) -> String {
    assert_eq!(o.status.code(), Some(0));
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn message(o: &Output) -> String {
    let s = out(o);
    assert_eq!(s.lines().count(), 1, "one line: {s:?}");
    let v: Value = serde_json::from_str(s.trim()).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 1);
    v["systemMessage"].as_str().unwrap().to_string()
}

fn commit() -> Vec<Value> {
    vec![
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"git commit -m x"}}]}}),
        json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"b1","content":"ok"}]}}),
    ]
}

#[test]
fn threshold_boundary_warns_once() {
    let e = Env::new();
    e.at(59, &[]);
    assert_eq!(out(&e.stop("s")), "");
    e.at(60, &[]);
    assert_eq!(
        message(&e.stop("s")),
        "ContextDiet: context is at ≈60% of 200k — /compact now makes every following message ≈90,000 tokens cheaper"
    );
    assert_eq!(out(&e.stop("s")), "");
    // A different session warns again.
    assert!(message(&e.stop("other")).contains("context is at ≈60% of 200k"));
}

#[test]
fn task_finished_suggests_once_above_min() {
    let e = Env::new();
    e.at(20, &commit());
    assert_eq!(out(&e.stop("s")), "");
    e.at(30, &commit());
    assert_eq!(
        message(&e.stop("s")),
        "ContextDiet: this task looks finished — a good moment to /compact"
    );
    assert_eq!(out(&e.stop("s")), "");
    e.at(30, &[]);
    assert_eq!(out(&e.stop("fresh")), "");
}

#[test]
fn threshold_wins_then_task_done_can_still_fire_once() {
    let e = Env::new();
    e.at(70, &commit());
    assert!(message(&e.stop("s")).contains("context is at ≈70% of 200k"));
    assert!(message(&e.stop("s")).contains("task looks finished"));
    assert_eq!(out(&e.stop("s")), "");
}

#[test]
fn config_context_window_changes_percent() {
    let e = Env::new();
    assert!(
        e.cmd(&["config", "set", "context_window", "100000"])
            .output()
            .unwrap()
            .status
            .success()
    );
    e.at(30, &[]); // 60000 tokens of a 100k window
    let m = message(&e.stop("s"));
    assert!(m.contains("context is at ≈60% of 100k"), "{m}");
    assert!(m.contains("≈45,000 tokens"), "{m}");
}

#[test]
fn saved_status_line_window_beats_config() {
    let e = Env::new();
    std::fs::create_dir_all(e.data()).unwrap();
    std::fs::write(
        e.data().join("window.json"),
        r#"{"context_window_size":1000000}"#,
    )
    .unwrap();
    e.at(30, &[]); // 60000 tokens of a 1M window is 6%: silent
    assert_eq!(out(&e.stop("s")), "");
    std::fs::write(
        e.data().join("window.json"),
        r#"{"context_window_size":100000}"#,
    )
    .unwrap();
    let m = message(&e.stop("s"));
    assert!(m.contains("context is at ≈60% of 100k"), "{m}");
}

#[test]
fn bad_arguments_under_hook_exit_zero_silently() {
    let e = Env::new();
    for args in [
        &["hook", "stop", "--bogus"][..],
        &["hook", "nope"],
        &["hook"],
        &["statusline", "--x"],
    ] {
        let o = e.cmd(args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        assert!(o.stdout.is_empty() && o.stderr.is_empty(), "{args:?}");
    }
    let o = e.cmd(&["bogus"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn help_under_hook_still_prints_and_out_of_range_window_is_ignored() {
    let e = Env::new();
    for args in [&["hook", "--help"][..], &["statusline", "--help"]] {
        let o = e.cmd(args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        assert!(!o.stdout.is_empty(), "{args:?}");
    }
    std::fs::create_dir_all(e.data()).unwrap();
    for w in ["10", "5000000"] {
        std::fs::write(
            e.data().join("window.json"),
            format!(r#"{{"context_window_size":{w}}}"#),
        )
        .unwrap();
        e.at(60, &[]);
        let m = message(&e.stop("s"));
        assert!(m.contains("≈60% of 200k"), "{w}: {m}");
        std::fs::remove_dir_all(e.data().join("sessions")).ok();
    }
}

#[test]
fn silent_without_transcript_or_on_garbage_input() {
    let e = Env::new();
    assert_eq!(out(&e.stop("s")), "");
    assert_eq!(out(&e.stop_with("")), "");
    assert_eq!(out(&e.stop_with("{garbage")), "");
    assert_eq!(out(&e.stop_with(r#"{"session_id":"s"}"#)), "");
    std::fs::write(e.transcript(), "{nope\n\0\0\n").unwrap();
    assert_eq!(out(&e.stop("s")), "");
}

#[test]
fn missing_session_id_keys_on_transcript_path() {
    let e = Env::new();
    e.at(65, &[]);
    let stdin = json!({"transcript_path": e.transcript()}).to_string();
    assert!(message(&e.stop_with(&stdin)).contains("65%"));
    assert_eq!(out(&e.stop_with(&stdin)), "");
}

#[test]
fn turkish_output() {
    let mut e = Env::new();
    e.lang = "tr";
    e.at(65, &[]);
    let m = message(&e.stop("s"));
    assert_eq!(
        m,
        "ContextDiet: bağlam ≈%65 dolu (200k pencere) — şimdi /compact yapmak sonraki her mesajı ≈100.000 token daha ucuz yapar"
    );
}
