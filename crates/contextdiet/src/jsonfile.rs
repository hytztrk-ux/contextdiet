//! Safe JSON file reading, atomic writing and backups.

use serde_json::Value;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
    let mut text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    text.push('\n');
    write_bytes_atomic(path, text.as_bytes())
}

/// Like [`write_atomic`] but for raw bytes, written verbatim. When `path`
/// already exists its permission bits are kept (Unix).
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(dir)?;
    let tmp = temp_path(path);
    let result = write_and_rename(&tmp, path, bytes);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_and_rename(tmp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        std::fs::set_permissions(tmp, meta.permissions())?;
    }
    std::fs::rename(tmp, path)
}

/// A temp file name next to `path`, unique per call (pid, nanos, counter).
fn temp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(
        ".{}.{nanos}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    dir.join(name)
}

/// Copy `path` to `<backups_dir>/<file name>.<unix millis>.bak` (a numeric
/// suffix is added instead of overwriting an existing backup).
/// `Ok(None)` only when the source does not exist; any other failure is an error.
/// Create the backups directory with a `.gitignore` of `*`: backups can hold
/// secrets from settings files and must not be committed by accident. The
/// ignore file is written only when missing.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(".gitignore"))
    {
        Ok(mut f) => io::Write::write_all(&mut f, b"*\n"),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn backup(path: &Path, backups_dir: &Path) -> io::Result<Option<PathBuf>> {
    match std::fs::metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    ensure_private_dir(backups_dir)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut source = std::fs::File::open(path)?;
    for n in 0u32.. {
        let mut file = name.to_os_string();
        if n == 0 {
            file.push(format!(".{millis}.bak"));
        } else {
            file.push(format!(".{millis}-{n}.bak"));
        }
        let dest = backups_dir.join(file);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
        {
            Ok(mut out) => {
                let copied = std::io::copy(&mut source, &mut out).and_then(|_| out.sync_all());
                if let Err(e) = copied {
                    let _ = std::fs::remove_file(&dest);
                    return Err(e);
                }
                return Ok(Some(dest));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("backup name search is unbounded")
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

    #[test]
    fn backup_of_invalid_path_is_error_not_none_on_every_os() {
        // A NUL byte makes metadata fail with InvalidInput on Unix and Windows
        // alike; that must not be mistaken for "does not exist".
        let d = tempfile::tempdir().unwrap();
        let r = backup(&d.path().join("bad\0name.json"), &d.path().join("bk"));
        assert!(r.is_err(), "{r:?}");
    }

    #[cfg(unix)]
    #[test]
    fn backup_of_unreadable_metadata_is_error_not_none() {
        // A path component that is a file makes metadata fail with NotADirectory
        // on Unix (Windows reports NotFound), which must not be mistaken for
        // "does not exist".
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("file");
        std::fs::write(&f, "x").unwrap();
        let r = backup(&f.join("child.json"), &d.path().join("bk"));
        assert!(r.is_err(), "{r:?}");
    }

    #[test]
    fn backups_in_the_same_millisecond_do_not_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        let bdir = d.path().join("bk");
        let mut seen = std::collections::HashSet::new();
        for i in 0..30 {
            std::fs::write(&p, format!("{{\"n\":{i}}}")).unwrap();
            let b = backup(&p, &bdir).unwrap().unwrap();
            assert!(seen.insert(b.clone()), "reused {b:?}");
        }
        // The 30 backups plus the `.gitignore` that protects them.
        assert_eq!(std::fs::read_dir(&bdir).unwrap().count(), 31);
        assert!(bdir.join(".gitignore").exists());
    }

    #[test]
    fn temp_names_are_unique_per_call() {
        let a = temp_path(Path::new("/x/s.json"));
        let b = temp_path(Path::new("/x/s.json"));
        assert_ne!(a, b);
    }

    #[cfg(unix)]
    #[test]
    fn replacing_keeps_permission_bits() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, "{}").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&p, &json!({"v": 1})).unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[test]
    fn write_bytes_is_verbatim() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        let raw = b"\xEF\xBB\xBF{ \"a\" :1 }\r\n";
        write_bytes_atomic(&p, raw).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), raw);
    }

    #[test]
    fn round_trip_under_spaces_and_non_ascii_dirs() {
        let d = tempfile::tempdir().unwrap();
        let p = d
            .path()
            .join("Proje Öztürk")
            .join("oyun x")
            .join(".claude")
            .join("settings.local.json");
        let v = json!({"ad": "Öztürk", "n": [1, 2]});
        write_atomic(&p, &v).unwrap();
        assert_eq!(read(&p).unwrap(), Some(v));
        let b = backup(&p, &p.parent().unwrap().join("bk"))
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read(b).unwrap(), std::fs::read(&p).unwrap());
    }
}
