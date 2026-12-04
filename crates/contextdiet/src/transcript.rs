//! Reads the tail of a Claude Code transcript (JSONL) for context fill and
//! "task finished" signals. Record shapes are controller rulings (NOTES
//! Task 7), to be confirmed on a real Claude Code. Parsing is defensive: a
//! line that is not JSON, or lacks the expected fields, is skipped.

use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const TAIL_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub context_tokens: u64,
    pub window: u64,
}

impl Usage {
    /// floor(tokens * 100 / window), capped at 100.
    pub fn percent(&self) -> u64 {
        if self.window == 0 {
            return 100;
        }
        (self.context_tokens.saturating_mul(100) / self.window).min(100)
    }
}

/// Parse the last 256 KiB into JSON lines. The first line is dropped when the
/// read does not start at byte 0 (it may be partial); unparseable lines,
/// including a truncated last one, are skipped.
fn parse_tail(path: &Path) -> Option<Vec<Value>> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    f.take(TAIL_BYTES).read_to_end(&mut buf).ok()?;
    let mut lines = buf.split(|b| *b == b'\n');
    if start > 0 {
        lines.next();
    }
    Some(
        lines
            .filter_map(|l| serde_json::from_slice::<Value>(l).ok())
            .collect(),
    )
}

fn is_sidechain(v: &Value) -> bool {
    v.get("isSidechain").and_then(Value::as_bool) == Some(true)
}

