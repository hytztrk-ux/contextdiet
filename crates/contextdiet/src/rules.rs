//! Project detection and the rule that turns an inventory item into a
//! keep / disable / unsure verdict.

use crate::inventory::{Item, Kind, Toggle};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectTraits {
    /// Language families present: rust, javascript, typescript, python, php,
    /// go, dotnet, java, swift.
    pub languages: BTreeSet<String>,
    /// Manifest file names that were found (e.g. `Cargo.toml`).
    pub markers: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Keep,
    Disable,
    Unsure,
}

/// (file name, language)
const MANIFESTS: &[(&str, &str)] = &[
    ("Cargo.toml", "rust"),
    ("package.json", "javascript"),
    ("tsconfig.json", "typescript"),
    ("pyproject.toml", "python"),
    ("requirements.txt", "python"),
    ("composer.json", "php"),
    ("go.mod", "go"),
    ("pom.xml", "java"),
    ("build.gradle", "java"),
    ("Package.swift", "swift"),
    ("setup.py", "python"),
    ("Pipfile", "python"),
    ("setup.cfg", "python"),
    ("build.gradle.kts", "java"),
    ("settings.gradle", "java"),
    ("settings.gradle.kts", "java"),
    ("deno.json", "javascript"),
];

/// Manifests recognised by extension: (extension, language). `.xcodeproj` is
/// a directory on disk, the others are files.
const MANIFEST_EXTENSIONS: &[(&str, &str)] = &[
    (".csproj", "dotnet"),
    (".fsproj", "dotnet"),
    (".sln", "dotnet"),
    (".xcodeproj", "swift"),
];

/// Look at manifest files in the project root and one directory level down.
pub fn detect(project_dir: &Path) -> ProjectTraits {
    let mut t = ProjectTraits::default();
    let mut dirs = vec![project_dir.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(project_dir) {
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let skip = name.starts_with('.') || name == "node_modules" || name == "target";
            if !skip && e.path().is_dir() {
                dirs.push(e.path());
            }
        }
    }
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_file = e.path().is_file();
            let lang = MANIFESTS
                .iter()
                .find(|(f, _)| is_file && *f == name)
                .map(|(_, l)| *l)
                .or_else(|| {
                    MANIFEST_EXTENSIONS
                        .iter()
                        .find(|(ext, _)| name.ends_with(ext) && (is_file || *ext == ".xcodeproj"))
                        .map(|(_, l)| *l)
                });
            if let Some(l) = lang {
                t.languages.insert(l.to_string());
                t.markers.insert(name);
            }
        }
    }
    t
}

struct Family {
    key: &'static str,
    /// Reason key when the family is absent from the project.
    needs: &'static str,
    /// Unambiguous whole-word aliases matched in name or description.
    words: &'static [&'static str],
    /// Ambiguous aliases matched only as whole words of the name.
    name_words: &'static [&'static str],
}

