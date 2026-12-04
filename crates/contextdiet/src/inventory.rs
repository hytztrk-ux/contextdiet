//! Inventory of skills, plugins, MCP servers and memory files, with the
//! fixed per-turn token cost of each and how it can be switched off.

use crate::estimate::estimate_tokens;
use crate::jsonfile;
use crate::paths::ClaudePaths;
use crate::settings::{Settings, Source};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skill,
    Plugin,
    McpServer,
    MemoryFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    User,
    Project,
    /// Plugin id, `<name>@<marketplace>`.
    Plugin(String),
}

/// How an item can be turned off for this project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    PluginSetting,
    SkillOverride,
    McpSetting,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub origin: Origin,
    pub enabled: bool,
    pub fixed_tokens: u64,
    pub deferred: bool,
    pub toggle: Toggle,
    pub locked: bool,
    pub children: Vec<String>,
    /// Free text the rules match against (skill descriptions); may be empty.
    pub description: String,
}

pub fn collect(paths: &ClaudePaths, settings: &Settings) -> Vec<Item> {
    collect_with_managed(paths, settings, Some(&default_managed_dir()))
}

pub fn collect_with_managed(
    paths: &ClaudePaths,
    settings: &Settings,
    managed_dir: Option<&Path>,
) -> Vec<Item> {
    let managed = managed_dir.map(load_managed_plugins).unwrap_or_default();
    let mut items = Vec::new();
    collect_memory(paths, &mut items);
    collect_user_and_project_skills(paths, settings, &mut items);
    collect_plugins(paths, settings, &managed, &mut items);
    collect_mcp(paths, settings, &mut items);
    items
}

fn default_managed_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Program Files\ClaudeCode")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Library/Application Support/ClaudeCode")
    } else {
        PathBuf::from("/etc/claude-code")
    }
}

/// `enabledPlugins` from managed-settings.json then managed-settings.d/*.json
/// (alphabetical, later wins). Unreadable files contribute nothing.
fn load_managed_plugins(dir: &Path) -> BTreeMap<String, bool> {
    let mut files = vec![dir.join("managed-settings.json")];
    if let Ok(rd) = std::fs::read_dir(dir.join("managed-settings.d")) {
        let mut drop_ins: Vec<PathBuf> = rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        drop_ins.sort();
        files.extend(drop_ins);
    }
    let mut out = BTreeMap::new();
    for f in files {
        if let Ok(Some(v)) = jsonfile::read(&f)
            && let Some(map) = v.get("enabledPlugins").and_then(Value::as_object)
        {
            for (k, b) in map {
                if let Some(b) = b.as_bool() {
                    out.insert(k.clone(), b);
                }
            }
        }
    }
    out
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

// ---------------------------------------------------------------- memory

fn collect_memory(paths: &ClaudePaths, items: &mut Vec<Item>) {
    let candidates = [
        (paths.user_dir.join("CLAUDE.md"), Origin::User),
        (paths.project_dir.join("CLAUDE.md"), Origin::Project),
        (
            paths.project_dir.join(".claude").join("CLAUDE.md"),
            Origin::Project,
        ),
        (paths.project_dir.join("CLAUDE.local.md"), Origin::Project),
    ];
    let mut seen = HashSet::new();
    for (path, origin) in candidates {
        if !path.is_file() || !seen.insert(canon(&path)) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        items.push(Item {
            id: format!("memory:{}", path.display()),
            kind: Kind::MemoryFile,
            name,
            origin,
            enabled: true,
            fixed_tokens: estimate_tokens(&text),
            deferred: false,
            toggle: Toggle::None,
            locked: false,
            children: Vec::new(),
            description: String::new(),
        });
    }
}

// ---------------------------------------------------------------- skills

struct SkillInfo {
    name: String,
    description: String,
    /// Tokens of name + description (0 when not model-invocable).
    tokens: u64,
    name_tokens: u64,
    invocable: bool,
}

/// Every `<dir>/<skill>/SKILL.md` with readable UTF-8 and well-formed frontmatter.
fn scan_skills(dir: &Path) -> Vec<SkillInfo> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for d in dirs {
        let Ok(bytes) = std::fs::read(d.join("SKILL.md")) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let Some(fm) = parse_frontmatter(&text) else {
            continue;
        };
        let dir_name = d
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = fm_get(&fm, "name")
            .filter(|n| !n.is_empty())
            .map_or(dir_name, str::to_string);
        let desc = fm_get(&fm, "description").unwrap_or("");
        let invocable = !fm_get(&fm, "disable-model-invocation").is_some_and(is_truthy);
        let full = estimate_tokens(&format!("{name}{desc}"));
        out.push(SkillInfo {
            name_tokens: estimate_tokens(&name),
            tokens: if invocable { full } else { 0 },
            invocable,
            description: desc.to_string(),
            name,
        });
    }
    out
}

