//! Per-project hook state in `<data dir>/state.json`, keyed by a hash of the
//! canonical project path.

use crate::jsonfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectState {
    pub last_warned_day: Option<String>,
    pub last_recommendation_hash: Option<String>,
    pub known_items: Vec<String>,
}

/// FNV-1a 64 as 16 hex digits. Deterministic across Rust versions.
pub fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Hash of the sorted, de-duplicated ids (order-independent).
pub fn recommendation_hash(ids: &[String]) -> String {
    let mut v: Vec<&str> = ids.iter().map(String::as_str).collect();
    v.sort_unstable();
    v.dedup();
    fnv1a_hex(v.join("\n").as_bytes())
}

pub fn project_key(project: &Path) -> String {
    let p = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    fnv1a_hex(p.to_string_lossy().as_bytes())
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("state.json")
}

type All = BTreeMap<String, ProjectState>;

fn load_all(data_dir: &Path) -> All {
    jsonfile::read(&file(data_dir))
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

pub fn load(data_dir: &Path, key: &str) -> ProjectState {
    load_all(data_dir).remove(key).unwrap_or_default()
}

pub fn save(data_dir: &Path, key: &str, st: &ProjectState) -> std::io::Result<()> {
    let mut all = load_all(data_dir);
    all.insert(key.to_string(), st.clone());
    let v = serde_json::to_value(&all).map_err(std::io::Error::other)?;
    jsonfile::write_atomic(&file(data_dir), &v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_known_vectors() {
        assert_eq!(fnv1a_hex(b""), "cbf29ce484222325");
        assert_eq!(fnv1a_hex(b"a"), "af63dc4c8601ec8c");
    }

    #[test]
    fn hash_ignores_order() {
        let a = vec!["b".to_string(), "a".to_string()];
        let b = vec!["a".to_string(), "b".to_string()];
        assert_eq!(recommendation_hash(&a), recommendation_hash(&b));
        assert_ne!(recommendation_hash(&a), recommendation_hash(&b[..1]));
    }

    #[test]
    fn round_trip_keeps_other_projects() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("new");
        let s = ProjectState {
            last_warned_day: Some("2026-12-04".into()),
            ..Default::default()
        };
        save(&dir, "k1", &s).unwrap();
        save(&dir, "k2", &ProjectState::default()).unwrap();
        assert_eq!(load(&dir, "k1"), s);
        assert_eq!(load(&dir, "zz"), ProjectState::default());
    }
}
