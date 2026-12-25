use std::path::Path;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use asend_core::files::disk;
use asend_kernel::config::{
    DEFAULT_STORAGE_BUSY_TIMEOUT, DEFAULT_STORAGE_QUEUE_CAPACITY, FILES_SCHEMA_VERSION,
};
use asend_kernel::Subject;
use asend_kernel::*;

use crate::schema::{self, SchemaError};
use crate::sqlite_io::{SqliteQueueError, SqliteReader, SqliteWriter};

pub(super) const DEFAULT_QUEUE_CAPACITY: usize = DEFAULT_STORAGE_QUEUE_CAPACITY;

pub(super) struct TransferRow {
    pub(super) manifest: FileManifest,
    pub(super) state: TransferState,
    pub(super) epoch: u64,
    pub(super) hash_errors: u32,
    pub(super) computed_final_digest: Option<[u8; 32]>,
    pub(super) final_digest: Option<[u8; 32]>,
    pub(super) commit_phase: Option<String>,
}

pub(super) type TransferRowRaw = (
    String,
    String,
    i64,
    i64,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<String>,
);

pub(super) type TicketRowRaw = (Option<Vec<u8>>, i64, i64, i64, Vec<u8>);

pub(super) struct FileDatabase {
    writer: SqliteWriter,
    reader: SqliteReader,
}

impl FileDatabase {
    pub(super) fn open(db_path: &Path, capacity: usize) -> Result<Self, FileError> {
        disk::ensure_parent(db_path)?;
        let mut conn = Connection::open(db_path).map_err(|e| FileError::Storage(e.to_string()))?;
        conn.busy_timeout(DEFAULT_STORAGE_BUSY_TIMEOUT)
            .map_err(|e| FileError::Storage(e.to_string()))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(|e| FileError::Storage(e.to_string()))?;
        schema::initialize_fresh(
            &mut conn,
            FILES_SCHEMA_VERSION,
            FILE_SCHEMA_SQL,
            FILE_TABLES,
        )
        .map_err(map_schema_error)?;
        let reader = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| FileError::Storage(e.to_string()))?;
        reader
            .busy_timeout(DEFAULT_STORAGE_BUSY_TIMEOUT)
            .map_err(|e| FileError::Storage(e.to_string()))?;
        reader
            .execute_batch("PRAGMA query_only=ON;")
            .map_err(|e| FileError::Storage(e.to_string()))?;
        schema::verify_existing(&reader, FILES_SCHEMA_VERSION, FILE_TABLES)
            .map_err(map_schema_error)?;
        let writer = SqliteWriter::spawn(conn, capacity).map_err(FileError::Storage)?;
        Ok(Self {
            writer,
            reader: SqliteReader::new(reader),
        })
    }

    pub(super) fn write<T, F>(&self, operation: F) -> Result<T, FileError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, FileError> + Send + 'static,
    {
        self.writer.execute(operation).map_err(|error| match error {
            SqliteQueueError::Busy => FileError::Busy,
            SqliteQueueError::Closed => FileError::Storage("write worker is closed".to_string()),
            SqliteQueueError::Operation(error) => error,
        })
    }

    pub(super) fn read<T, F>(&self, operation: F) -> Result<T, FileError>
    where
        F: FnOnce(&Connection) -> Result<T, FileError>,
    {
        self.reader.execute(operation)
    }
}

