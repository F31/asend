//! SQLite adapter for the ports declared by `asend-core`.

#[cfg(feature = "transfer")]
mod file_manager;
#[cfg(feature = "transfer")]
mod file_repository;
mod hosting_manager;
mod message_store;
mod schema;
mod sqlite_io;

#[cfg(feature = "transfer")]
pub(crate) fn file_db_error(error: rusqlite::Error) -> asend_kernel::FileError {
    asend_kernel::FileError::Storage(error.to_string())
}

use std::path::{Path, PathBuf};
use std::sync::Arc;

use asend_kernel::{MessageStore as MessageStorePort, MessageStoreFactory, StorageError};

#[cfg(feature = "transfer")]
pub use file_manager::{FileManager, SqliteTransferFactory};
pub use hosting_manager::HostingManager;
pub use message_store::MessageStore;
pub use sqlite_io::{SqliteQueueError, SqliteWriter};

/// Composition-root factory for the SQLite message/delivery adapter.
#[derive(Debug, Clone)]
pub struct SqliteMessageStoreFactory {
    db_path: PathBuf,
}

impl SqliteMessageStoreFactory {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            db_path: data_dir.join(asend_kernel::config::MESSAGES_DB_FILE),
        }
    }

    pub fn from_path(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl MessageStoreFactory for SqliteMessageStoreFactory {
    fn open(&self) -> Result<Arc<dyn MessageStorePort>, StorageError> {
        Ok(Arc::new(MessageStore::open(&self.db_path)?))
    }

    fn open_read_only(&self) -> Result<Arc<dyn MessageStorePort>, StorageError> {
        Ok(Arc::new(MessageStore::open_read_only(&self.db_path)?))
    }
}

#[derive(Debug, Clone)]
pub struct SqliteHostingFactory {
    db_path: PathBuf,
}

impl SqliteHostingFactory {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            db_path: data_dir.join(asend_kernel::config::HOSTING_DB_FILE),
        }
    }

    pub fn from_path(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl asend_kernel::HostingFactory for SqliteHostingFactory {
    fn open(&self) -> Result<Arc<dyn asend_kernel::HostingRepository>, asend_kernel::HostingError> {
        Ok(Arc::new(HostingManager::open(&self.db_path)?))
    }

    fn open_read_only(
        &self,
    ) -> Result<Arc<dyn asend_kernel::HostingRepository>, asend_kernel::HostingError> {
        Ok(Arc::new(HostingManager::open_read_only(&self.db_path)?))
    }
}