fn is_truthy(v: &str) -> bool {
    matches!(v.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1")
}

/// Value of `skillOverrides[name]` from the highest-precedence source.
fn skill_override(settings: &Settings, name: &str) -> Option<String> {
    Source::ALL.iter().rev().find_map(|&s| {
        settings
            .value(s)?
            .get("skillOverrides")?
            .get(name)?
            .as_str()
            .map(str::to_string)
    })
}

fn collect_user_and_project_skills(
    paths: &ClaudePaths,
    settings: &Settings,
    items: &mut Vec<Item>,
) {
    let user_skills = paths.user_dir.join("skills");
    let project_skills = paths.project_dir.join(".claude").join("skills");
    let project_is_user = canon(&project_skills) == canon(&user_skills);
    let mut scopes = vec![(user_skills, Origin::User)];
    if !project_is_user {
        scopes.push((project_skills, Origin::Project));
    }
    for (dir, origin) in scopes {
        for s in scan_skills(&dir) {
            let id = match origin {
                Origin::Project => format!("skill:project:{}", s.name),
                _ => format!("skill:{}", s.name),
            };
            if items.iter().any(|i| i.id == id) {
                continue;
            }
            let (enabled, fixed_tokens) = match skill_override(settings, &s.name).as_deref() {
                Some("off" | "user-invocable-only") => (false, s.tokens),
                Some("name-only") => (true, if s.invocable { s.name_tokens } else { 0 }),
                _ => (true, s.tokens),
            };
            items.push(Item {
                id,
                kind: Kind::Skill,
                name: s.name,
                origin: origin.clone(),
                enabled,
                fixed_tokens,
                deferred: false,
                toggle: Toggle::SkillOverride,
                locked: false,
                children: Vec::new(),
                description: s.description,
            });
        }
    }
}

// --------------------------------------------------------------- plugins

struct PluginRoot {
    id: String,
    name: String,
    root: PathBuf,
    synced: bool,
}

fn manifest_name(root: &Path) -> Option<String> {
    let v = jsonfile::read(&root.join(".claude-plugin").join("plugin.json")).ok()??;
    v.get("name")?
        .as_str()
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

/// Directories under `base` holding `.claude-plugin/plugin.json`, found down to
/// `max_depth` levels; does not descend into a found root.
fn find_manifest_roots(base: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk_roots(base, max_depth, &mut out);
    out
}

fn walk_roots(dir: &Path, depth_left: usize, out: &mut Vec<PathBuf>) {
    if dir.join(".claude-plugin").join("plugin.json").is_file() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth_left == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subs: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    subs.sort();
    for s in subs {
        walk_roots(&s, depth_left - 1, out);
    }
}

/// Plugin roots in `cache/<marketplace>/<plugin>/<version>/`, newest version
/// per id, skipping versions marked `.orphaned_at`.
fn cache_roots(plugins_dir: &Path) -> BTreeMap<String, PathBuf> {
    let cache = plugins_dir.join("cache");
    let mut best: BTreeMap<String, (String, PathBuf)> = BTreeMap::new();
    for root in find_manifest_roots(&cache, 4) {
        if root.join(".orphaned_at").exists() {
            continue;
        }
        let Ok(rel) = root.strip_prefix(&cache) else {
            continue;
        };
        let comps: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if comps.len() < 2 {
            continue;
        }
        let name = manifest_name(&root).unwrap_or_else(|| comps[1].clone());
        let id = format!("{name}@{}", comps[0]);
        let version = comps.get(2).cloned().unwrap_or_default();
        if best.get(&id).is_none_or(|(v, _)| version > *v) {
            best.insert(id, (version, root));
        }
    }
    best.into_iter().map(|(k, (_, p))| (k, p)).collect()
}

fn entry_applies(entry: &Value, project: &Path) -> bool {
    match entry.get("scope").and_then(Value::as_str) {
        Some("project" | "local") => entry
            .get("projectPath")
            .and_then(Value::as_str)
            .is_none_or(|p| Path::new(p) == project),
        _ => true,
    }
}

/// Ids listed in installed_plugins.json with their install path, if any, and
/// whether some entry applies to this project.
/// The schema is unverified, so this accepts `{"plugins":{id:[entry]|entry}}`
/// and a bare `{id: ...}` map, and ignores anything else.
fn installed_entries(plugins_dir: &Path, project: &Path) -> Vec<(String, Option<PathBuf>, bool)> {
    let Ok(Some(v)) = jsonfile::read(&plugins_dir.join("installed_plugins.json")) else {
        return Vec::new();
    };
    let Some(map) = v
        .get("plugins")
        .and_then(Value::as_object)
        .or_else(|| v.as_object())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (id, val) in map {
        if !id.contains('@') {
            continue;
        }
        let entries: Vec<&Value> = match val {
            Value::Array(a) => a.iter().collect(),
            Value::Object(_) => vec![val],
            _ => continue,
        };
        let path = entries
            .iter()
            .rev()
            .filter(|e| entry_applies(e, project))
            .find_map(|e| e.get("installPath").and_then(Value::as_str))
            .map(PathBuf::from);
        let applies = entries.iter().any(|e| entry_applies(e, project));
        out.push((id.clone(), path, applies));
    }
    out
}

fn discover_plugins(paths: &ClaudePaths) -> Vec<PluginRoot> {
    let plugins_dir = paths.user_dir.join("plugins");
    let cache = cache_roots(&plugins_dir);
    let installed = installed_entries(&plugins_dir, &paths.project_dir);
    let mut out = Vec::new();
    let mut push = |id: String, root: PathBuf, synced: bool| {
        let name = id.split('@').next().unwrap_or(&id).to_string();
        out.push(PluginRoot {
            id,
            name,
            root,
            synced,
        });
    };
    if installed.is_empty() {
        for (id, root) in cache {
            push(id, root, false);
        }
    } else {
        for (id, path, applies) in installed {
            if !applies {
                continue;
            }
            let root = path
                .filter(|p| p.is_dir())
                .or_else(|| cache.get(&id).cloned());
            if let Some(root) = root {
                push(id, root, false);
            }
        }
    }
    for root in find_manifest_roots(&plugins_dir.join("synced"), 3) {
        let name = manifest_name(&root)
            .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()));
        if let Some(name) = name {
            push(format!("{name}@synced"), root, true);
        }
    }
    out
}

