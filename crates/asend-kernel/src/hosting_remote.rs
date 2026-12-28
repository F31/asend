//! Transport-neutral logical contract for future cross-machine hosting.
//!
//! Phase 0 only defines logical request/response shapes and pure validation.
//! It performs no I/O, framing, persistence, authorization against stored
//! grants, or transport work; no listener or wire encoding is implied.

use std::fmt;

use crate::domain::Subject;
use crate::hosting::HostingError;

pub const HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION: u16 = 1;
pub const HOSTING_REMOTE_MAX_OPERATION_ID_LEN: usize = 128;
pub const HOSTING_REMOTE_MAX_STATE_LEN: usize = 64;
pub const HOSTING_REMOTE_MAX_PUBLIC_PAYLOAD_LEN: usize = 12_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingRemoteChannel {
    PlatformOps,
    MemberContent,
}

impl HostingRemoteChannel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlatformOps => "platform_ops",
            Self::MemberContent => "member_content",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingRemoteAction {
    PlatformStatusRead,
    PlatformEventsRead,
    PlatformExportRead,
    PlatformLeaseRecovery,
    PlatformForceTakeover,
    PlatformRemoteWrite,
    MemberObjectStatus,
    MemberRetrieve,
    ContributionEnable,
    ContributionUpload,
    ContributionStop,
}

impl HostingRemoteAction {
    pub const fn channel(self) -> HostingRemoteChannel {
        match self {
            Self::PlatformStatusRead
            | Self::PlatformEventsRead
            | Self::PlatformExportRead
            | Self::PlatformLeaseRecovery
            | Self::PlatformForceTakeover
            | Self::PlatformRemoteWrite => HostingRemoteChannel::PlatformOps,
            Self::MemberObjectStatus
            | Self::MemberRetrieve
            | Self::ContributionEnable
            | Self::ContributionUpload
            | Self::ContributionStop => HostingRemoteChannel::MemberContent,
        }
    }