const FILE_SCHEMA_SQL: &str = "
CREATE TABLE transfers (
    local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
    origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
    endpoint_id BLOB NOT NULL, transfer_id BLOB NOT NULL,
    manifest_json TEXT NOT NULL, state TEXT NOT NULL,
    epoch INTEGER NOT NULL, hash_errors INTEGER NOT NULL,
    computed_final_digest BLOB, final_digest BLOB,
    commit_phase TEXT, resume_id BLOB,
    ticket BLOB, ticket_expires_ms INTEGER NOT NULL DEFAULT 0,
    ticket_consumed INTEGER NOT NULL DEFAULT 0,
    ticket_failures INTEGER NOT NULL DEFAULT 0,
    check_started_ms INTEGER NOT NULL DEFAULT 0,
    commit_started_ms INTEGER NOT NULL DEFAULT 0,
    control_id BLOB NOT NULL DEFAULT X'0000000000000000000000000000000000000000000000000000000000000000',
    conversation_id BLOB,
    direction TEXT NOT NULL DEFAULT 'incoming',
    PRIMARY KEY (
        local_domain, local_peer, origin_domain, origin_peer,
        endpoint_id, transfer_id
    )
);
CREATE TABLE file_events (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_id BLOB NOT NULL,
    conversation_id BLOB,
    direction TEXT NOT NULL,
    state TEXT NOT NULL,
    at_ms INTEGER NOT NULL
);
CREATE TABLE transfer_conversation_links (
    transfer_id BLOB PRIMARY KEY,
    conversation_id BLOB NOT NULL
);
CREATE TABLE transfer_resumes (
    local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
    origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
    endpoint_id BLOB NOT NULL, transfer_id BLOB NOT NULL,
    resume_id BLOB NOT NULL, from_epoch INTEGER NOT NULL,
    new_epoch INTEGER NOT NULL, ranges_json TEXT NOT NULL,
    control_id BLOB NOT NULL DEFAULT X'0000000000000000000000000000000000000000000000000000000000000000',
    PRIMARY KEY (
        local_domain, local_peer, origin_domain, origin_peer,
        endpoint_id, transfer_id, resume_id
    )
);
CREATE TABLE transfer_files (
    local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
    origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
    endpoint_id BLOB NOT NULL, transfer_id BLOB NOT NULL,
    file_id INTEGER NOT NULL, path TEXT NOT NULL,
    kind INTEGER NOT NULL, size INTEGER NOT NULL,
    confirmed_end INTEGER NOT NULL,
    PRIMARY KEY (
        local_domain, local_peer, origin_domain, origin_peer,
        endpoint_id, transfer_id, file_id
    )
);
";

const FILE_TABLES: &[&str] = &[
    "transfers",
    "file_events",
    "transfer_conversation_links",
    "transfer_resumes",
    "transfer_files",
];

fn map_schema_error(error: SchemaError) -> FileError {
    match error {
        SchemaError::Sqlite(error) => FileError::Storage(error),
        SchemaError::Unsupported { found, expected } => {
            FileError::SchemaUnsupported { found, expected }
        }
        SchemaError::MissingTable(table) => {
            FileError::Storage(format!("invalid schema: missing table {table}"))
        }
    }
}

pub(super) fn write_conversation_link(
    conn: &Connection,
    transfer_id: [u8; 16],
    conversation_id: Option<[u8; 16]>,
) -> Result<(), FileError> {
    match conversation_id {
        Some(conversation_id) => {
            conn.execute(
                    "INSERT INTO transfer_conversation_links (transfer_id, conversation_id)
                     VALUES (?1, ?2)
                     ON CONFLICT(transfer_id) DO UPDATE SET conversation_id=excluded.conversation_id",
                    params![transfer_id.as_slice(), conversation_id.as_slice()],
                )
                .map_err(|error| FileError::Storage(error.to_string()))?;
        }
        None => {
            conn.execute(
                "DELETE FROM transfer_conversation_links WHERE transfer_id=?1",
                params![transfer_id.as_slice()],
            )
            .map_err(|error| FileError::Storage(error.to_string()))?;
        }
    }
    Ok(())
}

