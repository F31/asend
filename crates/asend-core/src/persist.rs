use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use asend_kernel::PersistError;
use serde_json::{Map, Value};

pub const FORMAT_VERSION_FIELD: &str = "format_version";
pub const STORAGE_REVISION_FIELD: &str = "storage_revision";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn io_error(path: &Path, operation: &'static str, error: io::Error) -> PersistError {
    if error.kind() == io::ErrorKind::PermissionDenied {
        PersistError::PermissionDenied {
            path: path.to_path_buf(),
            operation,
        }
    } else {
        PersistError::Io {
            path: path.to_path_buf(),
            operation,
            message: error.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedJson {
    pub value: Value,
    pub revision: u64,
}

pub struct PersistentJson {
    root: PathBuf,
    file_name: String,
    format_version: u32,
    writable: bool,
}

impl PersistentJson {
    pub fn new(root: &Path, file_name: &str, format_version: u32) -> Self {
        Self::with_writable(root, file_name, format_version, true)
    }

    pub fn read_only(root: &Path, file_name: &str, format_version: u32) -> Self {
        Self::with_writable(root, file_name, format_version, false)
    }

    pub fn from_path(path: &Path, format_version: u32) -> Self {
        let root = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self::with_writable(root, &file_name, format_version, true)
    }

    pub(crate) fn with_writable(
        root: &Path,
        file_name: &str,
        format_version: u32,
        writable: bool,
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            file_name: file_name.to_string(),
            format_version,
            writable,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.root.join(&self.file_name)
    }

    pub fn load(&self) -> Result<Option<LoadedJson>, PersistError> {
        let path = self.path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io_error(&path, "read state file", error)),
        };
        let mut value: Value =
            serde_json::from_slice(&bytes).map_err(|error| PersistError::Corrupt {
                path: path.clone(),
                reason: error.to_string(),
            })?;
        let object = value.as_object_mut().ok_or_else(|| PersistError::Corrupt {
            path: path.clone(),
            reason: "state document must be a JSON object".to_string(),
        })?;
        let found = object.get(FORMAT_VERSION_FIELD).and_then(Value::as_u64);
        if found != Some(u64::from(self.format_version)) {
            return Err(PersistError::UnsupportedVersion {
                path,
                found,
                expected: self.format_version,
            });
        }
        let revision = object
            .get(STORAGE_REVISION_FIELD)
            .and_then(Value::as_u64)
            .filter(|revision| *revision >= 1)
            .ok_or_else(|| PersistError::Corrupt {
                path: path.clone(),
                reason: "storage_revision missing or invalid".to_string(),
            })?;
        object.remove(FORMAT_VERSION_FIELD);
        object.remove(STORAGE_REVISION_FIELD);
        Ok(Some(LoadedJson { value, revision }))
    }

    pub fn load_value(&self) -> Result<Option<Value>, PersistError> {
        Ok(self.load()?.map(|loaded| loaded.value))
    }

    pub fn save(&self, value: &Value) -> Result<(), PersistError> {
        if !self.writable {
            return Err(PersistError::ReadOnly(self.path()));
        }
        let revision = match self.load()? {
            Some(loaded) => loaded.revision.saturating_add(1),
            None => 1,
        };
        self.write_document(value, revision)
    }

    pub fn save_checked(&self, value: &Value, expected_revision: u64) -> Result<u64, PersistError> {
        if !self.writable {
            return Err(PersistError::ReadOnly(self.path()));
        }
        let current = self.load()?;
        let actual = current.as_ref().map(|loaded| loaded.revision).unwrap_or(0);
        if actual != expected_revision {
            return Err(PersistError::RevisionConflict {
                path: self.path(),
                expected: expected_revision,
                actual,
            });
        }
        let next = actual.saturating_add(1);
        self.write_document(value, next)?;
        Ok(next)
    }

    fn write_document(&self, value: &Value, revision: u64) -> Result<(), PersistError> {
        let path = self.path();
        let mut object: Map<String, Value> =
            value
                .as_object()
                .cloned()
                .ok_or_else(|| PersistError::InvalidDocument {
                    path: path.clone(),
                    reason: "state document must be a JSON object".to_string(),
                })?;
        object.insert(
            FORMAT_VERSION_FIELD.to_string(),
            Value::from(self.format_version),
        );
        object.insert(STORAGE_REVISION_FIELD.to_string(), Value::from(revision));
        let bytes = serde_json::to_vec(&Value::Object(object)).map_err(|error| {
            PersistError::InvalidDocument {
                path: path.clone(),
                reason: error.to_string(),
            }
        })?;
        atomic_write(&self.root, &self.file_name, &bytes, None)
    }
}

pub(crate) fn cleanup_stale_temp_files(root: &Path) -> io::Result<usize> {
    let mut removed = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_state_temp_file_name(name) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(removed)
}

fn is_state_temp_file_name(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix('.')
        .and_then(|value| value.strip_suffix(".tmp"))
    else {
        return false;
    };
    let mut parts = rest.rsplitn(3, '.');
    let (Some(counter), Some(pid), Some(file)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !file.is_empty()
        && !counter.is_empty()
        && counter.bytes().all(|byte| byte.is_ascii_digit())
        && !pid.is_empty()
        && pid.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn atomic_write(
    root: &Path,
    file_name: &str,
    bytes: &[u8],
    mode: Option<u32>,
) -> Result<(), PersistError> {
    atomic_write_with(root, file_name, bytes, mode, || Ok(()))
}

fn atomic_write_with<F>(
    root: &Path,
    file_name: &str,
    bytes: &[u8],
    mode: Option<u32>,
    before_rename: F,
) -> Result<(), PersistError>
where
    F: FnOnce() -> io::Result<()>,
{
    #[cfg(not(unix))]
    let _ = mode;
    let metadata =
        fs::metadata(root).map_err(|error| io_error(root, "check data directory", error))?;
    if !metadata.is_dir() {
        return Err(PersistError::NotDirectory(root.to_path_buf()));
    }
    let path = root.join(file_name);
    if let Ok(existing) = fs::metadata(&path) {
        if existing.is_dir() {
            return Err(PersistError::Io {
                path: path.clone(),
                operation: "check state file",
                message: "target is a directory".to_string(),
            });
        }
        if existing.permissions().readonly() {
            return Err(PersistError::ReadOnly(path));
        }
    }
    let temp = unique_temp_path(root, file_name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(mode) = mode {
            options.mode(mode);
        }
    }
    let mut file = options
        .open(&temp)
        .map_err(|error| io_error(&temp, "create temp state file", error))?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|error| io_error(&temp, "set state file mode", error))?;
    }
    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        before_rename()?;
        fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(io_error(&path, "write state file", error));
    }
    Ok(())
}

fn unique_temp_path(root: &Path, file_name: &str) -> PathBuf {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    root.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        counter
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_write_keeps_previous_state_and_removes_temp_file() {
        let dir = std::env::temp_dir().join(format!(
            "asend-persist-interrupt-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = PersistentJson::new(&dir, "state.json", 1);
        file.save(&serde_json::json!({"value": 1})).unwrap();
        let before = fs::read(file.path()).unwrap();
        let result = atomic_write_with(&dir, "state.json", b"{\"value\":2}", None, || {
            Err(io::Error::other("injected interruption"))
        });
        assert!(matches!(result, Err(PersistError::Io { .. })));
        assert_eq!(fs::read(file.path()).unwrap(), before);
        assert_eq!(
            file.load_value().unwrap(),
            Some(serde_json::json!({"value": 1}))
        );
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftovers={leftovers:?}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
