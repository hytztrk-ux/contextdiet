//! Fixture builder shared by inventory tests. Everything lives in a temp dir;
//! the "home" is the temp root, so `~/.claude.json` is `<root>/.claude.json`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

pub struct Fx {
    pub tmp: tempfile::TempDir,
    pub user_dir: PathBuf,
    pub project_dir: PathBuf,
    pub managed_dir: PathBuf,
}

impl Fx {
    pub fn new() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let user_dir = tmp.path().join(".claude");
        // Spaces and non-ASCII on purpose.
        let project_dir = tmp.path().join("Proje Öztürk").join("oyun x");
        let managed_dir = tmp.path().join("managed");
        std::fs::create_dir_all(&project_dir).unwrap();
        Fx {
            tmp,
            user_dir,
            project_dir,
            managed_dir,
        }
    }

    pub fn root(&self) -> &Path {
        self.tmp.path()
    }

    fn put(base: &Path, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        let p = base.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    pub fn write_root(&self, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        Self::put(self.root(), rel, body)
    }

    pub fn write_user(&self, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        Self::put(&self.user_dir, rel, body)
    }

    pub fn write_project(&self, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        Self::put(&self.project_dir, rel, body)
    }

    pub fn write_managed(&self, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        Self::put(&self.managed_dir, rel, body)
    }
}

pub fn skill_md(name: &str, desc: &str) -> String {
    format!("---\nname: {name}\ndescription: {desc}\n---\nBody text.\n")
}

/// Install a plugin the way the inventory discovers it: manifest + skills under
/// the plugin cache, plus an `enabledPlugins` entry in user settings merged by
/// the caller. Returns nothing; `id` is `<name>@<marketplace>`.
pub fn add_plugin(fx: &Fx, id: &str, skills: &[(&str, &str)]) {
    let (name, mk) = id.split_once('@').unwrap();
    let root = format!("plugins/cache/{mk}/{name}/1.0.0");
    fx.write_user(
        &format!("{root}/.claude-plugin/plugin.json"),
        format!(r#"{{"name":"{name}"}}"#),
    );
    for (n, d) in skills {
        fx.write_user(&format!("{root}/skills/{n}/SKILL.md"), skill_md(n, d));
    }
}
