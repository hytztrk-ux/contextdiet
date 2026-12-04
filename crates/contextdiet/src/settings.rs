//! Claude Code settings sources and their merge.
//!
//! User = `<user_dir>/settings.json`, Project = `<project_dir>/.claude/settings.json`,
//! Local = `<project_dir>/.claude/settings.local.json`. Precedence low to high.

use crate::jsonfile::{self, JsonError};
use crate::paths::ClaudePaths;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    User,
    Project,
    Local,
}

impl Source {
    /// Lowest to highest precedence.
    pub const ALL: [Source; 3] = [Source::User, Source::Project, Source::Local];

    pub fn file_path(self, paths: &ClaudePaths) -> PathBuf {
        match self {
            Source::User => paths.user_dir.join("settings.json"),
            Source::Project => paths.project_dir.join(".claude").join("settings.json"),
            Source::Local => paths
                .project_dir
                .join(".claude")
                .join("settings.local.json"),
        }
    }
}

type Loaded = Result<Option<Value>, JsonError>;

#[derive(Debug)]
pub struct Settings {
    user: Loaded,
    project: Loaded,
    local: Loaded,
}

impl Settings {
    pub fn load(paths: &ClaudePaths) -> Settings {
        let read = |s: Source| jsonfile::read(&s.file_path(paths));
        Settings {
            user: read(Source::User),
            project: read(Source::Project),
            local: read(Source::Local),
        }
    }

    /// The parsed value of one source, or `None` if absent or unparseable.
    pub fn value(&self, source: Source) -> Option<&Value> {
        match self.loaded(source) {
            Ok(v) => v.as_ref(),
            Err(_) => None,
        }
    }

    fn loaded(&self, source: Source) -> &Loaded {
        match source {
            Source::User => &self.user,
            Source::Project => &self.project,
            Source::Local => &self.local,
        }
    }

    /// Value from the highest-precedence source that mentions `plugin_id`
    /// with a boolean. Unparseable sources and non-boolean values are skipped.
    pub fn plugin_enabled(&self, plugin_id: &str) -> Option<(bool, Source)> {
        Source::ALL.iter().rev().find_map(|&s| {
            let b = self
                .value(s)?
                .get("enabledPlugins")?
                .get(plugin_id)?
                .as_bool()?;
            Some((b, s))
        })
    }

    pub fn problems(&self) -> Vec<JsonError> {
        Source::ALL
            .iter()
            .filter_map(|&s| self.loaded(s).as_ref().err().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn write(dir: &Path, rel: &str, body: &[u8]) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    fn setup() -> (tempfile::TempDir, ClaudePaths) {
        let d = tempfile::tempdir().unwrap();
        let paths = ClaudePaths {
            user_dir: d.path().join("user"),
            project_dir: d.path().join("proj"),
        };
        (d, paths)
    }

    #[test]
    fn local_overrides_user() {
        let (d, paths) = setup();
        write(
            d.path(),
            "user/settings.json",
            br#"{"enabledPlugins":{"a@m":true}}"#,
        );
        write(
            d.path(),
            "proj/.claude/settings.local.json",
            br#"{"enabledPlugins":{"a@m":false}}"#,
        );
        let s = Settings::load(&paths);
        assert_eq!(s.plugin_enabled("a@m"), Some((false, Source::Local)));
    }

    #[test]
    fn project_beats_user_local_beats_project() {
        let (d, paths) = setup();
        write(
            d.path(),
            "user/settings.json",
            br#"{"enabledPlugins":{"a@m":true}}"#,
        );
        write(
            d.path(),
            "proj/.claude/settings.json",
            br#"{"enabledPlugins":{"a@m":false}}"#,
        );
        assert_eq!(
            Settings::load(&paths).plugin_enabled("a@m"),
            Some((false, Source::Project))
        );
        write(
            d.path(),
            "proj/.claude/settings.local.json",
            br#"{"enabledPlugins":{"a@m":true}}"#,
        );
        assert_eq!(
            Settings::load(&paths).plugin_enabled("a@m"),
            Some((true, Source::Local))
        );
    }

    #[test]
    fn only_user_mentions_it() {
        let (d, paths) = setup();
        write(
            d.path(),
            "user/settings.json",
            br#"{"enabledPlugins":{"a@m":true}}"#,
        );
        write(
            d.path(),
            "proj/.claude/settings.local.json",
            br#"{"enabledPlugins":{"b@m":false}}"#,
        );
        assert_eq!(
            Settings::load(&paths).plugin_enabled("a@m"),
            Some((true, Source::User))
        );
    }

    #[test]
    fn unmentioned_is_none() {
        let (_d, paths) = setup();
        let s = Settings::load(&paths);
        assert_eq!(s.plugin_enabled("a@m"), None);
        assert!(s.problems().is_empty());
    }

    #[test]
    fn bom_settings_parse() {
        let (d, paths) = setup();
        write(
            d.path(),
            "user/settings.json",
            b"\xEF\xBB\xBF{\"enabledPlugins\":{\"a@m\":true}}",
        );
        let s = Settings::load(&paths);
        assert!(s.problems().is_empty());
        assert_eq!(s.plugin_enabled("a@m"), Some((true, Source::User)));
    }

    #[test]
    fn malformed_and_empty_are_problems_and_skipped() {
        let (d, paths) = setup();
        write(
            d.path(),
            "user/settings.json",
            br#"{"enabledPlugins":{"a@m":true}}"#,
        );
        write(d.path(), "proj/.claude/settings.json", b"{ nope");
        write(d.path(), "proj/.claude/settings.local.json", b"");
        let s = Settings::load(&paths);
        assert_eq!(s.problems().len(), 2);
        assert_eq!(s.plugin_enabled("a@m"), Some((true, Source::User)));
    }

    #[test]
    fn odd_shapes_do_not_panic() {
        let (d, paths) = setup();
        write(d.path(), "user/settings.json", b"[1,2]");
        write(
            d.path(),
            "proj/.claude/settings.json",
            br#"{"enabledPlugins":["a@m"]}"#,
        );
        write(
            d.path(),
            "proj/.claude/settings.local.json",
            br#"{"enabledPlugins":{"a@m":"yes"}}"#,
        );
        assert_eq!(Settings::load(&paths).plugin_enabled("a@m"), None);
    }
}
