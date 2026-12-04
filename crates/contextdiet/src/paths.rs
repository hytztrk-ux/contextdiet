use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Locations ContextDiet reads from and writes next to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudePaths {
    /// `$CLAUDE_CONFIG_DIR` if set and non-empty, else `<home>/.claude`.
    pub user_dir: PathBuf,
    /// The given project path, else the current directory.
    pub project_dir: PathBuf,
}

impl ClaudePaths {
    pub fn discover(project: Option<&Path>) -> ClaudePaths {
        let user_dir = resolve_user_dir(std::env::var_os("CLAUDE_CONFIG_DIR"), home_dir());
        let project_dir = match project {
            Some(p) => p.to_path_buf(),
            None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        };
        ClaudePaths {
            user_dir,
            project_dir,
        }
    }
}

impl ClaudePaths {
    /// `.claude.json` next to the user dir (`~/.claude.json` by default).
    pub fn claude_json(&self) -> PathBuf {
        match self.user_dir.parent() {
            Some(p) => p.join(".claude.json"),
            None => PathBuf::from(".claude.json"),
        }
    }
}

impl ClaudePaths {
    /// One deterministic folder for every mode: `<user_dir>/contextdiet`.
    /// `$CLAUDE_PLUGIN_DATA` is deliberately ignored (hooks get it, commands
    /// run from the Bash tool do not, so settings would never reach hooks).
    /// `$CONTEXTDIET_DATA_DIR` is a test-only override.
    /// Not created here; writers create it lazily.
    pub fn data_dir(&self) -> PathBuf {
        resolve_data_dir(std::env::var_os("CONTEXTDIET_DATA_DIR"), &self.user_dir)
    }
}

fn resolve_data_dir(override_dir: Option<OsString>, user_dir: &Path) -> PathBuf {
    match override_dir.filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => user_dir.join("contextdiet"),
    }
}

fn home_dir() -> Option<PathBuf> {
    resolve_home(
        std::env::var_os("USERPROFILE"),
        std::env::var_os("HOME"),
        cfg!(windows),
    )
}

/// Pure home resolution: each value is filtered for emptiness before
/// falling back; `USERPROFILE` is preferred on Windows, `HOME` elsewhere.
fn resolve_home(
    userprofile: Option<OsString>,
    home: Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let userprofile = userprofile.filter(|v| !v.is_empty());
    let home = home.filter(|v| !v.is_empty());
    let (first, second) = if windows {
        (userprofile, home)
    } else {
        (home, userprofile)
    };
    first.or(second).map(PathBuf::from)
}

/// Pure resolution of the user config dir from environment values.
fn resolve_user_dir(config_dir: Option<OsString>, home: Option<PathBuf>) -> PathBuf {
    match config_dir.filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home.unwrap_or_default().join(".claude"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[test]
    fn config_dir_env_wins() {
        let dir = resolve_user_dir(
            Some(OsString::from("/custom/claude")),
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(dir, PathBuf::from("/custom/claude"));
    }

    #[test]
    fn empty_config_dir_falls_back_to_home() {
        let dir = resolve_user_dir(Some(OsString::new()), Some(PathBuf::from("/home/u")));
        assert_eq!(dir, PathBuf::from("/home/u/.claude"));
    }

    #[test]
    fn home_fallback() {
        let dir = resolve_user_dir(None, Some(PathBuf::from("/home/u")));
        assert_eq!(dir, PathBuf::from("/home/u/.claude"));
    }

    #[test]
    fn no_home_uses_relative_dot_claude() {
        assert_eq!(resolve_user_dir(None, None), PathBuf::from(".claude"));
    }

    #[test]
    fn empty_home_falls_through_to_userprofile() {
        let h = resolve_home(Some("C:\\Users\\u".into()), Some(OsString::new()), false);
        assert_eq!(h, Some(PathBuf::from("C:\\Users\\u")));
    }

    #[test]
    fn windows_prefers_userprofile_unix_prefers_home() {
        let up = Some(OsString::from("/up"));
        let hm = Some(OsString::from("/hm"));
        assert_eq!(
            resolve_home(up.clone(), hm.clone(), true),
            Some("/up".into())
        );
        assert_eq!(resolve_home(up, hm, false), Some("/hm".into()));
    }

    #[test]
    fn both_empty_is_none() {
        assert_eq!(resolve_home(Some(OsString::new()), None, true), None);
    }

    #[test]
    fn data_dir_env_then_fallback() {
        let u = Path::new("/h/.claude");
        assert_eq!(
            resolve_data_dir(Some("/data".into()), u),
            PathBuf::from("/data")
        );
        assert_eq!(
            resolve_data_dir(Some(OsString::new()), u),
            PathBuf::from("/h/.claude/contextdiet")
        );
        assert_eq!(
            resolve_data_dir(None, u),
            PathBuf::from("/h/.claude/contextdiet")
        );
    }

    #[test]
    fn plugin_data_env_is_ignored() {
        let paths = ClaudePaths {
            user_dir: PathBuf::from("/h/.claude"),
            project_dir: PathBuf::from("p"),
        };
        // data_dir reads only CONTEXTDIET_DATA_DIR; the pure resolver has no
        // notion of CLAUDE_PLUGIN_DATA at all.
        assert_eq!(
            resolve_data_dir(None, &paths.user_dir),
            PathBuf::from("/h/.claude/contextdiet")
        );
    }

    #[test]
    fn claude_json_is_next_to_user_dir() {
        let mk = |u: &str| ClaudePaths {
            user_dir: PathBuf::from(u),
            project_dir: PathBuf::from("p"),
        };
        assert_eq!(
            mk("/home/u/.claude").claude_json(),
            PathBuf::from("/home/u/.claude.json")
        );
        assert_eq!(mk(".claude").claude_json(), PathBuf::from(".claude.json"));
    }

    #[test]
    fn project_path_round_trips() {
        let p = Path::new("/tmp/Proje Öztürk/oyun x");
        let paths = ClaudePaths::discover(Some(p));
        assert_eq!(paths.project_dir, p);
    }

    #[test]
    fn project_defaults_to_current_dir() {
        let paths = ClaudePaths::discover(None);
        assert_eq!(paths.project_dir, std::env::current_dir().unwrap());
    }
}