pub(super) fn load_row(
    conn: &Connection,
    key: &TransferKey,
) -> Result<Option<TransferRow>, FileError> {
    let row: Option<TransferRowRaw> = conn
        .query_row(
            "SELECT manifest_json, state, epoch, hash_errors, computed_final_digest,
                        final_digest, commit_phase
                 FROM transfers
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
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()
        .map_err(crate::file_db_error)?;
    let Some((manifest_json, state, epoch, hash_errors, computed, final_digest, commit_phase)) =
        row
    else {
        return Ok(None);
    };
    let manifest: FileManifest =
        serde_json::from_str(&manifest_json).map_err(|e| FileError::Storage(e.to_string()))?;
    let to32 = |v: Option<Vec<u8>>| -> Option<[u8; 32]> { v.and_then(|b| b.try_into().ok()) };
    Ok(Some(TransferRow {
        manifest,
        state: TransferState::parse(&state)?,
        epoch: epoch as u64,
        hash_errors: hash_errors as u32,
        computed_final_digest: to32(computed),
        final_digest: to32(final_digest),
        commit_phase,
    }))
}

pub(super) fn update_state(
    conn: &Connection,
    key: &TransferKey,
    state: TransferState,
    extra_sql: Option<&str>,
) -> Result<(), FileError> {
    let sql = match extra_sql {
            Some(extra) => format!(
                "UPDATE transfers SET state=?1, {extra} WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7"
            ),
            None => "UPDATE transfers SET state=?1 WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5 AND endpoint_id=?6 AND transfer_id=?7".to_string(),
        };
    conn.execute(
        &sql,
        params![
            state.as_str(),
            key.local.domain_id.as_slice(),
            key.local.peer_id.as_slice(),
            key.origin.domain_id.as_slice(),
            key.origin.peer_id.as_slice(),
            key.endpoint_id.as_slice(),
            key.transfer_id.as_slice()
        ],
    )
    .map_err(crate::file_db_error)?;
    Ok(())
}

pub(super) fn confirmed_end(
    conn: &Connection,
    key: &TransferKey,
    file_id: u32,
) -> Result<u64, FileError> {
    let end: Option<i64> = conn
        .query_row(
            "SELECT confirmed_end FROM transfer_files
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND endpoint_id=?5 AND transfer_id=?6 AND file_id=?7",
            params![
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice(),
                file_id
            ],
            |r| r.get(0),
        )
        .optional()
        .map_err(crate::file_db_error)?;
    Ok(end.unwrap_or(0) as u64)
}

pub(super) fn record_event(
    conn: &Connection,
    key: &TransferKey,
    state: TransferState,
    at_ms: u64,
) -> Result<(), FileError> {
    conn.execute(
        "INSERT INTO file_events (transfer_id, conversation_id, direction, state, at_ms)
             SELECT transfer_id, conversation_id, direction, ?1, ?2
             FROM transfers
             WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6
               AND endpoint_id=?7 AND transfer_id=?8",
        params![
            state.as_str(),
            at_ms.min(i64::MAX as u64) as i64,
            key.local.domain_id.as_slice(),
            key.local.peer_id.as_slice(),
            key.origin.domain_id.as_slice(),
            key.origin.peer_id.as_slice(),
            key.endpoint_id.as_slice(),
            key.transfer_id.as_slice(),
        ],
    )
    .map_err(crate::file_db_error)?;
    Ok(())
}

pub(super) fn issue_ticket(
    conn: &Connection,
    key: &TransferKey,
    epoch: u64,
    now_ms: u64,
) -> Result<[u8; 32], FileError> {
    let mut ticket = [0u8; 32];
    getrandom::fill(&mut ticket).map_err(|e| FileError::Io(e.to_string()))?;
    conn.execute(
            "UPDATE transfers SET ticket=?1, ticket_expires_ms=?2, ticket_consumed=0, ticket_failures=0, epoch=?3 WHERE local_domain=?4 AND local_peer=?5 AND origin_domain=?6 AND origin_peer=?7 AND endpoint_id=?8 AND transfer_id=?9",
            params![
                ticket.as_slice(),
                (now_ms + 60_000) as i64,
                epoch as i64,
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        ).map_err(crate::file_db_error)?;
    Ok(ticket)
}

pub(super) fn commit_elapsed_ms(conn: &Connection, key: &TransferKey) -> Result<u64, FileError> {
    let started: i64 = conn.query_row(
            "SELECT commit_started_ms FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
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
    Ok(started.max(0) as u64)
}

pub(super) fn sanitized_transfers(db_path: &Path) -> Result<Vec<TransferSummary>, FileError> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| FileError::Storage(error.to_string()))?;
    conn.execute_batch("PRAGMA busy_timeout=0; PRAGMA query_only=ON;")
        .map_err(|error| FileError::Storage(error.to_string()))?;
    schema::verify_existing(&conn, FILES_SCHEMA_VERSION, FILE_TABLES).map_err(map_schema_error)?;
    let mut stmt = conn
        .prepare(
            "SELECT local_domain, local_peer, origin_domain, origin_peer,
                        endpoint_id, transfer_id, manifest_json, state, epoch,
                        final_digest, resume_id, conversation_id, direction
                 FROM transfers
                 ORDER BY local_domain, local_peer, origin_domain, origin_peer, transfer_id",
        )
        .map_err(|error| FileError::Storage(error.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Vec<u8>>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, Vec<u8>>(4)?,
                row.get::<_, Vec<u8>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, Option<Vec<u8>>>(9)?,
                row.get::<_, Option<Vec<u8>>>(10)?,
                row.get::<_, Option<Vec<u8>>>(11)?,
                row.get::<_, String>(12)?,
            ))
        })
        .map_err(|error| FileError::Storage(error.to_string()))?;
    let mut summaries = Vec::new();
    for row in rows {
        let (
            local_d,
            local_p,
            origin_d,
            origin_p,
            endpoint,
            transfer_id,
            manifest_json,
            state,
            epoch,
            final_digest,
            resume_id,
            conversation_id,
            direction,
        ) = row.map_err(|error| FileError::Storage(error.to_string()))?;
        let manifest: FileManifest = serde_json::from_str(&manifest_json)
            .map_err(|error| FileError::Storage(format!("corrupt manifest: {error}")))?;
        let state = TransferState::parse(&state)?;
        let final_digest: Option<[u8; 32]> = final_digest
            .as_deref()
            .and_then(|digest| digest.try_into().ok());
        let final_digest_present = final_digest.is_some();
        let saved_evidence = state == TransferState::Saved && final_digest_present;
        summaries.push(TransferSummary {
            local: Subject::new(
                local_d
                    .try_into()
                    .map_err(|_| FileError::Storage("bad local domain".into()))?,
                local_p
                    .try_into()
                    .map_err(|_| FileError::Storage("bad local peer".into()))?,
            ),
            origin: Subject::new(
                origin_d
                    .try_into()
                    .map_err(|_| FileError::Storage("bad origin domain".into()))?,
                origin_p
                    .try_into()
                    .map_err(|_| FileError::Storage("bad origin peer".into()))?,
            ),
            endpoint_id: endpoint
                .try_into()
                .map_err(|_| FileError::Storage("bad endpoint".into()))?,
            transfer_id: transfer_id
                .try_into()
                .map_err(|_| FileError::Storage("bad transfer id".into()))?,
            direction,
            state,
            epoch: epoch
                .try_into()
                .map_err(|_| FileError::Storage("bad epoch".into()))?,
            file_count: manifest.entries.len(),
            total_bytes: manifest.total_bytes,
            final_digest_present,
            final_digest,
            saved_evidence,
            checkpoint_present: resume_id.is_some(),
            conversation_id: conversation_id
                .map(|bytes| {
                    bytes
                        .try_into()
                        .map_err(|_| FileError::Storage("bad conversation_id".into()))
                })
                .transpose()?,
        });
    }
    Ok(summaries)
}

