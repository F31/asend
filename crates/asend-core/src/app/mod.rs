//! Shared application services.
//!
//! Adapters (desktop HTTP, CLI, headless node, mobile) call these services
//! instead of opening databases, reading or writing binding files, or
//! reimplementing target/trust and operation state transitions. Application
//! calls always carry an explicit [`CallerContext`] and return classified
//! [`AppError`] values so every adapter maps the same semantic outcome to its
//! own transport.

mod assistant;
mod bindings;
mod contacts;
#[cfg(feature = "transfer")]
mod files;
mod group_titles;
#[cfg(feature = "messaging")]
mod groups;
mod hosting;
mod inbox;
mod members;
#[cfg(feature = "messaging")]
mod messages;
mod notices;
mod ops;
mod preferences;
mod query;
#[cfg(feature = "messaging")]
mod relay;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::config::HostingPlatformConfig;
use asend_kernel::{
    BindingRepository, Clock, FileError, HostingContentStore, HostingExternalStorageReview,
    HostingRepository, HostingStorageProbe, MessageStore, MessageStoreFactory, OperationError,
    OperationMutation, OperationPort, OperationStore, PersistError, StorageError, Subject,
};
#[cfg(feature = "transfer")]
use asend_kernel::{TransferFactory, TransferOperations, TransferStore};

use crate::data_dir::DataDir;
use crate::hosting_content::FileHostingContentStore;
use crate::hosting_storage::SystemHostingStorageProbe;
#[cfg(feature = "network")]
use crate::identity::load_or_generate_in_dir;
use crate::persist::PersistentJson;
#[cfg(feature = "network")]
use asend_kernel::EndpointIdentity;
pub use bindings::{BindingCounts, ValidatedTarget};
pub use contacts::{contacts_profile, Contacts};
#[cfg(feature = "transfer")]
pub use files::{
    FileActionOutcome, FileResumeSendRequest, FileSendOutcome, FileSendRecovery, FileSendRequest,
    ReceiveFileRequest,
};
pub use group_titles::GroupTitles;
#[cfg(feature = "messaging")]
pub use groups::{GroupMemberRequest, GroupSendOutcome, GroupSendRequest};
pub use hosting::{
    HostingAssignmentCreateRequest, HostingAssignmentHealth, HostingAssignmentRevokeRequest,
    HostingCapacityAdmission, HostingCapacityAdmissionRequest, HostingCleanupOutcome,
    HostingCleanupRequest, HostingContributionEnableRequest, HostingContributionStopRequest,
    HostingContributionSummary, HostingContributionUploadRequest, HostingDeviceGrantRequest,
    HostingExpiryOutcome, HostingFileImportRequest, HostingGrantRevokeRequest, HostingGrantSummary,
    HostingGroupGrantRequest, HostingHealthCheck, HostingHealthProjection,
    HostingLeaseAcquireRequest, HostingLeaseActivateRequest, HostingLeaseFreezeRequest,
    HostingLeaseOutcome, HostingLeaseReconcileRequest, HostingLeaseRenewRequest,
    HostingLeaseStageRequest, HostingLeaseUnfreezeRequest, HostingLocalSaveOutcome,
    HostingLocalSaveRequest, HostingNodeRegisterRequest, HostingObjectCopyOutcome,
    HostingObjectCopyRequest, HostingObjectPrepareRequest, HostingObjectPublishRequest,
    HostingObjectRetrieveRequest, HostingObjectSummary, HostingPermitRequest,
    HostingPlatformAccessAction, HostingPlatformAuditSummary, HostingPlatformControlAction,
    HostingPlatformControlApprovalRequest, HostingPlatformControlRequest,
    HostingPlatformLeaseSummary, HostingPlatformOpsSnapshot, HostingRemoteLocalSaveRequest,
    HostingRetrieveOutcome, HostingWorkspaceProjection, HostingWriterAuthorization,
    UnavailableHostingRepository,
};
pub use members::{member_effective, MemberPermissionRequest};
#[cfg(feature = "messaging")]
pub use messages::{MessageSendOutcome, MessageSendRequest};
pub use notices::{valid_notice_id, validate_notice_body, NoticePublishRequest, NOTICE_BODY_LIMIT};
pub use ops::{classify_state, OperationStart};
#[cfg(feature = "messaging")]
pub use relay::{RelaySendRequest, RELAY_CONTENT_PREFIX};

