use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use asend_core::files::disk;
use asend_kernel::{
    blake3_32, CommitEcho, FileError, FileEvent, FileManifest, ResumeInfo, TransferFactory,
    TransferKey, TransferOperations, TransferState, TransferStatus, TransferStore, TransferSummary,
};
use rusqlite::{params, Connection, OptionalExtension};

use crate::file_repository::{self as repository, FileDatabase, TicketRowRaw, TransferRow};

fn wall_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct FileManager {
    db: Arc<FileDatabase>,
    db_path: PathBuf,
    root: PathBuf,
}

impl FileManager {
    pub fn open(db_path: &Path, root_dir: &Path) -> Result<Self, FileError> {
        Self::open_with_queue_capacity(db_path, root_dir, repository::DEFAULT_QUEUE_CAPACITY)
    }

    pub fn open_with_queue_capacity(
        db_path: &Path,
        root_dir: &Path,
        capacity: usize,
    ) -> Result<Self, FileError> {
        let db = Arc::new(FileDatabase::open(db_path, capacity)?);
        disk::ensure_root(root_dir)?;
        Ok(Self {
            db,
            db_path: db_path.to_path_buf(),
            root: root_dir.to_path_buf(),
        })
    }

    fn write<T, F>(&self, operation: F) -> Result<T, FileError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, FileError> + Send + 'static,
    {
        self.db.write(operation)
    }

