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

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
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