fn field(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Tokens of the last non-sidechain line carrying a `message.usage` object.
fn last_context_tokens(lines: &[Value]) -> Option<u64> {
    let u = lines
        .iter()
        .rev()
        .filter(|l| !is_sidechain(l))
        .find_map(|l| l.get("message")?.get("usage").filter(|u| u.is_object()))?;
    Some(
        field(u, "input_tokens")
            + field(u, "cache_creation_input_tokens")
            + field(u, "cache_read_input_tokens")
            + field(u, "output_tokens"),
    )
}

/// Context fill of the latest turn, against `window` tokens.
pub fn read_tail(path: &Path, window: u64) -> Option<Usage> {
    let lines = parse_tail(path)?;
    Some(Usage {
        context_tokens: last_context_tokens(&lines)?,
        window,
    })
}

/// Content blocks of a line's message (empty when content is a string).
fn blocks(v: &Value) -> &[Value] {
    v.get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn is_user_typed(v: &Value) -> bool {
    if v.get("type").and_then(Value::as_str) != Some("user") {
        return false;
    }
    match v.get("message").and_then(|m| m.get("content")) {
        Some(Value::String(_)) => true,
        Some(Value::Array(a)) => a
            .iter()
            .any(|b| b.get("type").and_then(Value::as_str) == Some("text")),
        _ => false,
    }
}

fn tool_uses(lines: &[Value]) -> impl Iterator<Item = &Value> {
    lines
        .iter()
        .filter(|l| l.get("type").and_then(Value::as_str) == Some("assistant"))
        .flat_map(blocks)
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
}

/// A tool_result for `id` exists in `lines` and is not an error.
fn succeeded(lines: &[Value], id: &str) -> bool {
    lines
        .iter()
        .filter(|l| l.get("type").and_then(Value::as_str) == Some("user"))
        .flat_map(blocks)
        .any(|b| {
            b.get("type").and_then(Value::as_str) == Some("tool_result")
                && b.get("tool_use_id").and_then(Value::as_str) == Some(id)
                && b.get("is_error").and_then(Value::as_bool) != Some(true)
        })
}

fn name(b: &Value) -> &str {
    b.get("name").and_then(Value::as_str).unwrap_or("")
}

fn bash_command(b: &Value) -> &str {
    if name(b) != "Bash" {
        return "";
    }
    b.get("input")
        .and_then(|i| i.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// (a) All todos completed, or a TaskUpdate marking a task completed.
fn todos_completed(after: &[Value]) -> bool {
    tool_uses(after).any(|b| {
        let input = b.get("input");
        match name(b) {
            "TodoWrite" => input
                .and_then(|i| i.get("todos"))
                .and_then(Value::as_array)
                .is_some_and(|t| {
                    !t.is_empty()
                        && t.iter()
                            .all(|x| x.get("status").and_then(Value::as_str) == Some("completed"))
                }),
            "TaskUpdate" => {
                input.and_then(|i| i.get("status")).and_then(Value::as_str) == Some("completed")
            }
            _ => false,
        }
    })
}

/// A successful Bash call whose command contains any of `needles`.
fn bash_succeeded(after: &[Value], needles: &[&str]) -> bool {
    tool_uses(after).any(|b| {
        let cmd = bash_command(b);
        needles.iter().any(|n| cmd.contains(n))
            && b.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| succeeded(after, id))
    })
}

/// (b) git commit or PR creation succeeded.
fn committed(after: &[Value]) -> bool {
    bash_succeeded(after, &["git commit", "gh pr create"])
}

/// (c) a test run succeeded.
fn tests_passed(after: &[Value]) -> bool {
    bash_succeeded(
        after,
        &[
            "cargo test",
            "npm test",
            "pnpm test",
            "yarn test",
            "pytest",
            "go test",
        ],
    )
}

fn finished_in(lines: &[Value]) -> bool {
    let lines: Vec<Value> = lines.iter().filter(|l| !is_sidechain(l)).cloned().collect();
    let from = lines.iter().rposition(is_user_typed).map_or(0, |i| i + 1);
    let after = &lines[from..];
    todos_completed(after) || committed(after) || tests_passed(after)
}

/// Whether the tail shows the current task reaching a natural end.
pub fn task_finished(path: &Path) -> bool {
    parse_tail(path).is_some_and(|l| finished_in(&l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn asst(u: Value) -> Value {
        json!({"type":"assistant","message":{"usage":u,"content":[]}})
    }
    fn tool(id: &str, nm: &str, input: Value) -> Value {
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":nm,"input":input}]}})
    }
    fn bash(id: &str, cmd: &str) -> Value {
        tool(id, "Bash", json!({"command": cmd}))
    }
    fn result(id: &str, err: bool) -> Value {
        json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":"x","is_error":err}]}})
    }
    fn typed() -> Value {
        json!({"type":"user","message":{"content":"do it"}})
    }

    #[test]
    fn sums_all_four_fields_and_missing_count_zero() {
        let l = [asst(
            json!({"input_tokens":1,"cache_creation_input_tokens":20,
            "cache_read_input_tokens":300,"output_tokens":4000}),
        )];
        assert_eq!(last_context_tokens(&l), Some(4321));
        assert_eq!(
            last_context_tokens(&[asst(json!({"output_tokens":7}))]),
            Some(7)
        );
        assert_eq!(last_context_tokens(&[json!({"type":"user"})]), None);
    }

    #[test]
    fn last_usage_wins_and_sidechain_is_skipped() {
        let mut side = asst(json!({"input_tokens":999999}));
        side["isSidechain"] = json!(true);
        let l = [
            asst(json!({"input_tokens":10})),
            asst(json!({"input_tokens":20})),
            side,
        ];
        assert_eq!(last_context_tokens(&l), Some(20));
    }

    #[test]
    fn percent_floors_and_caps() {
        let u = |t, w| {
            Usage {
                context_tokens: t,
                window: w,
            }
            .percent()
        };
        assert_eq!(u(119_999, 200_000), 59);
        assert_eq!(u(120_000, 200_000), 60);
        assert_eq!(u(900_000, 200_000), 100);
        assert_eq!(u(5, 0), 100);
    }

    #[test]
    fn user_typed_vs_tool_result() {
        assert!(is_user_typed(&typed()));
        assert!(is_user_typed(
            &json!({"type":"user","message":{"content":[{"type":"text","text":"hi"}]}})
        ));
        assert!(!is_user_typed(&result("a", false)));
        assert!(!is_user_typed(&asst(json!({}))));
    }

    #[test]
    fn detector_todos() {
        let done = tool(
            "t",
            "TodoWrite",
            json!({"todos":[{"status":"completed"},{"status":"completed"}]}),
        );
        let open = tool(
            "t",
            "TodoWrite",
            json!({"todos":[{"status":"completed"},{"status":"pending"}]}),
        );
        let empty = tool("t", "TodoWrite", json!({"todos":[]}));
        assert!(todos_completed(&[done]));
        assert!(!todos_completed(&[open]));
        assert!(!todos_completed(&[empty]));
        assert!(todos_completed(&[tool(
            "t",
            "TaskUpdate",
            json!({"status":"completed"})
        )]));
        assert!(!todos_completed(&[tool(
            "t",
            "TaskUpdate",
            json!({"status":"in_progress"})
        )]));
    }

    #[test]
    fn detector_commit_needs_success() {
        let ok = [
            bash("b", "git add . && git commit -m x"),
            result("b", false),
        ];
        assert!(committed(&ok));
        assert!(committed(&[
            bash("b", "gh pr create --fill"),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"b"}]}})
        ]));
        assert!(!committed(&[
            bash("b", "git commit -m x"),
            result("b", true)
        ]));
        assert!(!committed(&[bash("b", "git commit -m x")]));
        assert!(!committed(&[bash("b", "git status"), result("b", false)]));
        assert!(!committed(&[
            bash("b", "git commit -m x"),
            result("other", false)
        ]));
    }

    #[test]
    fn detector_tests_pass() {
        for c in [
            "cargo test --workspace",
            "npm test",
            "pnpm test",
            "yarn test",
            "pytest -q",
            "go test ./...",
        ] {
            assert!(tests_passed(&[bash("b", c), result("b", false)]), "{c}");
        }
        assert!(!tests_passed(&[bash("b", "cargo test"), result("b", true)]));
        assert!(!tests_passed(&[
            bash("b", "cargo build"),
            result("b", false)
        ]));
        assert!(!tests_passed(&[
            tool("b", "Read", json!({"command":"cargo test"})),
            result("b", false)
        ]));
    }

    #[test]
    fn finished_only_counts_after_last_typed_message() {
        let early = [
            bash("b", "git commit -m x"),
            result("b", false),
            typed(),
            asst(json!({"output_tokens":1})),
        ];
        assert!(!finished_in(&early));
        let late = [typed(), bash("b", "git commit -m x"), result("b", false)];
        assert!(finished_in(&late));
        let mut side = bash("b", "git commit -m x");
        side["isSidechain"] = json!(true);
        assert!(!finished_in(&[typed(), side, result("b", false)]));
    }

    fn write(path: &Path, lines: &[Value], trailing: &str) {
        let mut f = File::create(path).unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
        f.write_all(trailing.as_bytes()).unwrap();
    }

    #[test]
    fn truncated_last_line_ignored_and_garbage_skipped() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.jsonl");
        write(
            &p,
            &[asst(json!({"input_tokens":50}))],
            "not json\n{\"type\":\"assistant\",\"message\":{\"usage\":{\"input_tokens\":9",
        );
        let u = read_tail(&p, 100).unwrap();
        assert_eq!(u.context_tokens, 50);
        assert!(read_tail(&d.path().join("missing"), 100).is_none());
    }

    #[test]
    fn partial_first_line_dropped_for_large_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.jsonl");
        let mut f = File::create(&p).unwrap();
        // A first line bigger than the tail whose slice would parse as JSON-ish text.
        writeln!(
            f,
            "{}",
            asst(json!({"input_tokens":1,"pad":"x".repeat(400_000)}))
        )
        .unwrap();
        writeln!(f, "{}", asst(json!({"input_tokens":77}))).unwrap();
        drop(f);
        assert_eq!(read_tail(&p, 100).unwrap().context_tokens, 77);
    }

    #[test]
    fn sparse_300mb_file_reads_fast() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("big.jsonl");
        let f = File::create(&p).unwrap();
        f.set_len(300 * 1024 * 1024).unwrap();
        drop(f);
        let mut f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.seek(SeekFrom::End(0)).unwrap();
        for i in 0..200 {
            writeln!(f, "{}", asst(json!({"input_tokens": 1000 + i}))).unwrap();
        }
        writeln!(f, "{}", asst(json!({"input_tokens":123_456}))).unwrap();
        drop(f);
        let t = std::time::Instant::now();
        let u = read_tail(&p, 200_000).unwrap();
        assert!(
            t.elapsed() < std::time::Duration::from_millis(200),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(u.context_tokens, 123_456);
    }
}
