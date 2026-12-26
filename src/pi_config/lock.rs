//! Cross-platform exclusive OS advisory file locking and atomic JSON object patching.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;

use serde_json::{Map, Value};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Default advisory lock path `<target>.lock`.
pub fn default_lock_path(target: &Path) -> PathBuf {
    let mut lock_name = target.as_os_str().to_os_string();
    lock_name.push(".lock");
    PathBuf::from(lock_name)
}

/// Exclusive OS advisory lock bound to an explicit lock file path.
struct ExclusiveLock {
    file: File,
}

impl ExclusiveLock {
    fn acquire_at(lock_path: &Path) -> Result<Self, String> {
        if let Some(parent) = lock_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("create directory {}: {error}", parent.display()))?;
        }
        let mut options = OpenOptions::new();
        options.create(true).read(true).write(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(lock_path)
            .map_err(|error| format!("open lock file {}: {error}", lock_path.display()))?;
        lock_file_exclusive(&file)
            .map_err(|error| format!("lock {}: {error}", lock_path.display()))?;
        Ok(Self { file })
    }
}

impl Drop for ExclusiveLock {
    fn drop(&mut self) {
        let _ = unlock_file(&self.file);
    }
}

#[cfg(unix)]
fn lock_file_exclusive(file: &File) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;
    let fd = file.as_raw_fd();
    loop {
        // SAFETY: `fd` is a valid open descriptor owned by `file` for the duration of this call.
        let rc = unsafe { libc::flock(fd, libc::LOCK_EX) };
        if rc == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

#[cfg(unix)]
fn unlock_file(file: &File) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;
    // SAFETY: `file` owns the descriptor until `Drop` completes.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn lock_file_exclusive(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::LockFile;

    let handle = HANDLE(file.as_raw_handle());
    for attempt in 0..500 {
        // SAFETY: `handle` is an open Win32 file handle owned by `file`.
        let result = unsafe { LockFile(handle, 0, 0, u32::MAX, u32::MAX) };
        if result.is_ok() {
            return Ok(());
        }
        if attempt + 1 == 500 {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "timed out waiting for exclusive file lock",
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
    unreachable!()
}

#[cfg(windows)]
fn unlock_file(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::UnlockFile;

    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: `handle` was locked by `lock_file_exclusive` and remains open.
    unsafe { UnlockFile(handle, 0, 0, u32::MAX, u32::MAX) }
        .map_err(|error| io::Error::other(error.to_string()))
}

struct TempFileGuard {
    path: PathBuf,
    persisted: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            persisted: false,
        }
    }

    fn persist(mut self) {
        self.persisted = true;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.persisted {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Reads any JSON value from `path`, stripping a leading UTF-8 BOM (`\u{feff}`),
/// returning `Ok(None)` if the file does not exist yet.
pub fn read_json_value(path: &Path) -> Result<Option<Value>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read {}: {error}", path.display())),
    };
    let clean = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let value: Value = serde_json::from_str(clean)
        .map_err(|error| format!("parse {}: {error}", path.display()))?;
    Ok(Some(value))
}

/// Reads a JSON object from `path`, returning an empty map if the file does not
/// exist yet, or an error if the file is unreadable, malformed, or not an object.
pub fn read_json_object(path: &Path) -> Result<Map<String, Value>, String> {
    match read_json_value(path)? {
        None => Ok(Map::new()),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err(format!(
            "{} must contain a top-level JSON object",
            path.display()
        )),
    }
}

/// Acquires an exclusive advisory lock on `lock_path`, reads `path` (or starts
/// from `{}` if absent), applies `mutate`, writes atomically via a temp file +
/// rename, and returns the updated object.
pub fn patch_json_file_with_lock<F>(
    path: &Path,
    lock_path: &Path,
    mutate: F,
) -> Result<Map<String, Value>, String>
where
    F: FnOnce(&mut Map<String, Value>) -> Result<(), String>,
{
    let _lock = ExclusiveLock::acquire_at(lock_path)?;
    let mut map = read_json_object(path)?;
    mutate(&mut map)?;
    let mut rendered = serde_json::to_string_pretty(&Value::Object(map.clone()))
        .map_err(|error| format!("serialize {}: {error}", path.display()))?;
    rendered.push('\n');
    write_atomic(path, rendered.as_bytes())?;
    Ok(map)
}

/// Acquires an exclusive advisory lock on `<path>.lock`, reads `path` (or starts
/// from `{}` if absent), applies `mutate`, writes atomically via a temp file +
/// rename, and returns the updated object.
pub fn patch_json_file<F>(path: &Path, mutate: F) -> Result<Map<String, Value>, String>
where
    F: FnOnce(&mut Map<String, Value>) -> Result<(), String>,
{
    patch_json_file_with_lock(path, &default_lock_path(path), mutate)
}

/// Acquires an exclusive advisory lock on `<path>.lock` and atomically replaces
/// `path` with `map` without reading any existing (potentially corrupt) file.
/// Used for explicit user-initiated recovery actions such as resetting a
/// corrupt `budget.json`.
pub fn overwrite_json_object_file(path: &Path, map: &Map<String, Value>) -> Result<(), String> {
    let _lock = ExclusiveLock::acquire_at(&default_lock_path(path))?;
    let mut rendered = serde_json::to_string_pretty(&Value::Object(map.clone()))
        .map_err(|error| format!("serialize {}: {error}", path.display()))?;
    rendered.push('\n');
    write_atomic(path, rendered.as_bytes())
}

/// Acquires an exclusive advisory lock on `lock_path`, reads any JSON value
/// (supporting top-level Arrays as well as Objects), applies `mutate`, writes
/// atomically via a temp file + rename, and returns the updated value.
pub fn patch_json_value_file<D, F>(
    path: &Path,
    lock_path: &Path,
    default_value: D,
    mutate: F,
) -> Result<Value, String>
where
    D: FnOnce() -> Value,
    F: FnOnce(&mut Value) -> Result<(), String>,
{
    let _lock = ExclusiveLock::acquire_at(lock_path)?;
    let mut value = read_json_value(path)?.unwrap_or_else(default_value);
    mutate(&mut value)?;
    let mut rendered = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("serialize {}: {error}", path.display()))?;
    rendered.push('\n');
    write_atomic(path, rendered.as_bytes())?;
    Ok(value)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|error| format!("create directory {}: {error}", parent.display()))?;

    let stem = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".to_string());
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{stem}.{}-{seq}.tmp", std::process::id()));
    let guard = TempFileGuard::new(tmp_path.clone());

    {
        #[cfg(unix)]
        let target_mode = {
            use std::os::unix::fs::PermissionsExt as _;
            fs::metadata(path)
                .map(|meta| meta.permissions().mode() & 0o777)
                .unwrap_or(0o600)
        };
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(target_mode);
        }
        let mut file = options
            .open(&tmp_path)
            .map_err(|error| format!("create temp file {}: {error}", tmp_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = file.set_permissions(fs::Permissions::from_mode(target_mode));
        }
        file.write_all(bytes)
            .map_err(|error| format!("write temp file {}: {error}", tmp_path.display()))?;
        file.sync_all()
            .map_err(|error| format!("sync temp file {}: {error}", tmp_path.display()))?;
    }

    rename_with_retry(&tmp_path, path)
        .map_err(|error| format!("replace {}: {error}", path.display()))?;
    guard.persist();

    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }

    Ok(())
}

fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        for attempt in 0..3 {
            match fs::rename(from, to) {
                Ok(()) => return Ok(()),
                Err(error)
                    if attempt < 2 && error.kind() == io::ErrorKind::PermissionDenied =>
                {
                    thread::sleep(Duration::from_millis(15));
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!()
    }
    #[cfg(not(windows))]
    {
        fs::rename(from, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-lock-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn patch_preserves_unknown_keys_and_cleans_temp_files() {
        let dir = temp_dir("preserve");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            r#"{"unknownTop": {"nested": 42}, "compaction": {"enabled": true, "extra": "keep"}}"#,
        )
        .unwrap();

        let result = patch_json_file(&path, |map| {
            let compaction = map
                .entry("compaction")
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or_else(|| "compaction not object".to_string())?;
            compaction.insert("reserveTokens".into(), json!(8192));
            Ok(())
        })
        .unwrap();

        assert_eq!(result["unknownTop"]["nested"], json!(42));
        assert_eq!(result["compaction"]["extra"], json!("keep"));
        assert_eq!(result["compaction"]["reserveTokens"], json!(8192));

        let on_disk: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_disk["unknownTop"]["nested"], json!(42));
        assert_eq!(on_disk["compaction"]["extra"], json!("keep"));
        assert_eq!(on_disk["compaction"]["reserveTokens"], json!(8192));

        let leftover_tmps: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(
            leftover_tmps.is_empty(),
            "leftover tmp files: {leftover_tmps:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_or_non_object_file_fails_without_truncating() {
        let dir = temp_dir("corrupt");
        let bad_json = dir.join("bad.json");
        let original_bad = "{ not valid json";
        fs::write(&bad_json, original_bad).unwrap();
        assert!(patch_json_file(&bad_json, |_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(&bad_json).unwrap(), original_bad);

        let array_json = dir.join("array.json");
        let original_array = "[1, 2]";
        fs::write(&array_json, original_array).unwrap();
        assert!(patch_json_file(&array_json, |_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(&array_json).unwrap(), original_array);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn strips_utf8_bom_supports_custom_lock_path_and_array_roots() {
        let dir = temp_dir("bom-lock-array");
        let bom_path = dir.join("bom.json");
        fs::write(&bom_path, "\u{feff}{\"a\": 1}").unwrap();
        let obj = read_json_object(&bom_path).unwrap();
        assert_eq!(obj["a"], json!(1));

        let target = dir.join("mcp.json");
        let custom_lock = dir.join(".mcp.json.lock");
        patch_json_file_with_lock(&target, &custom_lock, |map| {
            map.insert("version".into(), json!(1));
            Ok(())
        })
        .unwrap();
        assert!(custom_lock.exists(), "custom lock file must be created");
        assert!(
            !default_lock_path(&target).exists(),
            "default lock file must not be created when custom lock path is used"
        );

        let workspaces_path = dir.join("workspaces.json");
        fs::write(&workspaces_path, "\u{feff}[{\"name\":\"fast\"}]").unwrap();
        let updated = patch_json_value_file(
            &workspaces_path,
            &default_lock_path(&workspaces_path),
            || Value::Array(Vec::new()),
            |val| {
                let arr = val.as_array_mut().ok_or("expected array")?;
                arr.push(json!({"name": "slow"}));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(updated.as_array().unwrap().len(), 2);
        assert_eq!(read_json_value(&workspaces_path).unwrap(), Some(updated));

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_enforces_0600_for_new_files_and_preserves_existing_mode() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = temp_dir("unix-mode-600");
        let models_path = dir.join("models.json");
        patch_json_file(&models_path, |map| {
            map.insert("providers".into(), json!({}));
            Ok(())
        })
        .unwrap();
        let mode_new = fs::metadata(&models_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode_new, 0o600,
            "new secret-bearing config files must default to 0o600, got {:o}",
            mode_new
        );

        // Rewriting an existing 0o600 file must preserve 0o600 and never widen to 0o644
        patch_json_file(&models_path, |map| {
            map.insert("updated".into(), json!(true));
            Ok(())
        })
        .unwrap();
        let mode_after = fs::metadata(&models_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode_after, 0o600);

        let _ = fs::remove_dir_all(&dir);
    }
}
