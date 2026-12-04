//! Claude Code hook entry points. Hooks never fail the session: every
//! internal error is swallowed (and logged, capped) and the exit code is 0.

use crate::config::{self, Config};
use crate::inventory::{self, Kind, Origin};
use crate::paths::ClaudePaths;
use crate::report::{self, Lang};
use crate::settings::Settings;
use crate::state::{self, ProjectState};
use crate::transcript::{self, Usage};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LOG_CAP: u64 = 8 * 1024;

/// The one place that decides how a message reaches the user. SessionStart
/// `systemMessage` rendering is unconfirmed on a real Claude Code (NOTES F3);
/// never `additionalContext`, which would enter the model context.
pub fn emit_user_message(msg: &str) -> String {
    serde_json::json!({ "systemMessage": msg }).to_string()
}

/// One line to stdout; a closed pipe must not abort a hook.
pub fn say(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// Days since 1970-01-01 to a proleptic Gregorian `YYYY-MM-DD`.
pub fn civil_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// UTC day, overridable with `CONTEXTDIET_TODAY`.
pub fn today() -> String {
    if let Ok(v) = std::env::var("CONTEXTDIET_TODAY") {
        let v = v.trim();
        if !v.is_empty() {
            return v.to_string();
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil_from_days((secs / 86_400) as i64)
}

/// `cwd` from the hook JSON on stdin; current dir when empty or garbage.
fn project_from_stdin(raw: &str) -> PathBuf {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| v.get("cwd").and_then(|c| c.as_str().map(PathBuf::from)))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn warning_text(n: usize, savings: u64, new_items: usize, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let mut s = format!(
                "ContextDiet: turning off {n} unused items here would save ≈{savings} tokens every turn — /contextdiet"
            );
            if new_items > 0 {
                let noun = if new_items == 1 { "item" } else { "items" };
                s.push_str(&format!(" ({new_items} new {noun})"));
            }
            s
        }
        Lang::Tr => {
            let mut s = format!(
                "ContextDiet: burada kullanılmayan {n} öğeyi kapatmak her turda ≈{savings} token tasarruf sağlar — /contextdiet"
            );
            if new_items > 0 {
                s.push_str(&format!(" ({new_items} yeni öğe)"));
            }
            s
        }
    }
}

fn log(data_dir: &Path, msg: &str) {
    use std::io::Write;
    let p = data_dir.join("hook.log");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() >= LOG_CAP) {
        return;
    }
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
    {
        let _ = writeln!(f, "{} {msg}", today());
    }
}

/// Decide and record. Returns the message to show, if any.
pub fn session_start_message(paths: &ClaudePaths, today: &str) -> Option<String> {
    let data_dir = paths.data_dir();
    let cfg = Config::load(&data_dir);
    let settings = Settings::load(paths);
    let items = inventory::collect(paths, &settings);
    let traits = crate::rules::detect(&paths.project_dir);
    let profile = crate::rules::load_profile(&paths.project_dir);
    let report = report::build(&items, &traits, Vec::new(), profile.as_ref());

    let mut known: Vec<String> = items
        .iter()
        .filter(|i| !(i.kind == Kind::Skill && matches!(i.origin, Origin::Plugin(_))))
        .map(|i| i.id.clone())
        .collect();
    known.sort();
    known.dedup();

    let key = state::project_key(&paths.project_dir);
    let mut st: ProjectState = state::load(&data_dir, &key);
    st.known_items.sort();
    let new_items = if st.known_items.is_empty() {
        0
    } else {
        known
            .iter()
            .filter(|k| st.known_items.binary_search(k).is_err())
            .count()
    };
    let known_changed = st.known_items != known;
    st.known_items = known;

    let ids: Vec<String> = report
        .recommendations
        .iter()
        .map(|r| r.item.id.clone())
        .collect();
    let hash = state::recommendation_hash(&ids);
    let warn = report.savings >= cfg.warn_min_savings
        && !ids.is_empty()
        && (st.last_warned_day.as_deref() != Some(today)
            || st.last_recommendation_hash.as_deref() != Some(hash.as_str()));
    let msg = warn.then(|| {
        st.last_warned_day = Some(today.to_string());
        st.last_recommendation_hash = Some(hash);
        warning_text(
            ids.len(),
            report.savings,
            new_items,
            config::effective_lang(&data_dir),
        )
    });
    if (msg.is_some() || known_changed)
        && let Err(e) = state::save(&data_dir, &key, &st)
    {
        log(&data_dir, &format!("state save failed: {e}"));
    }
    msg
}

/// `contextdiet hook session-start`. Output is the JSON line or nothing.
pub fn session_start() {
    let mut raw = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut raw);
    let project = project_from_stdin(&raw);
    let paths = ClaudePaths::discover(Some(&project));
    if let Some(msg) = session_start_message(&paths, &today()) {
        say(&emit_user_message(&msg));
    }
}

fn group(n: u64, sep: char) -> String {
    let d = n.to_string().into_bytes();
    let mut parts: Vec<&str> = d
        .rchunks(3)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect();
    parts.reverse();
    parts.join(&sep.to_string())
}

/// `200k`, `1M`: the window size as people write it.
fn window_label(window: u64) -> String {
    if window >= 1_000_000 && window.is_multiple_of(1_000_000) {
        format!("{}M", window / 1_000_000)
    } else if window >= 1000 {
        format!("{}k", window / 1000)
    } else {
        window.to_string()
    }
}

