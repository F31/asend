//! Pure hosting domain model and persistence ports.
//!
//! This module intentionally contains no SQLite, filesystem, network or UI
//! dependencies. Adapters implement [`HostingRepository`] and are injected at
//! the composition root.

use std::collections::HashSet;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::domain::Subject;
use crate::hosting_remote::HostingRemoteRequestRecord;

pub const HOSTING_MAX_EVENT_PAGE: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingError {
    InvalidRequest(&'static str),
    Unauthorized,
    Revoked,
    Expired,
    NotFound,
    Conflict(&'static str),
    OperationConflict,
    RevisionConflict { expected: u64, actual: u64 },
    StaleGeneration { expected: u64, actual: u64 },
    LeaseConflict,
    TenantMismatch,
    TakeoverBlocked,
    CapacityInsufficient,
    ReadOnly,
    Busy,
    SchemaUnsupported { found: u32, expected: u32 },
    ClockUntrusted,
    Storage(String),
}

impl fmt::Display for HostingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(message) => write!(f, "invalid hosting request: {message}"),
            Self::Unauthorized => f.write_str("hosting request is not authorized"),
            Self::Revoked => f.write_str("hosting grant is revoked"),
            Self::Expired => f.write_str("hosting grant is expired"),
            Self::NotFound => f.write_str("hosting record not found"),
            Self::Conflict(message) => write!(f, "hosting conflict: {message}"),
            Self::OperationConflict => {
                f.write_str("operation_id is already used for a different request")
            }
            Self::RevisionConflict { expected, actual } => write!(
                f,
                "hosting revision conflict: expected {expected}, actual {actual}"
            ),
            Self::StaleGeneration { expected, actual } => write!(
                f,
                "hosting generation is stale: expected at least {expected}, actual {actual}"
            ),
            Self::LeaseConflict => f.write_str("hosting lease conflict"),
            Self::TenantMismatch => f.write_str("hosting tenant mismatch"),
            Self::TakeoverBlocked => {
                f.write_str("hosting takeover blocked: old writer isolation not proven")
            }
            Self::CapacityInsufficient => f.write_str("hosting capacity is insufficient"),
            Self::ReadOnly => f.write_str("hosting storage is read-only"),
            Self::Busy => f.write_str("hosting storage write queue is full"),
            Self::SchemaUnsupported { found, expected } => write!(
                f,
                "unsupported hosting storage schema version: found {found}, expected {expected}"
            ),
            Self::ClockUntrusted => {
                f.write_str("hosting clock rollback detected while replaying request")
            }
            Self::Storage(error) => write!(f, "hosting storage error: {error}"),
        }
    }
}

impl std::error::Error for HostingError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingHealthState {
    Healthy,
    Degraded,
    Unavailable,
    Unknown,
}

impl HostingHealthState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Unavailable => "unavailable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingProjectionState {
    Available,
    Degraded,
    Unavailable,
}

