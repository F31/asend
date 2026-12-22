use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::load::LoadError;
use crate::storage::Subject;

const MAX_COUNT: usize = 120_000;
const MAX_TOTAL_BYTES: u64 = 1_099_511_627_776; // 1 TiB
const MAX_BLOCK_BYTES: u32 = 4_194_304;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    InvalidManifest(&'static str),
    BadBlock(&'static str),
    OutOfOrder,
    BlockHashMismatch,
    IdConflict,
    MissingBlock,
    InvalidState,
    StaleEpoch,
    FinalDigestMismatch,
    TargetExists,
    TicketInvalid,
    Load(LoadError),
    Tls(String),
    Storage(String),
    Io(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidManifest(e) => write!(f, "invalid manifest: {e}"),
            Self::BadBlock(e) => write!(f, "invalid block: {e}"),
            Self::OutOfOrder => f.write_str("OUT_OF_ORDER"),
            Self::BlockHashMismatch => f.write_str("BLOCK_HASH_MISMATCH"),
            Self::IdConflict => f.write_str("ID_CONFLICT"),
            Self::MissingBlock => f.write_str("MISSING_BLOCK"),
            Self::InvalidState => f.write_str("INVALID_STATE"),
            Self::StaleEpoch => f.write_str("STALE_EPOCH"),
            Self::FinalDigestMismatch => f.write_str("FINAL_DIGEST_MISMATCH"),
            Self::TargetExists => f.write_str("target already exists"),
            Self::TicketInvalid => f.write_str("transfer ticket invalid/expired/consumed"),
            Self::Load(e) => write!(f, "load control: {e}"),
            Self::Tls(e) => write!(f, "data channel tls error: {e}"),
            Self::Storage(e) => write!(f, "file storage error: {e}"),
            Self::Io(e) => write!(f, "file io error: {e}"),
        }
    }
}

impl std::error::Error for FileError {}

impl From<LoadError> for FileError {
    fn from(value: LoadError) -> Self {
        Self::Load(value)
    }
}

impl From<rusqlite::Error> for FileError {
    fn from(v: rusqlite::Error) -> Self {
        Self::Storage(v.to_string())
    }
}

pub fn blake3_32(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

pub fn compute_final_digest(manifest_id: &[u8; 32], regular_file_digests: &[[u8; 32]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(manifest_id);
    for digest in regular_file_digests {
        hasher.update(digest);
    }
    *hasher.finalize().as_bytes()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub file_id: u32,
    pub path: String,
    pub size: u64,
    pub kind: u32,
}

impl ManifestEntry {
    pub fn new(file_id: u32, path: &str, size: u64, kind: u32) -> Result<Self, FileError> {
        validate_path(path)?;
        Ok(Self {
            file_id,
            path: path.to_string(),
            size,
            kind,
        })
    }

    fn encode_body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        encode_varint_field(1, u64::from(self.file_id), &mut out);
        encode_bytes_field(2, self.path.as_bytes(), &mut out);
        encode_varint_field(3, self.size, &mut out);
        encode_varint_field(4, u64::from(self.kind), &mut out);
        out
    }
}

fn validate_path(path: &str) -> Result<(), FileError> {
    if path.is_empty()
        || path.len() > 4096
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains('\\')
        || path.contains('\0')
    {
        return Err(FileError::InvalidManifest("invalid path"));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(FileError::InvalidManifest("invalid path segment"));
        }
    }
    Ok(())
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn encode_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3 | 2), out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn encode_varint_field(field: u32, value: u64, out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3), out);
    encode_varint(value, out);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileManifest {
    pub transfer_id: [u8; 16],
    pub block_bytes: u32,
    pub entries: Vec<ManifestEntry>,
    pub manifest_id: [u8; 32],
    pub total_bytes: u64,
}

