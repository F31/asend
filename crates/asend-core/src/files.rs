use std::fmt;
use std::fs::{self, OpenOptions};
use std::future::Future;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::hashing::blake3_file_cancellable;
use crate::load::LoadError;
use crate::protocol::Envelope;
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
    Busy,
    Rejected(String),
    SourceChanged,
    FinalDigestMismatch,
    TargetExists,
    TicketInvalid,
    TicketExpired,
    CheckTimeout,
    CommitTimeout,
    CheckCancelled,
    ConfirmTimeout,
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
            Self::Busy => f.write_str("BUSY"),
            Self::Rejected(code) => write!(f, "REJECTED: {code}"),
            Self::SourceChanged => f.write_str("SOURCE_CHANGED"),
            Self::FinalDigestMismatch => f.write_str("FINAL_DIGEST_MISMATCH"),
            Self::TargetExists => f.write_str("target already exists"),
            Self::TicketInvalid => f.write_str("transfer ticket invalid/consumed"),
            Self::TicketExpired => f.write_str("transfer ticket expired"),
            Self::CheckTimeout => f.write_str("CHECK_TIMEOUT"),
            Self::CommitTimeout => f.write_str("COMMIT_TIMEOUT"),
            Self::CheckCancelled => f.write_str("CHECK_CANCELLED"),
            Self::ConfirmTimeout => f.write_str("CONFIRM_TIMEOUT"),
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

pub trait ManifestPolicy: Send + Sync {
    fn review(&self, manifest: &FileManifest) -> Result<(), &'static str>;
}

pub struct AcceptAll;

impl ManifestPolicy for AcceptAll {
    fn review(&self, _manifest: &FileManifest) -> Result<(), &'static str> {
        Ok(())
    }
}

