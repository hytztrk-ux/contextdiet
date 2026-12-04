//! User configuration stored at `<data dir>/config.json`.

use crate::jsonfile;
use crate::report::Lang;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MODELS: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];
pub const KEYS: [&str; 6] = [
    "compact_threshold",
    "task_done_min",
    "warn_min_savings",
    "context_window",
    "profile_model",
    "lang",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub compact_threshold: u8,
    pub task_done_min: u8,
    pub warn_min_savings: u64,
    pub context_window: u64,
    pub profile_model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            compact_threshold: 60,
            task_done_min: 25,
            warn_min_savings: 2000,
            context_window: 200_000,
            profile_model: "sonnet".into(),
            lang: None,
        }
    }
}

pub fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("config.json")
}

impl Config {
    /// Missing, unreadable or malformed config means defaults.
    pub fn load(data_dir: &Path) -> Config {
        jsonfile::read(&file(data_dir))
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        let v = serde_json::to_value(self).map_err(std::io::Error::other)?;
        jsonfile::write_atomic(&file(data_dir), &v)
    }

    /// Display value of a key, `None` for an unknown key.
    pub fn get(&self, key: &str) -> Option<String> {
        Some(match key {
            "compact_threshold" => self.compact_threshold.to_string(),
            "task_done_min" => self.task_done_min.to_string(),
            "warn_min_savings" => self.warn_min_savings.to_string(),
            "context_window" => self.context_window.to_string(),
            "profile_model" => self.profile_model.clone(),
            "lang" => self.lang.clone().unwrap_or_else(|| "auto".into()),
            _ => return None,
        })
    }

    /// Validate and set; the error text lists the valid values.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        let range = |lo: u8, hi: u8| -> Result<u8, String> {
            value
                .parse::<u8>()
                .ok()
                .filter(|n| (lo..=hi).contains(n))
                .ok_or_else(|| format!("{key} must be a whole number from {lo} to {hi}"))
        };
        match key {
            "compact_threshold" => self.compact_threshold = range(10, 95)?,
            "task_done_min" => self.task_done_min = range(0, 95)?,
            "warn_min_savings" => {
                self.warn_min_savings = value
                    .parse()
                    .map_err(|_| format!("{key} must be a non-negative whole number"))?
            }
            "context_window" => {
                self.context_window = value
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (50_000..=2_000_000).contains(n))
                    .ok_or_else(|| format!("{key} must be a whole number from 50000 to 2000000"))?
            }
            "profile_model" => {
                let m = value.to_ascii_lowercase();
                if !MODELS.contains(&m.as_str()) {
                    return Err(format!(
                        "profile_model must be one of: {}",
                        MODELS.join(", ")
                    ));
                }
                self.profile_model = m;
            }
            "lang" => {
                self.lang = match value.to_ascii_lowercase().as_str() {
                    "auto" => None,
                    l @ ("en" | "tr") => Some(l.to_string()),
                    _ => return Err("lang must be one of: en, tr, auto".into()),
                }
            }
            _ => {
                return Err(format!(
                    "unknown key {key}. Valid keys: {}",
                    KEYS.join(", ")
                ));
            }
        }
        Ok(())
    }
}

/// `CONTEXTDIET_LANG` wins, then the configured `lang`, then the locale.
pub fn effective_lang(data_dir: &Path) -> Lang {
    let forced = std::env::var("CONTEXTDIET_LANG").ok();
    if forced
        .as_deref()
        .is_some_and(|f| matches!(f.trim().to_ascii_lowercase().as_str(), "en" | "tr"))
    {
        return Lang::from_env();
    }
    match Config::load(data_dir).lang.as_deref() {
        Some("tr") => Lang::Tr,
        Some("en") => Lang::En,
        _ => Lang::from_env(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_bounds() {
        let mut c = Config::default();
        assert_eq!(c.get("compact_threshold").unwrap(), "60");
        assert!(c.set("compact_threshold", "9").is_err());
        assert!(c.set("compact_threshold", "96").is_err());
        assert!(c.set("compact_threshold", "10").is_ok());
        assert!(c.set("task_done_min", "0").is_ok());
        assert!(c.set("task_done_min", "96").is_err());
        assert!(c.set("warn_min_savings", "-1").is_err());
        assert_eq!(c.get("context_window").unwrap(), "200000");
        assert!(c.set("context_window", "49999").is_err());
        assert!(c.set("context_window", "2000001").is_err());
        assert!(c.set("context_window", "1m").is_err());
        assert!(c.set("context_window", "1000000").is_ok());
        assert_eq!(c.context_window, 1_000_000);
        assert!(c.set("profile_model", "gpt").is_err());
        assert!(c.set("profile_model", "Opus").is_ok());
        assert_eq!(c.profile_model, "opus");
        assert!(c.set("lang", "tr").is_ok());
        assert_eq!(c.get("lang").unwrap(), "tr");
        assert!(c.set("lang", "auto").is_ok());
        assert_eq!(c.lang, None);
        assert!(c.set("nope", "1").is_err());
    }

    #[test]
    fn load_missing_or_garbage_is_default() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(d.path()), Config::default());
        std::fs::write(file(d.path()), "{nope").unwrap();
        assert_eq!(Config::load(d.path()), Config::default());
    }

    #[test]
    fn save_creates_dir_lazily_and_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("a").join("b");
        let mut c = Config::default();
        c.set("warn_min_savings", "7").unwrap();
        c.save(&dir).unwrap();
        assert_eq!(Config::load(&dir).warn_min_savings, 7);
    }
}