const FAMILIES: &[Family] = &[
    Family {
        key: "rust",
        needs: "needs-rust",
        words: &["rust", "rustc", "rustup"],
        name_words: &["cargo"],
    },
    Family {
        key: "php",
        needs: "needs-php",
        words: &["php", "laravel", "symfony"],
        name_words: &["composer"],
    },
    Family {
        key: "python",
        needs: "needs-python",
        words: &["python", "django", "pytest"],
        name_words: &["pip", "flask"],
    },
    Family {
        key: "typescript",
        needs: "needs-typescript",
        words: &["typescript", "tsc"],
        name_words: &[],
    },
    Family {
        key: "javascript",
        needs: "needs-javascript",
        words: &["javascript", "nodejs", "npm", "nextjs"],
        name_words: &["node", "react", "next"],
    },
    Family {
        key: "go",
        needs: "needs-go",
        words: &["golang"],
        name_words: &["go"],
    },
    Family {
        key: "java",
        needs: "needs-java",
        words: &["java", "maven", "gradle"],
        name_words: &[],
    },
    Family {
        key: "swift",
        needs: "needs-swift",
        words: &["swiftui"],
        name_words: &["swift"],
    },
    Family {
        key: "dotnet",
        needs: "needs-dotnet",
        words: &["dotnet", "csharp", "nuget"],
        name_words: &[],
    },
];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// True when `needle` occurs in `hay` not glued to a letter or digit after it.
fn contains_token(hay: &str, needle: &str) -> bool {
    hay.match_indices(needle).any(|(i, _)| {
        hay[i + needle.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Language families a name and description name. Ambiguous English words
/// (`react`, `node`, `go`, ...) count only in the name.
fn text_families(name: &str, description: &str) -> Vec<&'static Family> {
    let name_words = words(name);
    let desc_words = words(description);
    let lower = format!("{name} {description}").to_lowercase();
    FAMILIES
        .iter()
        .filter(|f| {
            let by_word = f
                .words
                .iter()
                .any(|w| name_words.iter().chain(&desc_words).any(|x| x == w));
            let by_name = f
                .name_words
                .iter()
                .any(|w| name_words.iter().any(|x| x == w));
            let by_text = match f.key {
                "go" => lower.contains("go.mod"),
                "dotnet" => contains_token(&lower, ".net") || lower.contains("c#"),
                _ => false,
            };
            by_word || by_name || by_text
        })
        .collect()
}

/// Language families the item names. A plugin counts a language only when
/// its own name has it or more than half of its skills (name or description)
/// do; one passing mention among many skills proves nothing.
fn named_families(item: &Item) -> Vec<&'static Family> {
    if item.kind != Kind::Plugin {
        return text_families(&item.name, &item.description);
    }
    let mut out = text_families(&item.name, "");
    let descs: Vec<&str> = item.description.split('\n').collect();
    let total = item.children.len();
    if total == 0 {
        return out;
    }
    let prefix = match &item.origin {
        crate::inventory::Origin::Plugin(id) => format!("skill:{id}:"),
        _ => String::new(),
    };
    let per_child: Vec<Vec<&'static Family>> = item
        .children
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let name = id.strip_prefix(&prefix).unwrap_or(id);
            text_families(name, descs.get(n).copied().unwrap_or(""))
        })
        .collect();
    for f in FAMILIES {
        let hits = per_child
            .iter()
            .filter(|fs| fs.iter().any(|x| x.key == f.key))
            .count();
        if hits * 2 > total && !out.iter().any(|x| x.key == f.key) {
            out.push(f);
        }
    }
    out
}

fn present(key: &str, traits: &ProjectTraits) -> bool {
    traits.languages.contains(key)
        || (key == "javascript" && traits.languages.contains("typescript"))
}

/// The verdict ignoring whether the item can actually be switched off.
pub fn raw_verdict(item: &Item, traits: &ProjectTraits) -> (Verdict, &'static str) {
    if item.kind == Kind::MemoryFile {
        return (Verdict::Keep, "memory");
    }
    let fams = named_families(item);
    if fams.is_empty() {
        return (Verdict::Unsure, "unsure");
    }
    if fams.iter().any(|f| present(f.key, traits)) {
        return (Verdict::Keep, "language-present");
    }
    // Nothing detected: an empty or unrecognised project proves no absence.
    if traits.languages.is_empty() {
        return (Verdict::Unsure, "unsure");
    }
    (Verdict::Disable, fams[0].needs)
}

/// Final verdict: only enabled, unlocked, switchable items can be `Disable`.
pub fn recommend(item: &Item, traits: &ProjectTraits) -> (Verdict, &'static str) {
    let (v, reason) = raw_verdict(item, traits);
    if v == Verdict::Disable {
        if !item.enabled {
            return (Verdict::Keep, "already-off");
        }
        if item.locked || item.toggle == Toggle::None {
            return (Verdict::Keep, "cannot-disable");
        }
    }
    (v, reason)
}

/// One keep / off decision for an item the rules were unsure about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub keep: bool,
    #[serde(default)]
    pub reason: String,
}

/// A project profile: decisions made once (by a model, approved by the user)
/// and stored in the project so every later scan gives the same answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub model: String,
    pub date: String,
    pub decisions: Vec<Decision>,
}

