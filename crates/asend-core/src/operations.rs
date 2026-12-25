//! Versioned operation repository adapter.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use asend_kernel::{
    BeginOutcome, NewOperation, OperationError, OperationMutation, OperationPort, OperationRecord,
    OperationState, OperationStore, PersistError, OPERATIONS_FORMAT_VERSION,
};
use serde_json::Value;

use crate::data_dir::DataDir;
use crate::persist::PersistentJson;

struct OperationRepositoryInner {
    file: PersistentJson,
    path: PathBuf,
    lock: Mutex<()>,
}

#[derive(Clone)]
pub struct OperationRepository {
    inner: Arc<OperationRepositoryInner>,
}

impl OperationRepository {
    pub fn from_data_dir(data_dir: &DataDir, file_name: &str) -> Self {
        Self::from_file(
            data_dir.json(file_name, OPERATIONS_FORMAT_VERSION),
            data_dir.root().join(file_name),
        )
    }

    pub fn from_path(path: &Path) -> Self {
        Self::from_file(
            PersistentJson::from_path(path, OPERATIONS_FORMAT_VERSION),
            path.to_path_buf(),
        )
    }

    fn from_file(file: PersistentJson, path: PathBuf) -> Self {
        Self {
            inner: Arc::new(OperationRepositoryInner {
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

    pub fn load(&self) -> Result<OperationStore, OperationError> {
        let _guard = self.lock();
        let (store, _) = self.load_locked()?;
        Ok(store)
    }

    pub fn get(&self, operation_id: &str) -> Result<Option<OperationRecord>, OperationError> {
        let _guard = self.lock();
        let (store, _) = self.load_locked()?;
        Ok(store.operations.get(operation_id).cloned())
    }

    pub fn begin(&self, new: NewOperation) -> Result<BeginOutcome, OperationError> {
        let _guard = self.lock();
        let (mut store, revision) = self.load_locked()?;
        if let Some(existing) = store.operations.get(&new.operation_id) {
            if existing.kind != new.kind || existing.request_hash != new.request_hash {
                return Err(OperationError::Conflict {
                    operation_id: new.operation_id,
                });
            }
            return Ok(BeginOutcome::Existing(existing.clone()));
        }
        let record = OperationRecord {
            operation_id: new.operation_id.clone(),
            kind: new.kind,
            request_hash: new.request_hash,
            target: new.target,
            stable_id: new.stable_id,
            state: OperationState::Prepared,
            version: 1,
            remote_evidence: Value::Null,
            result: Value::Null,
            error: None,
            updated_ms: new.updated_ms,
        };
        store.operations.insert(new.operation_id, record.clone());
        self.save_locked(&store, revision)?;
        Ok(BeginOutcome::Created(record))
    }

    pub fn update<F>(
        &self,
        operation_id: &str,
        expected_version: u64,
        mutate: F,
    ) -> Result<OperationRecord, OperationError>
    where
        F: FnOnce(&mut OperationRecord),
    {
        let _guard = self.lock();
        let (mut store, revision) = self.load_locked()?;
        let record =
            store
                .operations
                .get_mut(operation_id)
                .ok_or_else(|| OperationError::NotFound {
                    operation_id: operation_id.to_string(),
                })?;
        if record.version != expected_version {
            return Err(OperationError::VersionConflict {
                operation_id: operation_id.to_string(),
                expected: expected_version,
                actual: record.version,
            });
        }
        mutate(record);
        record.operation_id = operation_id.to_string();
        record.version = expected_version.saturating_add(1);
        let updated = record.clone();
        self.validate_store(&store)?;
        self.save_locked(&store, revision)?;
        Ok(updated)
    }

    fn load_locked(&self) -> Result<(OperationStore, u64), OperationError> {
        let Some(loaded) = self.inner.file.load().map_err(OperationError::Storage)? else {
            return Ok((OperationStore::default(), 0));
        };
        let store: OperationStore = serde_json::from_value(loaded.value).map_err(|error| {
            OperationError::Storage(PersistError::Corrupt {
                path: self.inner.path.clone(),
                reason: format!("invalid operations document: {error}"),
            })
        })?;
        self.validate_store(&store)?;
        Ok((store, loaded.revision))
    }

    fn validate_store(&self, store: &OperationStore) -> Result<(), OperationError> {
        for (key, record) in &store.operations {
            if record.operation_id != *key {
                return Err(OperationError::Storage(PersistError::Corrupt {
                    path: self.inner.path.clone(),
                    reason: format!("operation key {key} does not match record id"),
                }));
            }
            if record.operation_id.is_empty()
                || record.kind.is_empty()
                || record.request_hash.is_empty()
                || record.stable_id.is_empty()
                || record.version == 0
            {
                return Err(OperationError::Storage(PersistError::Corrupt {
                    path: self.inner.path.clone(),
                    reason: format!("operation {key} has invalid required fields"),
                }));
            }
        }
        Ok(())
    }

    fn save_locked(&self, store: &OperationStore, revision: u64) -> Result<(), OperationError> {
        let value = serde_json::to_value(store).map_err(|error| {
            OperationError::Storage(PersistError::InvalidDocument {
                path: self.inner.path.clone(),
                reason: error.to_string(),
            })
        })?;
        self.inner
            .file
            .save_checked(&value, revision)
            .map_err(OperationError::Storage)?;
        Ok(())
    }
}

impl OperationPort for OperationRepository {
    fn load(&self) -> Result<OperationStore, OperationError> {
        OperationRepository::load(self)
    }

    fn get(&self, operation_id: &str) -> Result<Option<OperationRecord>, OperationError> {
        OperationRepository::get(self, operation_id)
    }

    fn begin(&self, new: NewOperation) -> Result<BeginOutcome, OperationError> {
        OperationRepository::begin(self, new)
    }

    fn update(
        &self,
        operation_id: &str,
        expected_version: u64,
        mutation: OperationMutation,
    ) -> Result<OperationRecord, OperationError> {
        OperationRepository::update(self, operation_id, expected_version, move |record| {
            mutation.apply(record)
        })
    }
}
