//! `contextdiet statusline`: one short line for Claude Code's `statusLine`
//! setting. Reads only the status-line JSON from stdin (no transcript), so it
//! is fast and costs no model tokens. It never fails: any problem gives an
//! empty line and exit 0.

use crate::config::Config;
use crate::inventory;
use crate::paths::ClaudePaths;
use crate::report;
use crate::rules;
use crate::settings::Settings;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

/// What the status-line JSON gives us; each part is optional.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// Context fill, floor(total_input_tokens * 100 / context_window_size).
    pub percent: Option<u64>,
    pub dir: Option<PathBuf>,
    /// `context_window.context_window_size`, whole tokens.
    pub window: Option<u64>,
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
}

/// Parse defensively: garbage or missing fields leave the part out.
pub fn parse(raw: &str) -> Input {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Input::default();
    };
    let cw = v.get("context_window");
    let size = number(cw.and_then(|c| c.get("context_window_size"))).filter(|s| *s > 0.0);
    let used = number(cw.and_then(|c| c.get("total_input_tokens")));
    let percent = match (used, size) {
        (Some(u), Some(s)) => Some(((u * 100.0 / s).floor() as u64).min(100)),
        _ => None,
    };
    let text = |p: &[&str]| {
        let mut cur = Some(&v);
        for k in p {
            cur = cur.and_then(|c| c.get(*k));
        }
        cur.and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let dir = text(&["cwd"])
        .or_else(|| text(&["workspace", "current_dir"]))
        .or_else(|| text(&["workspace", "project_dir"]));
    Input {
        percent,
        dir,
        window: size.map(|s| s as u64),
    }
}

/// `≈850` below a thousand, otherwise `≈12.4k` (one decimal, rounded).
pub fn format_fixed(tokens: u64) -> String {
    if tokens < 1000 {
        return format!("≈{tokens}");
    }
    let tenths = (tokens + 50) / 100;
    let (whole, frac) = (tenths / 10, tenths % 10);
    if frac == 0 {
        format!("≈{whole}k")
    } else {
        format!("≈{whole}.{frac}k")
    }
}

/// Compose the line from the known parts; empty when nothing is known.
pub fn line(percent: Option<u64>, fixed: Option<u64>, threshold: u8) -> String {
    let mut parts = Vec::new();
    if let Some(p) = percent {
        parts.push(format!("ctx {p}%"));
    }
    if let Some(f) = fixed {
        parts.push(format!("fixed {}", format_fixed(f)));
    }
    if percent.is_some_and(|p| p >= u64::from(threshold)) {
        parts.push("/compact".to_string());
    }
    parts.join(" · ")
}

fn fixed_tokens(paths: &ClaudePaths) -> u64 {
    let settings = Settings::load(paths);
    let items = inventory::collect(paths, &settings);
    let traits = rules::detect(&paths.project_dir);
    let profile = rules::load_profile(&paths.project_dir);
    report::build(&items, &traits, Vec::new(), profile.as_ref()).total_fixed
}

/// Persist the last seen window size for `hook stop`; best effort, and only
/// rewritten when it changed.
fn remember_window(data_dir: &std::path::Path, window: u64) {
    if crate::hook::saved_window(data_dir) == Some(window) {
        return;
    }
    let _ = crate::jsonfile::write_atomic(
        &data_dir.join("window.json"),
        &serde_json::json!({ "context_window_size": window }),
    );
}

/// The whole command: stdin in, one line out, always exit 0.
pub fn run() {
    let mut raw = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut raw);
    let input = parse(&raw);
    let paths = ClaudePaths::discover(input.dir.as_deref());
    let data_dir = paths.data_dir();
    if let Some(w) = input.window {
        remember_window(&data_dir, w);
    }
    let cfg = Config::load(&data_dir);
    let fixed = Some(fixed_tokens(&paths));
    crate::hook::say(&line(input.percent, fixed, cfg.compact_threshold));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_percent_and_dir() {
        let i = parse(
            r#"{"cwd":"/p","context_window":{"context_window_size":200000,"total_input_tokens":86000}}"#,
        );
        assert_eq!(i.percent, Some(43));
        assert_eq!(i.dir, Some(PathBuf::from("/p")));
    }

    #[test]
    fn dir_falls_back_to_workspace() {
        assert_eq!(
            parse(r#"{"workspace":{"current_dir":"/w","project_dir":"/q"}}"#).dir,
            Some(PathBuf::from("/w"))
        );
        assert_eq!(
            parse(r#"{"workspace":{"project_dir":"/q"}}"#).dir,
            Some(PathBuf::from("/q"))
        );
    }

    #[test]
    fn missing_or_bad_fields_are_omitted() {
        assert_eq!(parse(""), Input::default());
        assert_eq!(parse("not json"), Input::default());
        assert_eq!(parse("[1]"), Input::default());
        let p = |s: &str| parse(s).percent;
        assert_eq!(
            p(r#"{"context_window":{"context_window_size":0,"total_input_tokens":5}}"#),
            None
        );
        assert_eq!(p(r#"{"context_window":{"total_input_tokens":5}}"#), None);
        assert_eq!(
            p(r#"{"context_window":{"context_window_size":200000}}"#),
            None
        );
        assert_eq!(
            p(r#"{"context_window":{"context_window_size":"x","total_input_tokens":5}}"#),
            None
        );
        assert_eq!(
            p(r#"{"context_window":{"context_window_size":100,"total_input_tokens":500}}"#),
            Some(100)
        );
    }

    #[test]
    fn formats_fixed() {
        assert_eq!(format_fixed(0), "≈0");
        assert_eq!(format_fixed(999), "≈999");
        assert_eq!(format_fixed(1000), "≈1k");
        assert_eq!(format_fixed(12_449), "≈12.4k");
        assert_eq!(format_fixed(12_450), "≈12.5k");
        assert_eq!(format_fixed(19_960), "≈20k");
    }

    #[test]
    fn composes_line() {
        assert_eq!(line(Some(43), Some(12_400), 60), "ctx 43% · fixed ≈12.4k");
        assert_eq!(
            line(Some(60), Some(12_400), 60),
            "ctx 60% · fixed ≈12.4k · /compact"
        );
        assert_eq!(line(Some(59), Some(850), 60), "ctx 59% · fixed ≈850");
        assert_eq!(line(None, Some(850), 60), "fixed ≈850");
        assert_eq!(line(Some(70), None, 60), "ctx 70% · /compact");
        assert_eq!(line(None, None, 60), "");
    }
}