pub const OPERATIONS_FILE: &str = "desktop-operations.json";
pub const MAX_OPERATION_ID_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallerKind {
    Desktop,
    Cli,
    HeadlessNode,
    Mobile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallerContext {
    pub kind: CallerKind,
    pub subject: Subject,
    pub endpoint_id: [u8; 32],
}

impl CallerContext {
    pub fn new(kind: CallerKind, subject: Subject, endpoint_id: [u8; 32]) -> AppResult<Self> {
        if !valid_subject(subject) {
            return Err(AppError::invalid(
                "INVALID_CALLER",
                "caller subject must be non-zero",
            ));
        }
        if endpoint_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_CALLER",
                "caller endpoint must be non-zero",
            ));
        }
        Ok(Self {
            kind,
            subject,
            endpoint_id,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppErrorKind {
    InvalidRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    InProgress,
    Failed,
    UnknownResult,
    Unavailable,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    pub kind: AppErrorKind,
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn new(kind: AppErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
        }
    }

    pub fn invalid(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::InvalidRequest, code, message)
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::Forbidden, code, message)
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::NotFound, code, message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::Conflict, code, message)
    }

    pub fn in_progress(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::InProgress, code, message)
    }

    pub fn failed(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::Failed, code, message)
    }

    pub fn unknown(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::UnknownResult, code, message)
    }

    pub fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::Unavailable, code, message)
    }

    pub fn internal(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(AppErrorKind::Internal, code, message)
    }

    pub fn http_status(&self) -> u16 {
        match self.kind {
            AppErrorKind::InvalidRequest => 400,
            AppErrorKind::Unauthorized => 401,
            AppErrorKind::Forbidden => 403,
            AppErrorKind::NotFound => 404,
            AppErrorKind::Conflict
            | AppErrorKind::InProgress
            | AppErrorKind::Failed
            | AppErrorKind::UnknownResult => 409,
            AppErrorKind::Unavailable | AppErrorKind::Internal => 500,
        }
    }

    pub fn cli_exit_code(&self) -> i32 {
        1
    }

    pub fn from_persist(
        error: PersistError,
        corrupt_code: &'static str,
        label: &'static str,
    ) -> Self {
        match error {
            PersistError::ReadOnly(_)
            | PersistError::NotDirectory(_)
            | PersistError::PermissionDenied { .. } => {
                Self::forbidden("DENIED", format!("{label} failed: {error}"))
            }
            PersistError::Corrupt { .. }
            | PersistError::UnsupportedVersion { .. }
            | PersistError::InvalidDocument { .. } => {
                Self::internal(corrupt_code, format!("{label} failed: {error}"))
            }
            PersistError::RevisionConflict { .. } => {
                Self::conflict("VERSION_CONFLICT", format!("{label} failed: {error}"))
            }
            PersistError::Io { .. } => {
                Self::unavailable("IO_ERROR", format!("{label} failed: {error}"))
            }
        }
    }

    pub fn from_operation(error: OperationError) -> Self {
        match error {
            OperationError::Storage(error) => {
                Self::from_persist(error, "CORRUPT_OPERATIONS", "operations")
            }
            OperationError::Conflict { operation_id } => Self::conflict(
                "OPERATION_CONFLICT",
                format!("operation_id {operation_id} already used for a different request"),
            ),
            OperationError::VersionConflict { operation_id, .. } => Self::in_progress(
                "OPERATION_IN_PROGRESS",
                format!("operation {operation_id} is already in progress or changed"),
            ),
            OperationError::NotFound { operation_id } => Self::internal(
                "OPERATION_NOT_FOUND",
                format!("operation {operation_id} not found"),
            ),
        }
    }

    pub fn from_storage(error: StorageError) -> Self {
        match error {
            StorageError::SchemaUnsupported { .. } => Self::internal("DB_ERROR", error.to_string()),
            StorageError::ReadOnly => Self::forbidden("DENIED", error.to_string()),
            StorageError::Busy => Self::unavailable("STORAGE_BUSY", error.to_string()),
            _ => Self::internal("DB_ERROR", error.to_string()),
        }
    }

    pub fn from_file(error: FileError) -> Self {
        match error {
            FileError::SchemaUnsupported { .. } => {
                Self::internal("CORRUPT_FILES", error.to_string())
            }
            FileError::InvalidState => Self::conflict("INVALID_FILE_STATE", error.to_string()),
            FileError::Busy => Self::conflict("FILE_BUSY", error.to_string()),
            _ => Self::internal("CORRUPT_FILES", error.to_string()),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AppError {}

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultClass {
    Applied,
    Replayed,
    Unknown,
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Classified<T> {
    pub class: ResultClass,
    pub value: T,
}

impl<T> Classified<T> {
    pub fn applied(value: T) -> Self {
        Self {
            class: ResultClass::Applied,
            value,
        }
    }

    pub fn replayed(value: T) -> Self {
        Self {
            class: ResultClass::Replayed,
            value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSelector {
    Explicit {
        domain: [u8; 16],
        peer: [u8; 16],
        endpoint: [u8; 32],
    },
    Saved {
        domain: [u8; 16],
        peer: [u8; 16],
    },
    UniqueSaved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustPolicy {
    RequireActive,
    RegisterPending,
}

#[derive(Clone)]
pub struct AppService {
    data_dir: PathBuf,
    bindings: Arc<dyn BindingRepository>,
    operations: Arc<dyn OperationPort>,
    clock: Arc<dyn Clock>,
    messages: Arc<dyn MessageStoreFactory>,
    #[cfg(feature = "transfer")]
    transfers: Arc<dyn TransferFactory>,
    hosting: Arc<dyn HostingRepository>,
    hosting_storage: Arc<dyn HostingStorageProbe>,
    hosting_content: Arc<dyn HostingContentStore>,
    hosting_external_storage_enabled: bool,
    hosting_external_storage_review: Option<HostingExternalStorageReview>,
    hosting_platform: HostingPlatformConfig,
    #[cfg(feature = "messaging")]
    relay_lock: Arc<tokio::sync::Mutex<()>>,
    notices_lock: Arc<Mutex<()>>,
    members_lock: Arc<Mutex<()>>,
    inbox_lock: Arc<Mutex<()>>,
    preferences_lock: Arc<Mutex<()>>,
    contacts_lock: Arc<Mutex<()>>,
    group_titles_lock: Arc<Mutex<()>>,
    hosting_remote_lock: Arc<Mutex<()>>,
}

#[cfg(feature = "transfer")]
struct UnavailableTransfers;

#[cfg(feature = "transfer")]
impl TransferFactory for UnavailableTransfers {
    fn open_store(&self) -> Result<Arc<dyn TransferStore>, FileError> {
        Err(FileError::InvalidState)
    }

    fn open_operations(&self) -> Result<Arc<dyn TransferOperations>, FileError> {
        Err(FileError::InvalidState)
    }
}

impl AppService {
    #[cfg(feature = "transfer")]
    pub fn open(
        data_dir: &DataDir,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        transfers: Arc<dyn TransferFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        Self::assemble(
            data_dir.root().to_path_buf(),
            bindings,
            operations,
            clock,
            messages,
            transfers,
            hosting,
        )
    }

    #[cfg(feature = "transfer")]
    pub fn with_ports(
        data_dir: PathBuf,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        transfers: Arc<dyn TransferFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        Self::assemble(
            data_dir, bindings, operations, clock, messages, transfers, hosting,
        )
    }

    /// Local/read-only application composition without file-transfer wiring.
    pub fn open_local(
        data_dir: &DataDir,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        Self::with_local_ports(
            data_dir.root().to_path_buf(),
            bindings,
            operations,
            clock,
            messages,
            hosting,
        )
    }

    pub fn with_local_ports(
        data_dir: PathBuf,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        #[cfg(feature = "transfer")]
        {
            Self::assemble(
                data_dir,
                bindings,
                operations,
                clock,
                messages,
                Arc::new(UnavailableTransfers),
                hosting,
            )
        }
        #[cfg(not(feature = "transfer"))]
        {
            Self::assemble_local(data_dir, bindings, operations, clock, messages, hosting)
        }
    }

    pub fn with_hosting_storage_probe(mut self, probe: Arc<dyn HostingStorageProbe>) -> Self {
        self.hosting_storage = probe;
        self
    }

    pub fn with_hosting_content_store(mut self, store: Arc<dyn HostingContentStore>) -> Self {
        self.hosting_content = store;
        self
    }

    /// Explicit deployment opt-in for external object storage/CDN adapters.
    /// Defaults to false; no CLI or environment path enables it implicitly.
    pub fn with_hosting_external_storage_enabled(mut self, enabled: bool) -> Self {
        self.hosting_external_storage_enabled = enabled;
        self
    }

    pub fn with_hosting_external_storage_review(
        mut self,
        review: HostingExternalStorageReview,
    ) -> Self {
        self.hosting_external_storage_review = Some(review);
        self
    }

    pub fn with_hosting_platform_config(mut self, config: HostingPlatformConfig) -> Self {
        self.hosting_platform = config;
        self
    }

    #[cfg(feature = "transfer")]
    fn assemble(
        data_dir: PathBuf,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        transfers: Arc<dyn TransferFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        Self {
            data_dir,
            bindings,
            operations,
            clock,
            messages,
            transfers,
            hosting,
            hosting_storage: Arc::new(SystemHostingStorageProbe),
            hosting_content: Arc::new(FileHostingContentStore),
            hosting_external_storage_enabled: false,
            hosting_external_storage_review: None,
            hosting_platform: HostingPlatformConfig::default(),
            relay_lock: Arc::new(tokio::sync::Mutex::new(())),
            notices_lock: Arc::new(Mutex::new(())),
            members_lock: Arc::new(Mutex::new(())),
            inbox_lock: Arc::new(Mutex::new(())),
            preferences_lock: Arc::new(Mutex::new(())),
            contacts_lock: Arc::new(Mutex::new(())),
            group_titles_lock: Arc::new(Mutex::new(())),
            hosting_remote_lock: Arc::new(Mutex::new(())),
        }
    }

    #[cfg(not(feature = "transfer"))]
    fn assemble_local(
        data_dir: PathBuf,
        bindings: Arc<dyn BindingRepository>,
        operations: Arc<dyn OperationPort>,
        clock: Arc<dyn Clock>,
        messages: Arc<dyn MessageStoreFactory>,
        hosting: Arc<dyn HostingRepository>,
    ) -> Self {
        Self {
            data_dir,
            bindings,
            operations,
            clock,
            messages,
            hosting,
            hosting_storage: Arc::new(SystemHostingStorageProbe),
            hosting_content: Arc::new(FileHostingContentStore),
            hosting_external_storage_enabled: false,
            hosting_external_storage_review: None,
            hosting_platform: HostingPlatformConfig::default(),
            #[cfg(feature = "messaging")]
            relay_lock: Arc::new(tokio::sync::Mutex::new(())),
            notices_lock: Arc::new(Mutex::new(())),
            members_lock: Arc::new(Mutex::new(())),
            inbox_lock: Arc::new(Mutex::new(())),
            preferences_lock: Arc::new(Mutex::new(())),
            contacts_lock: Arc::new(Mutex::new(())),
            group_titles_lock: Arc::new(Mutex::new(())),
            hosting_remote_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub(crate) fn lock_hosting_remote_operation(&self) -> std::sync::MutexGuard<'_, ()> {
        self.hosting_remote_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn now(&self) -> SystemTime {
        self.clock.now()
    }

    pub fn now_ms(&self) -> u64 {
        system_time_ms(self.clock.now())
    }

    #[cfg(feature = "network")]
    pub fn caller(&self, kind: CallerKind, subject: Subject) -> AppResult<CallerContext> {
        let identity = self.identity()?;
        CallerContext::new(kind, subject, identity.endpoint_id())
    }

    #[cfg(feature = "network")]
    pub fn identity(&self) -> AppResult<EndpointIdentity> {
        load_or_generate_in_dir(&self.data_dir)
            .map_err(|error| AppError::internal("RUNTIME_IDENTITY", error.to_string()))
    }

    pub fn message_store(&self) -> AppResult<Arc<dyn MessageStore>> {
        self.messages.open().map_err(AppError::from_storage)
    }

    pub fn message_store_read_only(&self) -> AppResult<Arc<dyn MessageStore>> {
        self.messages
            .open_read_only()
            .map_err(AppError::from_storage)
    }

    #[cfg(feature = "transfer")]
    pub fn transfer_store(&self) -> AppResult<Arc<dyn TransferStore>> {
        self.transfers.open_store().map_err(AppError::from_file)
    }

    #[cfg(feature = "transfer")]
    pub fn transfer_operations(&self) -> AppResult<Arc<dyn TransferOperations>> {
        self.transfers
            .open_operations()
            .map_err(AppError::from_file)
    }

    #[cfg(feature = "network")]
    pub(crate) fn validate_caller_identity(
        &self,
        caller: &CallerContext,
        identity: &EndpointIdentity,
    ) -> AppResult<()> {
        if caller.endpoint_id != identity.endpoint_id() {
            return Err(AppError::forbidden(
                "INVALID_CALLER",
                "caller endpoint does not match local identity",
            ));
        }
        Ok(())
    }
}

pub(crate) fn system_time_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn valid_subject(subject: Subject) -> bool {
    !subject.domain_id.iter().all(|byte| *byte == 0)
        && !subject.peer_id.iter().all(|byte| *byte == 0)
}

pub(crate) fn valid_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_OPERATION_ID_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(feature = "messaging")]
pub(crate) fn deterministic_id(seed: &[u8], nonzero_fallback: u8) -> [u8; 16] {
    let digest = asend_kernel::blake3_32(seed);
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    if id.iter().all(|byte| *byte == 0) {
        id = [nonzero_fallback; 16];
    }
    id
}

#[cfg(feature = "transfer")]
pub(crate) fn random_id(nonzero_fallback: u8) -> AppResult<[u8; 16]> {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id)
        .map_err(|error| AppError::internal("IO_ERROR", format!("random id failed: {error}")))?;
    if id.iter().all(|byte| *byte == 0) {
        id[15] = nonzero_fallback;
    }
    Ok(id)
}

#[cfg(feature = "messaging")]
pub(crate) fn operation_request_hash(material: &serde_json::Value) -> String {
    hex(&asend_kernel::blake3_32(
        &serde_json::to_vec(material).unwrap_or_default(),
    ))
}

pub(crate) fn has_exact_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> bool {
    object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))
}

pub(crate) fn enum_field(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    allowed: &[&str],
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|value| allowed.contains(&value))
}

#[cfg(feature = "messaging")]
pub(crate) fn string_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).and_then(|value| value.as_str()).is_some()
}

pub(crate) fn hex_string_len(value: &str, bytes: usize) -> bool {
    value.len() == bytes * 2 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn hex_field(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    bytes: usize,
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|value| hex_string_len(value, bytes))
}

pub(crate) fn u64_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).and_then(|value| value.as_u64()).is_some()
}