/// Window size the status line last saw, if any.
pub fn saved_window(data_dir: &Path) -> Option<u64> {
    crate::jsonfile::read(&data_dir.join("window.json"))
        .ok()
        .flatten()?
        .get("context_window_size")?
        .as_u64()
        .filter(|w| (50_000..=2_000_000).contains(w))
}

/// Threshold warning. X = tokens above an assumed post-compact size of 15%
/// of the window.
pub fn threshold_text(usage: &Usage, lang: Lang) -> String {
    let saved = usage
        .context_tokens
        .saturating_sub(usage.window.saturating_mul(15) / 100);
    let pct = usage.percent();
    match lang {
        Lang::En => format!(
            "ContextDiet: context is at ≈{pct}% of {} — /compact now makes every following message ≈{} tokens cheaper",
            window_label(usage.window),
            group(saved, ',')
        ),
        Lang::Tr => format!(
            "ContextDiet: bağlam ≈%{pct} dolu ({} pencere) — şimdi /compact yapmak sonraki her mesajı ≈{} token daha ucuz yapar",
            window_label(usage.window),
            group(saved, '.')
        ),
    }
}

pub fn task_done_text(lang: Lang) -> String {
    match lang {
        Lang::En => "ContextDiet: this task looks finished — a good moment to /compact".into(),
        Lang::Tr => "ContextDiet: bu görev bitmiş görünüyor — /compact için iyi bir an".into(),
    }
}

/// Decide and record for one Stop event. Each message fires once per session;
/// the threshold warning wins when both would fire.
pub fn stop_message(data_dir: &Path, session_key: &str, transcript: &Path) -> Option<String> {
    let cfg = Config::load(data_dir);
    let usage = transcript::read_tail(
        transcript,
        saved_window(data_dir).unwrap_or(cfg.context_window),
    )?;
    let pct = usage.percent();
    let mut st = state::load_session(data_dir, session_key);
    let lang = config::effective_lang(data_dir);
    let msg = if pct >= u64::from(cfg.compact_threshold) && !st.warned_threshold {
        st.warned_threshold = true;
        threshold_text(&usage, lang)
    } else if !st.warned_task_done
        && pct >= u64::from(cfg.task_done_min)
        && transcript::task_finished(transcript)
    {
        st.warned_task_done = true;
        task_done_text(lang)
    } else {
        return None;
    };
    if let Err(e) = state::save_session(data_dir, session_key, &st) {
        log(data_dir, &format!("session state save failed: {e}"));
    }
    Some(msg)
}

/// `contextdiet hook stop`. Output is the JSON line or nothing; exit is 0.
pub fn stop() {
    let mut raw = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut raw);
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty());
    let Some(transcript) = get("transcript_path") else {
        return;
    };
    let key = get("session_id").unwrap_or(transcript);
    let paths = ClaudePaths::discover(Some(&project_from_stdin(&raw)));
    let data_dir = paths.data_dir();
    state::prune_sessions(&data_dir);
    if let Some(msg) = stop_message(&data_dir, key, Path::new(transcript)) {
        say(&emit_user_message(&msg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), "1970-01-01");
        assert_eq!(civil_from_days(11_017), "2000-03-01");
        assert_eq!(civil_from_days(11_016), "2000-02-29");
        assert_eq!(civil_from_days(19_782), "2024-02-29");
        assert_eq!(civil_from_days(20_791), "2026-12-04");
        assert_eq!(civil_from_days(-1), "1969-12-31");
    }

    #[test]
    fn emit_is_one_line_system_message() {
        let s = emit_user_message("a \"b\" — ≈1");
        assert!(!s.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["systemMessage"], "a \"b\" — ≈1");
        assert!(v.get("additionalContext").is_none());
        assert_eq!(v.as_object().unwrap().len(), 1);
    }

    #[test]
    fn warning_texts() {
        assert_eq!(
            warning_text(2, 3000, 0, Lang::En),
            "ContextDiet: turning off 2 unused items here would save ≈3000 tokens every turn — /contextdiet"
        );
        assert!(warning_text(2, 3000, 4, Lang::En).ends_with("(4 new items)"));
        assert!(warning_text(2, 3000, 1, Lang::En).ends_with("(1 new item)"));
        assert!(warning_text(2, 3000, 1, Lang::Tr).ends_with("(1 yeni öğe)"));
        assert!(warning_text(2, 3000, 4, Lang::Tr).contains("4 yeni öğe"));
    }

    #[test]
    fn stop_texts() {
        let u = Usage {
            context_tokens: 130_000,
            window: 200_000,
        };
        assert_eq!(
            threshold_text(&u, Lang::En),
            "ContextDiet: context is at ≈65% of 200k — /compact now makes every following message ≈100,000 tokens cheaper"
        );
        assert!(threshold_text(&u, Lang::Tr).contains("≈%65 dolu (200k pencere)"));
        assert!(threshold_text(&u, Lang::Tr).contains("≈100.000 token"));
        let tiny = Usage {
            context_tokens: 100,
            window: 200_000,
        };
        assert!(threshold_text(&tiny, Lang::En).contains("≈0 tokens"));
        assert_eq!(group(1_234_567, ','), "1,234,567");
        assert_eq!(group(999, ','), "999");
    }

    #[test]
    fn stdin_cwd_with_fallback() {
        assert_eq!(
            project_from_stdin(r#"{"cwd":"/a b/ö"}"#),
            PathBuf::from("/a b/ö")
        );
        let cur = std::env::current_dir().unwrap();
        assert_eq!(project_from_stdin(""), cur);
        assert_eq!(project_from_stdin("{garbage"), cur);
        assert_eq!(project_from_stdin(r#"{"cwd":""}"#), cur);
    }
}