pub trait ManifestConfirmation: Send + Sync {
    fn confirm<'a>(
        &'a self,
        manifest: &'a FileManifest,
    ) -> Pin<Box<dyn Future<Output = Result<(), &'static str>> + Send + 'a>>;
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
pub struct TransferSummary {
    pub local: Subject,
    pub origin: Subject,
    pub endpoint_id: [u8; 32],
    pub transfer_id: [u8; 16],
    pub direction: String,
    pub state: TransferState,
    pub epoch: u64,
    pub file_count: usize,
    pub total_bytes: u64,
    pub final_digest_present: bool,
    pub saved_evidence: bool,
    pub checkpoint_present: bool,
    pub conversation_id: Option<[u8; 16]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEvent {
    pub event_id: i64,
    pub transfer_id: [u8; 16],
    pub conversation_id: Option<[u8; 16]>,
    pub direction: String,
    pub state: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceReference {
    pub transfer_id: [u8; 16],
    pub conversation_id: [u8; 16],
}

pub fn parse_resource_reference(envelope: &Envelope) -> Option<ResourceReference> {
    if envelope.kind != 5
        || envelope.content_type != "application/vnd.asend.resource"
        || envelope.delivery != 3
        || envelope.content.len() != 16
        || envelope.conversation_id.len() != 16
    {
        return None;
    }
    let required_capabilities = ["file_v1", "resource_ref_v1"];
    if !required_capabilities
        .iter()
        .all(|capability| envelope.required.iter().any(|item| item == capability))
    {
        return None;
    }
    let transfer_id: [u8; 16] = envelope.content.as_slice().try_into().ok()?;
    let conversation_id: [u8; 16] = envelope.conversation_id.as_slice().try_into().ok()?;
    if transfer_id.iter().all(|byte| *byte == 0) || conversation_id.iter().all(|byte| *byte == 0) {
        return None;
    }
    Some(ResourceReference {
        transfer_id,
        conversation_id,
    })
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

type TicketRowRaw = (Option<Vec<u8>>, i64, i64, i64, Vec<u8>);

pub fn staged_final_digest(root: &Path, manifest: &FileManifest) -> Result<[u8; 32], FileError> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    staged_final_digest_cancellable(root, manifest, &cancel)
}

pub fn staged_final_digest_cancellable(
    root: &Path,
    manifest: &FileManifest,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<[u8; 32], FileError> {
    let staging = root.join("staging").join(hex(&manifest.transfer_id));
    let mut digests = Vec::new();
    for entry in manifest.regular_entries() {
        let path = staging.join(&entry.path);
        let digest = match blake3_file_cancellable(&path, cancel) {
            Ok((size, digest)) if size == entry.size => digest,
            Ok(_) => return Err(FileError::MissingBlock),
            Err(FileError::CheckCancelled) => return Err(FileError::CheckCancelled),
            Err(_) if entry.size == 0 => blake3_32(&[]),
            Err(_) => return Err(FileError::MissingBlock),
        };
        digests.push(digest);
    }
    Ok(compute_final_digest(&manifest.manifest_id, &digests))
}

pub struct FileManager {
    conn: Mutex<Connection>,
    root: PathBuf,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn wall_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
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
             CREATE TABLE IF NOT EXISTS file_events (
                 event_id INTEGER PRIMARY KEY AUTOINCREMENT,
                 transfer_id BLOB NOT NULL,
                 conversation_id BLOB,
                 direction TEXT NOT NULL,
                 state TEXT NOT NULL,
                 at_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS transfer_conversation_links (
                 transfer_id BLOB PRIMARY KEY,
                 conversation_id BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS transfer_resumes (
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
        let has_conversation_column = conn
            .prepare("PRAGMA table_info(transfers)")
            .map_err(|error| FileError::Storage(error.to_string()))?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|error| FileError::Storage(error.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| FileError::Storage(error.to_string()))?
            .iter()
            .any(|name| name == "conversation_id");
        if !has_conversation_column {
            conn.execute("ALTER TABLE transfers ADD COLUMN conversation_id BLOB", [])
                .map_err(|error| FileError::Storage(error.to_string()))?;
        }
        let has_direction_column = conn
            .prepare("PRAGMA table_info(transfers)")
            .map_err(|error| FileError::Storage(error.to_string()))?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|error| FileError::Storage(error.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| FileError::Storage(error.to_string()))?
            .iter()
            .any(|name| name == "direction");
        if !has_direction_column {
            conn.execute(
                "ALTER TABLE transfers ADD COLUMN direction TEXT NOT NULL DEFAULT 'incoming'",
                [],
            )
            .map_err(|error| FileError::Storage(error.to_string()))?;
        }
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

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn sanitized_transfers(db_path: &Path) -> Result<Vec<TransferSummary>, FileError> {
        if !db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| FileError::Storage(error.to_string()))?;
        let has_conversation_column = conn
            .prepare("PRAGMA table_info(transfers)")
            .map_err(|error| FileError::Storage(error.to_string()))?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|error| FileError::Storage(error.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| FileError::Storage(error.to_string()))?
            .iter()
            .any(|name| name == "conversation_id");
        let has_direction_column = conn
            .prepare("PRAGMA table_info(transfers)")
            .map_err(|error| FileError::Storage(error.to_string()))?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|error| FileError::Storage(error.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| FileError::Storage(error.to_string()))?
            .iter()
            .any(|name| name == "direction");
        let conversation_column = if has_conversation_column {
            "conversation_id"
        } else {
            "NULL"
        };
        let direction_column = if has_direction_column {
            "direction"
        } else {
            "'unknown'"
        };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT local_domain, local_peer, origin_domain, origin_peer,
                        endpoint_id, transfer_id, manifest_json, state, epoch,
                        final_digest, resume_id, {conversation_column}, {direction_column}
                 FROM transfers
                 ORDER BY local_domain, local_peer, origin_domain, origin_peer, transfer_id"
            ))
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
            let final_digest_present = final_digest.is_some_and(|digest| digest.len() == 32);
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

    pub fn list_file_events(db_path: &Path, limit: usize) -> Result<Vec<FileEvent>, FileError> {
        if !db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| FileError::Storage(error.to_string()))?;
        let exists = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='file_events'",
                [],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Ok(Vec::new());
        }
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

    fn record_event(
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
        )?;
        Ok(())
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
        now_ms: u64,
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
        let pending_conversation: Option<Vec<u8>> = tx
            .query_row(
                "SELECT conversation_id FROM transfer_conversation_links WHERE transfer_id=?1",
                params![key.transfer_id.as_slice()],
                |row| row.get(0),
            )
            .optional()?;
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
                )?;
            }
        }
        Self::record_event(&tx, key, TransferState::List, now_ms)?;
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

    pub fn set_transfer_conversation(
        &self,
        key: &TransferKey,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        let conn = self.lock()?;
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
        Self::write_conversation_link(&conn, key.transfer_id, conversation_id)?;
        Ok(())
    }