impl FileManifest {
    pub fn build(
        transfer_id: [u8; 16],
        block_bytes: u32,
        entries: Vec<ManifestEntry>,
    ) -> Result<Self, FileError> {
        if transfer_id.iter().all(|b| *b == 0) {
            return Err(FileError::InvalidManifest("zero transfer_id"));
        }
        if block_bytes == 0 || block_bytes > MAX_BLOCK_BYTES {
            return Err(FileError::InvalidManifest("block_bytes out of range"));
        }
        if entries.is_empty() || entries.len() > MAX_COUNT {
            return Err(FileError::InvalidManifest("entry count out of range"));
        }
        let top = &entries[0];
        if entries.len() > 1 && top.kind != 2 {
            return Err(FileError::InvalidManifest(
                "multiple entries require root directory",
            ));
        }
        if top.kind == 1 && entries.len() != 1 {
            return Err(FileError::InvalidManifest("single top-level file only"));
        }
        let mut total_bytes: u64 = 0;
        for (i, entry) in entries.iter().enumerate() {
            validate_path(&entry.path)?;
            if entry.file_id != (i as u32) + 1 {
                return Err(FileError::InvalidManifest(
                    "file_id must be contiguous from 1",
                ));
            }
            if entry.kind != 1 && entry.kind != 2 {
                return Err(FileError::InvalidManifest("kind must be 1 or 2"));
            }
            if entry.kind == 2 && entry.size != 0 {
                return Err(FileError::InvalidManifest("directory size must be 0"));
            }
            if i > 0 {
                if entries[i - 1].path.as_bytes() >= entry.path.as_bytes() {
                    return Err(FileError::InvalidManifest("entries must be sorted by path"));
                }
                let prefix = format!("{}/", top.path);
                if !entry.path.starts_with(&prefix) {
                    return Err(FileError::InvalidManifest("entries must share single root"));
                }
                if let Some(idx) = entry.path.rfind('/') {
                    let parent = &entry.path[..idx];
                    let parent_ok = entries[..i].iter().any(|e| e.path == parent && e.kind == 2);
                    if !parent_ok {
                        return Err(FileError::InvalidManifest(
                            "explicit parent directory missing",
                        ));
                    }
                }
            }
            if entry.kind == 1 {
                total_bytes = total_bytes
                    .checked_add(entry.size)
                    .ok_or(FileError::InvalidManifest("total_bytes overflow"))?;
                if total_bytes > MAX_TOTAL_BYTES {
                    return Err(FileError::InvalidManifest("total_bytes exceeds 1 TiB"));
                }
            }
        }
        let mut hasher = blake3::Hasher::new();
        for entry in &entries {
            let body = entry.encode_body();
            let len = u32::try_from(body.len())
                .map_err(|_| FileError::InvalidManifest("entry too large"))?;
            hasher.update(&len.to_be_bytes());
            hasher.update(&body);
        }
        let manifest_id = *hasher.finalize().as_bytes();
        Ok(Self {
            transfer_id,
            block_bytes,
            entries,
            manifest_id,
            total_bytes,
        })
    }

