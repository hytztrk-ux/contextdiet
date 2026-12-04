//! `apply` and `undo`: switch off recommended items in the project's
//! `.claude/settings.local.json`, with a backup and a way back.
//!
//! This is the only module that writes to Claude Code settings. Rules:
//! a malformed target is never touched, the original bytes are backed up
//! before any write, writes are atomic, and unrelated keys keep their order.

use crate::inventory::{Origin, Toggle};
use crate::jsonfile::{self, JsonError};
use crate::paths::ClaudePaths;
use crate::report::{self, Lang, Report};
use crate::rules;
use crate::settings::{Settings, Source};
use serde_json::{Map, Value, json};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Key whose value is a list of names; its changes add one element.
const ARRAY_KEY: &str = "disabledMcpjsonServers";

/// One edit to `settings.local.json`. For an object entry, `setting_path` is
/// the key path and `new_value` the value to set. For the single-key array
/// `disabledMcpjsonServers`, `new_value` is the one element to add (no
/// duplicates).
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub item_id: String,
    pub setting_path: Vec<String>,
    pub new_value: Value,
}

impl Change {
    fn adds_array_element(&self) -> bool {
        self.setting_path.len() == 1 && self.setting_path[0] == ARRAY_KEY
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The backup of the previous file; `None` when it did not exist.
    pub backup: Option<PathBuf>,
    pub before: u64,
    pub after: u64,
    /// An earlier, never-undone `last-apply.json` was replaced by this apply.
    pub replaced_previous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoResult {
    NothingToUndo,
    /// The file was restored byte for byte from `backup`. `saved_current` is
    /// a copy of the file as it was found, when it had changed since apply.
    Restored {
        backup: PathBuf,
        saved_current: Option<PathBuf>,
    },
    /// The file did not exist before apply: added keys were removed.
    /// `saved_current` is the backup taken of the file before it was touched
    /// (`None` when nothing needed removing or the file is gone).
    Removed {
        file_deleted: bool,
        saved_current: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// A file ContextDiet must not overwrite does not parse (or is not an object).
    Malformed {
        path: PathBuf,
        message: String,
    },
    /// A key we need to edit holds a value of an unexpected type.
    Shape {
        path: PathBuf,
        key: String,
    },
    Io {
        path: PathBuf,
        message: String,
    },
    BackupMissing {
        path: PathBuf,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplyError::Malformed { path, message } => write!(
                f,
                "{} is not valid settings JSON ({message}); nothing was changed. Fix or remove the file and try again.",
                path.display()
            ),
            ApplyError::Shape { path, key } => write!(
                f,
                "{}: \"{key}\" has an unexpected type; nothing was changed.",
                path.display()
            ),
            ApplyError::Io { path, message } => write!(f, "{}: {message}", path.display()),
            ApplyError::BackupMissing { path } => write!(
                f,
                "the backup {} is missing, so the previous settings cannot be restored",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ApplyError {}

fn io_err(path: &Path, e: impl fmt::Display) -> ApplyError {
    ApplyError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}

pub fn target_path(paths: &ClaudePaths) -> PathBuf {
    Source::Local.file_path(paths)
}

pub fn backups_dir(paths: &ClaudePaths) -> PathBuf {
    paths
        .project_dir
        .join(".claude")
        .join("contextdiet-backups")
}

fn last_apply_path(paths: &ClaudePaths) -> PathBuf {
    backups_dir(paths).join("last-apply.json")
}

/// Settings, inventory and report as they are on disk right now.
pub fn current_report(paths: &ClaudePaths) -> Report {
    let settings = Settings::load(paths);
    let items = crate::inventory::collect(paths, &settings);
    let traits = rules::detect(&paths.project_dir);
    let problems = settings
        .problems()
        .iter()
        .map(ToString::to_string)
        .collect();
    let profile = rules::load_profile(&paths.project_dir);
    report::build(&items, &traits, problems, profile.as_ref())
}

/// Parse the target file. `Ok(None)` when it does not exist; an unreadable,
/// unparseable or non-object file is an error and must not be written.
pub fn read_target(paths: &ClaudePaths) -> Result<Option<Value>, ApplyError> {
    let path = target_path(paths);
    match jsonfile::read(&path) {
        Ok(Some(v)) if !v.is_object() => Err(ApplyError::Malformed {
            path,
            message: "top level is not a JSON object".into(),
        }),
        Ok(v) => Ok(v),
        Err(JsonError::Malformed { message, .. }) => Err(ApplyError::Malformed { path, message }),
        Err(JsonError::Unreadable { message, .. }) => Err(ApplyError::Io { path, message }),
    }
}

fn change_for(rec: &report::Rec) -> Option<Change> {
    let item = &rec.item;
    if item.locked || !item.enabled {
        return None;
    }
    let (path, value) = match item.toggle {
        Toggle::PluginSetting => {
            let Origin::Plugin(id) = &item.origin else {
                return None;
            };
            (vec!["enabledPlugins".to_string(), id.clone()], json!(false))
        }
        Toggle::SkillOverride => (
            vec!["skillOverrides".to_string(), item.name.clone()],
            json!("off"),
        ),
        Toggle::McpSetting => (vec![ARRAY_KEY.to_string()], json!(item.name)),
        Toggle::None => return None,
    };
    Some(Change {
        item_id: item.id.clone(),
        setting_path: path,
        new_value: value,
    })
}

/// Ids that `plan` can act on, in report order.
pub fn plannable_ids(report: &Report) -> Vec<String> {
    report
        .recommendations
        .iter()
        .filter_map(change_for)
        .map(|c| c.item_id)
        .collect()
}

/// The changes for the recommended items, optionally only for `only` ids.
/// Items that cannot be toggled or are locked are never planned.
pub fn plan(report: &Report, only: Option<&[String]>) -> Vec<Change> {
    report
        .recommendations
        .iter()
        .filter_map(change_for)
        .filter(|c| only.is_none_or(|ids| ids.contains(&c.item_id)))
        .collect()
}

/// Apply one change to `root`. `Ok(true)` when something changed.
fn apply_change(
    root: &mut Map<String, Value>,
    c: &Change,
    file: &Path,
) -> Result<bool, ApplyError> {
    let shape = |key: &str| ApplyError::Shape {
        path: file.to_path_buf(),
        key: key.to_string(),
    };
    if c.adds_array_element() {
        let slot = root
            .entry(ARRAY_KEY)
            .or_insert_with(|| Value::Array(Vec::new()));
        let arr = slot.as_array_mut().ok_or_else(|| shape(ARRAY_KEY))?;
        if arr.contains(&c.new_value) {
            return Ok(false);
        }
        arr.push(c.new_value.clone());
        return Ok(true);
    }
    let (last, parents) = c.setting_path.split_last().expect("non-empty path");
    let mut cur = root;
    for key in parents {
        cur = cur
            .entry(key.as_str())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| shape(key))?;
    }
    if cur.get(last) == Some(&c.new_value) {
        return Ok(false);
    }
    cur.insert(last.clone(), c.new_value.clone());
    Ok(true)
}

/// FNV-1a, enough to notice that the file changed since apply.
fn fnv(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// `YYYY-MM-DDTHH:MM:SSZ` for the current UTC time.
fn utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Dry-run of the edit: the new file content and the changes that really
/// change something. Fails (writing nothing) on a malformed target or a
/// wrong-typed key.
fn build(paths: &ClaudePaths, changes: &[Change]) -> Result<(Value, Vec<Change>), ApplyError> {
    let file = target_path(paths);
    let mut root = read_target(paths)?.unwrap_or_else(|| json!({}));
    let mut effective = Vec::new();
    let map = root.as_object_mut().expect("checked to be an object");
    for c in changes {
        if apply_change(map, c, &file)? {
            effective.push(c.clone());
        }
    }
    Ok((root, effective))
}

/// Check that `execute` would accept `changes`, without writing anything.
pub fn validate(paths: &ClaudePaths, changes: &[Change]) -> Result<(), ApplyError> {
    build(paths, changes).map(|_| ())
}

/// Write `changes` into the project's `settings.local.json`.
/// Order: validate, back up, atomic write, re-measure, record `last-apply.json`.
pub fn execute(paths: &ClaudePaths, changes: &[Change]) -> Result<Applied, ApplyError> {
    let file = target_path(paths);
    let (root, effective) = build(paths, changes)?;
    let before = current_report(paths).total_fixed;
    if effective.is_empty() {
        return Ok(Applied {
            backup: None,
            before,
            after: before,
            replaced_previous: false,
        });
    }

    let bdir = backups_dir(paths);
    let backup = jsonfile::backup(&file, &bdir).map_err(|e| io_err(&bdir, e))?;
    jsonfile::write_atomic(&file, &root).map_err(|e| io_err(&file, e))?;
    let written = std::fs::read(&file).map_err(|e| io_err(&file, e))?;
    let after = current_report(paths).total_fixed;

    let record_path = last_apply_path(paths);
    let replaced_previous = record_path.exists();
    let record = json!({
        "timestamp": utc_timestamp(),
        "changes": effective.iter().map(|c| json!({
            "item_id": c.item_id,
            "setting_path": c.setting_path,
            "new_value": c.new_value,
        })).collect::<Vec<_>>(),
        "backup": backup.as_ref().and_then(|b| b.file_name()).map(|n| n.to_string_lossy()),
        "before": before,
        "after": after,
        "written_hash": fnv(&written),
    });
    if let Err(e) = jsonfile::write_atomic(&record_path, &record) {
        // Without the record undo would not work: put the old state back.
        let rolled_back = match &backup {
            Some(b) => {
                std::fs::read(b).and_then(|bytes| jsonfile::write_bytes_atomic(&file, &bytes))
            }
            None => std::fs::remove_file(&file),
        };
        return Err(match rolled_back {
            Ok(()) => io_err(&record_path, e),
            Err(re) => ApplyError::Io {
                path: file.clone(),
                message: format!(
                    "the settings file was changed, the undo record could not be written ({e}) and the automatic rollback failed ({re}); {}",
                    match &backup {
                        Some(b) => format!("restore it by copying {} back over it", b.display()),
                        None => "it did not exist before, so delete it to go back".to_string(),
                    }
                ),
            },
        });
    }
    Ok(Applied {
        backup,
        before,
        after,
        replaced_previous,
    })
}

fn bad_record(path: &Path, message: &str) -> ApplyError {
    ApplyError::Malformed {
        path: path.to_path_buf(),
        message: message.to_string(),
    }
}

/// Remove what `change` added from `root`, pruning containers left empty.
fn remove_change(root: &mut Map<String, Value>, path: &[String], value: &Value, array: bool) {
    fn go(map: &mut Map<String, Value>, path: &[String], value: &Value, array: bool) {
        let Some((first, rest)) = path.split_first() else {
            return;
        };
        if rest.is_empty() {
            if array {
                if let Some(Value::Array(a)) = map.get_mut(first) {
                    a.retain(|v| v != value);
                    if a.is_empty() {
                        map.remove(first);
                    }
                }
            } else if map.get(first) == Some(value) {
                map.remove(first);
            }
            return;
        }
        if let Some(Value::Object(inner)) = map.get_mut(first) {
            go(inner, rest, value, array);
            if inner.is_empty() {
                map.remove(first);
            }
        }
    }
    go(root, path, value, array);
}

/// Revert the last apply recorded in `last-apply.json`.
pub fn undo(paths: &ClaudePaths) -> Result<UndoResult, ApplyError> {
    let record_path = last_apply_path(paths);
    let record = match jsonfile::read(&record_path) {
        Ok(None) => return Ok(UndoResult::NothingToUndo),
        Ok(Some(v)) => v,
        Err(JsonError::Malformed { message, .. }) => {
            return Err(ApplyError::Malformed {
                path: record_path,
                message,
            });
        }
        Err(JsonError::Unreadable { message, .. }) => {
            return Err(ApplyError::Io {
                path: record_path,
                message,
            });
        }
    };
    let file = target_path(paths);
    let result = match record.get("backup") {
        Some(Value::String(name)) => {
            // Only a plain file name inside the backups dir is trusted.
            if Path::new(name).file_name().map(|n| n.to_string_lossy()) != Some(name.into()) {
                return Err(bad_record(
                    &record_path,
                    "backup name is not a plain file name",
                ));
            }
            let backup = backups_dir(paths).join(name);
            let bytes = match std::fs::read(&backup) {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(ApplyError::BackupMissing { path: backup });
                }
                Err(e) => return Err(io_err(&backup, e)),
            };
            // Keep edits made after apply: save the current file if it differs.
            let saved_current = match std::fs::read(&file) {
                Ok(cur) if Some(fnv(&cur)).as_deref() != record["written_hash"].as_str() => {
                    jsonfile::backup(&file, &backups_dir(paths)).map_err(|e| io_err(&file, e))?
                }
                Ok(_) => None,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(io_err(&file, e)),
            };
            jsonfile::write_bytes_atomic(&file, &bytes).map_err(|e| io_err(&file, e))?;
            UndoResult::Restored {
                backup,
                saved_current,
            }
        }
        Some(Value::Null) => {
            let mut root = read_target(paths)?;
            let mut file_deleted = false;
            let mut saved_current = None;
            if let Some(Value::Object(map)) = root.as_mut() {
                let original = map.clone();
                for c in record["changes"].as_array().into_iter().flatten() {
                    let path: Vec<String> = c["setting_path"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| s.as_str().map(str::to_string))
                        .collect();
                    let array = path.len() == 1 && path[0] == ARRAY_KEY;
                    remove_change(map, &path, &c["new_value"], array);
                }
                // Only touch the file when something is really removed, and
                // keep its current content as a backup first.
                if *map != original {
                    saved_current = jsonfile::backup(&file, &backups_dir(paths))
                        .map_err(|e| io_err(&file, e))?;
                    if map.is_empty() {
                        std::fs::remove_file(&file).map_err(|e| io_err(&file, e))?;
                        file_deleted = true;
                    } else {
                        jsonfile::write_atomic(&file, &Value::Object(std::mem::take(map)))
                            .map_err(|e| io_err(&file, e))?;
                    }
                }
            }
            UndoResult::Removed {
                file_deleted,
                saved_current,
            }
        }
        _ => return Err(bad_record(&record_path, "missing \"backup\" field")),
    };
    std::fs::remove_file(&record_path).map_err(|e| io_err(&record_path, e))?;
    Ok(result)
}

// ------------------------------------------------------------------ text

struct Text {
    plan: &'static str,
    will_disable: &'static str,
    estimated: &'static str,
    file: &'static str,
    backup_dir: &'static str,
    not_written: &'static str,
    dry_run: &'static str,
    nothing: &'static str,
    applied: &'static str,
    before: &'static str,
    after: &'static str,
    saved: &'static str,
    backup: &'static str,
    no_backup: &'static str,
    reload: &'static str,
    replaced: &'static str,
    undo_nothing: &'static str,
    undo_restored: &'static str,
    undo_saved: &'static str,
    undo_saved_copy: &'static str,
    undo_removed: &'static str,
    undo_deleted: &'static str,
    tokens: &'static str,
}

const EN: Text = Text {
    plan: "ContextDiet apply plan",
    will_disable: "Will switch off",
    estimated: "Estimated savings",
    file: "Settings file to write",
    backup_dir: "Backup location",
    not_written: "Nothing was written. Re-run with `--yes` to apply these changes.",
    dry_run: "Dry run: nothing was written.",
    nothing: "Nothing to change: no recommended item can be switched off in this project.",
    applied: "Applied {n} change(s) to {path}.",
    before: "Before",
    after: "After",
    saved: "Saved",
    backup: "Backup",
    no_backup: "none (the file did not exist before)",
    reload: "Changes take effect in a new session or after `/reload-plugins`. Run `/contextdiet undo` to revert.",
    replaced: "Note: an earlier apply was never undone; its undo record was replaced. Its backup file is kept in {dir}.",
    undo_nothing: "Nothing to undo.",
    undo_restored: "Restored {path} from the backup {backup}.",
    undo_saved: "The file had changed since apply; its current content was saved as {path}.",
    undo_saved_copy: "A backup of the file as it was found is at {path}.",
    undo_removed: "Removed the settings ContextDiet added to {path}.",
    undo_deleted: "The file would have been empty, so it was deleted.",
    tokens: "tokens",
};

const TR: Text = Text {
    plan: "ContextDiet uygulama planı",
    will_disable: "Kapatılacaklar",
    estimated: "Tahmini tasarruf",
    file: "Yazılacak ayar dosyası",
    backup_dir: "Yedek konumu",
    not_written: "Hiçbir şey yazılmadı. Bu değişiklikleri uygulamak için `--yes` ile yeniden çalıştırın.",
    dry_run: "Deneme çalıştırması: hiçbir şey yazılmadı.",
    nothing: "Değiştirilecek bir şey yok: bu projede kapatılabilecek önerilen öğe bulunmuyor.",
    applied: "{n} değişiklik {path} dosyasına uygulandı.",
    before: "Önce",
    after: "Sonra",
    saved: "Kazanç",
    backup: "Yedek",
    no_backup: "yok (dosya daha önce mevcut değildi)",
    reload: "Değişiklikler yeni bir oturumda ya da `/reload-plugins` sonrasında geçerli olur. Geri almak için `/contextdiet undo` komutunu çalıştırın.",
    replaced: "Not: önceki uygulama hiç geri alınmamıştı; geri alma kaydı yenisiyle değiştirildi. Önceki yedek dosyası {dir} klasöründe duruyor.",
    undo_nothing: "Geri alınacak bir şey yok.",
    undo_restored: "{path} dosyası {backup} yedeğinden geri yüklendi.",
    undo_saved: "Dosya uygulamadan sonra değişmişti; mevcut içeriği {path} olarak saklandı.",
    undo_saved_copy: "Dosyanın bulunduğu hâlinin yedeği {path} konumunda.",
    undo_removed: "ContextDiet'in {path} dosyasına eklediği ayarlar kaldırıldı.",
    undo_deleted: "Dosya boş kalacağı için silindi.",
    tokens: "jeton",
};

fn text(lang: Lang) -> &'static Text {
    match lang {
        Lang::En => &EN,
        Lang::Tr => &TR,
    }
}

fn tok(n: u64, t: &Text) -> String {
    format!("≈{n} {}", t.tokens)
}

pub fn nothing_to_change(lang: Lang) -> String {
    format!("{}\n", text(lang).nothing)
}

/// The plan: planned items with tokens, the file and the backup location.
pub fn render_plan(report: &Report, changes: &[Change], paths: &ClaudePaths, lang: Lang) -> String {
    let t = text(lang);
    let mut o = format!("{}\n{}:\n", t.plan, t.will_disable);
    let mut total = 0;
    for c in changes {
        if let Some(r) = report
            .recommendations
            .iter()
            .find(|r| r.item.id == c.item_id)
        {
            total += r.item.fixed_tokens;
            o.push_str(&format!(
                "  - {} ({}) [{}]\n",
                r.item.name,
                report::kind_singular(r.item.kind, lang),
                tok(r.item.fixed_tokens, t)
            ));
        }
    }
    o.push_str(&format!("{}: {}\n", t.estimated, tok(total, t)));
    o.push_str(&format!("{}: {}\n", t.file, target_path(paths).display()));
    o.push_str(&format!(
        "{}: {}\n",
        t.backup_dir,
        backups_dir(paths).display()
    ));
    o
}

pub fn render_not_written(lang: Lang) -> String {
    format!("{}\n", text(lang).not_written)
}

pub fn render_dry_run(lang: Lang) -> String {
    format!("{}\n", text(lang).dry_run)
}

pub fn render_applied(a: &Applied, n: usize, paths: &ClaudePaths, lang: Lang) -> String {
    let t = text(lang);
    let applied = t
        .applied
        .replace("{n}", &n.to_string())
        .replace("{path}", &target_path(paths).display().to_string());
    let backup = a
        .backup
        .as_ref()
        .map_or_else(|| t.no_backup.to_string(), |b| b.display().to_string());
    let note = if a.replaced_previous {
        format!(
            "{}\n",
            t.replaced
                .replace("{dir}", &backups_dir(paths).display().to_string())
        )
    } else {
        String::new()
    };
    format!(
        "{applied}\n{}: {}\n{}: {}\n{}: {}\n{}: {backup}\n{note}{}\n",
        t.before,
        tok(a.before, t),
        t.after,
        tok(a.after, t),
        t.saved,
        tok(a.before.saturating_sub(a.after), t),
        t.backup,
        t.reload
    )
}

pub fn render_undo(r: &UndoResult, paths: &ClaudePaths, lang: Lang) -> String {
    let t = text(lang);
    let file = target_path(paths).display().to_string();
    match r {
        UndoResult::NothingToUndo => format!("{}\n", t.undo_nothing),
        UndoResult::Restored {
            backup,
            saved_current,
        } => {
            let mut o = t
                .undo_restored
                .replace("{path}", &file)
                .replace("{backup}", &backup.display().to_string());
            o.push('\n');
            if let Some(s) = saved_current {
                o.push_str(&t.undo_saved.replace("{path}", &s.display().to_string()));
                o.push('\n');
            }
            o
        }
        UndoResult::Removed {
            file_deleted,
            saved_current,
        } => {
            let mut o = t.undo_removed.replace("{path}", &file);
            o.push('\n');
            if let Some(s) = saved_current {
                o.push_str(
                    &t.undo_saved_copy
                        .replace("{path}", &s.display().to_string()),
                );
                o.push('\n');
            }
            if *file_deleted {
                o.push_str(t.undo_deleted);
                o.push('\n');
            }
            o
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{Item, Kind};
    use crate::rules::{ProjectTraits, Verdict};

    fn paths_in(d: &Path) -> ClaudePaths {
        ClaudePaths {
            user_dir: d.join("user"),
            project_dir: d.join("Proje Öztürk").join("oyun x"),
        }
    }

    fn item(id: &str, origin: Origin, toggle: Toggle, locked: bool) -> Item {
        Item {
            id: id.into(),
            kind: Kind::Plugin,
            name: "n".into(),
            origin,
            enabled: true,
            fixed_tokens: 5,
            deferred: false,
            toggle,
            locked,
            children: Vec::new(),
            description: String::new(),
        }
    }

    fn report_with(items: Vec<Item>) -> Report {
        let mut r = report::build(&[], &ProjectTraits::default(), Vec::new(), None);
        r.recommendations = items
            .into_iter()
            .map(|item| report::Rec {
                item,
                verdict: Verdict::Disable,
                reason: "needs-php",
            })
            .collect();
        r
    }

    #[test]
    fn plan_never_includes_locked_or_untoggleable_items() {
        let p = |id: &str| Origin::Plugin(id.into());
        let r = report_with(vec![
            item("plugin:a@m", p("a@m"), Toggle::PluginSetting, false),
            item("plugin:b@m", p("b@m"), Toggle::PluginSetting, true),
            item("mcp:c", Origin::User, Toggle::None, false),
            item("skill:d", Origin::User, Toggle::SkillOverride, false),
        ]);
        let plan = plan(&r, None);
        let ids: Vec<_> = plan.iter().map(|c| c.item_id.as_str()).collect();
        assert_eq!(ids, ["plugin:a@m", "skill:d"]);
        assert_eq!(plan[0].setting_path, ["enabledPlugins", "a@m"]);
        assert_eq!(plan[0].new_value, json!(false));
        assert_eq!(plan[1].setting_path, ["skillOverrides", "n"]);
        assert_eq!(plan[1].new_value, json!("off"));
        let only = vec!["skill:d".to_string()];
        assert_eq!(super::plan(&r, Some(&only)).len(), 1);
    }

    #[test]
    fn execute_refuses_malformed_target_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{ nope").unwrap();
        let c = Change {
            item_id: "plugin:a@m".into(),
            setting_path: vec!["enabledPlugins".into(), "a@m".into()],
            new_value: json!(false),
        };
        let e = execute(&paths, &[c]).unwrap_err();
        assert!(
            matches!(&e, ApplyError::Malformed { path, .. } if *path == file),
            "{e:?}"
        );
        assert!(e.to_string().contains("settings.local.json"));
        assert_eq!(std::fs::read(&file).unwrap(), b"{ nope");
        assert!(!backups_dir(&paths).exists());
    }

    #[test]
    fn execute_then_undo_in_unicode_path_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let original = b"{\"a\" : 1}\n";
        std::fs::write(&file, original).unwrap();
        let c = Change {
            item_id: "plugin:a@m".into(),
            setting_path: vec!["enabledPlugins".into(), "a@m".into()],
            new_value: json!(false),
        };
        let done = execute(&paths, &[c]).unwrap();
        assert_eq!(
            std::fs::read(done.backup.as_ref().unwrap()).unwrap(),
            original
        );
        assert!(matches!(
            undo(&paths),
            Ok(UndoResult::Restored {
                saved_current: None,
                ..
            })
        ));
        assert_eq!(std::fs::read(&file).unwrap(), original);
        assert_eq!(undo(&paths), Ok(UndoResult::NothingToUndo));
    }

    #[test]
    fn undo_saves_edits_made_after_apply_before_restoring() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{}").unwrap();
        let c = Change {
            item_id: "x".into(),
            setting_path: vec!["enabledPlugins".into(), "a@m".into()],
            new_value: json!(false),
        };
        execute(&paths, &[c]).unwrap();
        std::fs::write(&file, r#"{"later":"edit"}"#).unwrap();
        let Ok(UndoResult::Restored {
            saved_current: Some(s),
            ..
        }) = undo(&paths)
        else {
            panic!("expected a saved copy");
        };
        assert_eq!(std::fs::read_to_string(s).unwrap(), r#"{"later":"edit"}"#);
        assert_eq!(std::fs::read(&file).unwrap(), b"{}");
    }

    #[test]
    fn undo_rejects_backup_names_that_escape_the_backups_dir() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let rec = last_apply_path(&paths);
        let bad = json!({"backup": "../settings.json", "changes": [], "written_hash": "x"});
        jsonfile::write_atomic(&rec, &bad).unwrap();
        assert!(matches!(undo(&paths), Err(ApplyError::Malformed { .. })));
        assert!(rec.exists());
    }

    #[test]
    fn timestamp_has_rfc3339_shape() {
        let t = utc_timestamp();
        assert_eq!(t.len(), 20);
        assert!(t.starts_with("20") && t.ends_with('Z') && &t[10..11] == "T");
    }

    fn php_change() -> Change {
        Change {
            item_id: "plugin:a@m".into(),
            setting_path: vec!["enabledPlugins".into(), "a@m".into()],
            new_value: json!(false),
        }
    }

    #[test]
    fn validate_refuses_wrong_types_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"enabledPlugins":["a"]}"#).unwrap();
        assert!(matches!(
            validate(&paths, &[php_change()]),
            Err(ApplyError::Shape { .. })
        ));
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(validate(&paths, &[php_change()]), Ok(()));
        assert_eq!(std::fs::read(&file).unwrap(), b"{}");
        assert!(!backups_dir(&paths).exists());
    }

    #[test]
    fn undo_without_backup_saves_file_first_and_skips_noop_writes() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        execute(&paths, &[php_change()]).unwrap();
        let edited = br#"{"mine":1,   "enabledPlugins":{"a@m":false}}"#;
        std::fs::write(&file, edited).unwrap();
        let Ok(UndoResult::Removed {
            saved_current: Some(s),
            ..
        }) = undo(&paths)
        else {
            panic!("expected a saved copy");
        };
        assert_eq!(std::fs::read(s).unwrap(), edited);
        assert_eq!(
            std::fs::read_to_string(&file)
                .unwrap()
                .replace(char::is_whitespace, ""),
            r#"{"mine":1}"#
        );

        // Nothing of ours left in the file: it is not rewritten, no backup.
        std::fs::remove_file(&file).unwrap();
        execute(&paths, &[php_change()]).unwrap();
        std::fs::write(&file, b"{ \"mine\" :  2 }").unwrap();
        let n = std::fs::read_dir(backups_dir(&paths)).unwrap().count();
        let Ok(UndoResult::Removed {
            saved_current: None,
            file_deleted: false,
        }) = undo(&paths)
        else {
            panic!("expected a no-op undo");
        };
        assert_eq!(std::fs::read(&file).unwrap(), b"{ \"mine\" :  2 }");
        assert_eq!(
            std::fs::read_dir(backups_dir(&paths)).unwrap().count(),
            n - 1
        );
    }

    #[test]
    fn record_without_changes_never_rewrites_the_file() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let file = target_path(&paths);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"{ \"a\" :1 }").unwrap();
        jsonfile::write_atomic(&last_apply_path(&paths), &json!({"backup": null})).unwrap();
        assert!(matches!(undo(&paths), Ok(UndoResult::Removed { .. })));
        assert_eq!(std::fs::read(&file).unwrap(), b"{ \"a\" :1 }");
        assert!(!backups_dir(&paths).join("last-apply.json").exists());
    }

    #[test]
    fn second_apply_reports_replaced_record() {
        let d = tempfile::tempdir().unwrap();
        let paths = paths_in(d.path());
        let first = execute(&paths, &[php_change()]).unwrap();
        assert!(!first.replaced_previous);
        let mut c = php_change();
        c.setting_path[1] = "b@m".into();
        let second = execute(&paths, &[c]).unwrap();
        assert!(second.replaced_previous);
        assert!(render_applied(&second, 1, &paths, Lang::En).contains("earlier apply"));
        assert!(render_applied(&second, 1, &paths, Lang::Tr).contains("geri alma kaydı"));
    }
}
