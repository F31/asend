use std::fmt;

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistError {
    ReadOnly(PathBuf),
    NotDirectory(PathBuf),
    Corrupt {
        path: PathBuf,
        reason: String,
    },
    UnsupportedVersion {
        path: PathBuf,
        found: Option<u64>,
        expected: u32,
    },
    RevisionConflict {
        path: PathBuf,
        expected: u64,
        actual: u64,
    },
    InvalidDocument {
        path: PathBuf,
        reason: String,
    },
    PermissionDenied {
        path: PathBuf,
        operation: &'static str,
    },
    Io {
        path: PathBuf,
        operation: &'static str,
        message: String,
    },
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadOnly(path) => write!(f, "state file is read-only: {}", path.display()),
            Self::NotDirectory(path) => {
                write!(f, "data directory is not a directory: {}", path.display())
            }
            Self::Corrupt { path, reason } => {
                write!(f, "corrupt state file {}: {reason}", path.display())
            }
            Self::UnsupportedVersion {
                path,
                found,
                expected,
            } => write!(
                f,
                "unsupported state format version in {}: found {:?}, expected {expected}",
                path.display(),
                found
            ),
            Self::RevisionConflict {
                path,
                expected,
                actual,
            } => write!(
                f,
                "state revision conflict in {}: expected {expected}, actual {actual}",
                path.display()
            ),
            Self::InvalidDocument { path, reason } => {
                write!(f, "invalid state document {}: {reason}", path.display())
            }
            Self::PermissionDenied { path, operation } => {
                write!(f, "{operation} {}: permission denied", path.display())
            }
            Self::Io {
                path,
                operation,
                message,
            } => write!(f, "{operation} {}: {message}", path.display()),
        }
    }
}

impl std::error::Error for PersistError {}