fn collect_plugins(
    paths: &ClaudePaths,
    settings: &Settings,
    managed: &BTreeMap<String, bool>,
    items: &mut Vec<Item>,
) {
    let mut seen = HashSet::new();
    for p in discover_plugins(paths) {
        if !seen.insert(p.id.clone()) {
            continue;
        }
        let (enabled, locked) = if let Some(&b) = managed.get(&p.id) {
            (b, true)
        } else if let Some((b, _)) = settings.plugin_enabled(&p.id) {
            (b, false)
        } else {
            (p.synced, false)
        };
        let mut children = Vec::new();
        let mut total = 0;
        let mut skill_items = Vec::new();
        let mut descriptions: Vec<String> = Vec::new();
        for s in scan_skills(&p.root.join("skills")) {
            let id = format!("skill:{}:{}", p.id, s.name);
            if children.contains(&id) {
                continue;
            }
            total += s.tokens;
            descriptions.push(s.description.replace('\n', " "));
            children.push(id.clone());
            skill_items.push(Item {
                id,
                kind: Kind::Skill,
                name: s.name,
                origin: Origin::Plugin(p.id.clone()),
                enabled,
                fixed_tokens: s.tokens,
                deferred: false,
                toggle: Toggle::None,
                locked: false,
                children: Vec::new(),
                description: s.description,
            });
        }
        items.push(Item {
            id: format!("plugin:{}", p.id),
            kind: Kind::Plugin,
            name: p.name.clone(),
            origin: Origin::Plugin(p.id.clone()),
            enabled,
            fixed_tokens: total,
            deferred: false,
            toggle: Toggle::PluginSetting,
            locked,
            children,
            // One line per child skill, in child order; the rules count per skill.
            description: descriptions.join("\n"),
        });
        items.extend(skill_items);
        for server in mcp_server_names(&p.root.join(".mcp.json")) {
            items.push(mcp_item(
                format!("mcp:plugin:{}:{server}", p.name),
                server,
                Origin::Plugin(p.id.clone()),
                enabled,
                Toggle::None,
            ));
        }
    }
}

