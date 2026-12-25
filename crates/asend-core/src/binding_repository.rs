//! Versioned JSON persistence adapter for device bindings.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use asend_kernel::config::{BINDINGS_FILE, BINDINGS_FORMAT_VERSION};
use asend_kernel::{BindingRepository, BindingSnapshot, BindingStore, PersistError};

use crate::data_dir::DataDir;
use crate::persist::PersistentJson;

struct BindingRepositoryInner {
    file: PersistentJson,
    path: PathBuf,
    lock: Mutex<()>,
}

#[derive(Clone)]
pub struct JsonBindingRepository {
    inner: Arc<BindingRepositoryInner>,
}

impl JsonBindingRepository {
    pub fn from_data_dir(data_dir: &DataDir) -> Self {
        Self::from_file(data_dir.json(BINDINGS_FILE, BINDINGS_FORMAT_VERSION))
    }

    pub fn from_path(path: &Path) -> Self {
        Self::from_file(PersistentJson::from_path(path, BINDINGS_FORMAT_VERSION))
    }

    fn from_file(file: PersistentJson) -> Self {
        let path = file.path();
        Self {
            inner: Arc::new(BindingRepositoryInner {
                file,
                path,
                lock: Mutex::new(()),
            }),
        }
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.inner
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn load(&self) -> Result<BindingSnapshot, PersistError> {
        let _guard = self.lock();
        self.load_locked()
    }

    pub fn save(&self, expected_revision: u64, store: &BindingStore) -> Result<u64, PersistError> {
        let _guard = self.lock();
        self.save_locked(expected_revision, store)
    }

    pub fn revoke(&self, endpoint: [u8; 32]) -> Result<BindingSnapshot, PersistError> {
        let _guard = self.lock();
        let mut snapshot = self.load_locked()?;
        snapshot.store.revoke(endpoint);
        let revision = self.save_locked(snapshot.revision, &snapshot.store)?;
        Ok(BindingSnapshot {
            store: snapshot.store,
            revision,
        })
    }

    fn load_locked(&self) -> Result<BindingSnapshot, PersistError> {
        let Some(loaded) = self.inner.file.load()? else {
            return Ok(BindingSnapshot {
                store: BindingStore::new(),
                revision: 0,
            });
        };
        let store: BindingStore =
            serde_json::from_value(loaded.value).map_err(|error| PersistError::Corrupt {
                path: self.inner.path.clone(),
                reason: format!("invalid bindings document: {error}"),
            })?;
        Ok(BindingSnapshot {
            store,
            revision: loaded.revision,
        })
    }

    fn save_locked(
        &self,
        expected_revision: u64,
        store: &BindingStore,
    ) -> Result<u64, PersistError> {
        let value = serde_json::to_value(store).map_err(|error| PersistError::InvalidDocument {
            path: self.inner.path.clone(),
            reason: error.to_string(),
        })?;
        self.inner.file.save_checked(&value, expected_revision)
    }
}

impl BindingRepository for JsonBindingRepository {
    fn load(&self) -> Result<BindingSnapshot, PersistError> {
        JsonBindingRepository::load(self)
    }

    fn save(&self, expected_revision: u64, store: &BindingStore) -> Result<u64, PersistError> {
        JsonBindingRepository::save(self, expected_revision, store)
    }

    fn revoke(&self, endpoint: [u8; 32]) -> Result<BindingSnapshot, PersistError> {
        JsonBindingRepository::revoke(self, endpoint)
    }
}