    pub const fn is_platform_control(self) -> bool {
        matches!(
            self,
            Self::PlatformLeaseRecovery | Self::PlatformForceTakeover | Self::PlatformRemoteWrite
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteRequest {
    pub protocol_version: u16,
    pub channel: HostingRemoteChannel,
    pub request_id: [u8; 16],
    pub operation_id: String,
    pub request_digest: [u8; 32],
    pub tenant_id: [u8; 16],
    pub service_subject: Option<Subject>,
    pub instance_generation: u64,
    pub caller_subject: Subject,
    pub caller_endpoint_id: [u8; 32],
    pub caller_group_id: Option<[u8; 16]>,
    pub caller_group_epoch: Option<u64>,
    pub action: HostingRemoteAction,
    pub target_object_id: Option<[u8; 16]>,
    pub target_assignment_id: Option<[u8; 16]>,
    pub target_lease_id: Option<[u8; 16]>,
    pub target_contribution_id: Option<[u8; 16]>,
    pub expected_revision: Option<u64>,
    pub writer_generation: Option<u64>,
    pub deadline_ms: u64,
    pub expires_at_ms: u64,
    pub replay_nonce: [u8; 16],
    pub old_writer_isolated: Option<bool>,
    pub device_owner_consent: Option<bool>,
    pub byte_count: Option<u64>,
    pub max_bandwidth_bps: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteMemberBinding {
    pub group_id: [u8; 16],
    pub group_epoch: u64,
    pub subject: Subject,
    pub endpoint_id: [u8; 32],
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteValidationContext {
    pub now_ms: u64,
    pub expected_tenant_id: Option<[u8; 16]>,
    pub expected_service_subject: Option<Subject>,
    pub current_instance_generation: u64,
    pub member_binding: Option<HostingRemoteMemberBinding>,
    pub target_revision: Option<u64>,
    pub target_writer_generation: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingRemoteResultClass {
    Success,
    Rejected,
    Conflict,
    Unknown,
    Unavailable,
}

impl HostingRemoteResultClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Rejected => "rejected",
            Self::Conflict => "conflict",
            Self::Unknown => "unknown",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "success" => Some(Self::Success),
            "rejected" => Some(Self::Rejected),
            "conflict" => Some(Self::Conflict),
            "unknown" => Some(Self::Unknown),
            "unavailable" => Some(Self::Unavailable),
            _ => None,
        }
    }
}

/// Persistent replay/idempotency record for a remote hosting request. The
/// record stores identity, request digest, replay nonce and the public result
/// summary only; it never stores content bytes, secrets or paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteRequestRecord {
    pub tenant_id: [u8; 16],
    pub operation_id: String,
    pub request_id: [u8; 16],
    pub request_digest: [u8; 32],
    pub replay_nonce: [u8; 16],
    pub result: HostingRemoteResultClass,
    pub result_code: String,
    pub revision: Option<u64>,
    pub state: Option<String>,
    pub created_ms: u64,
    pub expires_at_ms: u64,
}

impl HostingRemoteRequestRecord {
    pub fn validate(&self) -> Result<(), HostingError> {
        if !nonzero16(self.tenant_id)
            || !nonzero16(self.request_id)
            || !nonzero32(self.request_digest)
            || !nonzero16(self.replay_nonce)
        {
            return Err(HostingError::InvalidRequest(
                "missing or invalid remote request record identifiers",
            ));
        }
        if !valid_operation_id(&self.operation_id) {
            return Err(HostingError::InvalidRequest(
                "invalid remote request operation_id",
            ));
        }
        if self.result_code.is_empty()
            || self.result_code.len() > HOSTING_REMOTE_MAX_OPERATION_ID_LEN
            || self.result_code.chars().any(char::is_control)
        {
            return Err(HostingError::InvalidRequest(
                "invalid remote request result_code",
            ));
        }
        if self.revision == Some(0) {
            return Err(HostingError::InvalidRequest(
                "zero remote request record revision",
            ));
        }
        if self
            .state
            .as_deref()
            .is_some_and(|state| !valid_state(state))
        {
            return Err(HostingError::InvalidRequest(
                "invalid remote request record state",
            ));
        }
        if self.created_ms == 0 || self.expires_at_ms <= self.created_ms {
            return Err(HostingError::InvalidRequest(
                "invalid remote request record timestamps",
            ));
        }
        Ok(())
    }

    /// Compares an existing record with an incoming record carrying the same
    /// tenant/operation key. Same digest/identity/result replays succeed; a
    /// clock rollback is rejected; anything else is an operation conflict.
    pub fn verify_replay(&self, incoming: &Self) -> Result<(), HostingError> {
        self.validate()?;
        incoming.validate()?;
        if incoming.created_ms < self.created_ms {
            return Err(HostingError::ClockUntrusted);
        }
        if self.tenant_id != incoming.tenant_id
            || self.operation_id != incoming.operation_id
            || self.request_id != incoming.request_id
            || self.request_digest != incoming.request_digest
            || self.replay_nonce != incoming.replay_nonce
            || self.result != incoming.result
            || self.result_code != incoming.result_code
            || self.revision != incoming.revision
            || self.state != incoming.state
        {
            return Err(HostingError::OperationConflict);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingRemoteValidationError {
    UnsupportedVersion,
    InvalidRequest(&'static str),
    TenantMismatch,
    ServiceSubjectMismatch,
    OperatorUnauthorized,
    MemberNotAuthorized,
    GenerationStale { expected: u64, actual: u64 },
    RevisionConflict { expected: u64, actual: u64 },
    WriterGenerationConflict { expected: u64, actual: u64 },
    TakeoverBlocked,
    Expired,
    DeadlineInvalid,
    ControlNotFrozen,
}

impl HostingRemoteValidationError {
    pub const fn result_code(&self) -> &'static str {
        match self {
            Self::UnsupportedVersion => "HOSTING_REMOTE_VERSION_UNSUPPORTED",
            Self::InvalidRequest(_) => "INVALID_HOSTING_REQUEST",
            Self::TenantMismatch => "HOSTING_TENANT_MISMATCH",
            Self::ServiceSubjectMismatch => "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH",
            Self::OperatorUnauthorized => "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED",
            Self::MemberNotAuthorized => "HOSTING_NOT_AUTHORIZED",
            Self::GenerationStale { .. } => "HOSTING_GENERATION_STALE",
            Self::RevisionConflict { .. } => "HOSTING_VERSION_CONFLICT",
            Self::WriterGenerationConflict { .. } => "HOSTING_LEASE_CONFLICT",
            Self::TakeoverBlocked => "HOSTING_TAKEOVER_BLOCKED",
            Self::Expired => "HOSTING_GRANT_EXPIRED",
            Self::DeadlineInvalid => "HOSTING_REMOTE_DEADLINE_INVALID",
            Self::ControlNotFrozen => "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
        }
    }

    pub const fn result_class(&self) -> HostingRemoteResultClass {
        match self {
            Self::GenerationStale { .. }
            | Self::RevisionConflict { .. }
            | Self::WriterGenerationConflict { .. } => HostingRemoteResultClass::Conflict,
            _ => HostingRemoteResultClass::Rejected,
        }
    }
}

impl fmt::Display for HostingRemoteValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion => f.write_str("unsupported hosting remote protocol version"),
            Self::InvalidRequest(message) => write!(f, "invalid hosting remote request: {message}"),
            Self::TenantMismatch => f.write_str("hosting remote tenant mismatch"),
            Self::ServiceSubjectMismatch => f.write_str("hosting remote service subject mismatch"),
            Self::OperatorUnauthorized => f.write_str("hosting remote operator unauthorized"),
            Self::MemberNotAuthorized => f.write_str("hosting remote member not authorized"),
            Self::GenerationStale { expected, actual } => write!(
                f,
                "hosting remote instance generation stale: expected {expected}, actual {actual}"
            ),
            Self::RevisionConflict { expected, actual } => write!(
                f,
                "hosting remote revision conflict: expected {expected}, actual {actual}"
            ),
            Self::WriterGenerationConflict { expected, actual } => write!(
                f,
                "hosting remote writer generation conflict: expected {expected}, actual {actual}"
            ),
            Self::TakeoverBlocked => {
                f.write_str("hosting remote takeover blocked: old writer isolation not proven")
            }
            Self::Expired => f.write_str("hosting remote grant is expired"),
            Self::DeadlineInvalid => f.write_str("hosting remote deadline is invalid"),
            Self::ControlNotFrozen => {
                f.write_str("hosting platform remote control contract is not frozen")
            }
        }
    }
}

impl std::error::Error for HostingRemoteValidationError {}

fn nonzero16(value: [u8; 16]) -> bool {
    value.iter().any(|byte| *byte != 0)
}

fn nonzero32(value: [u8; 32]) -> bool {
    value.iter().any(|byte| *byte != 0)
}

fn valid_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= HOSTING_REMOTE_MAX_OPERATION_ID_LEN
        && !value.chars().any(char::is_control)
}

fn valid_state(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= HOSTING_REMOTE_MAX_STATE_LEN
        && !value.chars().any(char::is_control)
}

/// Phase 0 pure logical validation. It checks shape, identity/tenant bindings
/// against the caller-supplied context, instance generation, revision, writer
/// generation, deadlines and takeover proof. It does not read or write state.
pub fn validate_hosting_remote_request(
    request: &HostingRemoteRequest,
    context: &HostingRemoteValidationContext,
) -> Result<(), HostingRemoteValidationError> {
    if request.protocol_version != HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION {
        return Err(HostingRemoteValidationError::UnsupportedVersion);
    }
    if request.channel != request.action.channel() {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "channel does not match action",
        ));
    }
    if !nonzero16(request.request_id)
        || !nonzero32(request.request_digest)
        || !nonzero16(request.tenant_id)
        || !nonzero16(request.replay_nonce)
        || !valid_operation_id(&request.operation_id)
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "missing or invalid request metadata",
        ));
    }
    if !request.caller_subject.valid() || !nonzero32(request.caller_endpoint_id) {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "missing or invalid caller identity",
        ));
    }
    if request
        .service_subject
        .is_some_and(|subject| !subject.valid())
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "invalid service subject",
        ));
    }
    if request
        .caller_group_id
        .is_some_and(|group_id| !nonzero16(group_id))
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "zero caller group id",
        ));
    }
    if request
        .target_lease_id
        .is_some_and(|lease_id| !nonzero16(lease_id))
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "zero target lease id",
        ));
    }
    if request.expected_revision == Some(0) || request.writer_generation == Some(0) {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "zero revision or writer generation",
        ));
    }
    if request.byte_count == Some(0) || request.max_bandwidth_bps == Some(0) {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "zero byte_count or max_bandwidth_bps",
        ));
    }
    if context.current_instance_generation == 0 || request.instance_generation == 0 {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "zero instance generation",
        ));
    }

    match request.action {
        HostingRemoteAction::PlatformStatusRead
        | HostingRemoteAction::PlatformEventsRead
        | HostingRemoteAction::PlatformExportRead => {}
        HostingRemoteAction::PlatformLeaseRecovery | HostingRemoteAction::PlatformForceTakeover => {
            require_target16(request.target_assignment_id)?;
            if request.expected_revision.is_none() {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "missing expected_revision",
                ));
            }
        }
        HostingRemoteAction::PlatformRemoteWrite => {
            require_target16(request.target_assignment_id)?;
            if request.expected_revision.is_none() || request.writer_generation.is_none() {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "missing expected_revision or writer_generation",
                ));
            }
        }
        HostingRemoteAction::MemberObjectStatus | HostingRemoteAction::MemberRetrieve => {
            require_target16(request.target_object_id)?;
        }
        HostingRemoteAction::ContributionEnable => {
            require_target16(request.target_object_id)?;
            if request.max_bandwidth_bps.is_none() {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "missing max_bandwidth_bps",
                ));
            }
        }
        HostingRemoteAction::ContributionUpload => {
            require_target16(request.target_contribution_id)?;
            if request.byte_count.is_none() {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "missing byte_count",
                ));
            }
        }
        HostingRemoteAction::ContributionStop => {
            require_target16(request.target_contribution_id)?;
            if request.expected_revision.is_none() {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "missing expected_revision",
                ));
            }
        }
    }

    if request.expires_at_ms <= context.now_ms {
        return Err(HostingRemoteValidationError::Expired);
    }
    if request.deadline_ms <= context.now_ms || request.deadline_ms > request.expires_at_ms {
        return Err(HostingRemoteValidationError::DeadlineInvalid);
    }

    match request.action.channel() {
        HostingRemoteChannel::PlatformOps => {
            let expected_subject = context
                .expected_service_subject
                .ok_or(HostingRemoteValidationError::OperatorUnauthorized)?;
            if context.expected_tenant_id != Some(request.tenant_id) {
                return Err(HostingRemoteValidationError::TenantMismatch);
            }
            if request.service_subject != Some(expected_subject) {
                return Err(HostingRemoteValidationError::ServiceSubjectMismatch);
            }
            if request.caller_subject != expected_subject {
                return Err(HostingRemoteValidationError::OperatorUnauthorized);
            }
        }
        HostingRemoteChannel::MemberContent => {
            if let Some(expected_tenant_id) = context.expected_tenant_id {
                if expected_tenant_id != request.tenant_id {
                    return Err(HostingRemoteValidationError::TenantMismatch);
                }
            }
            let binding = context
                .member_binding
                .as_ref()
                .filter(|binding| binding.active)
                .ok_or(HostingRemoteValidationError::MemberNotAuthorized)?;
            if binding.subject != request.caller_subject
                || binding.endpoint_id != request.caller_endpoint_id
                || request.caller_group_id != Some(binding.group_id)
                || request.caller_group_epoch != Some(binding.group_epoch)
            {
                return Err(HostingRemoteValidationError::MemberNotAuthorized);
            }
        }
    }

    if request.instance_generation != context.current_instance_generation {
        return Err(HostingRemoteValidationError::GenerationStale {
            expected: context.current_instance_generation,
            actual: request.instance_generation,
        });
    }
    if let (Some(expected), Some(actual)) = (request.expected_revision, context.target_revision) {
        if expected != actual {
            return Err(HostingRemoteValidationError::RevisionConflict { expected, actual });
        }
    }
    if let (Some(requested), Some(actual)) =
        (request.writer_generation, context.target_writer_generation)
    {
        if requested != actual {
            return Err(HostingRemoteValidationError::WriterGenerationConflict {
                expected: actual,
                actual: requested,
            });
        }
    }

    if request.action.is_platform_control() {
        if matches!(
            request.action,
            HostingRemoteAction::PlatformLeaseRecovery | HostingRemoteAction::PlatformForceTakeover
        ) && request.old_writer_isolated != Some(true)
        {
            return Err(HostingRemoteValidationError::TakeoverBlocked);
        }
        return Err(HostingRemoteValidationError::ControlNotFrozen);
    }
    Ok(())
}