/// `<project>/.claude/contextdiet.local.json` (personal) or `contextdiet.json` (shared).
pub fn profile_path(project_dir: &Path, shared: bool) -> PathBuf {
    let name = if shared {
        "contextdiet.json"
    } else {
        "contextdiet.local.json"
    };
    project_dir.join(".claude").join(name)
}

/// The local profile wins over the shared one. A missing, unreadable or
/// malformed file counts as absent (it falls through to the next one).
pub fn load_profile(project_dir: &Path) -> Option<Profile> {
    [false, true].into_iter().find_map(|shared| {
        let v = crate::jsonfile::read(&profile_path(project_dir, shared))
            .ok()
            .flatten()?;
        serde_json::from_value(v).ok()
    })
}

/// Like [`recommend`], but an `Unsure` item the profile names is decided by it:
/// keep stays `Keep`, anything else becomes `Disable` (still subject to the
/// enabled / locked / switchable gate). Rule-based verdicts are never overridden.
pub fn recommend_profiled(
    item: &Item,
    traits: &ProjectTraits,
    profile: Option<&Profile>,
) -> (Verdict, &'static str) {
    let (v, reason) = recommend(item, traits);
    if v != Verdict::Unsure {
        return (v, reason);
    }
    let Some(d) = profile.and_then(|p| p.decisions.iter().find(|d| d.id == item.id)) else {
        return (v, reason);
    };
    if d.keep {
        return (Verdict::Keep, "profile-keep");
    }
    if !item.enabled {
        return (Verdict::Keep, "already-off");
    }
    if item.locked || item.toggle == Toggle::None {
        return (Verdict::Keep, "cannot-disable");
    }
    (Verdict::Disable, "profile-off")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Origin;

    fn profile(id: &str, keep: bool) -> Profile {
        Profile {
            model: "m".into(),
            date: "2026-12-04".into(),
            decisions: vec![Decision {
                id: id.into(),
                keep,
                reason: String::new(),
            }],
        }
    }

    #[test]
    fn profile_decides_unsure_items_only() {
        let t = traits(&["rust"]);
        let i = item(Kind::Skill, "alpha", "Does something");
        let off = profile("x:alpha", false);
        assert_eq!(recommend_profiled(&i, &t, None).0, Verdict::Unsure);
        assert_eq!(
            recommend_profiled(&i, &t, Some(&off)),
            (Verdict::Disable, "profile-off")
        );
        assert_eq!(
            recommend_profiled(&i, &t, Some(&profile("x:alpha", true))),
            (Verdict::Keep, "profile-keep")
        );
        // Not named: stays Unsure. Rule-decided items are not overridden.
        assert_eq!(
            recommend_profiled(&i, &t, Some(&profile("x:other", false))).0,
            Verdict::Unsure
        );
        let php = item(Kind::Skill, "php-x", "");
        assert_eq!(
            recommend_profiled(&php, &t, Some(&profile("x:php-x", true))).0,
            Verdict::Disable
        );
    }

    #[test]
    fn profile_off_respects_locked_toggle_none_and_disabled() {
        let t = traits(&["rust"]);
        let p = profile("x:alpha", false);
        let mut i = item(Kind::Skill, "alpha", "Does something");
        i.locked = true;
        assert_eq!(recommend_profiled(&i, &t, Some(&p)).0, Verdict::Keep);
        let mut i = item(Kind::Skill, "alpha", "Does something");
        i.toggle = Toggle::None;
        assert_eq!(recommend_profiled(&i, &t, Some(&p)).0, Verdict::Keep);
        let mut i = item(Kind::Skill, "alpha", "Does something");
        i.enabled = false;
        assert_eq!(recommend_profiled(&i, &t, Some(&p)).0, Verdict::Keep);
    }

    fn item(kind: Kind, name: &str, desc: &str) -> Item {
        Item {
            id: format!("x:{name}"),
            kind,
            name: name.into(),
            origin: Origin::User,
            enabled: true,
            fixed_tokens: 10,
            deferred: false,
            toggle: Toggle::SkillOverride,
            locked: false,
            children: Vec::new(),
            description: desc.into(),
        }
    }

    fn traits(langs: &[&str]) -> ProjectTraits {
        ProjectTraits {
            languages: langs.iter().map(|s| s.to_string()).collect(),
            markers: BTreeSet::new(),
        }
    }

    fn v(i: &Item, langs: &[&str]) -> Verdict {
        recommend(i, &traits(langs)).0
    }

    #[test]
    fn absent_language_is_disable_present_is_keep() {
        let php = item(Kind::Skill, "php-style", "Write PHP");
        assert_eq!(v(&php, &["rust"]), Verdict::Disable);
        assert_eq!(v(&php, &["php"]), Verdict::Keep);
        assert_eq!(recommend(&php, &traits(&["rust"])).1, "needs-php");
    }

    #[test]
    fn several_languages_keep_if_any_present() {
        let i = item(Kind::Skill, "multi", "Works with Python and Rust projects");
        assert_eq!(v(&i, &["rust"]), Verdict::Keep);
        assert_eq!(v(&i, &["go"]), Verdict::Disable);
    }

    #[test]
    fn java_is_not_inside_javascript() {
        let js = item(Kind::Skill, "js-helper", "Helps with JavaScript");
        assert_eq!(v(&js, &["java"]), Verdict::Disable);
        assert_eq!(v(&js, &["javascript"]), Verdict::Keep);
        let jv = item(Kind::Skill, "helper", "A Java helper");
        assert_eq!(v(&jv, &["javascript"]), Verdict::Disable);
    }

    #[test]
    fn go_only_as_name_word_or_golang() {
        assert_eq!(
            v(
                &item(Kind::Skill, "x", "let's go ahead and plan"),
                &["rust"]
            ),
            Verdict::Unsure
        );
        assert_eq!(
            v(&item(Kind::Skill, "go-tools", ""), &["rust"]),
            Verdict::Disable
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "golang linting"), &["rust"]),
            Verdict::Disable
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "edit go.mod files"), &["rust"]),
            Verdict::Disable
        );
        assert_eq!(
            v(&item(Kind::Skill, "go-tools", ""), &["go"]),
            Verdict::Keep
        );
        assert_eq!(
            v(&item(Kind::Skill, "mongo", ""), &["rust"]),
            Verdict::Unsure
        );
    }

    #[test]
    fn aliases_and_dotnet() {
        assert_eq!(
            v(&item(Kind::Skill, "x", "uses rustc"), &["php"]),
            Verdict::Disable
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "uses rustc"), &["rust"]),
            Verdict::Keep
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "Laravel apps"), &["php"]),
            Verdict::Keep
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "C# and ASP.NET"), &["rust"]),
            Verdict::Disable
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "C# stuff"), &["dotnet"]),
            Verdict::Keep
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "the .network layer"), &["rust"]),
            Verdict::Unsure
        );
        assert_eq!(
            v(&item(Kind::Skill, "x", "next steps"), &["rust"]),
            Verdict::Unsure
        );
        assert_eq!(
            v(&item(Kind::Skill, "next-app", ""), &["rust"]),
            Verdict::Disable
        );
    }

    #[test]
    fn ambiguous_words_count_in_names_only() {
        for w in [
            "react", "node", "swift", "composer", "cargo", "pip", "flask", "go", "next",
        ] {
            let desc = format!("works with {w} sometimes");
            assert_eq!(
                v(&item(Kind::Skill, "helper", &desc), &["haskell"]),
                Verdict::Unsure,
                "{w} in a description"
            );
            assert_eq!(
                v(&item(Kind::Skill, &format!("{w}-tools"), ""), &["haskell"]),
                Verdict::Disable,
                "{w} in a name"
            );
        }
    }

    #[test]
    fn empty_project_recommends_nothing() {
        let php = item(Kind::Skill, "php-style", "Write PHP");
        assert_eq!(v(&php, &[]), Verdict::Unsure);
    }

    fn plugin(name: &str, skills: &[(&str, &str)]) -> Item {
        let mut p = item(Kind::Plugin, name, "");
        p.origin = Origin::Plugin(format!("{name}@m"));
        p.children = skills
            .iter()
            .map(|(n, _)| format!("skill:{name}@m:{n}"))
            .collect();
        p.description = skills
            .iter()
            .map(|(_, d)| *d)
            .collect::<Vec<_>>()
            .join("\n");
        p
    }

    #[test]
    fn plugin_language_needs_name_or_majority_of_skills() {
        // One passing mention among several skills: not a language plugin.
        let terminal = plugin(
            "terminal",
            &[
                ("shell", "Run commands"),
                ("repl", "Python/Node REPLs and shells"),
                ("ssh", "Remote machines"),
            ],
        );
        assert_eq!(v(&terminal, &["rust"]), Verdict::Unsure);
        // Named in the plugin name.
        let py = plugin("python-tools", &[("a", "x"), ("b", "y")]);
        assert_eq!(v(&py, &["rust"]), Verdict::Disable);
        // Majority of skills.
        let most = plugin(
            "tools",
            &[("a", "PHP linting"), ("b", "PHP tests"), ("c", "Other")],
        );
        assert_eq!(v(&most, &["rust"]), Verdict::Disable);
        assert_eq!(v(&most, &["php"]), Verdict::Keep);
    }

    #[test]
    fn detect_new_markers() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "setup.py",
            "Pipfile",
            "build.gradle.kts",
            "App.sln",
            "deno.json",
            "x.fsproj",
        ] {
            std::fs::write(d.path().join(f), "").unwrap();
        }
        std::fs::create_dir(d.path().join("App.xcodeproj")).unwrap();
        let t = detect(d.path());
        let langs: Vec<&str> = t.languages.iter().map(String::as_str).collect();
        assert_eq!(langs, ["dotnet", "java", "javascript", "python", "swift"]);
        assert!(t.markers.contains("App.xcodeproj"));
    }

    #[test]
    fn typescript_project_has_javascript() {
        let js = item(Kind::Skill, "x", "JavaScript tips");
        assert_eq!(v(&js, &["typescript"]), Verdict::Keep);
    }

    #[test]
    fn memory_always_keep_and_unnamed_unsure() {
        let m = item(Kind::MemoryFile, "CLAUDE.md", "rust php");
        assert_eq!(v(&m, &[]), Verdict::Keep);
        assert_eq!(
            v(&item(Kind::McpServer, "github", ""), &["rust"]),
            Verdict::Unsure
        );
        assert_eq!(
            v(&item(Kind::McpServer, "php-docs", ""), &["rust"]),
            Verdict::Disable
        );
    }

    #[test]
    fn locked_none_toggle_and_disabled_are_never_disable() {
        let t = traits(&["rust"]);
        let mut i = item(Kind::Plugin, "php-x", "");
        i.locked = true;
        assert_eq!(recommend(&i, &t).0, Verdict::Keep);
        assert_eq!(raw_verdict(&i, &t).0, Verdict::Disable);
        let mut i = item(Kind::Skill, "php-x", "");
        i.toggle = Toggle::None;
        assert_eq!(recommend(&i, &t).0, Verdict::Keep);
        let mut i = item(Kind::Skill, "php-x", "");
        i.enabled = false;
        assert_eq!(recommend(&i, &t).0, Verdict::Keep);
    }

    #[test]
    fn detect_root_and_one_level_down() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Cargo.toml"), "").unwrap();
        std::fs::create_dir_all(d.path().join("web")).unwrap();
        std::fs::write(d.path().join("web/package.json"), "").unwrap();
        std::fs::write(d.path().join("web/App.csproj"), "").unwrap();
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        std::fs::write(d.path().join("a/b/go.mod"), "").unwrap();
        std::fs::create_dir_all(d.path().join("node_modules")).unwrap();
        std::fs::write(d.path().join("node_modules/composer.json"), "").unwrap();
        let t = detect(d.path());
        let langs: Vec<&str> = t.languages.iter().map(String::as_str).collect();
        assert_eq!(langs, ["dotnet", "javascript", "rust"]);
        assert!(t.markers.contains("Cargo.toml"));
    }

    #[test]
    fn detect_missing_dir_is_empty() {
        assert_eq!(
            detect(Path::new("/definitely/not/here")),
            ProjectTraits::default()
        );
    }
}
