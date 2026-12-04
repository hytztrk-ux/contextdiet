//! Safe JSON file reading, atomic writing and backups.

use serde_json::Value;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonError {
    /// The file exists but is not valid JSON (including a zero-byte file).
    Malformed { path: PathBuf, message: String },
    /// The file exists but could not be read.
    Unreadable { path: PathBuf, message: String },
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::Malformed { path, message } => {
                write!(f, "{}: malformed JSON: {message}", path.display())
            }
            JsonError::Unreadable { path, message } => {
                write!(f, "{}: cannot read: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for JsonError {}

/// Read and parse a JSON file. `Ok(None)` when it does not exist.
/// A leading UTF-8 BOM is ignored; an empty file is malformed.
pub fn read(path: &Path) -> Result<Option<Value>, JsonError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(JsonError::Unreadable {
                path: path.to_path_buf(),
                message: e.to_string(),
            });
        }
    };
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(body)
        .map(Some)
        .map_err(|e| JsonError::Malformed {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
}

/// Write pretty JSON plus a trailing newline via a temp file in the same
/// directory and a rename. Creates parent directories.
pub fn write_atomic(path: &Path, value: &Value) -> io::Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(dir)?;
    let mut text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    text.push('\n');
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp = dir.join(tmp_name);
    let result = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Copy `path` to `<backups_dir>/<file name>.<unix millis>.bak`.
/// `Ok(None)` when the source does not exist.
pub fn backup(path: &Path, backups_dir: &Path) -> io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    std::fs::create_dir_all(backups_dir)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut file = name.to_os_string();
    file.push(format!(".{millis}.bak"));
    let dest = backups_dir.join(file);
    std::fs::copy(path, &dest)?;
    Ok(Some(dest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_file_is_none() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(&d.path().join("nope.json")), Ok(None));
    }

    #[test]
    fn bom_is_stripped() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, b"\xEF\xBB\xBF{\"a\":1}").unwrap();
        assert_eq!(read(&p).unwrap(), Some(json!({"a": 1})));
    }

    #[test]
    fn malformed_is_error_not_panic() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, "{ not json").unwrap();
        assert!(matches!(read(&p), Err(JsonError::Malformed { .. })));
    }

    #[test]
    fn empty_file_is_malformed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, "").unwrap();
        assert!(matches!(read(&p), Err(JsonError::Malformed { .. })));
        std::fs::write(&p, b"\xEF\xBB\xBF").unwrap();
        assert!(matches!(read(&p), Err(JsonError::Malformed { .. })));
    }

    #[test]
    fn directory_is_unreadable_not_panic() {
        let d = tempfile::tempdir().unwrap();
        assert!(read(d.path()).is_err());
    }

    #[test]
    fn write_preserves_key_order_and_unknown_keys() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, r#"{"zeta":1,"alpha":{"y":2,"x":3},"mid":[1,2]}"#).unwrap();
        let mut v = read(&p).unwrap().unwrap();
        v["added"] = json!(true);
        write_atomic(&p, &v).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.ends_with("}\n"));
        let keys: Vec<_> = read(&p)
            .unwrap()
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(keys, ["zeta", "alpha", "mid", "added"]);
        let inner: Vec<_> = read(&p).unwrap().unwrap()["alpha"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(inner, ["y", "x"]);
    }

    #[test]
    fn write_creates_parents_replaces_and_leaves_no_temp() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/b/s.json");
        write_atomic(&p, &json!({"v": 1})).unwrap();
        write_atomic(&p, &json!({"v": 2})).unwrap();
        assert_eq!(read(&p).unwrap(), Some(json!({"v": 2})));
        let n = std::fs::read_dir(p.parent().unwrap()).unwrap().count();
        assert_eq!(n, 1);
    }

    #[test]
    fn backup_copies_with_millis_suffix() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.local.json");
        std::fs::write(&p, "{\"k\":1}").unwrap();
        let bdir = d.path().join("bk");
        let b = backup(&p, &bdir).unwrap().unwrap();
        let name = b.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("settings.local.json.") && name.ends_with(".bak"));
        let millis = &name["settings.local.json.".len()..name.len() - 4];
        assert!(millis.chars().all(|c| c.is_ascii_digit()) && !millis.is_empty());
        assert_eq!(std::fs::read_to_string(b).unwrap(), "{\"k\":1}");
    }

    #[test]
    fn backup_of_missing_source_is_none() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            backup(&d.path().join("x.json"), &d.path().join("bk")).unwrap(),
            None
        );
    }
}
