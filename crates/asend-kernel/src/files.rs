use std::fmt;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::{
    MAX_FILE_BLOCK_BYTES, MAX_FILE_TOTAL_BYTES, MAX_MANIFEST_ENTRIES, MAX_MANIFEST_PATH_BYTES,
};

use crate::domain::Subject;
use crate::load::LoadError;
use asend_protocol::Envelope;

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
    SchemaUnsupported { found: u32, expected: u32 },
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
            Self::SchemaUnsupported { found, expected } => {
                write!(
                    f,
                    "unsupported file storage schema version: found {found}, expected {expected}"
                )
            }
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
        || path.len() > MAX_MANIFEST_PATH_BYTES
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
        if block_bytes == 0 || block_bytes > MAX_FILE_BLOCK_BYTES {
            return Err(FileError::InvalidManifest("block_bytes out of range"));
        }
        if entries.is_empty() || entries.len() > MAX_MANIFEST_ENTRIES {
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
                if total_bytes > MAX_FILE_TOTAL_BYTES {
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

    pub fn regular_entries(&self) -> Vec<&ManifestEntry> {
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

    pub fn parse(text: &str) -> Result<Self, FileError> {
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
    pub final_digest: Option<[u8; 32]>,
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

/// Persistence/query port for file transfer summaries and conversation links.
pub trait TransferStore: Send + Sync {
    fn sanitized_transfers(&self) -> Result<Vec<TransferSummary>, FileError>;
    fn list_file_events(&self, limit: usize) -> Result<Vec<FileEvent>, FileError>;
    fn bind_conversation_by_transfer_id(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> Result<usize, FileError>;
    fn record_outgoing_saved(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError>;
    fn record_outgoing_failed(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        epoch: u64,
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError>;
    fn associate_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: [u8; 16],
    ) -> Result<usize, FileError>;
}

/// Runtime port used by the data and transfer engines.
pub trait TransferOperations: Send + Sync {
    fn root(&self) -> &Path;
    fn status(&self, key: &TransferKey) -> Result<TransferStatus, FileError>;
    fn manifest(&self, key: &TransferKey) -> Result<FileManifest, FileError>;
    fn pause_on_disconnect(&self, key: &TransferKey) -> Result<TransferStatus, FileError>;
    fn resume_at_on(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<ResumeInfo, FileError>;
    fn accept_resume_on(
        &self,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError>;
    fn consume_ticket_on(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError>;
    fn open_data(&self, key: &TransferKey) -> Result<(), FileError>;
    fn write_block(
        &self,
        key: &TransferKey,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError>;
    fn data_end(&self, key: &TransferKey, epoch: u64) -> Result<(), FileError>;
    /// Saves one already verified hosted object through the real file staging,
    /// digest, atomic rename and SAVED-record barrier without opening a network
    /// transfer session.
    #[allow(clippy::too_many_arguments)]
    fn save_local_object(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        bytes: &[u8],
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<CommitEcho, FileError>;

    fn status_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>>;
    fn manifest_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<FileManifest, FileError>> + Send + 'a>>;
    fn create_offer_async<'a>(
        &'a self,
        key: &'a TransferKey,
        manifest: &'a FileManifest,
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn accept_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn ticket_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<[u8; 32], FileError>> + Send + 'a>>;
    fn pause_on_disconnect_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>>;
    fn cancel_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>>;
    #[allow(clippy::too_many_arguments)]
    fn resume_at_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<ResumeInfo, FileError>> + Send + 'a>>;
    fn begin_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
        epoch: u64,
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn complete_check_with_digest_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: Duration,
        final_digest: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn timeout_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn commit_prepare_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        final_digest: [u8; 32],
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>>;
    fn publish_rename_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
    fn commit_finish_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>>;
    fn accept_resume_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>>;
}

/// Factory port injected at the composition root to open transfer adapters.
pub trait TransferFactory: Send + Sync {
    fn open_store(&self) -> Result<Arc<dyn TransferStore>, FileError>;
    fn open_operations(&self) -> Result<Arc<dyn TransferOperations>, FileError>;
}