impl HostingProjectionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Degraded => "degraded",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostingCapacityBudget {
    /// Free bytes reported by the local storage probe (F).
    pub free_bytes: u64,
    /// Outstanding bytes reserved by other in-flight tasks (R).
    pub reserved_bytes: u64,
    /// Worst-case bytes for this admission (B), including staging, copies,
    /// metadata and recovery overhead.
    pub worst_case_bytes: u64,
    /// Minimum free space that must remain reserved (H).
    pub reserve_floor_bytes: u64,
    /// Assignment quota and current usage.
    pub quota_bytes: u64,
    pub used_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingCapacityDenial {
    StorageInsufficient,
    QuotaInsufficient,
}

/// Pure capacity admission rule: F >= R + B + H, and used + B <= quota.
/// All additions are checked so overflow can never look like capacity.
pub fn check_hosting_capacity(budget: HostingCapacityBudget) -> Result<(), HostingCapacityDenial> {
    let required = budget
        .reserved_bytes
        .checked_add(budget.worst_case_bytes)
        .and_then(|value| value.checked_add(budget.reserve_floor_bytes))
        .ok_or(HostingCapacityDenial::StorageInsufficient)?;
    if budget.free_bytes < required {
        return Err(HostingCapacityDenial::StorageInsufficient);
    }
    let requested = budget
        .used_bytes
        .checked_add(budget.worst_case_bytes)
        .ok_or(HostingCapacityDenial::QuotaInsufficient)?;
    if requested > budget.quota_bytes {
        return Err(HostingCapacityDenial::QuotaInsufficient);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostingStorageSnapshot {
    pub free_bytes: u64,
    pub read_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingStorageProbeError {
    Full,
    ReadOnly,
    PermissionDenied,
    Unavailable,
}

/// Storage-capacity port. Hosts inject a real filesystem probe or a test
/// double; the kernel never touches the filesystem itself.
pub trait HostingStorageProbe: Send + Sync {
    fn probe(&self, data_dir: &Path) -> Result<HostingStorageSnapshot, HostingStorageProbeError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingContentStoreError {
    NotFound,
    InvalidRef,
    Io,
}

/// Declared storage adapter capabilities required by D04-45 and ND39.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingStorageAccessControl {
    PerRequestAuthorization,
    OpaqueCapabilityUrl,
    Public,
}

impl HostingStorageAccessControl {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PerRequestAuthorization => "per_request_authorization",
            Self::OpaqueCapabilityUrl => "opaque_capability_url",
            Self::Public => "public",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "per_request_authorization" => Some(Self::PerRequestAuthorization),
            "opaque_capability_url" => Some(Self::OpaqueCapabilityUrl),
            "public" => Some(Self::Public),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingStorageRevocationPropagation {
    Immediate,
    Bounded,
    None,
}

impl HostingStorageRevocationPropagation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Immediate => "immediate",
            Self::Bounded => "bounded",
            Self::None => "none",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "immediate" => Some(Self::Immediate),
            "bounded" => Some(Self::Bounded),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingStoragePlaintextVisibility {
    HostOnly,
    ProviderVisible,
    Public,
}

impl HostingStoragePlaintextVisibility {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostOnly => "host_only",
            Self::ProviderVisible => "provider_visible",
            Self::Public => "public",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "host_only" => Some(Self::HostOnly),
            "provider_visible" => Some(Self::ProviderVisible),
            "public" => Some(Self::Public),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingStorageCapabilities {
    pub external_object_storage: bool,
    pub access_control: HostingStorageAccessControl,
    pub revocation_propagation: HostingStorageRevocationPropagation,
    pub max_cache_ttl_ms: u64,
    pub region: String,
    pub plaintext_visibility: HostingStoragePlaintextVisibility,
}

impl HostingStorageCapabilities {
    pub fn validate(&self) -> Result<(), HostingStorageDecisionDenial> {
        if self.region.trim().is_empty()
            || self.region.len() > 128
            || self.region.chars().any(char::is_control)
        {
            return Err(HostingStorageDecisionDenial::RegionUnspecified);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingExternalStorageReview {
    pub adapter_label: String,
    pub dependency: String,
    pub license: String,
    pub platforms: Vec<String>,
    pub binary_size_impact_bytes: u64,
}

fn valid_external_review_field(text: &str, max_len: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_len && !text.chars().any(char::is_control)
}

impl HostingExternalStorageReview {
    pub fn validate(&self) -> Result<(), HostingStorageDecisionDenial> {
        if !valid_external_review_field(&self.adapter_label, 128)
            || !valid_external_review_field(&self.dependency, 128)
            || !valid_external_review_field(&self.license, 64)
            || self.platforms.is_empty()
            || self.platforms.len() > 16
            || self
                .platforms
                .iter()
                .any(|platform| !valid_external_review_field(platform, 64))
            || self.binary_size_impact_bytes == 0
        {
            return Err(HostingStorageDecisionDenial::ExternalReviewUnproven);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingStorageRequirement {
    StrictRevocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingStorageDecisionDenial {
    InvalidCapabilities,
    AccessControlUnproven,
    RevocationUnproven,
    CacheTtlUnbounded,
    RegionUnspecified,
    PlaintextExposed,
    ExternalStorageDisabled,
    ExternalReviewUnproven,
}

impl HostingStorageDecisionDenial {
    pub const fn as_reason_code(self) -> &'static str {
        match self {
            Self::InvalidCapabilities => "HOSTING_STORAGE_CAPABILITIES_INVALID",
            Self::AccessControlUnproven => "HOSTING_STORAGE_ACCESS_CONTROL_UNPROVEN",
            Self::RevocationUnproven => "HOSTING_STORAGE_REVOCATION_UNPROVEN",
            Self::CacheTtlUnbounded => "HOSTING_STORAGE_CACHE_TTL_UNBOUNDED",
            Self::RegionUnspecified => "HOSTING_STORAGE_REGION_UNSPECIFIED",
            Self::PlaintextExposed => "HOSTING_STORAGE_PLAINTEXT_EXPOSED",
            Self::ExternalStorageDisabled => "HOSTING_EXTERNAL_STORAGE_DISABLED",
            Self::ExternalReviewUnproven => "HOSTING_STORAGE_REVIEW_UNPROVEN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingStorageCandidate {
    pub adapter_label: String,
    pub capabilities: HostingStorageCapabilities,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingStorageCandidateDecision {
    pub adapter_label: String,
    pub eligible: bool,
    pub denial: Option<HostingStorageDecisionDenial>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingStorageSelection {
    pub selected: Option<String>,
    pub candidates: Vec<HostingStorageCandidateDecision>,
}

/// Pure hard-condition check for strict-revocation hosting candidates. An
/// adapter must be able to stop subsequent reads immediately, cannot rely on
/// public or opaque object URLs, must not allow shared caching, must declare
/// its region, and must not expose plaintext to the provider/public.
pub fn evaluate_hosting_storage_candidate(
    capabilities: &HostingStorageCapabilities,
    requirement: HostingStorageRequirement,
) -> Result<(), HostingStorageDecisionDenial> {
    match requirement {
        HostingStorageRequirement::StrictRevocation => {}
    }
    capabilities.validate()?;
    if capabilities.access_control != HostingStorageAccessControl::PerRequestAuthorization {
        return Err(HostingStorageDecisionDenial::AccessControlUnproven);
    }
    if capabilities.revocation_propagation != HostingStorageRevocationPropagation::Immediate {
        return Err(HostingStorageDecisionDenial::RevocationUnproven);
    }
    if capabilities.max_cache_ttl_ms != 0 {
        return Err(HostingStorageDecisionDenial::CacheTtlUnbounded);
    }
    if capabilities.plaintext_visibility != HostingStoragePlaintextVisibility::HostOnly {
        return Err(HostingStorageDecisionDenial::PlaintextExposed);
    }
    Ok(())
}

/// External object storage/CDN admission gate for HOST-45 (ND39). Strict
/// revocation hard conditions are always checked first; a non-external local
/// store is unaffected. An external adapter additionally requires an explicit
/// deployment opt-in (default off) and a complete dependency/license/platform/
/// binary-size review declaration. This is a local admission decision only and
/// does not replace real revocation-propagation/cache/region evidence.
pub fn evaluate_hosting_external_storage_candidate(
    capabilities: &HostingStorageCapabilities,
    requirement: HostingStorageRequirement,
    review: Option<&HostingExternalStorageReview>,
    explicitly_enabled: bool,
) -> Result<(), HostingStorageDecisionDenial> {
    evaluate_hosting_storage_candidate(capabilities, requirement)?;
    if !capabilities.external_object_storage {
        return Ok(());
    }
    if !explicitly_enabled {
        return Err(HostingStorageDecisionDenial::ExternalStorageDisabled);
    }
    let review = review.ok_or(HostingStorageDecisionDenial::ExternalReviewUnproven)?;
    review.validate()
}

/// Selects the first eligible candidate, recording every rejected candidate.
/// When none is eligible the result has no selected adapter; callers must not
/// expand to a weaker/rejected candidate.
pub fn select_hosting_storage_candidate(
    candidates: &[HostingStorageCandidate],
    requirement: HostingStorageRequirement,
) -> HostingStorageSelection {
    let mut selected = None;
    let mut decisions = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let label_valid = !candidate.adapter_label.is_empty()
            && candidate.adapter_label.len() <= 128
            && !candidate.adapter_label.chars().any(char::is_control);
        let outcome = if label_valid {
            evaluate_hosting_storage_candidate(&candidate.capabilities, requirement)
        } else {
            Err(HostingStorageDecisionDenial::InvalidCapabilities)
        };
        match outcome {
            Ok(()) => {
                if selected.is_none() {
                    selected = Some(candidate.adapter_label.clone());
                }
                decisions.push(HostingStorageCandidateDecision {
                    adapter_label: candidate.adapter_label.clone(),
                    eligible: true,
                    denial: None,
                });
            }
            Err(denial) => decisions.push(HostingStorageCandidateDecision {
                adapter_label: candidate.adapter_label.clone(),
                eligible: false,
                denial: Some(denial),
            }),
        }
    }
    HostingStorageSelection {
        selected,
        candidates: decisions,
    }
}

/// Hosted content byte storage port. The application verifies digests before
/// writing and after reading; this port only owns safe atomic storage of bytes
/// and declares its revocation/access-control capabilities for adapter
/// selection.
pub trait HostingContentStore: Send + Sync {
    fn capabilities(&self) -> HostingStorageCapabilities;
    fn write_object(
        &self,
        data_dir: &Path,
        object_id: [u8; 16],
        bytes: &[u8],
    ) -> Result<String, HostingContentStoreError>;
    fn read_object(
        &self,
        data_dir: &Path,
        storage_ref: &str,
    ) -> Result<Vec<u8>, HostingContentStoreError>;
    /// Erase controlled object bytes for cleanup. Returns `Ok(true)` when bytes
    /// were removed, `Ok(false)` when the reference is already absent, and an
    /// error when erasure could not be confirmed.
    fn erase_object(
        &self,
        data_dir: &Path,
        storage_ref: &str,
    ) -> Result<bool, HostingContentStoreError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingProviderKind {
    SelfHosted,
    Platform,
}

impl HostingProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SelfHosted => "self_hosted",
            Self::Platform => "platform",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "self_hosted" => Some(Self::SelfHosted),
            "platform" => Some(Self::Platform),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingNodeState {
    Registered,
    Available,
    Unavailable,
    Revoked,
}

impl HostingNodeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Available => "available",
            Self::Unavailable => "unavailable",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "registered" => Some(Self::Registered),
            "available" => Some(Self::Available),
            "unavailable" => Some(Self::Unavailable),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingGrantKind {
    DeviceAllow,
    GroupDelegation,
    RuntimePermit,
}

impl HostingGrantKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeviceAllow => "device_allow",
            Self::GroupDelegation => "group_delegation",
            Self::RuntimePermit => "runtime_permit",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "device_allow" => Some(Self::DeviceAllow),
            "group_delegation" => Some(Self::GroupDelegation),
            "runtime_permit" => Some(Self::RuntimePermit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingGrantState {
    Granted,
    Active,
    Revoked,
    Expired,
}

impl HostingGrantState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "granted" => Some(Self::Granted),
            "active" => Some(Self::Active),
            "revoked" => Some(Self::Revoked),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingAssignmentState {
    Preparing,
    Active,
    Degraded,
    Revoked,
    Expired,
    Blocked,
}

impl HostingAssignmentState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "PREPARING",
            Self::Active => "ACTIVE",
            Self::Degraded => "DEGRADED",
            Self::Revoked => "REVOKED",
            Self::Expired => "EXPIRED",
            Self::Blocked => "BLOCKED",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "PREPARING" => Some(Self::Preparing),
            "ACTIVE" => Some(Self::Active),
            "DEGRADED" => Some(Self::Degraded),
            "REVOKED" => Some(Self::Revoked),
            "EXPIRED" => Some(Self::Expired),
            "BLOCKED" => Some(Self::Blocked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingLeaseState {
    Held,
    Frozen,
    Expired,
    Staged,
    Activated,
    Reconciling,
    Blocked,
}

impl HostingLeaseState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Held => "HELD",
            Self::Frozen => "FROZEN",
            Self::Expired => "EXPIRED",
            Self::Staged => "STAGED",
            Self::Activated => "ACTIVATED",
            Self::Reconciling => "RECONCILING",
            Self::Blocked => "BLOCKED",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "HELD" => Some(Self::Held),
            "FROZEN" => Some(Self::Frozen),
            "EXPIRED" => Some(Self::Expired),
            "STAGED" => Some(Self::Staged),
            "ACTIVATED" => Some(Self::Activated),
            "RECONCILING" => Some(Self::Reconciling),
            "BLOCKED" => Some(Self::Blocked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingObjectState {
    Preparing,
    Hosted,
    Published,
    Degraded,
    Revoked,
    Expired,
}

impl HostingObjectState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "PREPARING",
            Self::Hosted => "HOSTED",
            Self::Published => "PUBLISHED",
            Self::Degraded => "DEGRADED",
            Self::Revoked => "REVOKED",
            Self::Expired => "EXPIRED",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "PREPARING" => Some(Self::Preparing),
            "HOSTED" => Some(Self::Hosted),
            "PUBLISHED" => Some(Self::Published),
            "DEGRADED" => Some(Self::Degraded),
            "REVOKED" => Some(Self::Revoked),
            "EXPIRED" => Some(Self::Expired),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingReplicaState {
    Preparing,
    Verified,
    Degraded,
    Removed,
}

impl HostingReplicaState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "PREPARING",
            Self::Verified => "VERIFIED",
            Self::Degraded => "DEGRADED",
            Self::Removed => "REMOVED",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "PREPARING" => Some(Self::Preparing),
            "VERIFIED" => Some(Self::Verified),
            "DEGRADED" => Some(Self::Degraded),
            "REMOVED" => Some(Self::Removed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingResourceScope {
    AssignmentStorage,
    GrantBandwidth,
}

impl HostingResourceScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AssignmentStorage => "assignment_storage",
            Self::GrantBandwidth => "grant_bandwidth",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "assignment_storage" => Some(Self::AssignmentStorage),
            "grant_bandwidth" => Some(Self::GrantBandwidth),
            _ => None,
        }
    }
}

/// Persistent resource ledger entry. Storage entries account for verified or
/// degraded hosted bytes; bandwidth entries account for delivered bytes within
/// a fixed wall-clock window. The adapter writes these with optimistic revision
/// checks and never edits immutable scope fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingResourceLedger {
    pub ledger_id: [u8; 16],
    pub scope: HostingResourceScope,
    pub scope_id: [u8; 16],
    pub tenant_id: Option<[u8; 16]>,
    pub window_started_ms: u64,
    pub used_bytes: u64,
    pub revision: u64,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostingResourceLedger {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.ledger_id, "zero ledger_id")?;
        validate_nonzero16(self.scope_id, "zero ledger scope_id")?;
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        match self.scope {
            HostingResourceScope::AssignmentStorage => {
                if self.window_started_ms != 0 {
                    return Err(HostingError::InvalidRequest(
                        "storage ledger must not carry a bandwidth window",
                    ));
                }
            }
            HostingResourceScope::GrantBandwidth => {
                if self.window_started_ms == 0 {
                    return Err(HostingError::InvalidRequest(
                        "bandwidth ledger requires window_started_ms",
                    ));
                }
                if self.window_started_ms > self.updated_ms {
                    return Err(HostingError::InvalidRequest(
                        "bandwidth window starts after updated_ms",
                    ));
                }
            }
        }
        if self.revision == 0 {
            return Err(HostingError::InvalidRequest(
                "zero resource ledger revision",
            ));
        }
        if self.created_ms == 0 {
            return Err(HostingError::InvalidRequest(
                "zero resource ledger created_ms",
            ));
        }
        if self.updated_ms < self.created_ms {
            return Err(HostingError::InvalidRequest(
                "resource ledger updated_ms before created_ms",
            ));
        }
        Ok(())
    }
}

/// Deterministic identifier for the single ledger entry of a scope.
pub fn hosting_resource_ledger_id(scope: HostingResourceScope, scope_id: [u8; 16]) -> [u8; 16] {
    let mut input = Vec::with_capacity(64);
    input.extend_from_slice(b"hosting-resource-ledger:");
    input.extend_from_slice(scope.as_str().as_bytes());
    input.push(b':');
    input.extend_from_slice(&scope_id);
    let digest = crate::blake3_32(&input);
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    if id.iter().all(|byte| *byte == 0) {
        id = [0x4c; 16];
    }
    id
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingContributionState {
    Active,
    Stopped,
    Expired,
}

impl HostingContributionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Stopped => "STOPPED",
            Self::Expired => "EXPIRED",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ACTIVE" => Some(Self::Active),
            "STOPPED" => Some(Self::Stopped),
            "EXPIRED" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// Explicit, revocable member contribution record. Enabling requires the
/// member's explicit consent, the assignment's contribution action, a
/// published object and a bounded validity window. Stopping invalidates new
/// contribution permits/uploads and never deletes the member's local original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingContribution {
    pub contribution_id: [u8; 16],
    pub object_id: [u8; 16],
    pub assignment_id: [u8; 16],
    pub group_id: [u8; 16],
    pub node_id: [u8; 16],
    pub member: Subject,
    pub tenant_id: Option<[u8; 16]>,
    pub max_bandwidth_bps: u64,
    pub expires_at_ms: u64,
    pub uploaded_bytes: u64,
    pub state: HostingContributionState,
    pub revision: u64,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostingContribution {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.contribution_id, "zero contribution_id")?;
        validate_nonzero16(self.object_id, "zero object_id")?;
        validate_nonzero16(self.assignment_id, "zero assignment_id")?;
        validate_nonzero16(self.group_id, "zero group_id")?;
        validate_nonzero16(self.node_id, "zero node_id")?;
        if !self.member.valid() {
            return Err(HostingError::InvalidRequest("invalid contribution member"));
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        if self.max_bandwidth_bps == 0 {
            return Err(HostingError::InvalidRequest(
                "zero contribution max_bandwidth_bps",
            ));
        }
        if self.expires_at_ms == 0 {
            return Err(HostingError::InvalidRequest(
                "zero contribution expires_at_ms",
            ));
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingEventKind {
    NodeRegistered,
    NodeUpdated,
    GrantCreated,
    GrantUpdated,
    AssignmentCreated,
    AssignmentUpdated,
    LeaseChanged,
    ObjectCreated,
    ObjectUpdated,
    ReplicaRecorded,
    CleanupRecorded,
    ContributionUpdated,
    PlatformAccess,
    MemberAccess,
}

impl HostingEventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NodeRegistered => "node_registered",
            Self::NodeUpdated => "node_updated",
            Self::GrantCreated => "grant_created",
            Self::GrantUpdated => "grant_updated",
            Self::AssignmentCreated => "assignment_created",
            Self::AssignmentUpdated => "assignment_updated",
            Self::LeaseChanged => "lease_changed",
            Self::ObjectCreated => "object_created",
            Self::ObjectUpdated => "object_updated",
            Self::ReplicaRecorded => "replica_recorded",
            Self::CleanupRecorded => "cleanup_recorded",
            Self::ContributionUpdated => "contribution_updated",
            Self::PlatformAccess => "platform_access",
            Self::MemberAccess => "member_access",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "node_registered" => Some(Self::NodeRegistered),
            "node_updated" => Some(Self::NodeUpdated),
            "grant_created" => Some(Self::GrantCreated),
            "grant_updated" => Some(Self::GrantUpdated),
            "assignment_created" => Some(Self::AssignmentCreated),
            "assignment_updated" => Some(Self::AssignmentUpdated),
            "lease_changed" => Some(Self::LeaseChanged),
            "object_created" => Some(Self::ObjectCreated),
            "object_updated" => Some(Self::ObjectUpdated),
            "replica_recorded" => Some(Self::ReplicaRecorded),
            "cleanup_recorded" => Some(Self::CleanupRecorded),
            "contribution_updated" => Some(Self::ContributionUpdated),
            "platform_access" => Some(Self::PlatformAccess),
            "member_access" => Some(Self::MemberAccess),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostingTargetKind {
    Node,
    Grant,
    Assignment,
    Lease,
    Object,
    Replica,
    Contribution,
    Platform,
}

impl HostingTargetKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Grant => "grant",
            Self::Assignment => "assignment",
            Self::Lease => "lease",
            Self::Object => "object",
            Self::Replica => "replica",
            Self::Contribution => "contribution",
            Self::Platform => "platform",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "node" => Some(Self::Node),
            "grant" => Some(Self::Grant),
            "assignment" => Some(Self::Assignment),
            "lease" => Some(Self::Lease),
            "object" => Some(Self::Object),
            "replica" => Some(Self::Replica),
            "contribution" => Some(Self::Contribution),
            "platform" => Some(Self::Platform),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingTenantScope {
    Any,
    SelfHosted,
    Tenant([u8; 16]),
}

impl HostingTenantScope {
    pub fn validate(self) -> Result<(), HostingError> {
        if let Self::Tenant(tenant_id) = self {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostingCapabilities(Vec<String>);

impl HostingCapabilities {
    pub fn new(values: Vec<String>) -> Result<Self, HostingError> {
        validate_identifiers(&values, 32, "invalid capabilities")?;
        Ok(Self(values))
    }

    pub fn contains(&self, value: &str) -> bool {
        self.0.iter().any(|item| item == value)
    }

    pub fn as_slice(&self) -> &[String] {
        &self.0
    }

    pub fn into_vec(self) -> Vec<String> {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostNode {
    pub node_id: [u8; 16],
    pub endpoint_id: [u8; 32],
    pub service_subject: Subject,
    pub provider_kind: HostingProviderKind,
    pub tenant_id: Option<[u8; 16]>,
    pub instance_generation: u64,
    pub capabilities: Vec<String>,
    pub state: HostingNodeState,
    pub last_seen_ms: u64,
    pub revision: u64,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostNode {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.node_id, "zero node_id")?;
        validate_nonzero32(self.endpoint_id, "zero endpoint_id")?;
        if !self.service_subject.valid() {
            return Err(HostingError::InvalidRequest("invalid service_subject"));
        }
        validate_provider_tenant(self.provider_kind, self.tenant_id)?;
        if self.instance_generation == 0 {
            return Err(HostingError::InvalidRequest("zero instance_generation"));
        }
        validate_identifiers(&self.capabilities, 32, "invalid capabilities")?;
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingGrant {
    pub grant_id: [u8; 16],
    pub kind: HostingGrantKind,
    pub issuer: Subject,
    pub subject_node: [u8; 16],
    pub group_id: Option<[u8; 16]>,
    pub actions: Vec<String>,
    pub storage_limit_bytes: u64,
    pub bandwidth_limit_bps: u64,
    pub retention_ms: u64,
    pub expires_at_ms: u64,
    pub revision: u64,
    pub device_generation: u64,
    pub instance_generation: u64,
    pub parent_grant_id: Option<[u8; 16]>,
    pub device_parent_grant_id: Option<[u8; 16]>,
    pub tenant_id: Option<[u8; 16]>,
    pub state: HostingGrantState,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostingGrant {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.grant_id, "zero grant_id")?;
        if !self.issuer.valid() {
            return Err(HostingError::InvalidRequest("invalid issuer"));
        }
        validate_nonzero16(self.subject_node, "zero subject_node")?;
        validate_identifiers(&self.actions, 64, "invalid actions")?;
        if self.expires_at_ms == 0 {
            return Err(HostingError::InvalidRequest("zero expires_at_ms"));
        }
        if self.device_generation == 0 {
            return Err(HostingError::InvalidRequest("zero device_generation"));
        }
        if self.instance_generation == 0 {
            return Err(HostingError::InvalidRequest("zero instance_generation"));
        }
        if let Some(group_id) = self.group_id {
            validate_nonzero16(group_id, "zero group_id")?;
        }
        if let Some(parent) = self.parent_grant_id {
            validate_nonzero16(parent, "zero parent_grant_id")?;
        }
        if let Some(parent) = self.device_parent_grant_id {
            validate_nonzero16(parent, "zero device_parent_grant_id")?;
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        match self.kind {
            HostingGrantKind::DeviceAllow => {
                if self.group_id.is_some()
                    || self.parent_grant_id.is_some()
                    || self.device_parent_grant_id.is_some()
                {
                    return Err(HostingError::InvalidRequest(
                        "device grant cannot target a group or parent",
                    ));
                }
            }
            HostingGrantKind::GroupDelegation => {
                if self.group_id.is_none()
                    || self.parent_grant_id.is_some()
                    || self.device_parent_grant_id.is_some()
                {
                    return Err(HostingError::InvalidRequest(
                        "group delegation requires group_id only",
                    ));
                }
            }
            HostingGrantKind::RuntimePermit => {
                if self.group_id.is_none()
                    || self.parent_grant_id.is_none()
                    || self.device_parent_grant_id.is_none()
                {
                    return Err(HostingError::InvalidRequest(
                        "runtime permit requires group_id, group parent and device parent",
                    ));
                }
                if self.parent_grant_id == self.device_parent_grant_id {
                    return Err(HostingError::InvalidRequest(
                        "runtime permit parents must be distinct grants",
                    ));
                }
            }
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingAssignment {
    pub assignment_id: [u8; 16],
    pub group_id: [u8; 16],
    pub node_id: [u8; 16],
    pub provider_kind: HostingProviderKind,
    pub tenant_id: Option<[u8; 16]>,
    pub actions: Vec<String>,
    pub state: HostingAssignmentState,
    pub lease_id: Option<[u8; 16]>,
    pub lease_until_ms: u64,
    pub writer_generation: u64,
    pub revision: u64,
    pub quota_bytes: u64,
    pub used_bytes: u64,
    pub retention_until_ms: u64,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostingAssignment {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.assignment_id, "zero assignment_id")?;
        validate_nonzero16(self.group_id, "zero group_id")?;
        validate_nonzero16(self.node_id, "zero node_id")?;
        validate_provider_tenant(self.provider_kind, self.tenant_id)?;
        validate_identifiers(&self.actions, 64, "invalid actions")?;
        if self.writer_generation == 0 {
            return Err(HostingError::InvalidRequest("zero writer_generation"));
        }
        if self.used_bytes > self.quota_bytes {
            return Err(HostingError::InvalidRequest(
                "used_bytes exceeds quota_bytes",
            ));
        }
        if self.retention_until_ms == 0 {
            return Err(HostingError::InvalidRequest("zero retention_until_ms"));
        }
        if let Some(lease_id) = self.lease_id {
            validate_nonzero16(lease_id, "zero lease_id")?;
            if self.lease_until_ms == 0 {
                return Err(HostingError::InvalidRequest("zero lease_until_ms"));
            }
        } else if self.lease_until_ms != 0 {
            return Err(HostingError::InvalidRequest(
                "lease_until_ms requires lease_id",
            ));
        }
        if matches!(
            self.state,
            HostingAssignmentState::Active | HostingAssignmentState::Degraded
        ) && self.lease_id.is_none()
        {
            return Err(HostingError::InvalidRequest(
                "active assignment requires a lease",
            ));
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingLease {
    pub lease_id: [u8; 16],
    pub assignment_id: [u8; 16],
    pub owner_node_id: [u8; 16],
    pub writer_generation: u64,
    pub state: HostingLeaseState,
    pub acquired_ms: u64,
    pub renewed_ms: u64,
    pub expires_ms: u64,
    pub revision: u64,
    pub tenant_id: Option<[u8; 16]>,
    pub blocked_reason: Option<String>,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostingLease {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.lease_id, "zero lease_id")?;
        validate_nonzero16(self.assignment_id, "zero assignment_id")?;
        validate_nonzero16(self.owner_node_id, "zero owner_node_id")?;
        if self.writer_generation == 0 {
            return Err(HostingError::InvalidRequest("zero writer_generation"));
        }
        if self.acquired_ms == 0 {
            return Err(HostingError::InvalidRequest("zero acquired_ms"));
        }
        if self.renewed_ms < self.acquired_ms {
            return Err(HostingError::InvalidRequest(
                "renewed_ms before acquired_ms",
            ));
        }
        if self.expires_ms < self.renewed_ms {
            return Err(HostingError::InvalidRequest("expires_ms before renewed_ms"));
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        match (&self.blocked_reason, self.state) {
            (Some(reason), HostingLeaseState::Blocked) => {
                if reason.is_empty() || reason.len() > 128 || reason.chars().any(char::is_control) {
                    return Err(HostingError::InvalidRequest("invalid blocked_reason"));
                }
            }
            (None, HostingLeaseState::Blocked) => {
                return Err(HostingError::InvalidRequest(
                    "blocked lease requires blocked_reason",
                ));
            }
            (Some(_), _) => {
                return Err(HostingError::InvalidRequest(
                    "unexpected blocked_reason on lease",
                ));
            }
            (None, _) => {}
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostedObject {
    pub object_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub size_bytes: u64,
    pub group_id: [u8; 16],
    pub source_publisher: Subject,
    pub assignment_id: [u8; 16],
    pub state: HostingObjectState,
    pub retention_until_ms: u64,
    pub replica_count: u32,
    pub verified_at_ms: Option<u64>,
    pub revision: u64,
    pub tenant_id: Option<[u8; 16]>,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostedObject {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.object_id, "zero object_id")?;
        validate_nonzero32(self.manifest_id, "zero manifest_id")?;
        validate_nonzero32(self.final_digest, "zero final_digest")?;
        validate_nonzero16(self.group_id, "zero group_id")?;
        if !self.source_publisher.valid() {
            return Err(HostingError::InvalidRequest("invalid source_publisher"));
        }
        validate_nonzero16(self.assignment_id, "zero assignment_id")?;
        if self.retention_until_ms == 0 {
            return Err(HostingError::InvalidRequest("zero retention_until_ms"));
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        if let Some(verified_at_ms) = self.verified_at_ms {
            if verified_at_ms == 0 {
                return Err(HostingError::InvalidRequest("zero verified_at_ms"));
            }
        }
        match self.state {
            HostingObjectState::Preparing => {
                if self.replica_count != 0 || self.verified_at_ms.is_some() {
                    return Err(HostingError::InvalidRequest(
                        "preparing object cannot have verified replicas",
                    ));
                }
            }
            HostingObjectState::Hosted | HostingObjectState::Published => {
                if self.replica_count == 0 || self.verified_at_ms.is_none() {
                    return Err(HostingError::InvalidRequest(
                        "hosted object requires a verified replica",
                    ));
                }
            }
            HostingObjectState::Degraded
            | HostingObjectState::Revoked
            | HostingObjectState::Expired => {}
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostedReplica {
    pub replica_id: [u8; 16],
    pub object_id: [u8; 16],
    pub node_id: [u8; 16],
    pub storage_ref: String,
    pub bytes_verified: u64,
    pub state: HostingReplicaState,
    pub verified_at_ms: Option<u64>,
    pub revision: u64,
    pub tenant_id: Option<[u8; 16]>,
    pub operation_id: String,
    pub created_ms: u64,
    pub updated_ms: u64,
}

impl HostedReplica {
    pub fn validate(&self) -> Result<(), HostingError> {
        validate_nonzero16(self.replica_id, "zero replica_id")?;
        validate_nonzero16(self.object_id, "zero object_id")?;
        validate_nonzero16(self.node_id, "zero node_id")?;
        if self.storage_ref.is_empty()
            || self.storage_ref.len() > 512
            || self.storage_ref.chars().any(char::is_control)
        {
            return Err(HostingError::InvalidRequest("invalid storage_ref"));
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        if let Some(verified_at_ms) = self.verified_at_ms {
            if verified_at_ms == 0 {
                return Err(HostingError::InvalidRequest("zero verified_at_ms"));
            }
        }
        match self.state {
            HostingReplicaState::Preparing | HostingReplicaState::Removed => {
                if self.verified_at_ms.is_some() {
                    return Err(HostingError::InvalidRequest(
                        "unverified replica cannot have verified_at_ms",
                    ));
                }
            }
            HostingReplicaState::Verified => {
                if self.verified_at_ms.is_none() {
                    return Err(HostingError::InvalidRequest(
                        "verified replica requires verified_at_ms",
                    ));
                }
            }
            HostingReplicaState::Degraded => {}
        }
        validate_common_metadata(
            self.revision,
            &self.operation_id,
            self.created_ms,
            self.updated_ms,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingEvent {
    pub event_id: u64,
    pub kind: HostingEventKind,
    pub actor: Subject,
    pub service_subject: Option<Subject>,
    pub target_kind: HostingTargetKind,
    pub target_id: [u8; 16],
    pub result_code: String,
    pub revision: u64,
    pub tenant_id: Option<[u8; 16]>,
    pub at_ms: u64,
}

impl HostingEvent {
    pub fn validate_draft(&self) -> Result<(), HostingError> {
        if self.event_id != 0 {
            return Err(HostingError::InvalidRequest("draft event_id must be zero"));
        }
        self.validate_fields()
    }

    pub fn validate_stored(&self) -> Result<(), HostingError> {
        if self.event_id == 0 {
            return Err(HostingError::InvalidRequest("stored event_id is zero"));
        }
        self.validate_fields()
    }

    fn validate_fields(&self) -> Result<(), HostingError> {
        if !self.actor.valid() {
            return Err(HostingError::InvalidRequest("invalid event actor"));
        }
        if self.service_subject.is_some_and(|subject| !subject.valid()) {
            return Err(HostingError::InvalidRequest("invalid service_subject"));
        }
        validate_nonzero16(self.target_id, "zero target_id")?;
        if self.result_code.is_empty()
            || self.result_code.len() > 64
            || !self
                .result_code
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
        {
            return Err(HostingError::InvalidRequest("invalid result_code"));
        }
        if self.revision == 0 {
            return Err(HostingError::InvalidRequest("zero event revision"));
        }
        if let Some(tenant_id) = self.tenant_id {
            validate_nonzero16(tenant_id, "zero tenant_id")?;
        }
        if self.at_ms == 0 {
            return Err(HostingError::InvalidRequest("zero at_ms"));
        }
        Ok(())
    }
}

fn validate_common_metadata(
    revision: u64,
    operation_id: &str,
    created_ms: u64,
    updated_ms: u64,
) -> Result<(), HostingError> {
    if revision == 0 {
        return Err(HostingError::InvalidRequest("zero revision"));
    }
    if operation_id.is_empty()
        || operation_id.len() > 128
        || operation_id.chars().any(char::is_control)
    {
        return Err(HostingError::InvalidRequest("invalid operation_id"));
    }
    if created_ms == 0 {
        return Err(HostingError::InvalidRequest("zero created_ms"));
    }
    if updated_ms < created_ms {
        return Err(HostingError::InvalidRequest("updated_ms before created_ms"));
    }
    Ok(())
}

fn validate_provider_tenant(
    provider_kind: HostingProviderKind,
    tenant_id: Option<[u8; 16]>,
) -> Result<(), HostingError> {
    match (provider_kind, tenant_id) {
        (HostingProviderKind::SelfHosted, None) => Ok(()),
        (HostingProviderKind::Platform, Some(tenant_id)) => {
            validate_nonzero16(tenant_id, "zero tenant_id")
        }
        _ => Err(HostingError::InvalidRequest(
            "provider_kind and tenant_id do not match",
        )),
    }
}

fn validate_nonzero16(value: [u8; 16], message: &'static str) -> Result<(), HostingError> {
    if value.iter().all(|byte| *byte == 0) {
        return Err(HostingError::InvalidRequest(message));
    }
    Ok(())
}

fn validate_nonzero32(value: [u8; 32], message: &'static str) -> Result<(), HostingError> {
    if value.iter().all(|byte| *byte == 0) {
        return Err(HostingError::InvalidRequest(message));
    }
    Ok(())
}

fn validate_identifiers(
    values: &[String],
    max_items: usize,
    message: &'static str,
) -> Result<(), HostingError> {
    if values.is_empty() || values.len() > max_items {
        return Err(HostingError::InvalidRequest(message));
    }
    let mut seen = HashSet::with_capacity(values.len());
    for value in values {
        if value.is_empty()
            || value.len() > 64
            || !value.chars().all(|ch| {
                ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '.' | '-')
            })
            || !seen.insert(value.as_str())
        {
            return Err(HostingError::InvalidRequest(message));
        }
    }
    Ok(())
}

/// Single-writer hosting persistence port. Implementations must validate
/// revisions, immutable fields, operation idempotency and tenant filters in the
/// same short transaction as the record write.
pub trait HostingRepository: Send + Sync {
    fn save_node(&self, node: &HostNode) -> Result<(), HostingError>;
    fn load_node(&self, node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError>;
    fn list_nodes(&self, tenant: HostingTenantScope) -> Result<Vec<HostNode>, HostingError>;

    fn save_grant(&self, grant: &HostingGrant) -> Result<(), HostingError>;
    fn load_grant(&self, grant_id: [u8; 16]) -> Result<Option<HostingGrant>, HostingError>;
    fn list_grants(
        &self,
        tenant: HostingTenantScope,
        node_id: Option<[u8; 16]>,
        group_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingGrant>, HostingError>;

    fn save_assignment(&self, assignment: &HostingAssignment) -> Result<(), HostingError>;
    fn load_assignment(
        &self,
        assignment_id: [u8; 16],
    ) -> Result<Option<HostingAssignment>, HostingError>;
    fn list_assignments(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        node_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingAssignment>, HostingError>;

    fn save_lease(&self, lease: &HostingLease) -> Result<(), HostingError>;
    fn load_lease(&self, lease_id: [u8; 16]) -> Result<Option<HostingLease>, HostingError>;
    fn list_leases(
        &self,
        tenant: HostingTenantScope,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingLease>, HostingError>;

    fn save_object(&self, object: &HostedObject) -> Result<(), HostingError>;
    fn load_object(&self, object_id: [u8; 16]) -> Result<Option<HostedObject>, HostingError>;
    fn list_objects(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedObject>, HostingError>;

    fn save_replica(&self, replica: &HostedReplica) -> Result<(), HostingError>;
    fn load_replica(&self, replica_id: [u8; 16]) -> Result<Option<HostedReplica>, HostingError>;
    fn list_replicas(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedReplica>, HostingError>;

    fn append_event(&self, event: &HostingEvent) -> Result<u64, HostingError>;
    fn list_events(
        &self,
        tenant: HostingTenantScope,
        limit: usize,
    ) -> Result<Vec<HostingEvent>, HostingError>;

    fn save_contribution(&self, contribution: &HostingContribution) -> Result<(), HostingError>;
    fn load_contribution(
        &self,
        contribution_id: [u8; 16],
    ) -> Result<Option<HostingContribution>, HostingError>;
    fn list_contributions(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingContribution>, HostingError>;

    fn load_resource_ledger(
        &self,
        ledger_id: [u8; 16],
    ) -> Result<Option<HostingResourceLedger>, HostingError>;
    fn save_resource_ledger(&self, ledger: &HostingResourceLedger) -> Result<(), HostingError>;

    fn save_remote_request(&self, record: &HostingRemoteRequestRecord) -> Result<(), HostingError>;
    /// Atomically appends the audit event and saves a new remote request
    /// record, returning the stored audit event id. If the record already
    /// exists, replay verification runs, no duplicate event is appended and
    /// `None` is returned; conflicts or validation failures write neither row.
    fn save_remote_request_with_event(
        &self,
        record: &HostingRemoteRequestRecord,
        event: &HostingEvent,
    ) -> Result<Option<u64>, HostingError>;
    fn load_remote_request(
        &self,
        tenant_id: [u8; 16],
        operation_id: &str,
    ) -> Result<Option<HostingRemoteRequestRecord>, HostingError>;
}

pub trait HostingFactory: Send + Sync {
    fn open(&self) -> Result<Arc<dyn HostingRepository>, HostingError>;
    fn open_read_only(&self) -> Result<Arc<dyn HostingRepository>, HostingError>;
}