// ------------------------------------------------------------------- mcp

fn mcp_item(id: String, name: String, origin: Origin, enabled: bool, toggle: Toggle) -> Item {
    Item {
        id,
        kind: Kind::McpServer,
        name,
        origin,
        enabled,
        // Tool schema size is unknown without running the server.
        fixed_tokens: 0,
        deferred: false,
        toggle,
        locked: false,
        children: Vec::new(),
        description: String::new(),
    }
}

/// Keys of `mcpServers` in a JSON file (empty when absent or malformed).
fn mcp_server_names(path: &Path) -> Vec<String> {
    match jsonfile::read(path) {
        Ok(Some(v)) => object_keys(v.get("mcpServers")),
        _ => Vec::new(),
    }
}

fn object_keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// `disabledMcpjsonServers` merged across all sources (lists merge).
fn rejected_project_servers(settings: &Settings) -> HashSet<String> {
    Source::ALL
        .iter()
        .filter_map(|&s| settings.value(s)?.get("disabledMcpjsonServers")?.as_array())
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn collect_mcp(paths: &ClaudePaths, settings: &Settings, items: &mut Vec<Item>) {
    // Precedence: local scope > project (.mcp.json) > user scope.
    let claude_json = jsonfile::read(&paths.claude_json()).ok().flatten();
    let mut found: Vec<(String, Origin, Toggle, bool)> = Vec::new();
    let project_key = paths.project_dir.to_string_lossy();
    if let Some(v) = &claude_json {
        let local = v
            .get("projects")
            .and_then(|p| p.get(project_key.as_ref()))
            .and_then(|p| p.get("mcpServers"));
        for n in object_keys(local) {
            found.push((n, Origin::Project, Toggle::None, true));
        }
    }
    let rejected = rejected_project_servers(settings);
    for n in mcp_server_names(&paths.project_dir.join(".mcp.json")) {
        let enabled = !rejected.contains(&n);
        found.push((n, Origin::Project, Toggle::McpSetting, enabled));
    }
    if let Some(v) = &claude_json {
        for n in object_keys(v.get("mcpServers")) {
            found.push((n, Origin::User, Toggle::None, true));
        }
    }
    let mut seen = HashSet::new();
    for (name, origin, toggle, enabled) in found {
        if seen.insert(name.clone()) {
            items.push(mcp_item(
                format!("mcp:{name}"),
                name,
                origin,
                enabled,
                toggle,
            ));
        }
    }
}

// ----------------------------------------------------------- frontmatter

fn fm_get<'a>(fm: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fm.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_indented(line: &str) -> bool {
    line.starts_with(' ') || line.starts_with('\t')
}

/// Index of the closing quote in `s` (which starts with the opening quote).
fn closing_quote(s: &str, q: char) -> Option<usize> {
    let mut chars = s.char_indices().skip(1).peekable();
    while let Some((i, c)) = chars.next() {
        if q == '"' && c == '\\' {
            chars.next();
        } else if c == q {
            if q == '\'' && chars.peek().is_some_and(|&(_, n)| n == '\'') {
                chars.next();
            } else {
                return Some(i);
            }
        }
    }
    None
}