fn require_target16(value: Option<[u8; 16]>) -> Result<(), HostingRemoteValidationError> {
    if value.is_some_and(nonzero16) {
        Ok(())
    } else {
        Err(HostingRemoteValidationError::InvalidRequest(
            "missing or zero target id",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteResponse {
    pub protocol_version: u16,
    pub request_id: [u8; 16],
    pub operation_id: String,
    pub result: HostingRemoteResultClass,
    pub result_code: String,
    pub revision: Option<u64>,
    pub state: Option<String>,
    pub authoritative_query_required: bool,
    pub public_payload: Option<String>,
}

pub const HOSTING_REMOTE_RESULT_UNKNOWN: &str = "HOSTING_RESULT_UNKNOWN";

impl HostingRemoteResponse {
    pub fn unknown(request_id: [u8; 16], operation_id: &str) -> Self {
        Self {
            protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
            request_id,
            operation_id: operation_id.to_string(),
            result: HostingRemoteResultClass::Unknown,
            result_code: HOSTING_REMOTE_RESULT_UNKNOWN.to_string(),
            revision: None,
            state: None,
            authoritative_query_required: true,
            public_payload: None,
        }
    }

    pub fn for_validation_error(
        request: &HostingRemoteRequest,
        error: HostingRemoteValidationError,
    ) -> Self {
        Self {
            protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
            request_id: request.request_id,
            operation_id: request.operation_id.clone(),
            result: error.result_class(),
            result_code: error.result_code().to_string(),
            revision: None,
            state: None,
            authoritative_query_required: false,
            public_payload: None,
        }
    }

    pub const fn is_success(&self) -> bool {
        matches!(self.result, HostingRemoteResultClass::Success)
            && !self.authoritative_query_required
    }

    pub const fn requires_authoritative_query(&self) -> bool {
        matches!(self.result, HostingRemoteResultClass::Unknown)
            || self.authoritative_query_required
    }
}

/// Validates the logical response invariants: an unknown result must require an
/// authoritative query and can never be treated as success; success must carry
/// an authoritative revision/state and cannot require a follow-up query.
pub fn validate_hosting_remote_response(
    response: &HostingRemoteResponse,
) -> Result<(), HostingRemoteValidationError> {
    if response.protocol_version != HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION {
        return Err(HostingRemoteValidationError::UnsupportedVersion);
    }
    if !nonzero16(response.request_id) || !valid_operation_id(&response.operation_id) {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "missing or invalid response metadata",
        ));
    }
    if response.result_code.is_empty()
        || response.result_code.len() > HOSTING_REMOTE_MAX_OPERATION_ID_LEN
        || response.result_code.chars().any(char::is_control)
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "missing or invalid result_code",
        ));
    }
    if response
        .state
        .as_deref()
        .is_some_and(|state| !valid_state(state))
    {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "invalid response state",
        ));
    }
    if response.public_payload.as_deref().is_some_and(|payload| {
        payload.is_empty()
            || payload.len() > HOSTING_REMOTE_MAX_PUBLIC_PAYLOAD_LEN
            || payload.chars().any(char::is_control)
    }) {
        return Err(HostingRemoteValidationError::InvalidRequest(
            "invalid public response payload",
        ));
    }
    match response.result {
        HostingRemoteResultClass::Unknown => {
            if response.result_code.as_str() != HOSTING_REMOTE_RESULT_UNKNOWN
                || !response.authoritative_query_required
            {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "unknown result requires authoritative query",
                ));
            }
        }
        HostingRemoteResultClass::Success => {
            if response.authoritative_query_required
                || response.result_code.as_str() == HOSTING_REMOTE_RESULT_UNKNOWN
                || response.revision.is_none_or(|revision| revision == 0)
                || response.state.is_none()
            {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "success requires authoritative revision/state",
                ));
            }
        }
        HostingRemoteResultClass::Rejected
        | HostingRemoteResultClass::Conflict
        | HostingRemoteResultClass::Unavailable => {
            if response.result_code.as_str() == HOSTING_REMOTE_RESULT_UNKNOWN {
                return Err(HostingRemoteValidationError::InvalidRequest(
                    "unknown result_code requires unknown classification",
                ));
            }
        }
    }
    Ok(())
}
