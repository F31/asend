use std::fmt;
use std::path::{Path, PathBuf};

use asend_core::node::{read_snapshot, NodeSnapshot};
use asend_core::storage::MessageStore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileError {
    NotFound,
    Closed,
    Storage(String),
}

impl fmt::Display for MobileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("db not found"),
            Self::Closed => f.write_str("instance closed"),
            Self::Storage(message) => write!(f, "storage error: {message}"),
        }
    }
}

impl std::error::Error for MobileError {}

pub struct MobileInstance {
    data_dir: PathBuf,
    store: Option<MessageStore>,
}

impl MobileInstance {
    pub fn open(data_dir: &Path) -> Result<Self, MobileError> {
        let db = data_dir.join("messages.db");
        if !db.exists() {
            return Err(MobileError::NotFound);
        }
        let store = MessageStore::open(&db).map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            store: Some(store),
        })
    }

    pub fn snapshot(&self) -> Result<NodeSnapshot, MobileError> {
        let store = self.store.as_ref().ok_or(MobileError::Closed)?;
        read_snapshot(store).map_err(|e| MobileError::Storage(e.to_string()))
    }

    pub fn close(&mut self) {
        self.store = None;
    }

    pub fn is_open(&self) -> bool {
        self.store.is_some()
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