pub(super) fn list_file_events(db_path: &Path, limit: usize) -> Result<Vec<FileEvent>, FileError> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| FileError::Storage(error.to_string()))?;
    conn.execute_batch("PRAGMA busy_timeout=0; PRAGMA query_only=ON;")
        .map_err(|error| FileError::Storage(error.to_string()))?;
    schema::verify_existing(&conn, FILES_SCHEMA_VERSION, FILE_TABLES).map_err(map_schema_error)?;
    let limit = i64::try_from(limit.clamp(1, 200)).unwrap_or(100);
    let mut stmt = conn
        .prepare(
            "SELECT event_id, transfer_id, conversation_id, direction, state, at_ms
                 FROM file_events ORDER BY event_id DESC LIMIT ?1",
        )
        .map_err(|error| FileError::Storage(error.to_string()))?;
    let rows = stmt
        .query_map([limit], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(|error| FileError::Storage(error.to_string()))?;
    let mut events = Vec::new();
    for row in rows {
        let (event_id, transfer_id, conversation_id, direction, state, at_ms) =
            row.map_err(|error| FileError::Storage(error.to_string()))?;
        events.push(FileEvent {
            event_id,
            transfer_id: transfer_id
                .try_into()
                .map_err(|_| FileError::Storage("bad event transfer id".into()))?,
            conversation_id: conversation_id
                .map(|bytes| {
                    bytes
                        .try_into()
                        .map_err(|_| FileError::Storage("bad event conversation id".into()))
                })
                .transpose()?,
            direction,
            state,
            at_ms: at_ms.max(0) as u64,
        });
    }
    Ok(events)
}
