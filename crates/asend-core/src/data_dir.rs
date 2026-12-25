//! Single-writer ownership for a data directory.
//!
//! Storage domains in one directory (`messages.db`, `files.sqlite`,
//! `bindings.json`, identity files and desktop state files) share the directory
//! ownership lock and are written only by that process. Format versions are
//! carried by each domain: SQLite schemas in `config::{MESSAGES,FILES}_SCHEMA_VERSION`,
//! bindings through `BindingRepository` with `config::BINDINGS_FORMAT_VERSION`,
//! and JSON state files in their per-store `*_FORMAT_VERSION` constant through
//! `PersistentJson`.

use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use crate::persist::PersistentJson;
use asend_kernel::config::DATA_DIR_LOCK_FILE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataDirError {
    Locked(PathBuf),
    NotDirectory(PathBuf),
    Io { path: PathBuf, message: String },
}

impl fmt::Display for DataDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked(path) => write!(
                f,
                "data directory is already in use by another writer: {}",
                path.display()
            ),
            Self::NotDirectory(path) => {
                write!(f, "data directory is not a directory: {}", path.display())
            }
            Self::Io { path, message } => {
                write!(f, "data directory {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for DataDirError {}

fn io_error(path: &Path, error: std::io::Error) -> DataDirError {
    DataDirError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

pub struct DataDir {
    root: PathBuf,
    lock: Option<File>,
    writable: bool,
}

impl DataDir {
    pub fn open_writable(root: &Path) -> Result<Self, DataDirError> {
        match fs::metadata(root) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(DataDirError::NotDirectory(root.to_path_buf())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir_all(root).map_err(|error| io_error(root, error))?;
            }
            Err(error) => return Err(io_error(root, error)),
        }
        let lock_path = root.join(DATA_DIR_LOCK_FILE);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|error| io_error(&lock_path, error))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(DataDirError::Locked(root.to_path_buf()));
            }
            Err(TryLockError::Error(error)) => return Err(io_error(&lock_path, error)),
        }
        // The exclusive lock guarantees no live writer owns a temp file, so
        // leftovers from a killed process can be removed safely at startup.
        crate::persist::cleanup_stale_temp_files(root).map_err(|error| io_error(root, error))?;
        Ok(Self {
            root: root.to_path_buf(),
            lock: Some(lock),
            writable: true,
        })
    }

    pub fn open_read_only(root: &Path) -> Result<Self, DataDirError> {
        let metadata = fs::metadata(root).map_err(|error| io_error(root, error))?;
        if !metadata.is_dir() {
            return Err(DataDirError::NotDirectory(root.to_path_buf()));
        }
        Ok(Self {
            root: root.to_path_buf(),
            lock: None,
            writable: false,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn is_writable(&self) -> bool {
        self.writable
    }

    pub fn json(&self, file_name: &str, format_version: u32) -> PersistentJson {
        PersistentJson::with_writable(&self.root, file_name, format_version, self.writable)
    }
}

impl Drop for DataDir {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.take() {
            let _ = lock.unlock();
        }
    }
}