    fn write_conversation_link(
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
        let conn = self.lock()?;
        Self::write_conversation_link(&conn, transfer_id, Some(conversation_id))?;
        conn.execute(
            "UPDATE transfers SET conversation_id=?1 WHERE transfer_id=?2",
            params![conversation_id.as_slice(), transfer_id.as_slice()],
        )
        .map_err(|error| FileError::Storage(error.to_string()))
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
        let conn = self.lock()?;
        let tx = conn.unchecked_transaction()?;
        let changed = tx.execute(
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
        )?;
        if changed == 0 {
            return Err(FileError::Storage("transfer not found".into()));
        }
        tx.execute(
            "UPDATE file_events SET direction='outgoing' WHERE transfer_id=?1",
            params![key.transfer_id.as_slice()],
        )?;
        Self::record_event(&tx, key, TransferState::Saved, now_ms)?;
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
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn bind_conversation_by_transfer_id(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> Result<usize, FileError> {
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        let conn = self.lock()?;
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
            Self::write_conversation_link(&conn, transfer_id, conversation_id)?;
        }
        Ok(changed)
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
        self.accept_on(key, now_ms, [0u8; 32])
    }

    pub fn accept_on(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::List {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Armed, None)?;
        Self::record_event(&conn, key, TransferState::Armed, now_ms)?;
        Self::issue_ticket(&conn, key, 1, now_ms)?;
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
        )?;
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
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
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
            .optional()?;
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
            )?;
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
        staged_final_digest(&self.root, manifest)
    }

    pub fn begin_check(&self, key: &TransferKey, epoch: u64, now_ms: u64) -> Result<(), FileError> {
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
        )?;
        Ok(())
    }

    pub fn complete_check(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<[u8; 32], FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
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
        )?;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
        if now_ms.saturating_sub(started.max(0) as u64) > timeout_ms {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
            return Err(FileError::CheckTimeout);
        }
        let compute_started = std::time::Instant::now();
        let final_digest = match self.compute_staged_final_digest(&row.manifest) {
            Ok(d) => d,
            Err(e) => {
                Self::update_state(&conn, key, TransferState::Paused, None)?;
                return Err(e);
            }
        };
        let elapsed_ms = now_ms
            .saturating_sub(started.max(0) as u64)
            .saturating_add(compute_started.elapsed().as_millis().min(u64::MAX as u128) as u64);
        if elapsed_ms > timeout_ms {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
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
        )?;
        Ok(final_digest)
    }

    pub fn timeout_check(&self, key: &TransferKey) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state == TransferState::Check {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
        }
        Ok(())
    }

    pub fn complete_check_with_digest(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
        final_digest: [u8; 32],
    ) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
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
        )?;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
        if now_ms.saturating_sub(started.max(0) as u64) > timeout_ms {
            Self::update_state(&conn, key, TransferState::Paused, None)?;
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
        )?;
        Ok(())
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
        )?;
        Ok(CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: row.manifest.manifest_id,
            final_digest,
            route_epoch: row.epoch,
        })
    }

    fn commit_elapsed_ms(conn: &Connection, key: &TransferKey) -> Result<u64, FileError> {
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
        )?;
        Ok(started.max(0) as u64)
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
        self.publish_rename_at(key, wall_now_ms(), std::time::Duration::from_secs(60))
    }

    pub fn publish_rename_at(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<(), FileError> {
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Committing || row.commit_phase.as_deref() != Some("INTENT") {
            return Err(FileError::InvalidState);
        }
        let started = Self::commit_elapsed_ms(&conn, key)?;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as u64;
        if now_ms.saturating_sub(started) > timeout_ms {
            Self::update_state(&conn, key, TransferState::Failed, None)?;
            return Err(FileError::CommitTimeout);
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
        self.commit_finish_at(key, wall_now_ms(), std::time::Duration::from_secs(60))
    }

    pub fn commit_finish_at(
        &self,
        key: &TransferKey,
        now_ms: u64,
        timeout: std::time::Duration,
    ) -> Result<CommitEcho, FileError> {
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
                let started = Self::commit_elapsed_ms(&conn, key)?;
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
                )?;
                Self::record_event(&conn, key, TransferState::Saved, now_ms)?;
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
            Self::record_event(&conn, key, TransferState::Paused, wall_now_ms())?;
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
                Self::record_event(&conn, key, TransferState::Cancelled, wall_now_ms())?;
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
        Self::record_event(&conn, key, TransferState::Rejected, wall_now_ms())?;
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
        let mut conn = self.lock()?;
        let tx = conn
            .transaction()
            .map_err(|e| FileError::Storage(e.to_string()))?;
        let row = Self::load_row(&tx, key)?.ok_or(FileError::InvalidState)?;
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
            let confirmed = Self::confirmed_end(&tx, key, entry.file_id)?;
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
        )?;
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
        )?;
        tx.commit().map_err(|e| FileError::Storage(e.to_string()))?;
        Ok(ResumeInfo {
            resume_id,
            new_epoch,
            ranges,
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
        let conn = self.lock()?;
        let row = Self::load_row(&conn, key)?.ok_or(FileError::InvalidState)?;
        if row.state != TransferState::Recover {
            return Err(FileError::InvalidState);
        }
        Self::update_state(&conn, key, TransferState::Armed, None)?;
        Self::issue_ticket(&conn, key, row.epoch, now_ms)?;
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
        )?;
        Ok(())
    }
}