pub(crate) fn optional_positive_u64(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> bool {
    match object.get(key) {
        Some(serde_json::Value::Null) => true,
        Some(value) => value.as_u64().is_some_and(|number| number >= 1),
        None => false,
    }
}

#[cfg(feature = "messaging")]
pub(crate) fn optional_bounded_string(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    max_len: usize,
) -> bool {
    match object.get(key) {
        Some(serde_json::Value::Null) => true,
        Some(value) => value
            .as_str()
            .is_some_and(|text| !text.is_empty() && text.len() <= max_len),
        None => false,
    }
}

pub(crate) fn positive_u64_field(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_u64())
        .is_some_and(|value| value >= 1)
}

pub(crate) fn decode_hex_exact(value: &str, bytes: usize) -> Option<Vec<u8>> {
    if value.len() != bytes * 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    for index in 0..bytes {
        out.push(u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?);
    }
    Some(out)
}

pub(crate) fn load_doc(
    file: &PersistentJson,
    corrupt_code: &'static str,
    label: &'static str,
) -> AppResult<Option<serde_json::Value>> {
    file.load_value()
        .map_err(|error| AppError::from_persist(error, corrupt_code, label))
}

pub(crate) fn save_doc(
    file: &PersistentJson,
    value: &serde_json::Value,
    corrupt_code: &'static str,
    label: &'static str,
) -> AppResult<()> {
    file.save(value)
        .map_err(|error| AppError::from_persist(error, corrupt_code, label))
}

pub(crate) fn bool_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).is_some_and(|value| value.is_boolean())
}

pub(crate) fn str_field_len(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    min: usize,
    max: usize,
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|text| text.len() >= min && text.len() <= max)
}