fn unquote(inner: &str, q: char) -> String {
    if q == '\'' {
        return inner.replace("''", "'");
    }
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn strip_comment(s: &str) -> &str {
    match s.find(" #") {
        Some(i) => &s[..i],
        None => s,
    }
}

/// Minimal YAML-subset frontmatter reader: top-level `key: value` pairs with
/// plain (multi-line), quoted (multi-line) and block (`|`, `>`) scalars.
/// `None` when the block is missing, unclosed or malformed.
fn parse_frontmatter(text: &str) -> Option<Vec<(String, String)>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    if lines.first()?.trim_end() != "---" {
        return None;
    }
    let end = lines[1..]
        .iter()
        .position(|l| matches!(l.trim_end(), "---" | "..."))?
        + 1;
    let block = &lines[1..end];
    let mut out = Vec::new();
    let mut i = 0;
    while i < block.len() {
        let line = block[i];
        i += 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if is_indented(line) {
            continue;
        }
        let (key, rest) = line.split_once(':')?;
        let key = key.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return None;
        }
        let rest = rest.trim();
        let value = if rest.starts_with(['|', '>']) {
            let literal = rest.starts_with('|');
            let mut body = Vec::new();
            while i < block.len() && (block[i].trim().is_empty() || is_indented(block[i])) {
                body.push(block[i]);
                i += 1;
            }
            let base = body
                .iter()
                .filter(|l| !l.trim().is_empty())
                .map(|l| indent_of(l))
                .min()
                .unwrap_or(0);
            let parts: Vec<&str> = body
                .iter()
                .map(|l| l.get(base.min(l.len())..).unwrap_or("").trim_end())
                .collect();
            if literal {
                parts.join("\n").trim_end().to_string()
            } else {
                parts
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        } else if let Some(q) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let mut acc = rest.to_string();
            let close = loop {
                if let Some(c) = closing_quote(&acc, q) {
                    break c;
                }
                if i >= block.len() {
                    return None;
                }
                acc.push(' ');
                acc.push_str(block[i].trim());
                i += 1;
            };
            unquote(&acc[1..close], q)
        } else {
            let mut acc = strip_comment(rest).trim().to_string();
            while i < block.len() && (block[i].trim().is_empty() || is_indented(block[i])) {
                let piece = strip_comment(block[i].trim()).trim();
                if !piece.is_empty() {
                    if !acc.is_empty() {
                        acc.push(' ');
                    }
                    acc.push_str(piece);
                }
                i += 1;
            }
            acc
        };
        out.push((key.to_string(), value));
    }
    Some(out)
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(test)]
mod tests {
    use super::common::{Fx, skill_md};
    use super::*;

    fn run(fx: &Fx) -> Vec<Item> {
        let paths = ClaudePaths {
            user_dir: fx.user_dir.clone(),
            project_dir: fx.project_dir.clone(),
        };
        let settings = Settings::load(&paths);
        collect_with_managed(&paths, &settings, Some(&fx.managed_dir))
    }