    fn regular_entries(&self) -> Vec<&ManifestEntry> {
        self.entries.iter().filter(|e| e.kind == 1).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TransferKey {
    pub local: Subject,
    pub origin: Subject,
    pub endpoint_id: [u8; 32],
    pub transfer_id: [u8; 16],
}

impl TransferKey {
    pub fn new(
        local: Subject,
        origin: Subject,
        endpoint_id: [u8; 32],
        transfer_id: [u8; 16],
    ) -> Self {
        Self {
            local,
            origin,
            endpoint_id,
            transfer_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferState {
    Unknown,
    List,
    Armed,
    Writing,
    Check,
    Recover,
    Ready,
    Committing,
    Saved,
    Paused,
    Rejected,
    Cancelled,
    Failed,
    Partial,
}

impl TransferState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::List => "LIST",
            Self::Armed => "ARMED",
            Self::Writing => "WRITING",
            Self::Check => "CHECK",
            Self::Recover => "RECOVER",
            Self::Ready => "READY",
            Self::Committing => "COMMITTING",
            Self::Saved => "SAVED",
            Self::Paused => "PAUSED",
            Self::Rejected => "REJECTED",
            Self::Cancelled => "CANCELLED",
            Self::Failed => "FAILED",
            Self::Partial => "PARTIAL",
        }
    }

    fn parse(text: &str) -> Result<Self, FileError> {
        Ok(match text {
            "LIST" => Self::List,
            "ARMED" => Self::Armed,
            "WRITING" => Self::Writing,
            "CHECK" => Self::Check,
            "RECOVER" => Self::Recover,
            "READY" => Self::Ready,
            "COMMITTING" => Self::Committing,
            "SAVED" => Self::Saved,
            "PAUSED" => Self::Paused,
            "REJECTED" => Self::Rejected,
            "CANCELLED" => Self::Cancelled,
            "FAILED" => Self::Failed,
            "PARTIAL" => Self::Partial,
            other => return Err(FileError::Storage(format!("unknown state {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferStatus {
    pub state: TransferState,
    pub epoch: u64,
    pub final_digest: Option<[u8; 32]>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitEcho {
    pub transfer_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub route_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeInfo {
    pub resume_id: [u8; 16],
    pub new_epoch: u64,
    pub ranges: Vec<(u32, u64, u64)>,
}

struct TransferRow {
    manifest: FileManifest,
    state: TransferState,
    epoch: u64,
    hash_errors: u32,
    computed_final_digest: Option<[u8; 32]>,
    final_digest: Option<[u8; 32]>,
    commit_phase: Option<String>,
}

type TransferRowRaw = (
    String,
    String,
    i64,
    i64,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<String>,
);

pub struct FileManager {
    conn: Mutex<Connection>,
    root: PathBuf,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl FileManager {
    pub fn open(db_path: &Path, root_dir: &Path) -> Result<Self, FileError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
            }
        }
        fs::create_dir_all(root_dir.join("staging")).map_err(|e| FileError::Io(e.to_string()))?;
        fs::create_dir_all(root_dir.join("output")).map_err(|e| FileError::Io(e.to_string()))?;
        let conn = Connection::open(db_path).map_err(|e| FileError::Storage(e.to_string()))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             PRAGMA busy_timeout=0;
             CREATE TABLE IF NOT EXISTS transfers (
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
                 PRIMARY KEY (
                     local_domain, local_peer, origin_domain, origin_peer,
                     endpoint_id, transfer_id
                 )
             );
             CREATE TABLE IF NOT EXISTS transfer_files (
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
             );",
        )
        .map_err(|e| FileError::Storage(e.to_string()))?;
        Ok(Self {
            conn: Mutex::new(conn),
            root: root_dir.to_path_buf(),
        })
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, FileError> {
        self.conn
            .lock()
            .map_err(|_| FileError::Storage("lock poisoned".into()))
    }

    fn staging_root(&self, transfer_id: &[u8; 16]) -> PathBuf {
        self.root.join("staging").join(hex(transfer_id))
    }

    fn output_root(&self) -> PathBuf {
        self.root.join("output")
    }

    fn load_row(conn: &Connection, key: &TransferKey) -> Result<Option<TransferRow>, FileError> {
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
            .optional()?;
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

    fn update_state(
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
        )?;
        Ok(())
    }

    fn confirmed_end(conn: &Connection, key: &TransferKey, file_id: u32) -> Result<u64, FileError> {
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
            .optional()?;
        Ok(end.unwrap_or(0) as u64)
    }

    pub fn create_offer(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        _now_ms: u64,
    ) -> Result<(), FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        let manifest_json =
            serde_json::to_string(manifest).map_err(|e| FileError::Storage(e.to_string()))?;
        let conn = self.lock()?;
        let tx = conn.unchecked_transaction()?;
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
        )?;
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
        )?;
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
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn issue_ticket(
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
        )?;
        Ok(ticket)
    }

    pub fn accept(&self, key: &TransferKey, now_ms: u64) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::List {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Armed, None)?;
        Self::issue_ticket(&conn, key, 1, now_ms)?;
        Ok(())
    }

    pub fn ticket(&self, key: &TransferKey) -> Result<[u8; 32], FileError> {
        let conn = self.lock()?;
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
            .optional()?;
        let raw = raw.ok_or(FileError::InvalidState)?;
        raw.try_into().map_err(|_| FileError::InvalidState)
    }

    pub fn consume_ticket(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        now_ms: u64,
    ) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        let raw: Option<(Option<Vec<u8>>, i64, i64, i64)> = conn
            .query_row(
                "SELECT ticket, ticket_expires_ms, ticket_consumed, ticket_failures FROM transfers WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4 AND endpoint_id=?5 AND transfer_id=?6",
                params![
                    key.local.domain_id.as_slice(),
                    key.local.peer_id.as_slice(),
                    key.origin.domain_id.as_slice(),
                    key.origin.peer_id.as_slice(),
                    key.endpoint_id.as_slice(),
                    key.transfer_id.as_slice()
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((stored, expires, consumed, failures)) = raw else {
            return Err(FileError::InvalidState);
        };
        let ok = row.state == TransferState::Armed
            && row.epoch == epoch
            && stored.as_deref() == Some(ticket.as_slice())
            && consumed == 0
            && (now_ms as i64) <= expires;
        if !ok {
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
            )?;
            return Err(FileError::TicketInvalid);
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
        )?;
        Ok(())
    }

    pub fn open_data(&self, key: &TransferKey) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Armed || row.epoch == 0 {
            return Err(FileError::InvalidState);
        }
        let staging = self.staging_root(&key.transfer_id);
        for entry in &row.manifest.entries {
            let path = staging.join(&entry.path);
            if entry.kind == 2 {
                fs::create_dir_all(&path).map_err(|e| FileError::Io(e.to_string()))?;
            } else if entry.size == 0 {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
                }
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(false)
                    .open(&path)
                    .map_err(|e| FileError::Io(e.to_string()))?;
            }
        }
        Self::update_state(&conn, key, TransferState::Writing, None)?;
        Ok(())
    }

    pub fn write_block(
        &self,
        key: &TransferKey,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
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
            )?;
            return Err(FileError::BlockHashMismatch);
        }
        let confirmed = Self::confirmed_end(&conn, key, file_id)?;
        let staging_file = self.staging_root(&key.transfer_id).join(&entry.path);
        if offset < confirmed {
            if end > confirmed {
                Self::update_state(&conn, key, TransferState::Failed, None)?;
                return Err(FileError::IdConflict);
            }
            let mut buf = vec![0u8; data.len()];
            let mut f = fs::File::open(&staging_file).map_err(|e| FileError::Io(e.to_string()))?;
            f.seek(SeekFrom::Start(offset))
                .map_err(|e| FileError::Io(e.to_string()))?;
            f.read_exact(&mut buf)
                .map_err(|e| FileError::Io(e.to_string()))?;
            if buf == data {
                return Ok(());
            }
            Self::update_state(&conn, key, TransferState::Failed, None)?;
            return Err(FileError::IdConflict);
        }
        if offset > confirmed {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
            return Err(FileError::OutOfOrder);
        }
        if let Some(parent) = staging_file.parent() {
            fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
        }
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&staging_file)
            .map_err(|e| FileError::Io(e.to_string()))?;
        f.seek(SeekFrom::Start(offset))
            .map_err(|e| FileError::Io(e.to_string()))?;
        f.write_all(&data)
            .map_err(|e| FileError::Io(e.to_string()))?;
        f.sync_data().map_err(|e| FileError::Io(e.to_string()))?;
        let tx = conn.unchecked_transaction()?;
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
        )?;
        tx.commit()?;
        Ok(())
    }

    fn compute_staged_final_digest(&self, manifest: &FileManifest) -> Result<[u8; 32], FileError> {
        let staging = self.staging_root(&manifest.transfer_id);
        let mut digests = Vec::new();
        for entry in manifest.regular_entries() {
            let path = staging.join(&entry.path);
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(_) if entry.size == 0 => Vec::new(),
                Err(_) => return Err(FileError::MissingBlock),
            };
            if bytes.len() as u64 != entry.size {
                return Err(FileError::MissingBlock);
            }
            digests.push(blake3_32(&bytes));
        }
        Ok(compute_final_digest(&manifest.manifest_id, &digests))
    }

    pub fn data_end(&self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.epoch != epoch {
            return Err(FileError::StaleEpoch);
        }
        if row.state != TransferState::Writing {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Check, None)?;
        for entry in row.manifest.regular_entries() {
            let confirmed = Self::confirmed_end(&conn, key, entry.file_id)?;
            if confirmed != entry.size {
                Self::update_state(&conn, key, TransferState::Paused, None)?;
                return Err(FileError::MissingBlock);
            }
        }
        let final_digest = match self.compute_staged_final_digest(&row.manifest) {
            Ok(d) => d,
            Err(e) => {
                Self::update_state(&conn, key, TransferState::Paused, None)?;
                return Err(e);
            }
        };
        conn.execute(
            "UPDATE transfers SET state=?1, computed_final_digest=?2 WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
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
        )?;
        Ok(())
    }

    pub fn commit_prepare(
        &self,
        key: &TransferKey,
        final_digest: [u8; 32],
    ) -> Result<CommitEcho, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Ready {
            return Err(FileError::InvalidState);
        }
        if row.computed_final_digest != Some(final_digest) {
            Self::update_state(&conn, key, TransferState::Failed, None)?;
            return Err(FileError::FinalDigestMismatch);
        }
        conn.execute(
            "UPDATE transfers SET state=?1, final_digest=?2, commit_phase='INTENT' WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6 AND endpoint_id=?7 AND transfer_id=?8",
            params![
                TransferState::Committing.as_str(),
                final_digest.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        )?;
        Ok(CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: row.manifest.manifest_id,
            final_digest,
            route_epoch: row.epoch,
        })
    }

    fn publish_inner(
        &self,
        conn: &Connection,
        key: &TransferKey,
        row: &TransferRow,
    ) -> Result<(), FileError> {
        let top = row
            .manifest
            .entries
            .first()
            .ok_or(FileError::InvalidState)?;
        let staging_top = self.staging_root(&key.transfer_id).join(&top.path);
        let output_top = self.output_root().join(&top.path);
        if output_top.exists() {
            return Err(FileError::TargetExists);
        }
        if let Some(parent) = output_top.parent() {
            fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
        }
        fs::rename(&staging_top, &output_top).map_err(|e| FileError::Io(e.to_string()))?;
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
        )?;
        Ok(())
    }

    pub fn publish_rename(&self, key: &TransferKey) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Committing || row.commit_phase.as_deref() != Some("INTENT") {
            return Err(FileError::InvalidState);
        }
        if let Err(e) = self.publish_inner(&conn, key, &row) {
            if matches!(e, FileError::TargetExists) {
                Self::update_state(&conn, key, TransferState::Failed, None)?;
            }
            return Err(e);
        }
        Ok(())
    }

    pub fn commit_finish(&self, key: &TransferKey) -> Result<CommitEcho, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        let echo = CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: row.manifest.manifest_id,
            final_digest: row.final_digest.ok_or(FileError::InvalidState)?,
            route_epoch: row.epoch,
        };
        match (row.state, row.commit_phase.as_deref()) {
            (TransferState::Saved, _) => Ok(echo),
            (TransferState::Committing, Some("PUBLISHED")) => {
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
                )?;
                Ok(echo)
            }
            _ => Err(FileError::InvalidState),
        }
    }

    pub fn recover(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let conn = self.lock()?;
        let Some(row) = Self::load_row(&conn, key)? else {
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
                Self::update_state(&conn, key, TransferState::Paused, None)?;
            }
            TransferState::Committing => match row.commit_phase.as_deref() {
                Some("INTENT") => {
                    if row.final_digest.is_none() {
                        Self::update_state(&conn, key, TransferState::Partial, None)?;
                    } else {
                        let top = row
                            .manifest
                            .entries
                            .first()
                            .ok_or(FileError::InvalidState)?;
                        let staging_top = self.staging_root(&key.transfer_id).join(&top.path);
                        if !staging_top.exists() {
                            Self::update_state(&conn, key, TransferState::Partial, None)?;
                        } else {
                            match self.compute_staged_final_digest(&row.manifest) {
                                Ok(fd) if row.final_digest == Some(fd) => {
                                    if self.publish_inner(&conn, key, &row).is_err() {
                                        Self::update_state(
                                            &conn,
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
                                        )?;
                                    }
                                }
                                _ => {
                                    Self::update_state(&conn, key, TransferState::Partial, None)?;
                                }
                            }
                        }
                    }
                }
                Some("PUBLISHED") => {
                    let top = row
                        .manifest
                        .entries
                        .first()
                        .ok_or(FileError::InvalidState)?;
                    let output_top = self.output_root().join(&top.path);
                    let state = if output_top.exists() {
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
                        )?;
                        TransferState::Saved
                    } else {
                        Self::update_state(&conn, key, TransferState::Partial, None)?;
                        TransferState::Partial
                    };
                    let _ = state;
                }
                _ => {
                    Self::update_state(&conn, key, TransferState::Partial, None)?;
                }
            },
            _ => {}
        }
        let updated = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        Ok(TransferStatus {
            state: updated.state,
            epoch: updated.epoch,
            final_digest: updated.final_digest,
            reason: None,
        })
    }

    pub fn pause_on_disconnect(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if matches!(
            row.state,
            TransferState::Armed
                | TransferState::Writing
                | TransferState::Check
                | TransferState::Recover
                | TransferState::Ready
        ) {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
        }
        drop(conn);
        self.status(key)
    }

    pub fn cancel(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        match row.state {
            TransferState::List
            | TransferState::Armed
            | TransferState::Writing
            | TransferState::Check
            | TransferState::Recover
            | TransferState::Paused
            | TransferState::Ready => {
                Self::update_state(&conn, key, TransferState::Cancelled, None)?;
            }
            TransferState::Cancelled => {}
            _ => return Err(FileError::InvalidState),
        }
        drop(conn);
        self.status(key)
    }

    pub fn reject(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::List && row.state != TransferState::Rejected {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Rejected, None)?;
        drop(conn);
        self.status(key)
    }

    pub fn status(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        let conn = self.lock()?;
        let Some(row) = Self::load_row(&conn, key)? else {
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
    }

    pub fn resume(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
    ) -> Result<ResumeInfo, FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if last_epoch != row.epoch {
            return Err(FileError::StaleEpoch);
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
        if resume_id.iter().all(|b| *b == 0) {
            return Err(FileError::InvalidState);
        }
        let new_epoch = row.epoch + 1;
        let mut ranges = Vec::new();
        for entry in row.manifest.regular_entries() {
            let confirmed = Self::confirmed_end(&conn, key, entry.file_id)?;
            if confirmed < entry.size {
                ranges.push((entry.file_id, confirmed, entry.size));
            }
        }
        conn.execute(
            "UPDATE transfers SET state=?1, epoch=?2, resume_id=?3 WHERE local_domain=?4 AND local_peer=?5 AND origin_domain=?6 AND origin_peer=?7 AND endpoint_id=?8 AND transfer_id=?9",
            params![
                TransferState::Recover.as_str(),
                new_epoch as i64,
                resume_id.as_slice(),
                key.local.domain_id.as_slice(),
                key.local.peer_id.as_slice(),
                key.origin.domain_id.as_slice(),
                key.origin.peer_id.as_slice(),
                key.endpoint_id.as_slice(),
                key.transfer_id.as_slice()
            ],
        )?;
        Ok(ResumeInfo {
            resume_id,
            new_epoch,
            ranges,
        })
    }

    pub fn accept_resume(&self, key: &TransferKey) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Recover {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Armed, None)?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self::issue_ticket(&conn, key, row.epoch, now_ms)?;
        Ok(())
    }
}