    fn read<T, F>(&self, operation: F) -> Result<T, FileError>
    where
        F: FnOnce(&Connection) -> Result<T, FileError>,
    {
        self.db.read(operation)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn sanitized_transfers(db_path: &Path) -> Result<Vec<TransferSummary>, FileError> {
        repository::sanitized_transfers(db_path)
    }

    pub fn list_file_events(db_path: &Path, limit: usize) -> Result<Vec<FileEvent>, FileError> {
        repository::list_file_events(db_path, limit)
    }

    pub fn create_offer(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        now_ms: u64,
    ) -> Result<(), FileError> {
        let key = key.clone();
        let manifest = manifest.clone();

        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        let manifest_json =
            serde_json::to_string(&manifest).map_err(|e| FileError::Storage(e.to_string()))?;
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let manifest = &manifest;
        let tx = conn.unchecked_transaction().map_err(crate::file_db_error)?;
        tx.execute(
            "INSERT OR REPLACE INTO transfers (
                 local_domain, local_peer, origin_domain, origin_peer, endpoint_id, transfer_id,
                 manifest_json, state, epoch, hash_errors, computed_final_digest, final_digest,
                 commit_phase, resume_id, ticket, ticket_expires_ms, ticket_consumed, ticket_failures
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,0,0,NULL,NULL,NULL,NULL,NULL,0,0,0)",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice(),
                manifest_json,
                TransferState::List.as_str(),
            ],
        ).map_err(crate::file_db_error)?;
        let pending_conversation: Option<Vec<u8>> = tx
            .query_row(
                "SELECT conversation_id FROM transfer_conversation_links WHERE transfer_id=?1",
                params![key.transfer_id.as_slice()],
                |row| row.get(0),
            )
            .optional().map_err(crate::file_db_error)?;
        if let Some(conversation) = pending_conversation {
            if conversation.len() == 16 {
                tx.execute(
                    "UPDATE transfers SET conversation_id=?1
                     WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5
                       AND endpoint_id=?6 AND transfer_id=?7",
                    params![
                        conversation,
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice(),
                    ],
                ).map_err(crate::file_db_error)?;
            }
        }
        repository::record_event(&tx, key, TransferState::List, now_ms)?;
        tx.execute(
            "DELETE FROM transfer_files
             WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
               AND endpoint_id=?5 AND transfer_id=?6",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        for entry in &manifest.entries {
            tx.execute(
                "INSERT INTO transfer_files (
                     local_domain, local_peer, origin_domain, origin_peer, endpoint_id, transfer_id,
                     file_id, path, kind, size, confirmed_end
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0)",
                params![
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice(),
                    entry.file_id,
                    entry.path,
                    entry.kind,
                    entry.size as i64,
                ],
            ).map_err(crate::file_db_error)?;
        }
        tx.commit().map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    pub fn set_transfer_conversation(
        &self,
        key: &TransferKey,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        let key = key.clone();

        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let changed = conn
                .execute(
                    "UPDATE transfers SET conversation_id=?1
                 WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5
                   AND endpoint_id=?6 AND transfer_id=?7",
                    params![
                        conversation_id.map(|id| id.to_vec()),
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice(),
                    ],
                )
                .map_err(|error| FileError::Storage(error.to_string()))?;
            if changed == 0 {
                return Err(FileError::Storage("transfer not found".into()));
            }
            repository::write_conversation_link(conn, key.transfer_id, conversation_id)?;
            Ok(())
        })
    }

    pub fn associate_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: [u8; 16],
    ) -> Result<usize, FileError> {
        if transfer_id.iter().all(|byte| *byte == 0)
            || conversation_id.iter().all(|byte| *byte == 0)
        {
            return Err(FileError::InvalidManifest(
                "zero transfer or conversation_id",
            ));
        }
        self.write(move |conn: &mut Connection| {
            repository::write_conversation_link(conn, transfer_id, Some(conversation_id))?;
            conn.execute(
                "UPDATE transfers SET conversation_id=?1 WHERE transfer_id=?2",
                params![conversation_id.as_slice(), transfer_id.as_slice()],
            )
            .map_err(|error| FileError::Storage(error.to_string()))
        })
    }

    pub fn record_outgoing_failed(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        epoch: u64,
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        if epoch == 0 {
            return Err(FileError::InvalidManifest("zero epoch"));
        }
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        self.create_offer(key, manifest, now_ms)?;
        let key = key.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let tx = conn.unchecked_transaction().map_err(crate::file_db_error)?;
            let changed = tx
                .execute(
                    "UPDATE transfers
             SET state=?1, epoch=?2, computed_final_digest=NULL, final_digest=NULL,
                 commit_phase=NULL, direction='outgoing', resume_id=NULL, ticket=NULL,
                 ticket_expires_ms=0, ticket_consumed=0, ticket_failures=0
             WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6
               AND endpoint_id=?7 AND transfer_id=?8",
                    params![
                        TransferState::Failed.as_str(),
                        epoch as i64,
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice(),
                    ],
                )
                .map_err(crate::file_db_error)?;
            if changed == 0 {
                return Err(FileError::Storage("transfer not found".into()));
            }
            tx.execute(
                "UPDATE file_events SET direction='outgoing' WHERE transfer_id=?1",
                params![key.transfer_id.as_slice()],
            )
            .map_err(crate::file_db_error)?;
            repository::record_event(&tx, key, TransferState::Failed, now_ms)?;
            tx.commit().map_err(crate::file_db_error)?;
            Ok(())
        })
    }

    pub fn save_local_object(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        bytes: &[u8],
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<CommitEcho, FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        let entry = match manifest.entries.as_slice() {
            [entry] if entry.kind == 1 && entry.size == bytes.len() as u64 => entry,
            _ => {
                return Err(FileError::InvalidManifest(
                    "local save requires one regular top-level file",
                ))
            }
        };
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        self.create_offer(key, manifest, now_ms)?;
        self.accept_on(key, now_ms, [0u8; 32])?;
        self.open_data(key)?;
        let block_bytes = manifest.block_bytes as usize;
        for (index, chunk) in bytes.chunks(block_bytes).enumerate() {
            let offset = (index * block_bytes) as u64;
            self.write_block(key, entry.file_id, offset, blake3_32(chunk), chunk.to_vec())?;
        }
        let epoch = self.status(key)?.epoch;
        self.data_end(key, epoch)?;
        self.commit_prepare_at(key, final_digest, now_ms)?;
        self.publish_rename_at(key, now_ms, std::time::Duration::from_secs(60))?;
        self.commit_finish_at(key, now_ms, std::time::Duration::from_secs(60))
    }

    pub fn record_outgoing_saved(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        self.create_offer(key, manifest, now_ms)?;
        let key = key.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let tx = conn.unchecked_transaction().map_err(crate::file_db_error)?;
            let changed = tx
                .execute(
                    "UPDATE transfers
             SET state=?1, epoch=1, computed_final_digest=?2, final_digest=?2,
                 commit_phase='SAVED', direction='outgoing', resume_id=NULL, ticket=NULL,
                 ticket_expires_ms=0, ticket_consumed=0, ticket_failures=0
             WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6
               AND endpoint_id=?7 AND transfer_id=?8",
                    params![
                        TransferState::Saved.as_str(),
                        final_digest.as_slice(),
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice(),
                    ],
                )
                .map_err(crate::file_db_error)?;
            if changed == 0 {
                return Err(FileError::Storage("transfer not found".into()));
            }
            tx.execute(
                "UPDATE file_events SET direction='outgoing' WHERE transfer_id=?1",
                params![key.transfer_id.as_slice()],
            )
            .map_err(crate::file_db_error)?;
            repository::record_event(&tx, key, TransferState::Saved, now_ms)?;
            tx.execute(
                "UPDATE transfer_files SET confirmed_end=size
             WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
               AND endpoint_id=?5 AND transfer_id=?6",
                params![
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice(),
                ],
            )
            .map_err(crate::file_db_error)?;
            tx.commit().map_err(crate::file_db_error)?;
            Ok(())
        })
    }

    pub fn bind_conversation_by_transfer_id(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> Result<usize, FileError> {
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        self.write(move |conn: &mut Connection| {
            let changed = conn
                .execute(
                    "UPDATE transfers SET conversation_id=?1 WHERE transfer_id=?2",
                    params![
                        conversation_id.map(|id| id.to_vec()),
                        transfer_id.as_slice()
                    ],
                )
                .map_err(|error| FileError::Storage(error.to_string()))?;
            if changed > 0 {
                repository::write_conversation_link(conn, transfer_id, conversation_id)?;
            }
            Ok(changed)
        })
    }

    pub fn accept(&self, key: &TransferKey, now_ms: u64) -> Result<(), FileError> {
        self.accept_on(key, now_ms, [0u8; 32])
    }

    pub fn accept_on(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::List {
            return Err(FileError::InvalidState);
        }
        repository::update_state(conn, key, TransferState::Armed, None)?;
        repository::record_event(conn, key, TransferState::Armed, now_ms)?;
        repository::issue_ticket(conn, key, 1, now_ms)?;
        conn.execute(
            "UPDATE transfers SET control_id=?1 WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
            params![
                control_id.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    pub fn ticket(&self, key: &TransferKey) -> Result<[u8; 32], FileError> {
        let key = key.clone();

        self.read(|conn: &Connection| {
            let key = &key;
        let raw: Option<Vec<u8>> = conn
            .query_row(
                "SELECT ticket FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
                params![
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice()
                ],
                |r| r.get(0),
            )
            .optional().map_err(crate::file_db_error)?;
        let raw = raw.ok_or(FileError::InvalidState)?;
        raw.try_into().map_err(|_| FileError::InvalidState)
        })
    }

    pub fn consume_ticket(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        now_ms: u64,
    ) -> Result<(), FileError> {
        self.consume_ticket_on(key, ticket, epoch, now_ms, [0u8; 32])
    }

    pub fn consume_ticket_on(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let key = key.clone();
        let ticket = *ticket;

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        let raw: Option<TicketRowRaw> = conn
            .query_row(
                "SELECT ticket, ticket_expires_ms, ticket_consumed, ticket_failures, control_id FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
                params![
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice()
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional().map_err(crate::file_db_error)?;
        let Some((stored, expires, consumed, failures, owner)) = raw else {
            return Err(FileError::InvalidState);
        };
        let base_ok = row.state == TransferState::Armed
            && row.epoch == epoch
            && stored.as_deref() == Some(ticket.as_slice())
            && consumed == 0
            && owner.as_slice() == control_id.as_slice();
        let expired = base_ok && (now_ms as i64) > expires;
        if !base_ok || expired {
            let failures = failures + 1;
            let consumed = if failures >= 3 { 1 } else { consumed };
            conn.execute(
                "UPDATE transfers SET ticket_failures=?1, ticket_consumed=?2 WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
                params![
                    failures,
                    consumed,
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice()
                ],
            ).map_err(crate::file_db_error)?;
            return Err(if expired {
                FileError::TicketExpired
            } else {
                FileError::TicketInvalid
            });
        }
        conn.execute(
            "UPDATE transfers SET ticket_consumed=1 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    pub fn open_data(&self, key: &TransferKey) -> Result<(), FileError> {
        let key = key.clone();
        let row = {
            let key = key.clone();
            self.read(move |conn: &Connection| {
                repository::load_row(conn, &key)?.ok_or(FileError::InvalidState)
            })?
        };
        if row.state != TransferState::Armed || row.epoch == 0 {
            return Err(FileError::InvalidState);
        }
        let staging = disk::staging_root(&self.root, &key.transfer_id);
        disk::prepare_staging_files(&staging, &row.manifest.entries)?;
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let current = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            if current.state != TransferState::Armed || current.epoch == 0 {
                return Err(FileError::InvalidState);
            }
            repository::update_state(conn, key, TransferState::Writing, None)?;
            Ok(())
        })
    }

    pub fn write_block(
        &self,
        key: &TransferKey,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        let key = key.clone();
        let staging = disk::staging_root(&self.root, &key.transfer_id);
        self.write(move |conn: &mut Connection| {
        let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Writing {
            return Err(FileError::InvalidState);
        }
        let entry = row
            .manifest
            .entries
            .iter()
            .find(|e| e.file_id == file_id)
            .ok_or(FileError::BadBlock("unknown file_id"))?;
        if entry.kind != 1 || entry.size == 0 {
            return Err(FileError::BadBlock("not a non-empty regular file"));
        }
        let block_bytes = u64::from(row.manifest.block_bytes);
        if !offset.is_multiple_of(block_bytes) || data.is_empty() || offset >= entry.size {
            return Err(FileError::BadBlock("offset/length alignment"));
        }
        let end = offset
            .checked_add(data.len() as u64)
            .ok_or(FileError::BadBlock("offset overflow"))?;
        if end > entry.size || end < offset {
            return Err(FileError::BadBlock("block exceeds file size"));
        }
        if end < entry.size && data.len() as u64 != block_bytes {
            return Err(FileError::BadBlock("non-final block must be full"));
        }
        if data.len() as u64 > block_bytes {
            return Err(FileError::BadBlock("block larger than block_bytes"));
        }
        if blake3_32(&data) != digest {
            let errors = row.hash_errors + 1;
            let state = if errors >= 3 {
                TransferState::Failed
            } else {
                TransferState::Paused
            };
            conn.execute(
                "UPDATE transfers SET hash_errors=?1, state=?2 WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
                params![
                    i64::from(errors),
                    state.as_str(),
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice()
                ],
            ).map_err(crate::file_db_error)?;
            return Err(FileError::BlockHashMismatch);
        }
        let confirmed = repository::confirmed_end(conn, key, file_id)?;
        let staging_file = staging.join(&entry.path);
        if offset < confirmed {
            if end > confirmed {
                repository::update_state(conn, key, TransferState::Failed, None)?;
                return Err(FileError::IdConflict);
            }
            let buf = disk::read_existing_block(&staging_file, offset, data.len())?;
            if buf == data {
                return Ok(());
            }
            repository::update_state(conn, key, TransferState::Failed, None)?;
            return Err(FileError::IdConflict);
        }
        if offset > confirmed {
            repository::update_state(conn, key, TransferState::Paused, None)?;
            return Err(FileError::OutOfOrder);
        }
        disk::write_block_file(&staging, &entry.path, offset, &data)?;
        let tx = conn.unchecked_transaction().map_err(crate::file_db_error)?;
        tx.execute(
            "UPDATE transfer_files SET confirmed_end=?1
             WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5
               AND endpoint_id=?6 AND transfer_id=?7 AND file_id=?8",
            params![
                end as i64,
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice(),
                file_id
            ],
        ).map_err(crate::file_db_error)?;
        tx.commit().map_err(crate::file_db_error)?;
        Ok(())

        })
    }

    pub fn begin_check(&self, key: &TransferKey, epoch: u64, now_ms: u64) -> Result<(), FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.epoch != epoch {
            return Err(FileError::StaleEpoch);
        }
        if row.state != TransferState::Writing {
            return Err(FileError::InvalidState);
        }
        repository::update_state(conn, key, TransferState::Check, None)?;
        for entry in row.manifest.regular_entries() {
            let confirmed = repository::confirmed_end(conn, key, entry.file_id)?;
            if confirmed != entry.size {
                repository::update_state(conn, key, TransferState::Paused, None)?;
                return Err(FileError::MissingBlock);
            }
        }
        conn.execute(
            "UPDATE transfers SET check_started_ms=?1 WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
            params![
                now_ms as i64,
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    pub fn complete_check(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<[u8; 32], FileError> {
        let key = key.clone();
        let root = self.root.clone();
        self.write(move |conn: &mut Connection| {
        let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Check {
            return Err(FileError::InvalidState);
        }
        let started: i64 = conn.query_row(
            "SELECT check_started_ms FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
            |r| r.get(0),
        ).map_err(crate::file_db_error)?;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
        if now_ms.saturating_sub(started.max(0) as u64) > timeout_ms {
            repository::update_state(conn, key, TransferState::Paused, None)?;
            return Err(FileError::CheckTimeout);
        }
        let compute_started = std::time::Instant::now();
        let final_digest = match disk::staged_final_digest(&root, &row.manifest) {
            Ok(d) => d,
            Err(e) => {
                repository::update_state(conn, key, TransferState::Paused, None)?;
                return Err(e);
            }
        };
        let elapsed_ms = now_ms
            .saturating_sub(started.max(0) as u64)
            .saturating_add(compute_started.elapsed().as_millis().min(u64::MAX as u128) as u64);
        if elapsed_ms > timeout_ms {
            repository::update_state(conn, key, TransferState::Paused, None)?;
            return Err(FileError::CheckTimeout);
        }
        conn.execute(
            "UPDATE transfers SET state=?1, computed_final_digest=?2, check_started_ms=0 WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
            params![
                TransferState::Ready.as_str(),
                final_digest.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(final_digest)

        })
    }

    pub fn timeout_check(&self, key: &TransferKey) -> Result<(), FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
            let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            if row.state == TransferState::Check {
                repository::update_state(conn, key, TransferState::Paused, None)?;
            }
            Ok(())
        })
    }

    pub fn complete_check_with_digest(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
        final_digest: [u8; 32],
    ) -> Result<(), FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Check {
            return Err(FileError::InvalidState);
        }
        let started: i64 = conn.query_row(
            "SELECT check_started_ms FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
            |r| r.get(0),
        ).map_err(crate::file_db_error)?;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
        if now_ms.saturating_sub(started.max(0) as u64) > timeout_ms {
            repository::update_state(conn, key, TransferState::Paused, None)?;
            return Err(FileError::CheckTimeout);
        }
        conn.execute(
            "UPDATE transfers SET state=?1, computed_final_digest=?2, check_started_ms=0 WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
            params![
                TransferState::Ready.as_str(),
                final_digest.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    pub fn data_end(&self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.begin_check(key, epoch, now_ms)?;
        self.complete_check(key, now_ms, std::time::Duration::from_secs(60))?;
        Ok(())
    }

    pub fn commit_prepare(
        &self,
        key: &TransferKey,
        final_digest: [u8; 32],
    ) -> Result<CommitEcho, FileError> {
        self.commit_prepare_at(key, final_digest, wall_now_ms())
    }

    pub fn commit_prepare_at(
        &self,
        key: &TransferKey,
        final_digest: [u8; 32],
        now_ms: u64,
    ) -> Result<CommitEcho, FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Ready {
            return Err(FileError::InvalidState);
        }
        if row.computed_final_digest != Some(final_digest) {
            repository::update_state(conn, key, TransferState::Failed, None)?;
            return Err(FileError::FinalDigestMismatch);
        }
        conn.execute(
            "UPDATE transfers SET state=?1, final_digest=?2, commit_phase='INTENT', commit_started_ms=?3 WHERE local_domain=?4 AND local_peer=?5 AND origin_domain=?6 AND origin_peer=?7 AND endpoint_id=?8 AND transfer_id=?9",
            params![
                TransferState::Committing.as_str(),
                final_digest.as_slice(),
                now_ms as i64,
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: row.manifest.manifest_id,
            final_digest,
            route_epoch: row.epoch,
        })
        })
    }

    fn publish_inner(
        root: &Path,
        conn: &Connection,
        key: &TransferKey,
        row: &TransferRow,
    ) -> Result<(), FileError> {
        disk::publish_staged(root, &key.transfer_id, &row.manifest)?;
        conn.execute(
            "UPDATE transfers SET commit_phase='PUBLISHED' WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
    }

    pub fn publish_rename(&self, key: &TransferKey) -> Result<(), FileError> {
        self.publish_rename_at(key, wall_now_ms(), std::time::Duration::from_secs(60))
    }

    pub fn publish_rename_at(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<(), FileError> {
        let key = key.clone();
        let root = self.root.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key;
            let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            if row.state != TransferState::Committing
                || row.commit_phase.as_deref() != Some("INTENT")
            {
                return Err(FileError::InvalidState);
            }
            let started = repository::commit_elapsed_ms(conn, key)?;
            let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
            if now_ms.saturating_sub(started) > timeout_ms {
                repository::update_state(conn, key, TransferState::Failed, None)?;
                return Err(FileError::CommitTimeout);
            }
            if let Err(e) = Self::publish_inner(&root, conn, key, &row) {
                if matches!(e, FileError::TargetExists) {
                    repository::update_state(conn, key, TransferState::Failed, None)?;
                }
                return Err(e);
            }
            Ok(())
        })
    }

    pub fn commit_finish(&self, key: &TransferKey) -> Result<CommitEcho, FileError> {
        self.commit_finish_at(key, wall_now_ms(), std::time::Duration::from_secs(60))
    }

    pub fn commit_finish_at(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<CommitEcho, FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        let echo = CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: row.manifest.manifest_id,
            final_digest: row.final_digest.ok_or(FileError::InvalidState)?,
            route_epoch: row.epoch,
        };
        match (row.state, row.commit_phase.as_deref()) {
            (TransferState::Saved, _) => Ok(echo),
            (TransferState::Committing, Some("PUBLISHED")) => {
                let started = repository::commit_elapsed_ms(conn, key)?;
                let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
                if now_ms.saturating_sub(started) > timeout_ms {
                    return Err(FileError::CommitTimeout);
                }
                conn.execute(
                    "UPDATE transfers SET state=?1, commit_phase='SAVED' WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
                    params![
                        TransferState::Saved.as_str(),
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice()
                    ],
                ).map_err(crate::file_db_error)?;
                repository::record_event(conn, key, TransferState::Saved, now_ms)?;
                Ok(echo)
            }
            _ => Err(FileError::InvalidState),
        }
        })
    }

    pub fn recover(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let key = key.clone();
        let root = self.root.clone();
        self.write(move |conn: &mut Connection| {
        let key = &key;
        let Some(row) = repository::load_row(conn, key)? else {
            return Ok(TransferStatus {
                state: TransferState::Unknown,
                epoch: 0,
                final_digest: None,
                reason: None,
            });
        };
        match row.state {
            TransferState::Armed
            | TransferState::Writing
            | TransferState::Check
            | TransferState::Recover
            | TransferState::Ready => {
                repository::update_state(conn, key, TransferState::Paused, None)?;
            }
            TransferState::Committing => match row.commit_phase.as_deref() {
                Some("INTENT") => {
                    if row.final_digest.is_none() {
                        repository::update_state(conn, key, TransferState::Partial, None)?;
                    } else {
                        if !disk::staging_top_exists(
                            &root,
                            &key.transfer_id,
                            &row.manifest,
                        ) {
                            repository::update_state(conn, key, TransferState::Partial, None)?;
                        } else {
                            match disk::staged_final_digest(&root, &row.manifest) {
                                Ok(fd) if row.final_digest == Some(fd) => {
                                    if Self::publish_inner(&root, conn, key, &row).is_err() {
                                        repository::update_state(
                                            conn,
                                            key,
                                            TransferState::Partial,
                                            None,
                                        )?;
                                    } else {
                                        conn.execute(
                                            "UPDATE transfers SET state=?1, commit_phase='SAVED' WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
                                            params![
                                                TransferState::Saved.as_str(),
                                                key.local.domain_id.as_slice(),
                                                key.local.peer_id.as_slice(),
                                                key.origin.domain_id.as_slice(),
                                                key.origin.peer_id.as_slice(),
                                                key.endpoint_id.as_slice(),
                                                key.transfer_id.as_slice()
                                            ],
                                        ).map_err(crate::file_db_error)?;
                                    }
                                }
                                _ => {
                                    repository::update_state(conn, key, TransferState::Partial, None)?;
                                }
                            }
                        }
                    }
                }
                Some("PUBLISHED") => {
                    let state = if disk::output_top_exists(&root, &row.manifest) {
                        conn.execute(
                            "UPDATE transfers SET state=?1, commit_phase='SAVED' WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
                            params![
                                TransferState::Saved.as_str(),
                                key.local.domain_id.as_slice(),
                                key.local.peer_id.as_slice(),
                                key.origin.domain_id.as_slice(),
                                key.origin.peer_id.as_slice(),
                                key.endpoint_id.as_slice(),
                                key.transfer_id.as_slice()
                            ],
                        ).map_err(crate::file_db_error)?;
                        TransferState::Saved
                    } else {
                        repository::update_state(conn, key, TransferState::Partial, None)?;
                        TransferState::Partial
                    };
                    let _ = state;
                }
                _ => {
                    repository::update_state(conn, key, TransferState::Partial, None)?;
                }
            },
            _ => {}
        }
        let updated = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        Ok(TransferStatus {
            state: updated.state,
            epoch: updated.epoch,
            final_digest: updated.final_digest,
            reason: None,
        })

        })
    }

    pub fn pause_on_disconnect(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let key_owned = key.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key_owned;
            let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            if matches!(
                row.state,
                TransferState::Armed
                    | TransferState::Writing
                    | TransferState::Check
                    | TransferState::Recover
                    | TransferState::Ready
            ) {
                repository::update_state(conn, key, TransferState::Paused, None)?;
                repository::record_event(conn, key, TransferState::Paused, wall_now_ms())?;
            }
            Ok(())
        })?;
        self.status(key)
    }

    pub fn cancel(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let key_owned = key.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key_owned;
            let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            match row.state {
                TransferState::List
                | TransferState::Armed
                | TransferState::Writing
                | TransferState::Check
                | TransferState::Recover
                | TransferState::Paused
                | TransferState::Ready => {
                    repository::update_state(conn, key, TransferState::Cancelled, None)?;
                    repository::record_event(conn, key, TransferState::Cancelled, wall_now_ms())?;
                }
                TransferState::Cancelled => {}
                _ => return Err(FileError::InvalidState),
            }
            Ok(())
        })?;
        self.status(key)
    }

    pub fn reject(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let key_owned = key.clone();
        self.write(move |conn: &mut Connection| {
            let key = &key_owned;
            let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
            if row.state != TransferState::List && row.state != TransferState::Rejected {
                return Err(FileError::InvalidState);
            }
            repository::update_state(conn, key, TransferState::Rejected, None)?;
            repository::record_event(conn, key, TransferState::Rejected, wall_now_ms())?;
            Ok(())
        })?;
        self.status(key)
    }

    pub fn manifest(&self, key: &TransferKey) -> Result<FileManifest, FileError> {
        let key = key.clone();
        self.read(|conn: &Connection| {
            let row = repository::load_row(conn, &key)?.ok_or(FileError::InvalidState)?;
            Ok(row.manifest)
        })
    }

    pub fn status(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let key = key.clone();

        self.read(|conn: &Connection| {
            let key = &key;
            let Some(row) = repository::load_row(conn, key)? else {
                return Ok(TransferStatus {
                    state: TransferState::Unknown,
                    epoch: 0,
                    final_digest: None,
                    reason: None,
                });
            };
            Ok(TransferStatus {
                state: row.state,
                epoch: row.epoch,
                final_digest: row.final_digest,
                reason: None,
            })
        })
    }

    pub fn resume(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
    ) -> Result<ResumeInfo, FileError> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.resume_at(key, resume_id, last_epoch, now_ms)
    }

    pub fn resume_at(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
    ) -> Result<ResumeInfo, FileError> {
        self.resume_at_on(key, resume_id, last_epoch, now_ms, [0u8; 32])
    }

    pub fn resume_at_on(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<ResumeInfo, FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let tx = conn
            .transaction()
            .map_err(|e| FileError::Storage(e.to_string()))?;
        let row = repository::load_row(&tx, key)?.ok_or(FileError::InvalidState)?;
        if resume_id.iter().all(|b| *b == 0) {
            return Err(FileError::InvalidState);
        }
        if row.state == TransferState::Recover {
            return Err(FileError::Busy);
        }
        if last_epoch != row.epoch {
            let replay: Option<(i64, i64, String, Vec<u8>)> = tx
                .query_row(
                    "SELECT from_epoch, new_epoch, ranges_json, control_id FROM transfer_resumes
                     WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                       AND endpoint_id=?5 AND transfer_id=?6 AND resume_id=?7",
                    params![
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice(),
                        resume_id.as_slice()
                    ],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| FileError::Storage(e.to_string()))?;
            let Some((from_epoch, new_epoch, ranges_json, owner)) = replay else {
                return Err(FileError::StaleEpoch);
            };
            let ticket_state: (i64, i64, Vec<u8>) = tx
                .query_row(
                    "SELECT ticket_consumed, ticket_expires_ms, control_id FROM transfers
                     WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                       AND endpoint_id=?5 AND transfer_id=?6",
                    params![
                        key.local.domain_id.as_slice(),
                        key.local.peer_id.as_slice(),
                        key.origin.domain_id.as_slice(),
                        key.origin.peer_id.as_slice(),
                        key.endpoint_id.as_slice(),
                        key.transfer_id.as_slice()
                    ],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| FileError::Storage(e.to_string()))?
                .ok_or(FileError::InvalidState)?;
            if from_epoch != last_epoch as i64
                || new_epoch != row.epoch as i64
                || row.state != TransferState::Armed
                || ticket_state.0 != 0
                || now_ms > ticket_state.1 as u64
                || owner.as_slice() != control_id.as_slice()
                || ticket_state.2.as_slice() != control_id.as_slice()
            {
                return Err(FileError::InvalidState);
            }
            let ranges: Vec<(u32, u64, u64)> = serde_json::from_str(&ranges_json)
                .map_err(|e| FileError::Storage(e.to_string()))?;
            return Ok(ResumeInfo {
                resume_id,
                new_epoch: new_epoch as u64,
                ranges,
            });
        }
        if !matches!(
            row.state,
            TransferState::Armed
                | TransferState::Writing
                | TransferState::Paused
                | TransferState::Ready
        ) {
            return Err(FileError::InvalidState);
        }
        let new_epoch = row.epoch + 1;
        let mut ranges = Vec::new();
        for entry in row.manifest.regular_entries() {
            let confirmed = repository::confirmed_end(&tx, key, entry.file_id)?;
            if confirmed < entry.size {
                ranges.push((entry.file_id, confirmed, entry.size));
            }
        }
        let ranges_json =
            serde_json::to_string(&ranges).map_err(|e| FileError::Storage(e.to_string()))?;
        tx.execute(
            "INSERT OR REPLACE INTO transfer_resumes
             (local_domain, local_peer, origin_domain, origin_peer, endpoint_id, transfer_id,
              resume_id, from_epoch, new_epoch, ranges_json, control_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice(),
                resume_id.as_slice(),
                last_epoch as i64,
                new_epoch as i64,
                ranges_json,
                control_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        tx.execute(
            "UPDATE transfers SET state=?1, epoch=?2, resume_id=?3, control_id=?4 WHERE local_domain=?5 AND local_peer=?6 AND origin_domain=?7 AND origin_peer=?8 AND endpoint_id=?9 AND transfer_id=?10",
            params![
                TransferState::Recover.as_str(),
                new_epoch as i64,
                resume_id.as_slice(),
                control_id.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        tx.commit().map_err(|e| FileError::Storage(e.to_string()))?;
        Ok(ResumeInfo {
            resume_id,
            new_epoch,
            ranges,
        })
        })
    }

    pub fn accept_resume(&self, key: &TransferKey) -> Result<(), FileError> {
        self.accept_resume_on(key, wall_now_ms(), [0u8; 32])
    }

    pub fn accept_resume_on(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let key = key.clone();

        self.write(move |conn: &mut Connection| {
            let key = &key;
        let row = repository::load_row(conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Recover {
            return Err(FileError::InvalidState);
        }
        repository::update_state(conn, key, TransferState::Armed, None)?;
        repository::issue_ticket(conn, key, row.epoch, now_ms)?;
        conn.execute(
            "UPDATE transfers SET control_id=?1 WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7",
            params![
                control_id.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
        Ok(())
        })
    }

    fn join_error(error: tokio::task::JoinError) -> FileError {
        FileError::Storage(error.to_string())
    }

    pub async fn status_async(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.status(&key))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn create_offer_async(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        now_ms: u64,
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        let manifest = manifest.clone();
        tokio::task::spawn_blocking(move || manager.create_offer(&key, &manifest, now_ms))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn accept_on_async(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.accept_on(&key, now_ms, control_id))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn ticket_async(&self, key: &TransferKey) -> Result<[u8; 32], FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.ticket(&key))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn pause_on_disconnect_async(
        &self,
        key: &TransferKey,
    ) -> Result<TransferStatus, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.pause_on_disconnect(&key))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn cancel_async(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.cancel(&key))
            .await
            .map_err(Self::join_error)?
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resume_at_on_async(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<ResumeInfo, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || {
            manager.resume_at_on(&key, resume_id, last_epoch, now_ms, control_id)
        })
        .await
        .map_err(Self::join_error)?
    }

    pub async fn begin_check_async(
        &self,
        key: &TransferKey,
        epoch: u64,
        now_ms: u64,
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.begin_check(&key, epoch, now_ms))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn complete_check_with_digest_async(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
        final_digest: [u8; 32],
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || {
            manager.complete_check_with_digest(&key, now_ms, timeout, final_digest)
        })
        .await
        .map_err(Self::join_error)?
    }

    pub async fn timeout_check_async(&self, key: &TransferKey) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.timeout_check(&key))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn commit_prepare_at_async(
        &self,
        key: &TransferKey,
        final_digest: [u8; 32],
        now_ms: u64,
    ) -> Result<CommitEcho, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.commit_prepare_at(&key, final_digest, now_ms))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn publish_rename_at_async(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.publish_rename_at(&key, now_ms, timeout))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn commit_finish_at_async(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<CommitEcho, FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.commit_finish_at(&key, now_ms, timeout))
            .await
            .map_err(Self::join_error)?
    }

    pub async fn accept_resume_on_async(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let manager = self.clone();
        let key = key.clone();
        tokio::task::spawn_blocking(move || manager.accept_resume_on(&key, now_ms, control_id))
            .await
            .map_err(Self::join_error)?
    }
}

