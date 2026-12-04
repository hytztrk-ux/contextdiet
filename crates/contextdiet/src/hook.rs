//! Claude Code hook entry points. Hooks never fail the session: every
//! internal error is swallowed (and logged, capped) and the exit code is 0.

use crate::config::{self, Config};
use crate::inventory::{self, Kind, Origin};
use crate::paths::ClaudePaths;
use crate::report::{self, Lang};
use crate::settings::Settings;
use crate::state::{self, ProjectState};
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
                s.push_str(&format!(" ({new_items} new items)"));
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
    let report = report::build(&items, &traits, Vec::new());

    let mut known: Vec<String> = items
        .iter()
        .filter(|i| !(i.kind == Kind::Skill && matches!(i.origin, Origin::Plugin(_))))
        .map(|i| i.id.clone())
        .collect();
    known.sort();
    known.dedup();

    let key = state::project_key(&paths.project_dir);
    let mut st: ProjectState = state::load(&data_dir, &key);
    let new_items = if st.known_items.is_empty() {
        0
    } else {
        known
            .iter()
            .filter(|k| st.known_items.binary_search(k).is_err())
            .count()
    };
    st.known_items.sort();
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
        println!("{}", emit_user_message(&msg));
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
        assert!(warning_text(2, 3000, 4, Lang::Tr).contains("4 yeni öğe"));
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