    fn get<'a>(items: &'a [Item], id: &str) -> &'a Item {
        items.iter().find(|i| i.id == id).unwrap_or_else(|| {
            panic!(
                "no item {id}; have {:?}",
                items.iter().map(|i| &i.id).collect::<Vec<_>>()
            )
        })
    }

    fn has(items: &[Item], id: &str) -> bool {
        items.iter().any(|i| i.id == id)
    }

    fn plugin_fixture(fx: &Fx, id: &str, root_rel: &str, skills: &[(&str, &str)]) -> PathBuf {
        let (name, _) = id.split_once('@').unwrap();
        fx.write_user(
            &format!("{root_rel}/.claude-plugin/plugin.json"),
            format!(r#"{{"name":"{name}"}}"#),
        );
        for (n, d) in skills {
            fx.write_user(&format!("{root_rel}/skills/{n}/SKILL.md"), skill_md(n, d));
        }
        fx.user_dir.join(root_rel)
    }

    #[test]
    fn user_skill_discovered_with_tokens() {
        let fx = Fx::new();
        fx.write_user("skills/alpha/SKILL.md", skill_md("alpha", "does things"));
        let items = run(&fx);
        let s = get(&items, "skill:alpha");
        assert_eq!(s.kind, Kind::Skill);
        assert_eq!(s.origin, Origin::User);
        assert_eq!(s.fixed_tokens, estimate_tokens("alphadoes things"));
        assert_eq!(s.fixed_tokens, 5);
        assert_eq!(s.toggle, Toggle::SkillOverride);
        assert!(s.enabled && !s.locked && !s.deferred);
    }

    #[test]
    fn project_skill_in_spaced_non_ascii_path_with_override() {
        let fx = Fx::new();
        fx.write_project(
            ".claude/skills/dir-x/SKILL.md",
            skill_md("pro", "uzun açıklama"),
        );
        fx.write_project(
            ".claude/settings.local.json",
            r#"{"skillOverrides":{"pro":"name-only"}}"#,
        );
        let items = run(&fx);
        let s = get(&items, "skill:project:pro");
        assert_eq!(s.origin, Origin::Project);
        assert_eq!(s.fixed_tokens, estimate_tokens("pro"));
        assert!(s.enabled);
        fx.write_project(
            ".claude/settings.local.json",
            r#"{"skillOverrides":{"pro":"off"}}"#,
        );
        let items = run(&fx);
        let s = get(&items, "skill:project:pro");
        assert!(!s.enabled);
        assert_eq!(s.fixed_tokens, estimate_tokens("prouzun açıklama"));
    }

    #[test]
    fn skill_name_falls_back_to_dir_name() {
        let fx = Fx::new();
        fx.write_user("skills/dirname/SKILL.md", "---\ndescription: d\n---\nx");
        assert!(has(&run(&fx), "skill:dirname"));
    }

    #[test]
    fn plugin_sums_skills_and_lists_children() {
        let fx = Fx::new();
        let root = plugin_fixture(
            &fx,
            "pl@mk",
            "plugins/cache/mk/pl/1.0.0",
            &[("one", "first"), ("two", "second one")],
        );
        fx.write_user(
            "plugins/installed_plugins.json",
            serde_json::json!({"version":2,"plugins":{"pl@mk":[{"scope":"user","installPath":root,"version":"1.0.0"}]}})
                .to_string(),
        );
        fx.write_user("settings.json", r#"{"enabledPlugins":{"pl@mk":true}}"#);
        let items = run(&fx);
        let p = get(&items, "plugin:pl@mk");
        assert_eq!(p.kind, Kind::Plugin);
        assert_eq!(p.toggle, Toggle::PluginSetting);
        assert!(p.enabled && !p.locked);
        assert_eq!(
            p.children,
            vec!["skill:pl@mk:one".to_string(), "skill:pl@mk:two".to_string()]
        );
        let a = get(&items, "skill:pl@mk:one");
        let b = get(&items, "skill:pl@mk:two");
        assert_eq!(a.origin, Origin::Plugin("pl@mk".into()));
        assert_eq!(a.toggle, Toggle::None);
        assert_eq!(a.fixed_tokens, estimate_tokens("onefirst"));
        assert_eq!(p.fixed_tokens, a.fixed_tokens + b.fixed_tokens);
        assert!(a.fixed_tokens > 0 && b.fixed_tokens > 0);
    }

    #[test]
    fn plugin_disabled_in_local_settings() {
        let fx = Fx::new();
        let root = plugin_fixture(
            &fx,
            "pl@mk",
            "plugins/cache/mk/pl/1.0.0",
            &[("one", "first")],
        );
        fx.write_user(
            "plugins/installed_plugins.json",
            serde_json::json!({"plugins":{"pl@mk":[{"scope":"user","installPath":root}]}})
                .to_string(),
        );
        fx.write_user("settings.json", r#"{"enabledPlugins":{"pl@mk":true}}"#);
        fx.write_project(
            ".claude/settings.local.json",
            r#"{"enabledPlugins":{"pl@mk":false}}"#,
        );
        let items = run(&fx);
        assert!(!get(&items, "plugin:pl@mk").enabled);
        assert!(!get(&items, "skill:pl@mk:one").enabled);
        assert!(!get(&items, "plugin:pl@mk").locked);
    }

    #[test]
    fn non_model_invocable_skill_counts_zero() {
        let fx = Fx::new();
        fx.write_user(
            "skills/hidden/SKILL.md",
            "---\nname: hidden\ndescription: long text here\ndisable-model-invocation: true\n---\n",
        );
        fx.write_user(
            "skills/hidden2/SKILL.md",
            "---\nname: hidden2\ndescription: x\ndisable-model-invocation: yes\n---\n",
        );
        let items = run(&fx);
        assert_eq!(get(&items, "skill:hidden").fixed_tokens, 0);
        assert_eq!(get(&items, "skill:hidden2").fixed_tokens, 0);
    }

    #[test]
    fn missing_dirs_give_empty_inventory() {
        let fx = Fx::new();
        std::fs::remove_dir_all(&fx.project_dir).unwrap();
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn broken_skills_are_skipped_not_fatal() {
        let fx = Fx::new();
        fx.write_user("skills/good/SKILL.md", skill_md("good", "ok"));
        fx.write_user(
            "skills/unclosed/SKILL.md",
            "---\nname: unclosed\ndescription: x\n",
        );
        fx.write_user("skills/nofm/SKILL.md", "no frontmatter at all");
        fx.write_user("skills/junk/SKILL.md", "---\nthis is not a key\n---\n");
        fx.write_user("skills/binary/SKILL.md", [0xff, 0xfe, 0x00, 0x9f]);
        fx.write_user("skills/emptydir/placeholder.txt", "x");
        let items = run(&fx);
        assert!(has(&items, "skill:good"));
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn frontmatter_forms() {
        let t = "\u{feff}---\r\nname: \"quoted: name\"\r\ndescription: >-\r\n  folded line one\r\n  line two\r\nwhen_to_use: 'it''s'\r\nplain: a\r\n  b # comment\r\nlit: |\n  x\n  y\nflag: true\n---\r\nbody";
        let fm = parse_frontmatter(t).expect("parses");
        let g = |k: &str| fm.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
        assert_eq!(g("name"), Some("quoted: name"));
        assert_eq!(g("description"), Some("folded line one line two"));
        assert_eq!(g("when_to_use"), Some("it's"));
        assert_eq!(g("plain"), Some("a b"));
        assert_eq!(g("lit"), Some("x\ny"));
        assert_eq!(g("flag"), Some("true"));
        assert!(parse_frontmatter("---\nname: \"open\n---\n").is_none());
    }

    #[test]
    fn synced_plugin_enabled_unless_settings_say_false() {
        let fx = Fx::new();
        plugin_fixture(&fx, "sy@synced", "plugins/synced/sy", &[("s", "d")]);
        let items = run(&fx);
        let p = get(&items, "plugin:sy@synced");
        assert!(p.enabled);
        assert_eq!(p.children, vec!["skill:sy@synced:s".to_string()]);
        fx.write_user("settings.json", r#"{"enabledPlugins":{"sy@synced":false}}"#);
        assert!(!get(&run(&fx), "plugin:sy@synced").enabled);
    }

    #[test]
    fn cache_scan_without_installed_json_skips_orphans_and_old_versions() {
        let fx = Fx::new();
        plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/1.0.0", &[("old", "d")]);
        plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/2.0.0", &[("new", "d")]);
        plugin_fixture(&fx, "dead@mk", "plugins/cache/mk/dead/1.0.0", &[("x", "d")]);
        fx.write_user("plugins/cache/mk/dead/1.0.0/.orphaned_at", "1");
        fx.write_user("plugins/installed_plugins.json", "{ garbage");
        fx.write_user("settings.json", r#"{"enabledPlugins":{"pl@mk":true}}"#);
        let items = run(&fx);
        assert!(has(&items, "skill:pl@mk:new"));
        assert!(!has(&items, "skill:pl@mk:old"));
        assert!(!has(&items, "plugin:dead@mk"));
        assert!(get(&items, "plugin:pl@mk").enabled);
    }

    #[test]
    fn unmentioned_marketplace_plugin_is_not_enabled() {
        let fx = Fx::new();
        plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/1.0.0", &[("a", "d")]);
        assert!(!get(&run(&fx), "plugin:pl@mk").enabled);
    }

    #[test]
    fn project_scoped_install_for_other_project_is_ignored() {
        let fx = Fx::new();
        let root = plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/1.0.0", &[("a", "d")]);
        fx.write_user(
            "plugins/installed_plugins.json",
            serde_json::json!({"plugins":{"pl@mk":[{"scope":"project","projectPath":"/elsewhere","installPath":root}]}})
                .to_string(),
        );
        assert!(!has(&run(&fx), "plugin:pl@mk"));
    }

    #[test]
    fn managed_settings_lock_plugin() {
        let fx = Fx::new();
        plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/1.0.0", &[("a", "d")]);
        fx.write_user("settings.json", r#"{"enabledPlugins":{"pl@mk":false}}"#);
        fx.write_managed(
            "managed-settings.json",
            r#"{"enabledPlugins":{"pl@mk":true}}"#,
        );
        let items = run(&fx);
        let p = get(&items, "plugin:pl@mk");
        assert!(p.locked && p.enabled);
        // Unreadable managed file: not locked.
        fx.write_managed("managed-settings.json", "{ nope");
        let items = run(&fx);
        let p = get(&items, "plugin:pl@mk");
        assert!(!p.locked && !p.enabled);
    }

    #[test]
    fn mcp_servers_from_all_places() {
        let fx = Fx::new();
        fx.write_project(
            ".mcp.json",
            r#"{"mcpServers":{"db":{"command":"x"},"web":{"command":"y"}}}"#,
        );
        fx.write_project(
            ".claude/settings.local.json",
            r#"{"disabledMcpjsonServers":["web"]}"#,
        );
        let key = fx.project_dir.to_string_lossy().into_owned();
        fx.write_root(
            ".claude.json",
            serde_json::json!({
                "mcpServers": {"glob": {"command": "g"}},
                "projects": {key: {"mcpServers": {"loc": {"command": "l"}}}}
            })
            .to_string(),
        );
        let root = plugin_fixture(&fx, "pl@mk", "plugins/cache/mk/pl/1.0.0", &[]);
        std::fs::write(
            root.join(".mcp.json"),
            r#"{"mcpServers":{"pdb":{"command":"p"}}}"#,
        )
        .unwrap();
        fx.write_user("settings.json", r#"{"enabledPlugins":{"pl@mk":true}}"#);
        let items = run(&fx);
        let db = get(&items, "mcp:db");
        assert_eq!(
            (db.toggle, db.enabled, db.origin.clone()),
            (Toggle::McpSetting, true, Origin::Project)
        );
        assert!(!get(&items, "mcp:web").enabled);
        assert_eq!(get(&items, "mcp:web").toggle, Toggle::McpSetting);
        assert_eq!(get(&items, "mcp:glob").toggle, Toggle::None);
        assert_eq!(get(&items, "mcp:glob").origin, Origin::User);
        assert_eq!(get(&items, "mcp:loc").toggle, Toggle::None);
        let pm = get(&items, "mcp:plugin:pl:pdb");
        assert_eq!((pm.toggle, pm.enabled), (Toggle::None, true));
        assert_eq!(pm.origin, Origin::Plugin("pl@mk".into()));
        assert_eq!(db.fixed_tokens, 0);
    }

    #[test]
    fn malformed_claude_json_and_mcp_json_are_ignored() {
        let fx = Fx::new();
        fx.write_root(".claude.json", "{ nope");
        fx.write_project(".mcp.json", "[1,2");
        assert!(run(&fx).is_empty());
        fx.write_root(".claude.json", r#"{"mcpServers":[1],"projects":{"x":5}}"#);
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn memory_files_cost_full_text() {
        let fx = Fx::new();
        let body = "# Notlar\nçok önemli talimatlar\n";
        fx.write_project("CLAUDE.md", body);
        fx.write_user("CLAUDE.md", "user memory");
        fx.write_project("CLAUDE.local.md", [0xff, 0xff]);
        let items = run(&fx);
        let mem: Vec<_> = items
            .iter()
            .filter(|i| i.kind == Kind::MemoryFile)
            .collect();
        assert_eq!(mem.len(), 2);
        let p = mem.iter().find(|i| i.origin == Origin::Project).unwrap();
        assert_eq!(p.fixed_tokens, estimate_tokens(body));
        assert_eq!(p.toggle, Toggle::None);
        let u = mem.iter().find(|i| i.origin == Origin::User).unwrap();
        assert_eq!(u.fixed_tokens, estimate_tokens("user memory"));
    }

    #[test]
    fn project_dir_equal_to_home_does_not_duplicate_user_items() {
        let fx = Fx::new();
        fx.write_user("skills/a/SKILL.md", skill_md("a", "d"));
        fx.write_user("CLAUDE.md", "mem");
        let paths = ClaudePaths {
            user_dir: fx.user_dir.clone(),
            project_dir: fx.root().to_path_buf(),
        };
        let settings = Settings::load(&paths);
        let items = collect_with_managed(&paths, &settings, None);
        assert_eq!(items.iter().filter(|i| i.kind == Kind::Skill).count(), 1);
        assert_eq!(
            items.iter().filter(|i| i.kind == Kind::MemoryFile).count(),
            1
        );
    }
}