impl TransferStore for FileManager {
    fn sanitized_transfers(&self) -> Result<Vec<TransferSummary>, FileError> {
        FileManager::sanitized_transfers(&self.db_path)
    }

    fn list_file_events(&self, limit: usize) -> Result<Vec<FileEvent>, FileError> {
        FileManager::list_file_events(&self.db_path, limit)
    }

    fn bind_conversation_by_transfer_id(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> Result<usize, FileError> {
        FileManager::bind_conversation_by_transfer_id(self, transfer_id, conversation_id)
    }

    fn record_outgoing_saved(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        FileManager::record_outgoing_saved(
            self,
            key,
            manifest,
            final_digest,
            now_ms,
            conversation_id,
        )
    }

    fn record_outgoing_failed(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        epoch: u64,
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        FileManager::record_outgoing_failed(self, key, manifest, epoch, now_ms, conversation_id)
    }

    fn associate_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: [u8; 16],
    ) -> Result<usize, FileError> {
        FileManager::associate_conversation(self, transfer_id, conversation_id)
    }
}

fn spawn_error(error: tokio::task::JoinError) -> FileError {
    FileError::Storage(error.to_string())
}

impl TransferOperations for FileManager {
    fn root(&self) -> &Path {
        FileManager::root(self)
    }

    fn status(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        FileManager::status(self, key)
    }

    fn manifest(&self, key: &TransferKey) -> Result<FileManifest, FileError> {
        FileManager::manifest(self, key)
    }

    fn pause_on_disconnect(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        FileManager::pause_on_disconnect(self, key)
    }

    fn resume_at_on(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<ResumeInfo, FileError> {
        FileManager::resume_at_on(self, key, resume_id, last_epoch, now_ms, control_id)
    }

    fn accept_resume_on(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        FileManager::accept_resume_on(self, key, now_ms, control_id)
    }

    fn consume_ticket_on(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        FileManager::consume_ticket_on(self, key, ticket, epoch, now_ms, control_id)
    }

    fn open_data(&self, key: &TransferKey) -> Result<(), FileError> {
        FileManager::open_data(self, key)
    }

    fn write_block(
        &self,
        key: &TransferKey,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        FileManager::write_block(self, key, file_id, offset, digest, data)
    }

    fn data_end(&self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        FileManager::data_end(self, key, epoch)
    }

    fn save_local_object(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        bytes: &[u8],
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<CommitEcho, FileError> {
        FileManager::save_local_object(
            self,
            key,
            manifest,
            bytes,
            final_digest,
            now_ms,
            conversation_id,
        )
    }

    fn status_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::status(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn manifest_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<FileManifest, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::manifest(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn create_offer_async<'a>(
        &'a self,
        key: &'a TransferKey,
        manifest: &'a FileManifest,
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            let manifest = manifest.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::create_offer(&manager, &key, &manifest, now_ms)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn accept_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::accept_on(&manager, &key, now_ms, control_id)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn ticket_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<[u8; 32], FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::ticket(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn pause_on_disconnect_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::pause_on_disconnect(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn cancel_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::cancel(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn resume_at_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<ResumeInfo, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::resume_at_on(&manager, &key, resume_id, last_epoch, now_ms, control_id)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn begin_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
        epoch: u64,
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::begin_check(&manager, &key, epoch, now_ms)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn complete_check_with_digest_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
        final_digest: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::complete_check_with_digest(
                    &manager,
                    &key,
                    now_ms,
                    timeout,
                    final_digest,
                )
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn timeout_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || FileManager::timeout_check(&manager, &key))
                .await
                .map_err(spawn_error)?
        })
    }

    fn commit_prepare_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        final_digest: [u8; 32],
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::commit_prepare_at(&manager, &key, final_digest, now_ms)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn publish_rename_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::publish_rename_at(&manager, &key, now_ms, timeout)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn commit_finish_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::commit_finish_at(&manager, &key, now_ms, timeout)
            })
            .await
            .map_err(spawn_error)?
        })
    }

    fn accept_resume_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let manager = self.clone();
            let key = key.clone();
            tokio::task::spawn_blocking(move || {
                FileManager::accept_resume_on(&manager, &key, now_ms, control_id)
            })
            .await
            .map_err(spawn_error)?
        })
    }
}

/// Composition-root factory for the SQLite file transfer adapter.
#[derive(Debug, Clone)]
pub struct SqliteTransferFactory {
    db_path: PathBuf,
    root_dir: PathBuf,
}

impl SqliteTransferFactory {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            db_path: data_dir.join(asend_kernel::config::FILES_DB_FILE),
            root_dir: data_dir.join(asend_kernel::config::FILES_ROOT_DIR),
        }
    }

    pub fn from_paths(db_path: PathBuf, root_dir: PathBuf) -> Self {
        Self { db_path, root_dir }
    }
}

impl TransferFactory for SqliteTransferFactory {
    fn open_store(&self) -> Result<Arc<dyn TransferStore>, FileError> {
        Ok(Arc::new(FileManager::open(&self.db_path, &self.root_dir)?))
    }

    fn open_operations(&self) -> Result<Arc<dyn TransferOperations>, FileError> {
        Ok(Arc::new(FileManager::open(&self.db_path, &self.root_dir)?))
    }
}
