use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use asend_kernel::config::{
    DEFAULT_FILE_BLOCK_BYTES, HOSTING_BANDWIDTH_WINDOW_MS, HOSTING_MAX_OBJECT_BYTES,
    HOSTING_NODE_FRESH_MS, HOSTING_REMOTE_CONTROL_STATE,
};
use asend_kernel::{
    blake3_32, check_hosting_capacity, compute_final_digest,
    evaluate_hosting_external_storage_candidate, hosting_resource_ledger_id, FileManifest,
    HostNode, HostedObject, HostedReplica, HostingAssignment, HostingAssignmentState,
    HostingCapacityBudget, HostingCapacityDenial, HostingContentStoreError, HostingContribution,
    HostingContributionState, HostingError, HostingEvent, HostingEventKind, HostingGrant,
    HostingGrantKind, HostingGrantState, HostingHealthState, HostingLease, HostingLeaseState,
    HostingNodeState, HostingObjectState, HostingPlatformControlApproval,
    HostingPlatformControlApprovalContext, HostingPlatformControlApprovalError,
    HostingProjectionState, HostingProviderKind, HostingRemoteAction, HostingRemoteRequestRecord,
    HostingReplicaState, HostingRepository, HostingResourceLedger, HostingResourceScope,
    HostingStorageDecisionDenial, HostingStorageProbeError, HostingStorageRequirement,
    HostingStorageSnapshot, HostingTargetKind, HostingTenantScope, ManifestEntry, Subject,
    TransferKey, TransferState, HOSTING_MAX_EVENT_PAGE,
};

use super::{
    hex, valid_operation_id, valid_subject, AppError, AppResult, AppService, CallerContext,
};

#[derive(Debug, Clone)]
pub struct HostingNodeRegisterRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub endpoint_id: [u8; 32],
    pub service_subject: Subject,
    pub provider_kind: HostingProviderKind,
    pub tenant_id: Option<[u8; 16]>,
    pub instance_generation: u64,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HostingDeviceGrantRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub node_id: [u8; 16],
    pub actions: Vec<String>,
    pub storage_limit_bytes: u64,
    pub bandwidth_limit_bps: u64,
    pub retention_ms: u64,
    pub expires_at_ms: u64,
    pub device_generation: u64,
}

#[derive(Debug, Clone)]
pub struct HostingGroupGrantRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub node_id: [u8; 16],
    pub group_id: [u8; 16],
    pub actions: Vec<String>,
    pub storage_limit_bytes: u64,
    pub bandwidth_limit_bps: u64,
    pub retention_ms: u64,
    pub expires_at_ms: u64,
    pub device_generation: u64,
}

#[derive(Debug, Clone)]
pub struct HostingPermitRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub node_id: [u8; 16],
    pub group_id: [u8; 16],
    pub device_grant_id: [u8; 16],
    pub group_grant_id: [u8; 16],
    pub expected_device_revision: u64,
    pub expected_group_revision: u64,
    pub expected_device_generation: u64,
    pub expected_instance_generation: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingAssignmentCreateRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub permit_id: [u8; 16],
}

#[derive(Debug, Clone)]
pub struct HostingLeaseAcquireRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub lease_until_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseRenewRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub lease_id: [u8; 16],
    pub expected_revision: u64,
    pub lease_until_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseFreezeRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub lease_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseUnfreezeRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub lease_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseStageRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub previous_lease_id: [u8; 16],
    pub expected_previous_revision: u64,
    pub target_node_id: [u8; 16],
    pub lease_until_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseActivateRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub lease_id: [u8; 16],
    pub previous_lease_id: [u8; 16],
    pub expected_revision: u64,
    pub old_writer_isolated: bool,
}

#[derive(Debug, Clone)]
pub struct HostingLeaseReconcileRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub lease_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingLeaseOutcome {
    pub assignment: HostingAssignment,
    pub lease: HostingLease,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingWriterAuthorization {
    pub assignment: HostingAssignment,
    pub lease: HostingLease,
}

#[derive(Debug, Clone)]
pub struct HostingCapacityAdmissionRequest {
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
    /// Outstanding bytes reserved by other local tasks (R).
    pub reserved_bytes: u64,
    /// Worst-case new bytes for this operation (B).
    pub worst_case_bytes: u64,
    /// Minimum free-space floor kept untouched (H).
    pub reserve_floor_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingCapacityAdmission {
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
    pub free_bytes: u64,
    pub reserved_bytes: u64,
    pub worst_case_bytes: u64,
    pub reserve_floor_bytes: u64,
    pub quota_bytes: u64,
    pub used_bytes: u64,
    pub remaining_quota_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingHealthCheck {
    pub state: HostingHealthState,
    pub reason_code: String,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingAssignmentHealth {
    pub assignment_id: [u8; 16],
    pub group_id: [u8; 16],
    pub node_id: [u8; 16],
    pub assignment_state: HostingAssignmentState,
    pub lease_id: Option<[u8; 16]>,
    pub writer_generation: u64,
    pub revision: u64,
    pub quota_bytes: u64,
    pub used_bytes: u64,
    pub available: bool,
    pub health: HostingHealthState,
    pub reason_codes: Vec<String>,
    pub checks: BTreeMap<String, HostingHealthCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingGrantSummary {
    pub grant_id: [u8; 16],
    pub kind: HostingGrantKind,
    pub subject_node: [u8; 16],
    pub group_id: Option<[u8; 16]>,
    pub actions: Vec<String>,
    pub state: HostingGrantState,
    pub revision: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingHealthProjection {
    pub checked_at_ms: u64,
    pub available: bool,
    pub state: HostingProjectionState,
    pub reason_code: String,
    pub missing: Vec<String>,
    pub checks: BTreeMap<String, HostingHealthCheck>,
    pub grants: Vec<HostingGrantSummary>,
    pub items: Vec<HostingAssignmentHealth>,
}

/// Public hosted-object summary for local UI selection. It intentionally omits
/// source paths, storage references, operation ids and bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingObjectSummary {
    pub object_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub size_bytes: u64,
    pub group_id: [u8; 16],
    pub assignment_id: [u8; 16],
    pub state: HostingObjectState,
    pub retention_until_ms: u64,
    pub replica_count: u32,
    pub verified_at_ms: Option<u64>,
    pub revision: u64,
}

/// Public member-contribution summary for the real contribution panel. It
/// omits operation ids and any local path or content detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingContributionSummary {
    pub contribution_id: [u8; 16],
    pub object_id: [u8; 16],
    pub assignment_id: [u8; 16],
    pub group_id: [u8; 16],
    pub node_id: [u8; 16],
    pub member: Subject,
    pub max_bandwidth_bps: u64,
    pub expires_at_ms: u64,
    pub uploaded_bytes: u64,
    pub state: HostingContributionState,
    pub revision: u64,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingWorkspaceProjection {
    pub health: HostingHealthProjection,
    pub objects: Vec<HostingObjectSummary>,
    pub contributions: Vec<HostingContributionSummary>,
}

#[derive(Debug, Clone)]
pub struct HostingGrantRevokeRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub grant_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone)]
pub struct HostingAssignmentRevokeRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone)]
pub struct HostingCleanupRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingExpiryOutcome {
    pub expired_grants: usize,
    pub expired_assignments: usize,
    pub expired_objects: usize,
    pub expired_contributions: usize,
    pub expired_leases: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingCleanupOutcome {
    pub assignment: HostingAssignment,
    pub objects_stopped: usize,
    pub replicas_marked_removed: usize,
    pub controlled_replicas_erased: usize,
    pub user_local_copies_removed: bool,
    pub complete: bool,
    pub remaining_obligations: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingPlatformAccessAction {
    StatusRead,
    EventsRead,
}

impl HostingPlatformAccessAction {
    pub const fn result_code(self) -> &'static str {
        match self {
            Self::StatusRead => "PLATFORM_STATUS_READ",
            Self::EventsRead => "PLATFORM_EVENTS_READ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingPlatformControlAction {
    LeaseRecovery,
    ForceTakeover,
    RemoteWrite,
}

impl HostingPlatformControlAction {
    pub const fn result_code(self) -> &'static str {
        match self {
            Self::LeaseRecovery => "PLATFORM_LEASE_RECOVERY_REFUSED",
            Self::ForceTakeover => "PLATFORM_FORCE_TAKEOVER_REFUSED",
            Self::RemoteWrite => "PLATFORM_REMOTE_WRITE_REFUSED",
        }
    }

    pub const fn remote_action(self) -> HostingRemoteAction {
        match self {
            Self::LeaseRecovery => HostingRemoteAction::PlatformLeaseRecovery,
            Self::ForceTakeover => HostingRemoteAction::PlatformForceTakeover,
            Self::RemoteWrite => HostingRemoteAction::PlatformRemoteWrite,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformControlRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub tenant_id: [u8; 16],
    pub action: HostingPlatformControlAction,
    pub assignment_id: [u8; 16],
    pub lease_id: Option<[u8; 16]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformControlApprovalRequest {
    pub control: HostingPlatformControlRequest,
    pub approval: Option<HostingPlatformControlApproval>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformLeaseSummary {
    pub lease_id: [u8; 16],
    pub assignment_id: [u8; 16],
    pub owner_node_id: [u8; 16],
    pub writer_generation: u64,
    pub state: HostingLeaseState,
    pub expires_ms: u64,
    pub revision: u64,
    pub expired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformAuditSummary {
    pub events_included: usize,
    pub result_codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformOpsSnapshot {
    pub tenant_id: [u8; 16],
    pub service_subject: Subject,
    pub data_location: String,
    pub checked_at_ms: u64,
    pub health: HostingHealthProjection,
    pub objects: Vec<HostingObjectSummary>,
    pub contributions: Vec<HostingContributionSummary>,
    pub leases: Vec<HostingPlatformLeaseSummary>,
    pub audit: HostingPlatformAuditSummary,
    pub audit_events: Vec<HostingEvent>,
    pub remote_control_contract: &'static str,
    pub remote_control_enabled: bool,
    pub content_bytes_accessible: bool,
    pub bypasses_user_grants: bool,
    pub force_takeover_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct HostingObjectPrepareRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub size_bytes: u64,
    pub retention_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingObjectCopyRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub object_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingObjectCopyOutcome {
    pub object: HostedObject,
    pub replica: HostedReplica,
}

#[derive(Debug, Clone)]
pub struct HostingObjectPublishRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub object_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
}

#[derive(Debug, Clone)]
pub struct HostingObjectRetrieveRequest {
    pub caller: CallerContext,
    pub object_id: [u8; 16],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRetrieveOutcome {
    pub object: HostedObject,
    pub replica: HostedReplica,
    pub bytes: Vec<u8>,
    pub final_digest: [u8; 32],
    pub content_verified: bool,
    pub delivered_bytes: u64,
    pub member_saved: bool,
    pub saved_barrier: &'static str,
}

#[derive(Debug, Clone)]
pub struct HostingLocalSaveRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub object_id: [u8; 16],
    pub file_name: String,
    pub conversation_id: Option<[u8; 16]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingLocalSaveOutcome {
    pub operation_id: String,
    pub object_id: [u8; 16],
    pub transfer_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub hosted_final_digest: [u8; 32],
    pub final_digest: [u8; 32],
    pub delivered_bytes: u64,
    pub state: &'static str,
    pub member_saved: bool,
    pub saved_evidence: bool,
    pub saved_barrier: &'static str,
}

#[derive(Debug, Clone)]
pub struct HostingRemoteLocalSaveRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub object_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub hosted_final_digest: [u8; 32],
    pub size_bytes: u64,
    pub file_name: String,
    pub origin_subject: Subject,
    pub origin_endpoint_id: [u8; 32],
    pub conversation_id: Option<[u8; 16]>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct HostingContributionEnableRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub object_id: [u8; 16],
    pub device_owner_consent: bool,
    pub max_bandwidth_bps: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct HostingContributionUploadRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub contribution_id: [u8; 16],
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct HostingContributionStopRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub contribution_id: [u8; 16],
    pub expected_revision: u64,
}

#[derive(Debug, Clone)]
pub struct HostingFileImportRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub writer_generation: u64,
    pub source_path: PathBuf,
    pub retention_ms: u64,
}

impl AppService {
    pub fn register_hosting_node(
        &self,
        request: &HostingNodeRegisterRequest,
    ) -> AppResult<HostNode> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        self.reject_platform_service_subject(&request.caller)?;
        if request.provider_kind == HostingProviderKind::Platform {
            if !self.hosting_platform.is_enabled() {
                return Err(AppError::forbidden(
                    "HOSTING_PLATFORM_DISABLED",
                    "platform hosting mode is disabled; enable it explicitly via typed CLI configuration",
                ));
            }
            if request.tenant_id != self.hosting_platform.tenant_id() {
                return Err(AppError::forbidden(
                    "HOSTING_TENANT_MISMATCH",
                    "platform node tenant does not match the configured tenant",
                ));
            }
            if self.hosting_platform.service_subject() != Some(request.service_subject)
                || request.service_subject == request.caller.subject
            {
                return Err(AppError::forbidden(
                    "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH",
                    "platform node requires the configured independent service subject",
                ));
            }
        }
        let now = self.now_ms();
        let node_id = hosting_id(&format!("hosting-node:{}", request.operation_id));
        let node = HostNode {
            node_id,
            endpoint_id: request.endpoint_id,
            service_subject: request.service_subject,
            provider_kind: request.provider_kind,
            tenant_id: request.tenant_id,
            instance_generation: request.instance_generation,
            capabilities: request.capabilities.clone(),
            state: HostingNodeState::Registered,
            last_seen_ms: 0,
            revision: 1,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        node.validate().map_err(map_hosting_error)?;
        if let Some(existing) = self.hosting.load_node(node_id).map_err(map_hosting_error)? {
            if node_matches_request(&existing, request) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different hosting node request",
            ));
        }
        self.hosting.save_node(&node).map_err(map_hosting_error)?;
        Ok(node)
    }

    pub fn create_hosting_device_grant(
        &self,
        request: &HostingDeviceGrantRequest,
    ) -> AppResult<HostingGrant> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        self.reject_platform_service_subject(&request.caller)?;
        let now = self.now_ms();
        validate_future_expiry(request.expires_at_ms, now)?;
        let node = self.load_hosting_node(request.node_id)?;
        ensure_node_usable(&node)?;
        let grant_id = hosting_id(&format!("hosting-grant:{}", request.operation_id));
        let grant = HostingGrant {
            grant_id,
            kind: HostingGrantKind::DeviceAllow,
            issuer: request.caller.subject,
            subject_node: request.node_id,
            group_id: None,
            actions: request.actions.clone(),
            storage_limit_bytes: request.storage_limit_bytes,
            bandwidth_limit_bps: request.bandwidth_limit_bps,
            retention_ms: request.retention_ms,
            expires_at_ms: request.expires_at_ms,
            revision: 1,
            device_generation: request.device_generation,
            instance_generation: node.instance_generation,
            parent_grant_id: None,
            device_parent_grant_id: None,
            tenant_id: node.tenant_id,
            state: HostingGrantState::Granted,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        grant.validate().map_err(map_hosting_error)?;
        if let Some(existing) = self
            .hosting
            .load_grant(grant_id)
            .map_err(map_hosting_error)?
        {
            if grant_matches_device_request(&existing, request, &node) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different device grant request",
            ));
        }
        self.hosting.save_grant(&grant).map_err(map_hosting_error)?;
        Ok(grant)
    }

    pub fn create_hosting_group_grant(
        &self,
        request: &HostingGroupGrantRequest,
    ) -> AppResult<HostingGrant> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        validate_future_expiry(request.expires_at_ms, now)?;
        let node = self.load_hosting_node(request.node_id)?;
        ensure_node_usable(&node)?;
        self.authorize_group_operator(request.group_id, &request.caller)?;
        let grant_id = hosting_id(&format!("hosting-grant:{}", request.operation_id));
        let grant = HostingGrant {
            grant_id,
            kind: HostingGrantKind::GroupDelegation,
            issuer: request.caller.subject,
            subject_node: request.node_id,
            group_id: Some(request.group_id),
            actions: request.actions.clone(),
            storage_limit_bytes: request.storage_limit_bytes,
            bandwidth_limit_bps: request.bandwidth_limit_bps,
            retention_ms: request.retention_ms,
            expires_at_ms: request.expires_at_ms,
            revision: 1,
            device_generation: request.device_generation,
            instance_generation: node.instance_generation,
            parent_grant_id: None,
            device_parent_grant_id: None,
            tenant_id: node.tenant_id,
            state: HostingGrantState::Granted,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        grant.validate().map_err(map_hosting_error)?;
        if let Some(existing) = self
            .hosting
            .load_grant(grant_id)
            .map_err(map_hosting_error)?
        {
            if grant_matches_group_request(&existing, request, &node) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different group grant request",
            ));
        }
        self.hosting.save_grant(&grant).map_err(map_hosting_error)?;
        Ok(grant)
    }

    pub fn issue_hosting_permit(&self, request: &HostingPermitRequest) -> AppResult<HostingGrant> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        validate_future_expiry(request.expires_at_ms, now)?;
        self.authorize_group_operator(request.group_id, &request.caller)?;
        let node = self.load_hosting_node(request.node_id)?;
        ensure_node_usable(&node)?;
        let device = self.load_hosting_grant(request.device_grant_id)?;
        let group = self.load_hosting_grant(request.group_grant_id)?;
        if device.kind != HostingGrantKind::DeviceAllow
            || group.kind != HostingGrantKind::GroupDelegation
        {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "grant kinds do not form a device and group delegation pair",
            ));
        }
        if node.tenant_id != device.tenant_id || node.tenant_id != group.tenant_id {
            return Err(AppError::forbidden(
                "HOSTING_TENANT_MISMATCH",
                "hosting tenant does not match node and parent grants",
            ));
        }
        if device.subject_node != node.node_id
            || group.subject_node != node.node_id
            || group.group_id != Some(request.group_id)
            || group.issuer != request.caller.subject
        {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "hosting grants do not match node, group or group operator",
            ));
        }
        ensure_grant_usable(&device, now)?;
        ensure_grant_usable(&group, now)?;
        if device.revision != request.expected_device_revision
            || group.revision != request.expected_group_revision
        {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "parent grant revision changed; reload before issuing a permit",
            ));
        }
        if node.instance_generation != request.expected_instance_generation
            || device.instance_generation != request.expected_instance_generation
            || group.instance_generation != request.expected_instance_generation
            || device.device_generation != request.expected_device_generation
            || group.device_generation != request.expected_device_generation
        {
            return Err(AppError::conflict(
                "HOSTING_GENERATION_STALE",
                "hosting generation is stale; refresh node and grant state",
            ));
        }
        let mut actions = Vec::new();
        for action in &device.actions {
            if group.actions.contains(action) && !actions.contains(action) {
                actions.push(action.clone());
            }
        }
        if actions.is_empty() {
            return Err(AppError::forbidden(
                "HOSTING_SCOPE_EMPTY",
                "device allow and group delegation actions have no intersection",
            ));
        }
        let expires_at_ms = device
            .expires_at_ms
            .min(group.expires_at_ms)
            .min(request.expires_at_ms);
        let grant_id = hosting_id(&format!("hosting-grant:{}", request.operation_id));
        let permit = HostingGrant {
            grant_id,
            kind: HostingGrantKind::RuntimePermit,
            issuer: request.caller.subject,
            subject_node: request.node_id,
            group_id: Some(request.group_id),
            actions: actions.clone(),
            storage_limit_bytes: device.storage_limit_bytes.min(group.storage_limit_bytes),
            bandwidth_limit_bps: device.bandwidth_limit_bps.min(group.bandwidth_limit_bps),
            retention_ms: device.retention_ms.min(group.retention_ms),
            expires_at_ms,
            revision: 1,
            device_generation: request.expected_device_generation,
            instance_generation: request.expected_instance_generation,
            parent_grant_id: Some(request.group_grant_id),
            device_parent_grant_id: Some(request.device_grant_id),
            tenant_id: node.tenant_id,
            state: HostingGrantState::Active,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        permit.validate().map_err(map_hosting_error)?;
        if let Some(existing) = self
            .hosting
            .load_grant(grant_id)
            .map_err(map_hosting_error)?
        {
            if permit_matches_request(&existing, &permit, request) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different permit request",
            ));
        }
        self.hosting
            .save_grant(&permit)
            .map_err(map_hosting_error)?;
        Ok(permit)
    }

    pub fn authorize_hosting_action(
        &self,
        permit_id: [u8; 16],
        action: &str,
    ) -> AppResult<HostingGrant> {
        if !valid_action(action) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "invalid hosting action",
            ));
        }
        let permit = self.load_hosting_grant(permit_id)?;
        if permit.kind != HostingGrantKind::RuntimePermit {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "grant is not a runtime permit",
            ));
        }
        let now = self.now_ms();
        ensure_grant_usable(&permit, now)?;
        if !permit.actions.iter().any(|item| item == action) {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "action is not in the runtime permit scope",
            ));
        }
        let node = self.load_hosting_node(permit.subject_node)?;
        ensure_node_usable(&node)?;
        if node.instance_generation != permit.instance_generation {
            return Err(AppError::conflict(
                "HOSTING_GENERATION_STALE",
                "hosting node instance generation changed",
            ));
        }
        let device_id = permit.device_parent_grant_id.ok_or_else(|| {
            AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "runtime permit has no device parent",
            )
        })?;
        let group_id = permit.parent_grant_id.ok_or_else(|| {
            AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "runtime permit has no group parent",
            )
        })?;
        let device = self.load_hosting_grant(device_id)?;
        let group = self.load_hosting_grant(group_id)?;
        if device.kind != HostingGrantKind::DeviceAllow
            || group.kind != HostingGrantKind::GroupDelegation
            || device.subject_node != permit.subject_node
            || group.subject_node != permit.subject_node
            || group.group_id != permit.group_id
            || device.tenant_id != permit.tenant_id
            || group.tenant_id != permit.tenant_id
            || node.tenant_id != permit.tenant_id
        {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "runtime permit parent linkage or tenant no longer matches",
            ));
        }
        ensure_grant_usable(&device, now)?;
        ensure_grant_usable(&group, now)?;
        if !device.actions.iter().any(|item| item == action)
            || !group.actions.iter().any(|item| item == action)
        {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "action is no longer allowed by both parent grants",
            ));
        }
        Ok(permit)
    }

    pub fn create_hosting_assignment(
        &self,
        request: &HostingAssignmentCreateRequest,
    ) -> AppResult<HostingAssignment> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let permit = self.authorize_hosting_action(request.permit_id, "storage")?;
        let group_id = permit.group_id.ok_or_else(|| {
            AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "runtime permit has no group scope",
            )
        })?;
        self.authorize_group_operator(group_id, &request.caller)?;
        if permit.issuer != request.caller.subject {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "caller does not own the runtime permit",
            ));
        }
        let node = self.load_hosting_node(permit.subject_node)?;
        ensure_node_usable(&node)?;
        if permit.storage_limit_bytes == 0 || permit.retention_ms == 0 {
            return Err(AppError::conflict(
                "HOSTING_CAPACITY_INSUFFICIENT",
                "permit has no storage quota or retention window",
            ));
        }
        let retention_until_ms = now
            .checked_add(permit.retention_ms)
            .filter(|until| *until > now)
            .ok_or_else(|| {
                AppError::invalid("INVALID_HOSTING_REQUEST", "retention window overflow")
            })?;
        let assignment_id = hosting_id(&format!("hosting-assignment:{}", request.operation_id));
        let assignment = HostingAssignment {
            assignment_id,
            group_id,
            node_id: node.node_id,
            provider_kind: node.provider_kind,
            tenant_id: permit.tenant_id,
            actions: permit.actions.clone(),
            state: HostingAssignmentState::Preparing,
            lease_id: None,
            lease_until_ms: 0,
            writer_generation: 1,
            revision: 1,
            quota_bytes: permit.storage_limit_bytes,
            used_bytes: 0,
            retention_until_ms,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        assignment.validate().map_err(map_hosting_error)?;
        if let Some(existing) = self
            .hosting
            .load_assignment(assignment_id)
            .map_err(map_hosting_error)?
        {
            if assignment_matches_request(&existing, request, &permit) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different assignment request",
            ));
        }
        self.hosting
            .save_assignment(&assignment)
            .map_err(map_hosting_error)?;
        Ok(assignment)
    }

    pub fn acquire_hosting_lease(
        &self,
        request: &HostingLeaseAcquireRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        validate_future_expiry(request.lease_until_ms, now)?;
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        self.ensure_assignment_grants_current(&assignment, now)?;
        let lease_id = hosting_id(&format!("hosting-lease:{}", request.operation_id));
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.acquire");
        let assignment_operation_id =
            derived_operation_id(&request.operation_id, "assignment.acquire");
        if let Some(existing) = self
            .hosting
            .load_lease(lease_id)
            .map_err(map_hosting_error)?
        {
            if existing.assignment_id == assignment.assignment_id
                && existing.owner_node_id == assignment.node_id
                && existing.writer_generation == assignment.writer_generation
                && existing.expires_ms == request.lease_until_ms
                && existing.tenant_id == assignment.tenant_id
                && existing.operation_id == lease_operation_id
            {
                if assignment.lease_id == Some(lease_id) {
                    return Ok(HostingLeaseOutcome {
                        assignment,
                        lease: existing,
                    });
                }
                if assignment.state == HostingAssignmentState::Preparing
                    && assignment.lease_id.is_none()
                {
                    let updated = self.activate_assignment_lease(
                        &assignment,
                        &existing,
                        &assignment_operation_id,
                        now,
                    )?;
                    return Ok(HostingLeaseOutcome {
                        assignment: updated,
                        lease: existing,
                    });
                }
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease acquire request",
            ));
        }
        if assignment.state != HostingAssignmentState::Preparing || assignment.lease_id.is_some() {
            return Err(lease_conflict("assignment already has an active lease"));
        }
        let lease = HostingLease {
            lease_id,
            assignment_id: assignment.assignment_id,
            owner_node_id: assignment.node_id,
            writer_generation: assignment.writer_generation,
            state: HostingLeaseState::Held,
            acquired_ms: now,
            renewed_ms: now,
            expires_ms: request.lease_until_ms,
            revision: 1,
            tenant_id: assignment.tenant_id,
            blocked_reason: None,
            operation_id: lease_operation_id,
            created_ms: now,
            updated_ms: now,
        };
        lease.validate().map_err(map_hosting_error)?;
        self.hosting.save_lease(&lease).map_err(map_hosting_error)?;
        let updated =
            self.activate_assignment_lease(&assignment, &lease, &assignment_operation_id, now)?;
        Ok(HostingLeaseOutcome {
            assignment: updated,
            lease,
        })
    }

    pub fn renew_hosting_lease(
        &self,
        request: &HostingLeaseRenewRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        validate_future_expiry(request.lease_until_ms, now)?;
        let lease = self.load_hosting_lease(request.lease_id)?;
        let assignment = self.load_hosting_assignment(lease.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.renew");
        if lease.operation_id == lease_operation_id
            && lease.state == HostingLeaseState::Held
            && lease.expires_ms == request.lease_until_ms
        {
            return Ok(HostingLeaseOutcome { assignment, lease });
        }
        if lease.operation_id == lease_operation_id {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease renewal",
            ));
        }
        if lease.state == HostingLeaseState::Expired
            || (lease.state == HostingLeaseState::Frozen && lease.expires_ms <= now)
        {
            return Err(lease_expired());
        }
        if lease.state != HostingLeaseState::Held || assignment.lease_id != Some(lease.lease_id) {
            return Err(lease_conflict("lease is not the active writer lease"));
        }
        if lease.revision != request.expected_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "lease revision changed; reload before renewing",
            ));
        }
        if lease.expires_ms <= now {
            self.persist_expired_lease(&lease, request.caller.subject, now)?;
            return Err(lease_expired());
        }
        if assignment.lease_until_ms <= now {
            return Err(lease_expired());
        }
        if lease.tenant_id != assignment.tenant_id {
            return Err(AppError::forbidden(
                "HOSTING_TENANT_MISMATCH",
                "lease tenant does not match assignment",
            ));
        }
        let renewed = HostingLease {
            renewed_ms: now,
            expires_ms: request.lease_until_ms,
            revision: lease.revision + 1,
            operation_id: lease_operation_id,
            updated_ms: now,
            ..lease.clone()
        };
        renewed.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&renewed)
            .map_err(map_hosting_error)?;
        let updated_assignment = HostingAssignment {
            lease_until_ms: renewed.expires_ms,
            revision: assignment.revision + 1,
            operation_id: derived_operation_id(&request.operation_id, "assignment.renew"),
            updated_ms: now,
            ..assignment
        };
        updated_assignment.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_assignment(&updated_assignment)
            .map_err(map_hosting_error)?;
        Ok(HostingLeaseOutcome {
            assignment: updated_assignment,
            lease: renewed,
        })
    }

    pub fn freeze_hosting_lease(
        &self,
        request: &HostingLeaseFreezeRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let lease = self.load_hosting_lease(request.lease_id)?;
        let assignment = self.load_hosting_assignment(lease.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.freeze");
        if lease.operation_id == lease_operation_id && lease.state == HostingLeaseState::Frozen {
            return Ok(HostingLeaseOutcome { assignment, lease });
        }
        if lease.operation_id == lease_operation_id {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease freeze",
            ));
        }
        if lease.state == HostingLeaseState::Expired {
            return Err(lease_expired());
        }
        if lease.state != HostingLeaseState::Held || assignment.lease_id != Some(lease.lease_id) {
            return Err(lease_conflict("only the active held lease can be frozen"));
        }
        if lease.revision != request.expected_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "lease revision changed; reload before freezing",
            ));
        }
        if lease.expires_ms <= now {
            self.persist_expired_lease(&lease, request.caller.subject, now)?;
            return Err(lease_expired());
        }
        if assignment.lease_until_ms <= now {
            return Err(lease_expired());
        }
        let frozen = HostingLease {
            state: HostingLeaseState::Frozen,
            revision: lease.revision + 1,
            operation_id: lease_operation_id,
            updated_ms: now,
            ..lease
        };
        frozen.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&frozen)
            .map_err(map_hosting_error)?;
        Ok(HostingLeaseOutcome {
            assignment,
            lease: frozen,
        })
    }

    pub fn unfreeze_hosting_lease(
        &self,
        request: &HostingLeaseUnfreezeRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let lease = self.load_hosting_lease(request.lease_id)?;
        let assignment = self.load_hosting_assignment(lease.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.unfreeze");
        if lease.operation_id == lease_operation_id
            && lease.state == HostingLeaseState::Held
            && assignment.lease_id == Some(lease.lease_id)
        {
            return Ok(HostingLeaseOutcome { assignment, lease });
        }
        if lease.operation_id == lease_operation_id {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease unfreeze",
            ));
        }
        if lease.revision != request.expected_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "lease revision changed; reload before unfreezing",
            ));
        }
        if assignment.state != HostingAssignmentState::Active
            || assignment.lease_id != Some(lease.lease_id)
            || lease.tenant_id != assignment.tenant_id
        {
            return Err(lease_conflict(
                "only the assignment's frozen active lease can be unfrozen",
            ));
        }
        if lease.state == HostingLeaseState::Expired {
            return Err(lease_expired());
        }
        if lease.state != HostingLeaseState::Frozen {
            return Err(lease_conflict("only a frozen lease can be unfrozen"));
        }
        if lease.expires_ms <= now || assignment.lease_until_ms <= now {
            return Err(lease_expired());
        }
        let leases = self
            .hosting
            .list_leases(
                tenant_scope(assignment.tenant_id),
                Some(assignment.assignment_id),
            )
            .map_err(map_hosting_error)?;
        for candidate in &leases {
            if candidate.lease_id == lease.lease_id {
                continue;
            }
            match candidate.state {
                HostingLeaseState::Activated
                | HostingLeaseState::Reconciling
                | HostingLeaseState::Held => {
                    return Err(lease_conflict(
                        "migration target is already activated; old writer cannot be unfrozen",
                    ));
                }
                HostingLeaseState::Staged
                    if candidate.writer_generation <= lease.writer_generation =>
                {
                    return Err(lease_conflict(
                        "staged migration target generation is invalid",
                    ));
                }
                HostingLeaseState::Staged
                | HostingLeaseState::Frozen
                | HostingLeaseState::Expired
                | HostingLeaseState::Blocked => {}
            }
        }
        // Cancel unactivated staged targets first. A crash after this leaves
        // the old writer frozen and the target blocked, so retry is safe.
        for mut target in leases.into_iter().filter(|candidate| {
            candidate.lease_id != lease.lease_id && candidate.state == HostingLeaseState::Staged
        }) {
            let operation_id = derived_operation_id(
                &request.operation_id,
                &format!("lease.rollback:{}", hex(&target.lease_id)),
            );
            target.state = HostingLeaseState::Blocked;
            target.blocked_reason = Some("ROLLED_BACK_TARGET_NOT_ACTIVATED".to_string());
            target.revision += 1;
            target.operation_id = operation_id;
            target.updated_ms = now;
            target.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_lease(&target)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::LeaseChanged,
                request.caller.subject,
                HostingTargetKind::Lease,
                target.lease_id,
                "ROLLED_BACK",
                target.revision,
                target.tenant_id,
                now,
            )?;
        }
        let unfrozen = HostingLease {
            state: HostingLeaseState::Held,
            revision: lease.revision + 1,
            operation_id: lease_operation_id,
            updated_ms: now,
            ..lease
        };
        unfrozen.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&unfrozen)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::LeaseChanged,
            request.caller.subject,
            HostingTargetKind::Lease,
            unfrozen.lease_id,
            "UNFROZEN",
            unfrozen.revision,
            unfrozen.tenant_id,
            now,
        )?;
        Ok(HostingLeaseOutcome {
            assignment,
            lease: unfrozen,
        })
    }

    pub fn stage_hosting_lease(
        &self,
        request: &HostingLeaseStageRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        validate_future_expiry(request.lease_until_ms, now)?;
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let previous = self.load_hosting_lease(request.previous_lease_id)?;
        let lease_id = hosting_id(&format!("hosting-lease:{}", request.operation_id));
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.stage");
        if let Some(existing) = self
            .hosting
            .load_lease(lease_id)
            .map_err(map_hosting_error)?
        {
            if existing.assignment_id == assignment.assignment_id
                && existing.owner_node_id == request.target_node_id
                && existing.writer_generation == previous.writer_generation.saturating_add(1)
                && existing.expires_ms == request.lease_until_ms
                && existing.tenant_id == assignment.tenant_id
                && existing.operation_id == lease_operation_id
                && existing.state == HostingLeaseState::Staged
            {
                return Ok(HostingLeaseOutcome {
                    assignment,
                    lease: existing,
                });
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease stage request",
            ));
        }
        if assignment.state != HostingAssignmentState::Active
            || assignment.lease_id != Some(previous.lease_id)
            || previous.assignment_id != assignment.assignment_id
            || previous.tenant_id != assignment.tenant_id
        {
            return Err(lease_conflict(
                "migration must start from the assignment's active lease",
            ));
        }
        if !matches!(
            previous.state,
            HostingLeaseState::Frozen | HostingLeaseState::Expired
        ) {
            return Err(lease_conflict(
                "previous lease must be frozen or expired before staging",
            ));
        }
        if previous.revision != request.expected_previous_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "previous lease revision changed; reload before staging",
            ));
        }
        if request.target_node_id != assignment.node_id {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "HOST-03 migration requires the same assignment node",
            ));
        }
        let next_generation = previous
            .writer_generation
            .checked_add(1)
            .ok_or_else(|| AppError::conflict("HOSTING_LEASE_CONFLICT", "generation overflow"))?;
        let leases = self
            .hosting
            .list_leases(
                tenant_scope(assignment.tenant_id),
                Some(assignment.assignment_id),
            )
            .map_err(map_hosting_error)?;
        if leases.iter().any(|lease| {
            lease.lease_id != previous.lease_id
                && matches!(
                    lease.state,
                    HostingLeaseState::Staged
                        | HostingLeaseState::Activated
                        | HostingLeaseState::Reconciling
                )
        }) {
            return Err(lease_conflict(
                "another migration lease is already staged or active",
            ));
        }
        let staged = HostingLease {
            lease_id,
            assignment_id: assignment.assignment_id,
            owner_node_id: request.target_node_id,
            writer_generation: next_generation,
            state: HostingLeaseState::Staged,
            acquired_ms: now,
            renewed_ms: now,
            expires_ms: request.lease_until_ms,
            revision: 1,
            tenant_id: assignment.tenant_id,
            blocked_reason: None,
            operation_id: lease_operation_id,
            created_ms: now,
            updated_ms: now,
        };
        staged.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&staged)
            .map_err(map_hosting_error)?;
        Ok(HostingLeaseOutcome {
            assignment,
            lease: staged,
        })
    }

    pub fn activate_hosting_lease(
        &self,
        request: &HostingLeaseActivateRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let lease = self.load_hosting_lease(request.lease_id)?;
        let assignment = self.load_hosting_assignment(lease.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let lease_operation_id = derived_operation_id(&request.operation_id, "lease.activate");
        let assignment_operation_id =
            derived_operation_id(&request.operation_id, "assignment.activate");
        if lease.operation_id == lease_operation_id
            && assignment.lease_id == Some(lease.lease_id)
            && matches!(
                lease.state,
                HostingLeaseState::Activated
                    | HostingLeaseState::Reconciling
                    | HostingLeaseState::Held
            )
        {
            return Ok(HostingLeaseOutcome { assignment, lease });
        }
        if lease.operation_id == lease_operation_id {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different lease activation",
            ));
        }
        if !request.old_writer_isolated {
            return Err(AppError::conflict(
                "HOSTING_TAKEOVER_BLOCKED",
                "old writer isolation was not proven; takeover is blocked",
            ));
        }
        let previous = self.load_hosting_lease(request.previous_lease_id)?;
        if lease.state != HostingLeaseState::Staged
            || lease.revision != request.expected_revision
            || lease.assignment_id != assignment.assignment_id
            || lease.tenant_id != assignment.tenant_id
            || lease.owner_node_id != assignment.node_id
            || lease.expires_ms <= now
            || previous.assignment_id != assignment.assignment_id
            || !matches!(
                previous.state,
                HostingLeaseState::Frozen | HostingLeaseState::Expired
            )
            || previous.writer_generation >= lease.writer_generation
            || assignment.lease_id != Some(previous.lease_id)
            || assignment.writer_generation != previous.writer_generation
        {
            return Err(
                match (lease.state, lease.revision == request.expected_revision) {
                    (HostingLeaseState::Staged, false) => AppError::conflict(
                        "HOSTING_VERSION_CONFLICT",
                        "staged lease revision changed; reload before activating",
                    ),
                    (HostingLeaseState::Staged, true) if lease.expires_ms <= now => lease_expired(),
                    _ => lease_conflict("staged lease or frozen previous lease is invalid"),
                },
            );
        }
        let activated = HostingLease {
            state: HostingLeaseState::Activated,
            revision: lease.revision + 1,
            operation_id: lease_operation_id,
            updated_ms: now,
            ..lease
        };
        activated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&activated)
            .map_err(map_hosting_error)?;
        let switched = HostingAssignment {
            lease_id: Some(activated.lease_id),
            lease_until_ms: activated.expires_ms,
            writer_generation: activated.writer_generation,
            state: HostingAssignmentState::Active,
            revision: assignment.revision + 1,
            operation_id: assignment_operation_id,
            updated_ms: now,
            ..assignment
        };
        switched.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_assignment(&switched)
            .map_err(map_hosting_error)?;
        Ok(HostingLeaseOutcome {
            assignment: switched,
            lease: activated,
        })
    }

    pub fn begin_hosting_reconcile(
        &self,
        request: &HostingLeaseReconcileRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        self.transition_reconcile(request, false)
    }

    pub fn complete_hosting_reconcile(
        &self,
        request: &HostingLeaseReconcileRequest,
    ) -> AppResult<HostingLeaseOutcome> {
        self.transition_reconcile(request, true)
    }

    fn transition_reconcile(
        &self,
        request: &HostingLeaseReconcileRequest,
        complete: bool,
    ) -> AppResult<HostingLeaseOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let lease = self.load_hosting_lease(request.lease_id)?;
        let assignment = self.load_hosting_assignment(lease.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let tag = if complete {
            "lease.reconcile.complete"
        } else {
            "lease.reconcile.begin"
        };
        let lease_operation_id = derived_operation_id(&request.operation_id, tag);
        let (required_state, next_state) = if complete {
            (HostingLeaseState::Reconciling, HostingLeaseState::Held)
        } else {
            (HostingLeaseState::Activated, HostingLeaseState::Reconciling)
        };
        if lease.operation_id == lease_operation_id && lease.state == next_state {
            return Ok(HostingLeaseOutcome { assignment, lease });
        }
        if lease.operation_id == lease_operation_id {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different reconciliation step",
            ));
        }
        if lease.state != required_state
            || lease.revision != request.expected_revision
            || assignment.lease_id != Some(lease.lease_id)
            || assignment.writer_generation != lease.writer_generation
        {
            return Err(if lease.state == required_state {
                AppError::conflict(
                    "HOSTING_VERSION_CONFLICT",
                    "lease revision changed; reload before reconciling",
                )
            } else {
                lease_conflict("lease is not in the required reconciliation state")
            });
        }
        if lease.expires_ms <= now || assignment.lease_until_ms <= now {
            return Err(lease_expired());
        }
        let updated = HostingLease {
            state: next_state,
            revision: lease.revision + 1,
            operation_id: lease_operation_id,
            updated_ms: now,
            ..lease
        };
        updated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&updated)
            .map_err(map_hosting_error)?;
        Ok(HostingLeaseOutcome {
            assignment,
            lease: updated,
        })
    }

    pub fn authorize_hosting_write(
        &self,
        assignment_id: [u8; 16],
        lease_id: [u8; 16],
        writer_generation: u64,
    ) -> AppResult<HostingWriterAuthorization> {
        if writer_generation == 0 {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero writer_generation",
            ));
        }
        let now = self.now_ms();
        let assignment = self.load_hosting_assignment(assignment_id)?;
        let lease = self.load_hosting_lease(lease_id)?;
        match assignment.state {
            HostingAssignmentState::Active => {}
            HostingAssignmentState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_REVOKED",
                    "hosting assignment is revoked",
                ));
            }
            HostingAssignmentState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_EXPIRED",
                    "hosting assignment is expired",
                ));
            }
            HostingAssignmentState::Blocked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_BLOCKED",
                    "hosting assignment is blocked",
                ));
            }
            HostingAssignmentState::Preparing | HostingAssignmentState::Degraded => {
                return Err(lease_conflict("assignment is not active for writes"));
            }
        }
        if assignment.lease_id != Some(lease.lease_id)
            || lease.assignment_id != assignment.assignment_id
            || lease.tenant_id != assignment.tenant_id
        {
            return Err(lease_conflict(
                "lease is not the assignment's active writer lease",
            ));
        }
        if writer_generation != lease.writer_generation
            || writer_generation != assignment.writer_generation
        {
            return Err(AppError::conflict(
                "HOSTING_GENERATION_STALE",
                "writer generation is stale",
            ));
        }
        if lease.state == HostingLeaseState::Expired
            || (lease.state == HostingLeaseState::Frozen && lease.expires_ms <= now)
        {
            return Err(lease_expired());
        }
        match lease.state {
            HostingLeaseState::Held => {}
            HostingLeaseState::Blocked => {
                return Err(AppError::conflict(
                    "HOSTING_TAKEOVER_BLOCKED",
                    "lease is blocked pending repair",
                ));
            }
            _ => return Err(lease_conflict("lease state does not allow writes")),
        }
        if lease.expires_ms <= now {
            self.persist_expired_lease(&lease, system_hosting_actor(), now)?;
            return Err(lease_expired());
        }
        if assignment.lease_until_ms <= now {
            return Err(lease_expired());
        }
        self.ensure_assignment_grants_current(&assignment, now)?;
        Ok(HostingWriterAuthorization { assignment, lease })
    }

    pub fn recover_hosting_state(&self) -> AppResult<usize> {
        let now = self.now_ms();
        let assignments = self
            .hosting
            .list_assignments(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        let mut repaired = 0usize;
        for assignment in assignments {
            let leases = self
                .hosting
                .list_leases(
                    tenant_scope(assignment.tenant_id),
                    Some(assignment.assignment_id),
                )
                .map_err(map_hosting_error)?;
            if assignment.state == HostingAssignmentState::Preparing
                && assignment.lease_id.is_none()
            {
                if let Some(lease) = leases
                    .iter()
                    .filter(|lease| {
                        lease.state == HostingLeaseState::Held
                            && lease.writer_generation == assignment.writer_generation
                            && lease.expires_ms > now
                            && lease.tenant_id == assignment.tenant_id
                    })
                    .min_by_key(|lease| lease.lease_id)
                {
                    let operation_id = recovery_operation_id(
                        &assignment.assignment_id,
                        assignment.revision,
                        "assignment.recover.adopt",
                    );
                    let updated = HostingAssignment {
                        state: HostingAssignmentState::Active,
                        lease_id: Some(lease.lease_id),
                        lease_until_ms: lease.expires_ms,
                        revision: assignment.revision + 1,
                        operation_id,
                        updated_ms: now,
                        ..assignment.clone()
                    };
                    updated.validate().map_err(map_hosting_error)?;
                    self.hosting
                        .save_assignment(&updated)
                        .map_err(map_hosting_error)?;
                    repaired += 1;
                }
                continue;
            }
            if assignment.state != HostingAssignmentState::Active {
                continue;
            }
            let Some(current_lease_id) = assignment.lease_id else {
                continue;
            };
            let current = leases
                .iter()
                .find(|lease| lease.lease_id == current_lease_id);
            match current {
                Some(current)
                    if current.state == HostingLeaseState::Held
                        && current.expires_ms != assignment.lease_until_ms =>
                {
                    let operation_id = recovery_operation_id(
                        &assignment.assignment_id,
                        assignment.revision,
                        "assignment.recover.sync",
                    );
                    let updated = HostingAssignment {
                        lease_until_ms: current.expires_ms,
                        revision: assignment.revision + 1,
                        operation_id,
                        updated_ms: now,
                        ..assignment.clone()
                    };
                    updated.validate().map_err(map_hosting_error)?;
                    self.hosting
                        .save_assignment(&updated)
                        .map_err(map_hosting_error)?;
                    repaired += 1;
                }
                Some(current) if current.state == HostingLeaseState::Frozen => {
                    if let Some(next) = leases
                        .iter()
                        .filter(|lease| {
                            lease.lease_id != current_lease_id
                                && lease.state == HostingLeaseState::Activated
                                && lease.writer_generation > assignment.writer_generation
                                && lease.expires_ms > now
                                && lease.tenant_id == assignment.tenant_id
                        })
                        .max_by_key(|lease| lease.writer_generation)
                    {
                        let operation_id = recovery_operation_id(
                            &assignment.assignment_id,
                            assignment.revision,
                            "assignment.recover.activate",
                        );
                        let updated = HostingAssignment {
                            lease_id: Some(next.lease_id),
                            lease_until_ms: next.expires_ms,
                            writer_generation: next.writer_generation,
                            revision: assignment.revision + 1,
                            operation_id,
                            updated_ms: now,
                            ..assignment.clone()
                        };
                        updated.validate().map_err(map_hosting_error)?;
                        self.hosting
                            .save_assignment(&updated)
                            .map_err(map_hosting_error)?;
                        repaired += 1;
                    }
                }
                Some(_) => {}
                None => {
                    let operation_id = recovery_operation_id(
                        &assignment.assignment_id,
                        assignment.revision,
                        "assignment.recover.block",
                    );
                    let updated = HostingAssignment {
                        state: HostingAssignmentState::Blocked,
                        revision: assignment.revision + 1,
                        operation_id,
                        updated_ms: now,
                        ..assignment.clone()
                    };
                    updated.validate().map_err(map_hosting_error)?;
                    self.hosting
                        .save_assignment(&updated)
                        .map_err(map_hosting_error)?;
                    repaired += 1;
                }
            }
        }
        let assignments = self
            .hosting
            .list_assignments(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        for assignment in assignments {
            self.sync_assignment_storage_ledger(&assignment, now)?;
        }
        Ok(repaired)
    }

    pub fn revoke_hosting_grant(
        &self,
        request: &HostingGrantRevokeRequest,
    ) -> AppResult<HostingGrant> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let mut grant = self.load_hosting_grant(request.grant_id)?;
        self.authorize_grant_revocation(&grant, &request.caller)?;
        let target_operation_id = derived_operation_id(&request.operation_id, "grant.revoke");
        if grant.state != HostingGrantState::Revoked {
            if grant.revision != request.expected_revision {
                return Err(AppError::conflict(
                    "HOSTING_VERSION_CONFLICT",
                    "grant revision changed; reload before revoking",
                ));
            }
            let updated = HostingGrant {
                state: HostingGrantState::Revoked,
                revision: grant.revision + 1,
                operation_id: target_operation_id.clone(),
                updated_ms: now,
                ..grant.clone()
            };
            updated.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_grant(&updated)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::GrantUpdated,
                request.caller.subject,
                HostingTargetKind::Grant,
                updated.grant_id,
                "REVOKED",
                updated.revision,
                updated.tenant_id,
                now,
            )?;
            grant = updated;
        }

        // Re-run the cascade even when the grant was already persisted as
        // revoked, so a retry with a new operation id converges after a crash
        // between the state write and child/assignment revocation.
        let grants = self
            .hosting
            .list_grants(tenant_scope(grant.tenant_id), None, None)
            .map_err(map_hosting_error)?;
        for mut permit in grants.into_iter().filter(|permit| {
            permit.kind == HostingGrantKind::RuntimePermit
                && permit.state != HostingGrantState::Revoked
                && (permit.parent_grant_id == Some(grant.grant_id)
                    || permit.device_parent_grant_id == Some(grant.grant_id))
        }) {
            let operation_id = derived_operation_id(
                &request.operation_id,
                &format!("grant.revoke.permit:{}", hex(&permit.grant_id)),
            );
            permit.state = HostingGrantState::Revoked;
            permit.revision += 1;
            permit.operation_id = operation_id;
            permit.updated_ms = now;
            permit.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_grant(&permit)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::GrantUpdated,
                request.caller.subject,
                HostingTargetKind::Grant,
                permit.grant_id,
                "PARENT_REVOKED",
                permit.revision,
                permit.tenant_id,
                now,
            )?;
        }
        let group_filter = match grant.kind {
            HostingGrantKind::DeviceAllow => None,
            HostingGrantKind::GroupDelegation | HostingGrantKind::RuntimePermit => grant.group_id,
        };
        let assignments = self
            .hosting
            .list_assignments(tenant_scope(grant.tenant_id), group_filter, None)
            .map_err(map_hosting_error)?;
        for assignment in assignments {
            let affected = match grant.kind {
                HostingGrantKind::DeviceAllow => {
                    assignment.node_id == grant.subject_node
                        && assignment.tenant_id == grant.tenant_id
                }
                HostingGrantKind::GroupDelegation => {
                    assignment.node_id == grant.subject_node
                        && Some(assignment.group_id) == grant.group_id
                        && assignment.tenant_id == grant.tenant_id
                }
                HostingGrantKind::RuntimePermit => {
                    assignment.node_id == grant.subject_node
                        && Some(assignment.group_id) == grant.group_id
                        && assignment.tenant_id == grant.tenant_id
                }
            };
            if !affected || assignment.state == HostingAssignmentState::Revoked {
                continue;
            }
            let operation_id = derived_operation_id(
                &request.operation_id,
                &format!("grant.revoke.assignment:{}", hex(&assignment.assignment_id)),
            );
            self.revoke_assignment_record(
                assignment,
                request.caller.subject,
                &operation_id,
                now,
                "REVOKED",
            )?;
        }
        Ok(grant)
    }

    pub fn revoke_hosting_assignment(
        &self,
        request: &HostingAssignmentRevokeRequest,
    ) -> AppResult<HostingAssignment> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let target_operation_id = derived_operation_id(&request.operation_id, "assignment.revoke");
        if assignment.state == HostingAssignmentState::Revoked {
            return self.revoke_assignment_record(
                assignment,
                request.caller.subject,
                &target_operation_id,
                now,
                "REVOKED",
            );
        }
        if assignment.revision != request.expected_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "assignment revision changed; reload before revoking",
            ));
        }
        self.revoke_assignment_record(
            assignment,
            request.caller.subject,
            &target_operation_id,
            now,
            "REVOKED",
        )
    }

    pub fn expire_hosting_records(&self) -> AppResult<HostingExpiryOutcome> {
        let now = self.now_ms();
        let actor = system_hosting_actor();
        let mut expired_grants = 0usize;
        let mut expired_assignments = 0usize;
        let mut expired_objects = 0usize;
        let mut expired_contributions = 0usize;
        let mut expired_leases = 0usize;

        let grants = self
            .hosting
            .list_grants(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        for mut grant in grants {
            if matches!(
                grant.state,
                HostingGrantState::Granted | HostingGrantState::Active
            ) && grant.expires_at_ms <= now
            {
                let operation_id = derived_operation_id(
                    &format!("{}:{}", hex(&grant.grant_id), grant.revision),
                    "grant.expire",
                );
                grant.state = HostingGrantState::Expired;
                grant.revision += 1;
                grant.operation_id = operation_id;
                grant.updated_ms = now;
                grant.validate().map_err(map_hosting_error)?;
                self.hosting.save_grant(&grant).map_err(map_hosting_error)?;
                self.append_hosting_event(
                    HostingEventKind::GrantUpdated,
                    actor,
                    HostingTargetKind::Grant,
                    grant.grant_id,
                    "EXPIRED",
                    grant.revision,
                    grant.tenant_id,
                    now,
                )?;
                expired_grants += 1;
            }
        }

        let grants = self
            .hosting
            .list_grants(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        let mut grants_by_id: BTreeMap<[u8; 16], HostingGrant> = grants
            .iter()
            .cloned()
            .map(|grant| (grant.grant_id, grant))
            .collect();
        let child_permits: Vec<HostingGrant> = grants
            .iter()
            .filter(|grant| {
                grant.kind == HostingGrantKind::RuntimePermit
                    && matches!(
                        grant.state,
                        HostingGrantState::Granted | HostingGrantState::Active
                    )
                    && [grant.parent_grant_id, grant.device_parent_grant_id]
                        .into_iter()
                        .flatten()
                        .any(|parent_id| {
                            grants_by_id
                                .get(&parent_id)
                                .is_some_and(|parent| parent.state == HostingGrantState::Expired)
                        })
            })
            .cloned()
            .collect();
        for mut permit in child_permits {
            let operation_id = derived_operation_id(
                &format!("{}:{}", hex(&permit.grant_id), permit.revision),
                "permit.expire.parent",
            );
            permit.state = HostingGrantState::Expired;
            permit.revision += 1;
            permit.operation_id = operation_id;
            permit.updated_ms = now;
            permit.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_grant(&permit)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::GrantUpdated,
                actor,
                HostingTargetKind::Grant,
                permit.grant_id,
                "PARENT_EXPIRED",
                permit.revision,
                permit.tenant_id,
                now,
            )?;
            grants_by_id.insert(permit.grant_id, permit);
            expired_grants += 1;
        }

        let assignments = self
            .hosting
            .list_assignments(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        for assignment in assignments {
            if matches!(
                assignment.state,
                HostingAssignmentState::Revoked | HostingAssignmentState::Expired
            ) {
                continue;
            }
            let retention_expired = assignment.retention_until_ms <= now;
            let grant_expired =
                assignment_grant_chain_expired(grants_by_id.values(), &assignment, now);
            if !retention_expired && !grant_expired {
                continue;
            }
            let operation_id = derived_operation_id(
                &format!("{}:{}", hex(&assignment.assignment_id), assignment.revision),
                "assignment.expire",
            );
            let updated = HostingAssignment {
                state: HostingAssignmentState::Expired,
                revision: assignment.revision + 1,
                operation_id: operation_id.clone(),
                updated_ms: now,
                ..assignment.clone()
            };
            updated.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_assignment(&updated)
                .map_err(map_hosting_error)?;
            self.freeze_assignment_lease_for_stop(&updated, actor, &operation_id, now)?;
            self.append_hosting_event(
                HostingEventKind::AssignmentUpdated,
                actor,
                HostingTargetKind::Assignment,
                updated.assignment_id,
                "EXPIRED",
                updated.revision,
                updated.tenant_id,
                now,
            )?;
            expired_assignments += 1;
        }

        let objects = self
            .hosting
            .list_objects(HostingTenantScope::Any, None, None)
            .map_err(map_hosting_error)?;
        for mut object in objects {
            if matches!(
                object.state,
                HostingObjectState::Revoked | HostingObjectState::Expired
            ) || object.retention_until_ms > now
            {
                continue;
            }
            let operation_id = derived_operation_id(
                &format!("{}:{}", hex(&object.object_id), object.revision),
                "object.expire",
            );
            object.state = HostingObjectState::Expired;
            object.revision += 1;
            object.operation_id = operation_id;
            object.updated_ms = now;
            object.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_object(&object)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::ObjectUpdated,
                actor,
                HostingTargetKind::Object,
                object.object_id,
                "EXPIRED",
                object.revision,
                object.tenant_id,
                now,
            )?;
            expired_objects += 1;
        }

        let contributions = self
            .hosting
            .list_contributions(HostingTenantScope::Any, None)
            .map_err(map_hosting_error)?;
        for contribution in contributions {
            if contribution.state != HostingContributionState::Active {
                continue;
            }
            let assignment = self
                .hosting
                .load_assignment(contribution.assignment_id)
                .map_err(map_hosting_error)?;
            let object = self
                .hosting
                .load_object(contribution.object_id)
                .map_err(map_hosting_error)?;
            let should_expire = contribution.expires_at_ms <= now
                || assignment.as_ref().is_none_or(|assignment| {
                    assignment.state != HostingAssignmentState::Active
                        || assignment.retention_until_ms <= now
                })
                || object.as_ref().is_none_or(|object| {
                    object.state != HostingObjectState::Published
                        || object.retention_until_ms <= now
                });
            if !should_expire {
                continue;
            }
            self.expire_contribution_record(&contribution, actor, "contribution.expire", now)?;
            expired_contributions += 1;
        }

        let leases = self
            .hosting
            .list_leases(HostingTenantScope::Any, None)
            .map_err(map_hosting_error)?;
        for lease in leases {
            if lease.state != HostingLeaseState::Held || lease.expires_ms > now {
                continue;
            }
            self.persist_expired_lease(&lease, actor, now)?;
            expired_leases += 1;
        }

        Ok(HostingExpiryOutcome {
            expired_grants,
            expired_assignments,
            expired_objects,
            expired_contributions,
            expired_leases,
        })
    }

    pub fn cleanup_hosting_assignment(
        &self,
        request: &HostingCleanupRequest,
    ) -> AppResult<HostingCleanupOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        if !matches!(
            assignment.state,
            HostingAssignmentState::Revoked | HostingAssignmentState::Expired
        ) {
            return Err(AppError::conflict(
                "HOSTING_CLEANUP_BLOCKED",
                "assignment must be revoked or expired before cleanup",
            ));
        }
        let target_state = match assignment.state {
            HostingAssignmentState::Revoked => HostingObjectState::Revoked,
            _ => HostingObjectState::Expired,
        };
        let result_code = match target_state {
            HostingObjectState::Revoked => "REVOKED",
            _ => "EXPIRED",
        };
        let expired_contributions = self.expire_contributions_for_assignment(
            assignment.assignment_id,
            request.caller.subject,
            now,
        )?;
        let objects = self
            .hosting
            .list_objects(
                tenant_scope(assignment.tenant_id),
                Some(assignment.group_id),
                Some(assignment.assignment_id),
            )
            .map_err(map_hosting_error)?;
        let mut objects_stopped = 0usize;
        let mut replicas_marked_removed = 0usize;
        let mut controlled_replicas_erased = 0usize;
        let mut controlled_erasure_incomplete = false;
        let storage_eligible = self.ensure_hosting_storage_adapter_eligible().is_ok();
        let mut changed = false;
        for mut object in objects {
            if !matches!(
                object.state,
                HostingObjectState::Revoked | HostingObjectState::Expired
            ) {
                let operation_id = derived_operation_id(
                    &request.operation_id,
                    &format!("cleanup.object:{}", hex(&object.object_id)),
                );
                object.state = target_state;
                object.revision += 1;
                object.operation_id = operation_id;
                object.updated_ms = now;
                object.validate().map_err(map_hosting_error)?;
                self.hosting
                    .save_object(&object)
                    .map_err(map_hosting_error)?;
                self.append_hosting_event(
                    HostingEventKind::ObjectUpdated,
                    request.caller.subject,
                    HostingTargetKind::Object,
                    object.object_id,
                    result_code,
                    object.revision,
                    object.tenant_id,
                    now,
                )?;
                changed = true;
            }
            if matches!(
                object.state,
                HostingObjectState::Revoked | HostingObjectState::Expired
            ) {
                objects_stopped += 1;
            }
            let replicas = self
                .hosting
                .list_replicas(tenant_scope(assignment.tenant_id), Some(object.object_id))
                .map_err(map_hosting_error)?;
            for mut replica in replicas {
                if storage_eligible {
                    match self
                        .hosting_content
                        .erase_object(&self.data_dir, &replica.storage_ref)
                    {
                        Ok(_) => controlled_replicas_erased += 1,
                        Err(_) => controlled_erasure_incomplete = true,
                    }
                } else {
                    controlled_erasure_incomplete = true;
                }
                if replica.state != HostingReplicaState::Removed {
                    let operation_id = derived_operation_id(
                        &request.operation_id,
                        &format!("cleanup.replica:{}", hex(&replica.replica_id)),
                    );
                    replica.state = HostingReplicaState::Removed;
                    replica.verified_at_ms = None;
                    replica.revision += 1;
                    replica.operation_id = operation_id;
                    replica.updated_ms = now;
                    replica.validate().map_err(map_hosting_error)?;
                    self.hosting
                        .save_replica(&replica)
                        .map_err(map_hosting_error)?;
                    self.append_hosting_event(
                        HostingEventKind::ReplicaRecorded,
                        request.caller.subject,
                        HostingTargetKind::Replica,
                        replica.replica_id,
                        "REMOVED",
                        replica.revision,
                        replica.tenant_id,
                        now,
                    )?;
                    changed = true;
                }
                if replica.state == HostingReplicaState::Removed {
                    replicas_marked_removed += 1;
                }
            }
        }
        self.sync_assignment_storage_ledger(&assignment, now)?;
        if expired_contributions > 0 {
            changed = true;
        }
        if changed {
            self.append_hosting_event(
                HostingEventKind::CleanupRecorded,
                request.caller.subject,
                HostingTargetKind::Assignment,
                assignment.assignment_id,
                "CLEANUP_PARTIAL",
                assignment.revision,
                assignment.tenant_id,
                now,
            )?;
        }
        let mut remaining_obligations = vec!["USER_LOCAL_COPIES_NOT_VERIFIED".to_string()];
        if controlled_erasure_incomplete {
            remaining_obligations.push("CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED".to_string());
        }
        Ok(HostingCleanupOutcome {
            assignment,
            objects_stopped,
            replicas_marked_removed,
            controlled_replicas_erased,
            user_local_copies_removed: false,
            complete: false,
            remaining_obligations,
        })
    }

    pub fn hosting_events(&self, limit: usize) -> AppResult<Vec<HostingEvent>> {
        validate_hosting_event_limit(limit)?;
        self.hosting
            .list_events(HostingTenantScope::SelfHosted, limit)
            .map_err(map_hosting_error)
    }

    pub fn hosting_platform_events(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
        limit: usize,
    ) -> AppResult<Vec<HostingEvent>> {
        validate_hosting_event_limit(limit)?;
        self.authorize_platform_operator(caller, tenant_id)?;
        self.hosting
            .list_events(HostingTenantScope::Tenant(tenant_id), limit)
            .map_err(map_hosting_error)
    }

    pub(crate) fn record_hosting_member_access(
        &self,
        actor: Subject,
        tenant_id: [u8; 16],
        object_id: [u8; 16],
        revision: u64,
        replayed: bool,
        at_ms: u64,
    ) -> AppResult<()> {
        let result_code = if replayed {
            "MEMBER_RETRIEVE_REPLAYED"
        } else {
            "MEMBER_RETRIEVE_DELIVERED"
        };
        self.append_hosting_event(
            HostingEventKind::MemberAccess,
            actor,
            HostingTargetKind::Object,
            object_id,
            result_code,
            revision,
            Some(tenant_id),
            at_ms,
        )
    }

    pub fn record_platform_operator_access(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
        action: HostingPlatformAccessAction,
    ) -> AppResult<()> {
        self.authorize_platform_operator(caller, tenant_id)?;
        let now = self.now_ms();
        self.append_hosting_event(
            HostingEventKind::PlatformAccess,
            caller.subject,
            HostingTargetKind::Platform,
            tenant_id,
            action.result_code(),
            1,
            Some(tenant_id),
            now,
        )
    }

    pub fn request_platform_control(
        &self,
        request: &HostingPlatformControlRequest,
    ) -> AppResult<()> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        if request.assignment_id.iter().all(|byte| *byte == 0)
            || request
                .lease_id
                .is_some_and(|lease_id| lease_id.iter().all(|byte| *byte == 0))
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero control target id",
            ));
        }
        self.authorize_platform_operator(&request.caller, request.tenant_id)?;
        let now = self.now_ms();
        self.append_hosting_event(
            HostingEventKind::PlatformAccess,
            request.caller.subject,
            HostingTargetKind::Platform,
            request.tenant_id,
            request.action.result_code(),
            1,
            Some(request.tenant_id),
            now,
        )?;
        Err(AppError::forbidden(
            "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
            "platform remote control actions require an independent frozen approval and audit contract",
        ))
    }

    /// Validates an independent platform control approval and records its
    /// refusal or acceptance in tenant-scoped audit. Even a complete approval
    /// cannot execute remote control while the remote contract is NOT_FROZEN.
    pub fn request_platform_control_with_approval(
        &self,
        request: &HostingPlatformControlApprovalRequest,
    ) -> AppResult<()> {
        let control = &request.control;
        validate_caller(&control.caller)?;
        validate_operation_id(&control.operation_id)?;
        if control.assignment_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero control target assignment id",
            ));
        }
        let lease_id = control
            .lease_id
            .filter(|lease_id| lease_id.iter().any(|byte| *byte != 0))
            .ok_or_else(|| {
                AppError::invalid(
                    "INVALID_HOSTING_REQUEST",
                    "missing or zero control target lease id",
                )
            })?;
        self.authorize_platform_operator(&control.caller, control.tenant_id)?;
        let now = self.now_ms();
        let assignment = self.load_hosting_assignment(control.assignment_id)?;
        if assignment.tenant_id != Some(control.tenant_id) {
            return Err(AppError::forbidden(
                "HOSTING_TENANT_MISMATCH",
                "control target assignment is outside the platform tenant",
            ));
        }
        let lease = self.load_hosting_lease(lease_id)?;
        if lease.assignment_id != assignment.assignment_id
            || lease.tenant_id != Some(control.tenant_id)
        {
            return Err(AppError::conflict(
                "HOSTING_LEASE_CONFLICT",
                "control target lease does not belong to the tenant assignment",
            ));
        }
        let context = HostingPlatformControlApprovalContext {
            now_ms: now,
            tenant_id: control.tenant_id,
            operation_id: control.operation_id.clone(),
            action: control.action.remote_action(),
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease_id,
            requester: control.caller.subject,
            expected_revision: assignment.revision,
            writer_generation: lease.writer_generation,
        };
        match asend_kernel::validate_hosting_platform_control_approval(
            request.approval.as_ref(),
            &context,
        ) {
            Ok(()) => {
                self.append_hosting_event(
                    HostingEventKind::PlatformAccess,
                    control.caller.subject,
                    HostingTargetKind::Platform,
                    control.tenant_id,
                    control.action.result_code(),
                    1,
                    Some(control.tenant_id),
                    now,
                )?;
                Err(AppError::forbidden(
                    "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
                    "platform remote control actions require an independent frozen approval and audit contract",
                ))
            }
            Err(error) => {
                self.append_hosting_event(
                    HostingEventKind::PlatformAccess,
                    control.caller.subject,
                    HostingTargetKind::Platform,
                    control.tenant_id,
                    error.audit_result_code(),
                    1,
                    Some(control.tenant_id),
                    now,
                )?;
                Err(map_platform_control_approval_error(error))
            }
        }
    }

    pub fn load_hosting_remote_request(
        &self,
        tenant_id: [u8; 16],
        operation_id: &str,
    ) -> AppResult<Option<HostingRemoteRequestRecord>> {
        self.hosting
            .load_remote_request(tenant_id, operation_id)
            .map_err(map_hosting_error)
    }

    pub fn save_hosting_remote_request(
        &self,
        record: &HostingRemoteRequestRecord,
    ) -> AppResult<()> {
        self.hosting
            .save_remote_request(record)
            .map_err(map_hosting_error)
    }

    pub(crate) fn save_hosting_platform_access_and_request(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
        action: HostingPlatformAccessAction,
        record: &HostingRemoteRequestRecord,
    ) -> AppResult<Option<HostingEvent>> {
        self.authorize_platform_operator(caller, tenant_id)?;
        let mut event = HostingEvent {
            event_id: 0,
            kind: HostingEventKind::PlatformAccess,
            actor: caller.subject,
            service_subject: self.platform_service_subject_for_tenant(Some(tenant_id)),
            target_kind: HostingTargetKind::Platform,
            target_id: tenant_id,
            result_code: action.result_code().to_string(),
            revision: 1,
            tenant_id: Some(tenant_id),
            at_ms: record.created_ms,
        };
        event.validate_draft().map_err(map_hosting_error)?;
        let event_id = self
            .hosting
            .save_remote_request_with_event(record, &event)
            .map_err(map_hosting_error)?;
        match event_id {
            Some(event_id) => {
                event.event_id = event_id;
                event.validate_stored().map_err(map_hosting_error)?;
                Ok(Some(event))
            }
            None => Ok(None),
        }
    }

    pub(crate) fn save_hosting_member_retrieval(
        &self,
        record: &HostingRemoteRequestRecord,
        actor: Subject,
        tenant_id: [u8; 16],
        object_id: [u8; 16],
        revision: u64,
        at_ms: u64,
    ) -> AppResult<()> {
        let event = HostingEvent {
            event_id: 0,
            kind: HostingEventKind::MemberAccess,
            actor,
            service_subject: self.platform_service_subject_for_tenant(Some(tenant_id)),
            target_kind: HostingTargetKind::Object,
            target_id: object_id,
            result_code: "MEMBER_RETRIEVE_DELIVERED".into(),
            revision,
            tenant_id: Some(tenant_id),
            at_ms,
        };
        event.validate_draft().map_err(map_hosting_error)?;
        self.hosting
            .save_remote_request_with_event(record, &event)
            .map(|_| ())
            .map_err(map_hosting_error)
    }

    pub fn hosting_platform_ops_snapshot(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
        event_limit: usize,
    ) -> AppResult<HostingPlatformOpsSnapshot> {
        validate_hosting_event_limit(event_limit)?;
        self.authorize_platform_operator(caller, tenant_id)?;
        let health = self.hosting_health_scoped(HostingTenantScope::Tenant(tenant_id))?;
        let checked_at_ms = health.checked_at_ms;
        let mut objects = self
            .hosting
            .list_objects(HostingTenantScope::Tenant(tenant_id), None, None)
            .map_err(map_hosting_error)?
            .into_iter()
            .filter(|object| object.tenant_id == Some(tenant_id))
            .map(hosting_object_summary)
            .collect::<Vec<_>>();
        objects.sort_by_key(|object| object.object_id);
        let mut contributions = self
            .hosting
            .list_contributions(HostingTenantScope::Tenant(tenant_id), None)
            .map_err(map_hosting_error)?
            .into_iter()
            .filter(|contribution| contribution.tenant_id == Some(tenant_id))
            .map(hosting_contribution_summary)
            .collect::<Vec<_>>();
        contributions.sort_by_key(|contribution| contribution.contribution_id);
        let mut leases = self
            .hosting
            .list_leases(HostingTenantScope::Tenant(tenant_id), None)
            .map_err(map_hosting_error)?
            .into_iter()
            .filter(|lease| lease.tenant_id == Some(tenant_id))
            .map(|lease| HostingPlatformLeaseSummary {
                lease_id: lease.lease_id,
                assignment_id: lease.assignment_id,
                owner_node_id: lease.owner_node_id,
                writer_generation: lease.writer_generation,
                state: lease.state,
                expires_ms: lease.expires_ms,
                revision: lease.revision,
                expired: lease.expires_ms <= checked_at_ms,
            })
            .collect::<Vec<_>>();
        leases.sort_by_key(|lease| lease.lease_id);
        let audit_events = self
            .hosting
            .list_events(HostingTenantScope::Tenant(tenant_id), event_limit)
            .map_err(map_hosting_error)?;
        let result_codes = audit_events
            .iter()
            .map(|event| event.result_code.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let data_location = self
            .hosting_platform
            .data_location()
            .unwrap_or("")
            .to_string();
        let service_subject = self
            .hosting_platform
            .service_subject()
            .ok_or_else(|| {
                AppError::forbidden(
                    "HOSTING_PLATFORM_DISABLED",
                    "platform hosting mode is disabled; enable it explicitly via typed CLI configuration",
                )
            })?;
        Ok(HostingPlatformOpsSnapshot {
            tenant_id,
            service_subject,
            data_location,
            checked_at_ms,
            health,
            objects,
            contributions,
            leases,
            audit: HostingPlatformAuditSummary {
                events_included: audit_events.len(),
                result_codes,
            },
            audit_events,
            remote_control_contract: HOSTING_REMOTE_CONTROL_STATE,
            remote_control_enabled: false,
            content_bytes_accessible: false,
            bypasses_user_grants: false,
            force_takeover_enabled: false,
        })
    }

    pub fn hosting_storage_adapter_decision(&self) -> Result<(), HostingStorageDecisionDenial> {
        evaluate_hosting_external_storage_candidate(
            &self.hosting_content.capabilities(),
            HostingStorageRequirement::StrictRevocation,
            self.hosting_external_storage_review.as_ref(),
            self.hosting_external_storage_enabled,
        )
    }

    fn ensure_hosting_storage_adapter_eligible(&self) -> AppResult<()> {
        self.hosting_storage_adapter_decision().map_err(|denial| {
            AppError::conflict(
                denial.as_reason_code(),
                "hosting storage adapter is not eligible for strict revocation hosting",
            )
        })
    }

    pub fn prepare_hosting_object(
        &self,
        request: &HostingObjectPrepareRequest,
    ) -> AppResult<HostedObject> {
        self.prepare_hosting_object_mode(request, false)
    }

    fn prepare_hosting_object_mode(
        &self,
        request: &HostingObjectPrepareRequest,
        clamp_retention: bool,
    ) -> AppResult<HostedObject> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let authorized = self.authorize_hosting_write(
            request.assignment_id,
            request.lease_id,
            request.writer_generation,
        )?;
        let assignment = authorized.assignment;
        self.ensure_hosting_storage_adapter_eligible()?;
        if request.manifest_id.iter().all(|byte| *byte == 0)
            || request.final_digest.iter().all(|byte| *byte == 0)
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "manifest_id and final_digest must be non-zero",
            ));
        }
        if request.size_bytes > HOSTING_MAX_OBJECT_BYTES {
            return Err(AppError::invalid(
                "HOSTING_OBJECT_TOO_LARGE",
                "hosted object exceeds the configured size limit",
            ));
        }
        if request.retention_ms == 0 {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "retention_ms must be non-zero",
            ));
        }
        let mut retention_until_ms = now
            .checked_add(request.retention_ms)
            .filter(|until| *until > now)
            .ok_or_else(|| {
                AppError::invalid("INVALID_HOSTING_REQUEST", "retention window overflow")
            })?;
        if retention_until_ms > assignment.retention_until_ms {
            if clamp_retention {
                retention_until_ms = assignment.retention_until_ms;
                if retention_until_ms <= now {
                    return Err(AppError::conflict(
                        "HOSTING_OBJECT_EXPIRED",
                        "hosting assignment retention has ended",
                    ));
                }
            } else {
                return Err(AppError::conflict(
                    "HOSTING_RETENTION_EXCEEDED",
                    "object retention exceeds the hosting assignment retention",
                ));
            }
        }
        let object_id = hosting_id(&format!("hosting-object:{}", request.operation_id));
        if let Some(existing) = self
            .hosting
            .load_object(object_id)
            .map_err(map_hosting_error)?
        {
            if object_matches_prepare(&existing, request, &assignment, clamp_retention) {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different hosted object request",
            ));
        }
        self.admit_hosting_capacity(&HostingCapacityAdmissionRequest {
            caller: request.caller,
            assignment_id: request.assignment_id,
            lease_id: request.lease_id,
            writer_generation: request.writer_generation,
            reserved_bytes: 0,
            worst_case_bytes: request.size_bytes,
            reserve_floor_bytes: 0,
        })?;
        let object = HostedObject {
            object_id,
            manifest_id: request.manifest_id,
            final_digest: request.final_digest,
            size_bytes: request.size_bytes,
            group_id: assignment.group_id,
            source_publisher: request.caller.subject,
            assignment_id: assignment.assignment_id,
            state: HostingObjectState::Preparing,
            retention_until_ms,
            replica_count: 0,
            verified_at_ms: None,
            revision: 1,
            tenant_id: assignment.tenant_id,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        object.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_object(&object)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ObjectCreated,
            request.caller.subject,
            HostingTargetKind::Object,
            object.object_id,
            "PREPARING",
            object.revision,
            object.tenant_id,
            now,
        )?;
        Ok(object)
    }

    pub fn copy_hosting_object_replica(
        &self,
        request: &HostingObjectCopyRequest,
    ) -> AppResult<HostingObjectCopyOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let object = self.load_hosted_object(request.object_id)?;
        let assignment = self.load_hosting_assignment(object.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let authorized = self.authorize_hosting_write(
            object.assignment_id,
            request.lease_id,
            request.writer_generation,
        )?;
        let assignment = authorized.assignment;
        self.ensure_hosting_storage_adapter_eligible()?;
        match object.state {
            HostingObjectState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_REVOKED",
                    "hosted object is revoked",
                ));
            }
            HostingObjectState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_EXPIRED",
                    "hosted object is expired",
                ));
            }
            _ => {}
        }
        if object.retention_until_ms <= now {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_EXPIRED",
                "hosted object retention has ended",
            ));
        }
        let replica_id = hosting_id(&format!(
            "hosting-replica:{}:{}",
            hex(&object.object_id),
            hex(&assignment.node_id)
        ));
        let existing_replica = self
            .hosting
            .load_replica(replica_id)
            .map_err(map_hosting_error)?;
        if let Some(existing) = &existing_replica {
            if existing.state == HostingReplicaState::Verified
                && existing.verified_at_ms.is_some()
                && existing.bytes_verified == object.size_bytes
                && matches!(
                    object.state,
                    HostingObjectState::Hosted | HostingObjectState::Published
                )
            {
                self.sync_assignment_storage_ledger(&assignment, now)?;
                return Ok(HostingObjectCopyOutcome {
                    object,
                    replica: existing.clone(),
                });
            }
        }
        let needs_replica_write = !existing_replica.as_ref().is_some_and(|replica| {
            replica.state == HostingReplicaState::Verified
                && replica.verified_at_ms.is_some()
                && replica.bytes_verified == object.size_bytes
        });
        let replica = if needs_replica_write {
            let bytes = read_hosting_source(&request.source_path, HOSTING_MAX_OBJECT_BYTES)?;
            let computed = compute_final_digest(&object.manifest_id, &[blake3_32(&bytes)]);
            if bytes.len() as u64 != object.size_bytes || computed != object.final_digest {
                return Err(AppError::conflict(
                    "HOSTING_DIGEST_MISMATCH",
                    "source bytes do not match the prepared object digest",
                ));
            }
            self.admit_hosting_capacity(&HostingCapacityAdmissionRequest {
                caller: request.caller,
                assignment_id: object.assignment_id,
                lease_id: request.lease_id,
                writer_generation: request.writer_generation,
                reserved_bytes: 0,
                worst_case_bytes: object.size_bytes,
                reserve_floor_bytes: 0,
            })?;
            let storage_ref = self
                .hosting_content
                .write_object(&self.data_dir, object.object_id, &bytes)
                .map_err(map_content_store_write_error)?;
            let operation_id = derived_operation_id(&request.operation_id, "replica.copy");
            let replica = match existing_replica {
                Some(existing) => {
                    if existing.storage_ref != storage_ref {
                        return Err(AppError::conflict(
                            "HOSTING_REPLICA_CONFLICT",
                            "existing replica storage reference does not match",
                        ));
                    }
                    let updated = HostedReplica {
                        state: HostingReplicaState::Verified,
                        bytes_verified: object.size_bytes,
                        verified_at_ms: Some(now),
                        revision: existing.revision + 1,
                        operation_id,
                        updated_ms: now,
                        ..existing
                    };
                    updated.validate().map_err(map_hosting_error)?;
                    updated
                }
                None => {
                    let replica = HostedReplica {
                        replica_id,
                        object_id: object.object_id,
                        node_id: assignment.node_id,
                        storage_ref,
                        bytes_verified: object.size_bytes,
                        state: HostingReplicaState::Verified,
                        verified_at_ms: Some(now),
                        revision: 1,
                        tenant_id: object.tenant_id,
                        operation_id,
                        created_ms: now,
                        updated_ms: now,
                    };
                    replica.validate().map_err(map_hosting_error)?;
                    replica
                }
            };
            self.hosting
                .save_replica(&replica)
                .map_err(map_hosting_error)?;
            self.append_hosting_event(
                HostingEventKind::ReplicaRecorded,
                request.caller.subject,
                HostingTargetKind::Replica,
                replica.replica_id,
                "VERIFIED",
                replica.revision,
                replica.tenant_id,
                now,
            )?;
            replica
        } else {
            existing_replica.ok_or_else(|| {
                AppError::internal(
                    "CORRUPT_HOSTING",
                    "verified replica disappeared during copy",
                )
            })?
        };
        let replicas = self
            .hosting
            .list_replicas(tenant_scope(object.tenant_id), Some(object.object_id))
            .map_err(map_hosting_error)?;
        let verified_count = replicas
            .iter()
            .filter(|replica| {
                replica.state == HostingReplicaState::Verified
                    && replica.verified_at_ms.is_some()
                    && replica.bytes_verified == object.size_bytes
            })
            .count();
        let next_state = if object.state == HostingObjectState::Published {
            HostingObjectState::Published
        } else {
            HostingObjectState::Hosted
        };
        if object.state == next_state
            && object.replica_count == u32::try_from(verified_count).unwrap_or(u32::MAX)
            && object.verified_at_ms.is_some()
        {
            self.sync_assignment_storage_ledger(&assignment, now)?;
            return Ok(HostingObjectCopyOutcome { object, replica });
        }
        let hosted = HostedObject {
            state: next_state,
            replica_count: u32::try_from(verified_count).unwrap_or(u32::MAX),
            verified_at_ms: Some(object.verified_at_ms.unwrap_or(now)),
            revision: object.revision + 1,
            operation_id: derived_operation_id(&request.operation_id, "object.hosted"),
            updated_ms: now,
            ..object
        };
        hosted.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_object(&hosted)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ObjectUpdated,
            request.caller.subject,
            HostingTargetKind::Object,
            hosted.object_id,
            "HOSTED",
            hosted.revision,
            hosted.tenant_id,
            now,
        )?;
        self.sync_assignment_storage_ledger(&assignment, now)?;
        Ok(HostingObjectCopyOutcome {
            object: hosted,
            replica,
        })
    }

    pub fn publish_hosting_object(
        &self,
        request: &HostingObjectPublishRequest,
    ) -> AppResult<HostedObject> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let object = self.load_hosted_object(request.object_id)?;
        let assignment = self.load_hosting_assignment(object.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        self.authorize_hosting_write(
            object.assignment_id,
            request.lease_id,
            request.writer_generation,
        )?;
        self.ensure_hosting_storage_adapter_eligible()?;
        if object.retention_until_ms <= now {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_EXPIRED",
                "hosted object retention has ended",
            ));
        }
        match object.state {
            HostingObjectState::Published => return Ok(object),
            HostingObjectState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_REVOKED",
                    "hosted object is revoked",
                ));
            }
            HostingObjectState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_EXPIRED",
                    "hosted object is expired",
                ));
            }
            HostingObjectState::Preparing
            | HostingObjectState::Hosted
            | HostingObjectState::Degraded => {}
        }
        if object.state != HostingObjectState::Hosted {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_NOT_HOSTED",
                "hosted object must have a verified hosted replica before publishing",
            ));
        }
        let replicas = self
            .hosting
            .list_replicas(tenant_scope(object.tenant_id), Some(object.object_id))
            .map_err(map_hosting_error)?;
        let replica = replicas
            .into_iter()
            .find(|replica| {
                replica.state == HostingReplicaState::Verified
                    && replica.verified_at_ms.is_some()
                    && replica.bytes_verified == object.size_bytes
            })
            .ok_or_else(|| {
                AppError::conflict(
                    "HOSTING_REPLICA_UNVERIFIED",
                    "hosted object has no verified replica",
                )
            })?;
        self.verify_hosted_content(&object, &replica, request.caller.subject, now)?;
        let published = HostedObject {
            state: HostingObjectState::Published,
            revision: object.revision + 1,
            operation_id: derived_operation_id(&request.operation_id, "object.publish"),
            updated_ms: now,
            ..object
        };
        published.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_object(&published)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ObjectUpdated,
            request.caller.subject,
            HostingTargetKind::Object,
            published.object_id,
            "PUBLISHED",
            published.revision,
            published.tenant_id,
            now,
        )?;
        Ok(published)
    }

    pub fn retrieve_hosting_object(
        &self,
        request: &HostingObjectRetrieveRequest,
    ) -> AppResult<HostingRetrieveOutcome> {
        self.retrieve_hosting_object_mode(request, true)
    }

    /// Replays an already-authorised remote member retrieval. All current
    /// authorization, revocation, retention and content checks still run; only
    /// the duplicate bandwidth charge is skipped.
    pub(crate) fn retrieve_hosting_object_for_replay(
        &self,
        request: &HostingObjectRetrieveRequest,
    ) -> AppResult<HostingRetrieveOutcome> {
        self.retrieve_hosting_object_mode(request, false)
    }

    fn retrieve_hosting_object_mode(
        &self,
        request: &HostingObjectRetrieveRequest,
        charge_bandwidth: bool,
    ) -> AppResult<HostingRetrieveOutcome> {
        validate_caller(&request.caller)?;
        let now = self.now_ms();
        let object = self.load_hosted_object(request.object_id)?;
        let assignment = self.load_hosting_assignment(object.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        match assignment.state {
            HostingAssignmentState::Active => {}
            HostingAssignmentState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_REVOKED",
                    "hosting assignment is revoked",
                ));
            }
            HostingAssignmentState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_EXPIRED",
                    "hosting assignment is expired",
                ));
            }
            HostingAssignmentState::Blocked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_BLOCKED",
                    "hosting assignment is blocked",
                ));
            }
            HostingAssignmentState::Preparing | HostingAssignmentState::Degraded => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_NOT_ACTIVE",
                    "hosting assignment is not active",
                ));
            }
        }
        self.ensure_assignment_grants_current(&assignment, now)?;
        if object.retention_until_ms <= now {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_EXPIRED",
                "hosted object retention has ended",
            ));
        }
        match object.state {
            HostingObjectState::Published => {}
            HostingObjectState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_REVOKED",
                    "hosted object is revoked",
                ));
            }
            HostingObjectState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_EXPIRED",
                    "hosted object is expired",
                ));
            }
            HostingObjectState::Degraded => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_DEGRADED",
                    "hosted object content is degraded",
                ));
            }
            HostingObjectState::Preparing | HostingObjectState::Hosted => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_NOT_PUBLISHED",
                    "hosted object is not published",
                ));
            }
        }
        self.ensure_hosting_storage_adapter_eligible()?;
        let replicas = self
            .hosting
            .list_replicas(tenant_scope(object.tenant_id), Some(object.object_id))
            .map_err(map_hosting_error)?;
        let replica = replicas
            .into_iter()
            .find(|replica| {
                replica.state == HostingReplicaState::Verified
                    && replica.verified_at_ms.is_some()
                    && replica.bytes_verified == object.size_bytes
            })
            .ok_or_else(|| {
                AppError::conflict(
                    "HOSTING_REPLICA_UNVERIFIED",
                    "hosted object has no verified replica",
                )
            })?;
        let bytes = match self
            .hosting_content
            .read_object(&self.data_dir, &replica.storage_ref)
        {
            Ok(bytes) => bytes,
            Err(HostingContentStoreError::NotFound | HostingContentStoreError::InvalidRef) => {
                self.degrade_hosted_content(
                    &object,
                    &replica,
                    request.caller.subject,
                    now,
                    "MISSING",
                )?;
                return Err(AppError::conflict(
                    "HOSTING_CONTENT_MISSING",
                    "hosted content bytes are missing",
                ));
            }
            Err(HostingContentStoreError::Io) => {
                self.degrade_hosted_content(
                    &object,
                    &replica,
                    request.caller.subject,
                    now,
                    "READ_FAILED",
                )?;
                return Err(AppError::unavailable(
                    "HOSTING_CONTENT_READ_FAILED",
                    "hosted content bytes could not be read",
                ));
            }
        };
        let computed = compute_final_digest(&object.manifest_id, &[blake3_32(&bytes)]);
        if bytes.len() as u64 != object.size_bytes || computed != object.final_digest {
            self.degrade_hosted_content(
                &object,
                &replica,
                request.caller.subject,
                now,
                "DIGEST_MISMATCH",
            )?;
            return Err(AppError::conflict(
                "HOSTING_CONTENT_DIGEST_MISMATCH",
                "hosted content digest does not match the published object",
            ));
        }
        let delivered_bytes = bytes.len() as u64;
        if charge_bandwidth {
            self.charge_hosting_bandwidth(&assignment, delivered_bytes, now, None)?;
        }
        Ok(HostingRetrieveOutcome {
            object,
            replica,
            bytes,
            final_digest: computed,
            content_verified: true,
            delivered_bytes,
            member_saved: false,
            saved_barrier: "FILE_COMMIT_BARRIER_REQUIRED",
        })
    }

    #[cfg(feature = "transfer")]
    pub fn save_hosting_object_local(
        &self,
        request: &HostingLocalSaveRequest,
    ) -> AppResult<HostingLocalSaveOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        if request.file_name.is_empty()
            || request.file_name.len() > 255
            || request.file_name == "."
            || request.file_name == ".."
            || request.file_name.contains('/')
            || request.file_name.contains('\\')
            || request.file_name.chars().any(char::is_control)
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "local save file_name must be a single safe file name",
            ));
        }
        if request
            .conversation_id
            .is_some_and(|id| id.iter().all(|byte| *byte == 0))
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero conversation_id",
            ));
        }
        let object = self.load_hosted_object(request.object_id)?;
        let assignment = self.load_hosting_assignment(object.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let node = self.load_hosting_node(assignment.node_id)?;
        if let Some(conversation_id) = request.conversation_id {
            if self.conversation(conversation_id)?.is_none() {
                return Err(AppError::not_found(
                    "CONVERSATION_NOT_FOUND",
                    "conversation not found",
                ));
            }
        }
        let transfer_id = hosting_id(&format!("hosting-local-save:{}", request.operation_id));
        let manifest = FileManifest::build(
            transfer_id,
            DEFAULT_FILE_BLOCK_BYTES,
            vec![
                ManifestEntry::new(1, &request.file_name, object.size_bytes, 1).map_err(
                    |error| AppError::invalid("INVALID_HOSTING_REQUEST", error.to_string()),
                )?,
            ],
        )
        .map_err(|error| AppError::invalid("INVALID_HOSTING_REQUEST", error.to_string()))?;
        let key = TransferKey::new(
            request.caller.subject,
            node.service_subject,
            node.endpoint_id,
            transfer_id,
        );
        let store = self.transfer_store()?;
        let manager = self.transfer_operations()?;
        let existing = store
            .sanitized_transfers()
            .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))?
            .into_iter()
            .find(|transfer| transfer.transfer_id == transfer_id);
        if let Some(summary) = existing {
            let existing_manifest = manager
                .manifest(&key)
                .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))?;
            if summary.total_bytes != object.size_bytes
                || summary.local != key.local
                || summary.origin != key.origin
                || summary.endpoint_id != key.endpoint_id
                || summary.conversation_id != request.conversation_id
                || existing_manifest != manifest
            {
                return Err(AppError::conflict(
                    "HOSTING_LOCAL_SAVE_CONFLICT",
                    "existing local save transfer does not match this request",
                ));
            }
            if summary.saved_evidence {
                let final_digest = summary.final_digest.ok_or_else(|| {
                    AppError::internal(
                        "CORRUPT_FILES",
                        "SAVED local transfer is missing its final digest",
                    )
                })?;
                return Ok(HostingLocalSaveOutcome {
                    operation_id: request.operation_id.clone(),
                    object_id: object.object_id,
                    transfer_id,
                    manifest_id: manifest.manifest_id,
                    hosted_final_digest: object.final_digest,
                    final_digest,
                    delivered_bytes: summary.total_bytes,
                    state: TransferState::Saved.as_str(),
                    member_saved: true,
                    saved_evidence: true,
                    saved_barrier: "FILE_COMMIT_BARRIER_COMPLETED",
                });
            }
            // A failed or incomplete attempt with the same operation id and
            // manifest may be retried; save_local_object resets the transfer
            // through the normal staging/digest/rename/SAVED barrier.
        }
        let retrieved = self.retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: request.caller,
            object_id: request.object_id,
        })?;
        if retrieved.bytes.len() as u64 != object.size_bytes {
            return Err(AppError::internal(
                "CORRUPT_HOSTING",
                "retrieved hosted bytes do not match object size",
            ));
        }
        let final_digest =
            compute_final_digest(&manifest.manifest_id, &[blake3_32(&retrieved.bytes)]);
        manager
            .save_local_object(
                &key,
                &manifest,
                &retrieved.bytes,
                final_digest,
                self.now_ms(),
                request.conversation_id,
            )
            .map_err(|error| AppError::failed("HOSTING_LOCAL_SAVE_FAILED", error.to_string()))?;
        Ok(HostingLocalSaveOutcome {
            operation_id: request.operation_id.clone(),
            object_id: object.object_id,
            transfer_id,
            manifest_id: manifest.manifest_id,
            hosted_final_digest: object.final_digest,
            final_digest,
            delivered_bytes: retrieved.delivered_bytes,
            state: TransferState::Saved.as_str(),
            member_saved: true,
            saved_evidence: true,
            saved_barrier: "FILE_COMMIT_BARRIER_COMPLETED",
        })
    }

    #[cfg(feature = "transfer")]
    pub fn save_hosting_object_remote_local(
        &self,
        request: &HostingRemoteLocalSaveRequest,
    ) -> AppResult<HostingLocalSaveOutcome> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        if request.file_name.is_empty()
            || request.file_name.len() > 255
            || request.file_name == "."
            || request.file_name == ".."
            || request.file_name.contains('/')
            || request.file_name.contains('\\')
            || request.file_name.chars().any(char::is_control)
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "local save file_name must be a single safe file name",
            ));
        }
        if request.object_id.iter().all(|byte| *byte == 0)
            || request.manifest_id.iter().all(|byte| *byte == 0)
            || request.hosted_final_digest.iter().all(|byte| *byte == 0)
            || request.origin_endpoint_id.iter().all(|byte| *byte == 0)
            || !request.origin_subject.valid()
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero or invalid remote local save identifiers",
            ));
        }
        if request
            .conversation_id
            .is_some_and(|id| id.iter().all(|byte| *byte == 0))
        {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero conversation_id",
            ));
        }
        let identity = self.identity()?;
        self.validate_caller_identity(&request.caller, &identity)?;
        if request.bytes.len() as u64 != request.size_bytes
            || compute_final_digest(&request.manifest_id, &[blake3_32(&request.bytes)])
                != request.hosted_final_digest
        {
            return Err(AppError::conflict(
                "HOSTING_CONTENT_DIGEST_MISMATCH",
                "retrieved hosted bytes do not match the published object",
            ));
        }
        let transfer_id = hosting_id(&format!("hosting-remote-save:{}", request.operation_id));
        let manifest = FileManifest::build(
            transfer_id,
            DEFAULT_FILE_BLOCK_BYTES,
            vec![
                ManifestEntry::new(1, &request.file_name, request.size_bytes, 1).map_err(
                    |error| AppError::invalid("INVALID_HOSTING_REQUEST", error.to_string()),
                )?,
            ],
        )
        .map_err(|error| AppError::invalid("INVALID_HOSTING_REQUEST", error.to_string()))?;
        let key = TransferKey::new(
            request.caller.subject,
            request.origin_subject,
            request.origin_endpoint_id,
            transfer_id,
        );
        let store = self.transfer_store()?;
        let manager = self.transfer_operations()?;
        let existing = store
            .sanitized_transfers()
            .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))?
            .into_iter()
            .find(|transfer| transfer.transfer_id == transfer_id);
        if let Some(summary) = existing {
            let existing_manifest = manager
                .manifest(&key)
                .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))?;
            if summary.total_bytes != request.size_bytes
                || summary.local != key.local
                || summary.origin != key.origin
                || summary.endpoint_id != key.endpoint_id
                || summary.conversation_id != request.conversation_id
                || existing_manifest != manifest
            {
                return Err(AppError::conflict(
                    "HOSTING_LOCAL_SAVE_CONFLICT",
                    "existing local save transfer does not match this request",
                ));
            }
            if summary.saved_evidence {
                let final_digest = summary.final_digest.ok_or_else(|| {
                    AppError::internal(
                        "CORRUPT_FILES",
                        "SAVED local transfer is missing its final digest",
                    )
                })?;
                return Ok(HostingLocalSaveOutcome {
                    operation_id: request.operation_id.clone(),
                    object_id: request.object_id,
                    transfer_id,
                    manifest_id: manifest.manifest_id,
                    hosted_final_digest: request.hosted_final_digest,
                    final_digest,
                    delivered_bytes: summary.total_bytes,
                    state: TransferState::Saved.as_str(),
                    member_saved: true,
                    saved_evidence: true,
                    saved_barrier: "FILE_COMMIT_BARRIER_COMPLETED",
                });
            }
        }
        let final_digest =
            compute_final_digest(&manifest.manifest_id, &[blake3_32(&request.bytes)]);
        manager
            .save_local_object(
                &key,
                &manifest,
                &request.bytes,
                final_digest,
                self.now_ms(),
                request.conversation_id,
            )
            .map_err(|error| AppError::failed("HOSTING_LOCAL_SAVE_FAILED", error.to_string()))?;
        Ok(HostingLocalSaveOutcome {
            operation_id: request.operation_id.clone(),
            object_id: request.object_id,
            transfer_id,
            manifest_id: manifest.manifest_id,
            hosted_final_digest: request.hosted_final_digest,
            final_digest,
            delivered_bytes: request.size_bytes,
            state: TransferState::Saved.as_str(),
            member_saved: true,
            saved_evidence: true,
            saved_barrier: "FILE_COMMIT_BARRIER_COMPLETED",
        })
    }

    pub fn enable_hosting_contribution(
        &self,
        request: &HostingContributionEnableRequest,
    ) -> AppResult<HostingContribution> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        self.reject_platform_service_subject(&request.caller)?;
        if !request.device_owner_consent {
            return Err(AppError::forbidden(
                "HOSTING_CONTRIBUTION_CONSENT_REQUIRED",
                "explicit device owner consent is required for member contribution",
            ));
        }
        let now = self.now_ms();
        let object = self.load_hosted_object(request.object_id)?;
        let assignment = self.load_hosting_assignment(object.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        if !assignment
            .actions
            .iter()
            .any(|action| action == "contribute")
        {
            return Err(AppError::forbidden(
                "HOSTING_CONTRIBUTION_NOT_AUTHORIZED",
                "hosting assignment scope does not allow member contribution",
            ));
        }
        match assignment.state {
            HostingAssignmentState::Active => {}
            HostingAssignmentState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_REVOKED",
                    "hosting assignment is revoked",
                ));
            }
            HostingAssignmentState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_EXPIRED",
                    "hosting assignment is expired",
                ));
            }
            HostingAssignmentState::Blocked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_BLOCKED",
                    "hosting assignment is blocked",
                ));
            }
            HostingAssignmentState::Preparing | HostingAssignmentState::Degraded => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_NOT_ACTIVE",
                    "hosting assignment is not active",
                ));
            }
        }
        self.ensure_assignment_grants_current(&assignment, now)?;
        if object.retention_until_ms <= now {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_EXPIRED",
                "hosted object retention has ended",
            ));
        }
        match object.state {
            HostingObjectState::Published => {}
            HostingObjectState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_REVOKED",
                    "hosted object is revoked",
                ));
            }
            HostingObjectState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_EXPIRED",
                    "hosted object is expired",
                ));
            }
            HostingObjectState::Degraded => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_DEGRADED",
                    "hosted object content is degraded",
                ));
            }
            HostingObjectState::Preparing | HostingObjectState::Hosted => {
                return Err(AppError::conflict(
                    "HOSTING_OBJECT_NOT_PUBLISHED",
                    "hosted object is not published",
                ));
            }
        }
        if request.max_bandwidth_bps == 0 {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "contribution max_bandwidth_bps must be positive",
            ));
        }
        let active_grants = self.active_hosting_grants(&assignment, now)?;
        let effective_bandwidth = active_grants
            .iter()
            .map(|grant| grant.bandwidth_limit_bps)
            .min()
            .unwrap_or(0);
        if request.max_bandwidth_bps > effective_bandwidth {
            return Err(AppError::conflict(
                "HOSTING_BANDWIDTH_LIMIT_EXCEEDED",
                "contribution bandwidth exceeds active grant limit",
            ));
        }
        if request.expires_at_ms <= now {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "contribution expires_at_ms must be in the future",
            ));
        }
        let effective_expiry = active_grants
            .iter()
            .map(|grant| grant.expires_at_ms)
            .min()
            .unwrap_or(0);
        if request.expires_at_ms > object.retention_until_ms
            || request.expires_at_ms > assignment.retention_until_ms
            || request.expires_at_ms > effective_expiry
        {
            return Err(AppError::conflict(
                "HOSTING_RETENTION_EXCEEDED",
                "contribution expiry exceeds hosted object, assignment retention or active grant expiry",
            ));
        }
        let contribution_id = hosting_id(&format!("hosting-contribution:{}", request.operation_id));
        if let Some(existing) = self
            .hosting
            .load_contribution(contribution_id)
            .map_err(map_hosting_error)?
        {
            if existing.object_id == request.object_id
                && existing.assignment_id == assignment.assignment_id
                && existing.group_id == assignment.group_id
                && existing.node_id == assignment.node_id
                && existing.member == request.caller.subject
                && existing.tenant_id == assignment.tenant_id
                && existing.max_bandwidth_bps == request.max_bandwidth_bps
                && existing.expires_at_ms == request.expires_at_ms
            {
                return Ok(existing);
            }
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation_id already used for a different contribution request",
            ));
        }
        let contribution = HostingContribution {
            contribution_id,
            object_id: object.object_id,
            assignment_id: assignment.assignment_id,
            group_id: assignment.group_id,
            node_id: assignment.node_id,
            member: request.caller.subject,
            tenant_id: assignment.tenant_id,
            max_bandwidth_bps: request.max_bandwidth_bps,
            expires_at_ms: request.expires_at_ms,
            uploaded_bytes: 0,
            state: HostingContributionState::Active,
            revision: 1,
            operation_id: request.operation_id.clone(),
            created_ms: now,
            updated_ms: now,
        };
        contribution.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_contribution(&contribution)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ContributionUpdated,
            request.caller.subject,
            HostingTargetKind::Contribution,
            contribution.contribution_id,
            "CONTRIBUTION_ENABLED",
            contribution.revision,
            contribution.tenant_id,
            now,
        )?;
        Ok(contribution)
    }

    pub fn record_hosting_contribution_upload(
        &self,
        request: &HostingContributionUploadRequest,
    ) -> AppResult<HostingContribution> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let contribution = self.load_hosting_contribution(request.contribution_id)?;
        let object = self.load_hosted_object(contribution.object_id)?;
        let assignment = self.load_hosting_assignment(contribution.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        if request.caller.subject != contribution.member {
            return Err(AppError::forbidden(
                "HOSTING_CONTRIBUTION_NOT_OWNER",
                "only the contributing member can record contribution uploads",
            ));
        }
        if contribution.state == HostingContributionState::Stopped {
            return Err(AppError::conflict(
                "HOSTING_CONTRIBUTION_STOPPED",
                "member contribution is stopped",
            ));
        }
        if contribution.state == HostingContributionState::Expired
            || contribution.expires_at_ms <= now
        {
            if contribution.state == HostingContributionState::Active {
                self.expire_contribution_record(
                    &contribution,
                    request.caller.subject,
                    "contribution.expire",
                    now,
                )?;
            }
            return Err(AppError::conflict(
                "HOSTING_CONTRIBUTION_EXPIRED",
                "member contribution is expired",
            ));
        }
        if request.bytes == 0 {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "contribution upload bytes must be positive",
            ));
        }
        let upload_operation_id =
            derived_operation_id(&request.operation_id, "contribution.upload");
        if contribution.operation_id == upload_operation_id {
            return Ok(contribution);
        }
        match assignment.state {
            HostingAssignmentState::Active => {}
            HostingAssignmentState::Revoked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_REVOKED",
                    "hosting assignment is revoked",
                ));
            }
            HostingAssignmentState::Expired => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_EXPIRED",
                    "hosting assignment is expired",
                ));
            }
            HostingAssignmentState::Blocked => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_BLOCKED",
                    "hosting assignment is blocked",
                ));
            }
            HostingAssignmentState::Preparing | HostingAssignmentState::Degraded => {
                return Err(AppError::conflict(
                    "HOSTING_ASSIGNMENT_NOT_ACTIVE",
                    "hosting assignment is not active",
                ));
            }
        }
        self.ensure_assignment_grants_current(&assignment, now)?;
        if object.retention_until_ms <= now {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_EXPIRED",
                "hosted object retention has ended",
            ));
        }
        if object.state != HostingObjectState::Published {
            return Err(AppError::conflict(
                "HOSTING_OBJECT_NOT_PUBLISHED",
                "hosted object is not published",
            ));
        }
        self.charge_hosting_bandwidth(
            &assignment,
            request.bytes,
            now,
            Some(contribution.max_bandwidth_bps),
        )?;
        let uploaded_bytes = contribution
            .uploaded_bytes
            .checked_add(request.bytes)
            .ok_or_else(|| {
                AppError::conflict(
                    "HOSTING_CONTRIBUTION_OVERFLOW",
                    "contribution uploaded bytes overflow",
                )
            })?;
        let updated = HostingContribution {
            uploaded_bytes,
            revision: contribution.revision + 1,
            operation_id: upload_operation_id,
            updated_ms: now,
            ..contribution
        };
        updated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_contribution(&updated)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ContributionUpdated,
            request.caller.subject,
            HostingTargetKind::Contribution,
            updated.contribution_id,
            "CONTRIBUTION_UPLOADED",
            updated.revision,
            updated.tenant_id,
            now,
        )?;
        Ok(updated)
    }

    pub fn stop_hosting_contribution(
        &self,
        request: &HostingContributionStopRequest,
    ) -> AppResult<HostingContribution> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let now = self.now_ms();
        let contribution = self.load_hosting_contribution(request.contribution_id)?;
        let assignment = self.load_hosting_assignment(contribution.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        if request.caller.subject != contribution.member {
            return Err(AppError::forbidden(
                "HOSTING_CONTRIBUTION_NOT_OWNER",
                "only the contributing member can stop this contribution",
            ));
        }
        if contribution.state == HostingContributionState::Stopped {
            return Ok(contribution);
        }
        if contribution.state == HostingContributionState::Expired
            || contribution.expires_at_ms <= now
        {
            if contribution.state == HostingContributionState::Active {
                self.expire_contribution_record(
                    &contribution,
                    request.caller.subject,
                    "contribution.expire",
                    now,
                )?;
            }
            return Err(AppError::conflict(
                "HOSTING_CONTRIBUTION_EXPIRED",
                "member contribution is expired",
            ));
        }
        if contribution.revision != request.expected_revision {
            return Err(AppError::conflict(
                "HOSTING_VERSION_CONFLICT",
                "contribution revision changed; reload before stopping",
            ));
        }
        let operation_id = derived_operation_id(&request.operation_id, "contribution.stop");
        let stopped = HostingContribution {
            state: HostingContributionState::Stopped,
            revision: contribution.revision + 1,
            operation_id,
            updated_ms: now,
            ..contribution
        };
        stopped.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_contribution(&stopped)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ContributionUpdated,
            request.caller.subject,
            HostingTargetKind::Contribution,
            stopped.contribution_id,
            "CONTRIBUTION_STOPPED",
            stopped.revision,
            stopped.tenant_id,
            now,
        )?;
        Ok(stopped)
    }

    pub fn import_hosting_file(
        &self,
        request: &HostingFileImportRequest,
    ) -> AppResult<HostedObject> {
        validate_caller(&request.caller)?;
        validate_operation_id(&request.operation_id)?;
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        self.authorize_hosting_write(
            request.assignment_id,
            request.lease_id,
            request.writer_generation,
        )?;
        self.ensure_hosting_storage_adapter_eligible()?;
        let bytes = read_hosting_source(&request.source_path, HOSTING_MAX_OBJECT_BYTES)?;
        let file_digest = blake3_32(&bytes);
        let manifest_id = file_digest;
        let final_digest = compute_final_digest(&manifest_id, &[file_digest]);
        let prepared = self.prepare_hosting_object_mode(
            &HostingObjectPrepareRequest {
                operation_id: derived_operation_id(&request.operation_id, "import.prepare"),
                caller: request.caller,
                assignment_id: request.assignment_id,
                lease_id: request.lease_id,
                writer_generation: request.writer_generation,
                manifest_id,
                final_digest,
                size_bytes: bytes.len() as u64,
                retention_ms: request.retention_ms,
            },
            true,
        )?;
        self.copy_hosting_object_replica(&HostingObjectCopyRequest {
            operation_id: derived_operation_id(&request.operation_id, "import.copy"),
            caller: request.caller,
            object_id: prepared.object_id,
            lease_id: request.lease_id,
            writer_generation: request.writer_generation,
            source_path: request.source_path.clone(),
        })?;
        self.publish_hosting_object(&HostingObjectPublishRequest {
            operation_id: derived_operation_id(&request.operation_id, "import.publish"),
            caller: request.caller,
            object_id: prepared.object_id,
            lease_id: request.lease_id,
            writer_generation: request.writer_generation,
        })
    }

    fn assignment_used_bytes(&self, assignment: &HostingAssignment) -> AppResult<u64> {
        let objects = self
            .hosting
            .list_objects(
                tenant_scope(assignment.tenant_id),
                Some(assignment.group_id),
                Some(assignment.assignment_id),
            )
            .map_err(map_hosting_error)?;
        let replicas = self
            .hosting
            .list_replicas(tenant_scope(assignment.tenant_id), None)
            .map_err(map_hosting_error)?;
        Ok(compute_assignment_used_bytes(
            assignment, &objects, &replicas,
        ))
    }

    fn sync_assignment_storage_ledger(
        &self,
        assignment: &HostingAssignment,
        now: u64,
    ) -> AppResult<HostingResourceLedger> {
        let used_bytes = self.assignment_used_bytes(assignment)?;
        let ledger_id = hosting_resource_ledger_id(
            HostingResourceScope::AssignmentStorage,
            assignment.assignment_id,
        );
        let existing = self
            .hosting
            .load_resource_ledger(ledger_id)
            .map_err(map_hosting_error)?;
        let Some(existing) = existing else {
            let ledger = HostingResourceLedger {
                ledger_id,
                scope: HostingResourceScope::AssignmentStorage,
                scope_id: assignment.assignment_id,
                tenant_id: assignment.tenant_id,
                window_started_ms: 0,
                used_bytes,
                revision: 1,
                created_ms: now,
                updated_ms: now,
            };
            ledger.validate().map_err(map_hosting_error)?;
            self.hosting
                .save_resource_ledger(&ledger)
                .map_err(map_hosting_error)?;
            return Ok(ledger);
        };
        if existing.scope != HostingResourceScope::AssignmentStorage
            || existing.scope_id != assignment.assignment_id
            || existing.tenant_id != assignment.tenant_id
        {
            return Err(AppError::internal(
                "CORRUPT_HOSTING",
                "storage resource ledger scope does not match assignment",
            ));
        }
        if existing.used_bytes == used_bytes {
            return Ok(existing);
        }
        let updated = HostingResourceLedger {
            used_bytes,
            revision: existing.revision + 1,
            updated_ms: now.max(existing.updated_ms),
            ..existing
        };
        updated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_resource_ledger(&updated)
            .map_err(map_hosting_error)?;
        Ok(updated)
    }

    fn active_hosting_grants(
        &self,
        assignment: &HostingAssignment,
        now: u64,
    ) -> AppResult<Vec<HostingGrant>> {
        let node = self.load_hosting_node(assignment.node_id)?;
        let grants = self
            .hosting
            .list_grants(
                tenant_scope(assignment.tenant_id),
                Some(assignment.node_id),
                None,
            )
            .map_err(map_hosting_error)?;
        let active_grants: Vec<HostingGrant> = grants
            .into_iter()
            .filter(|grant| {
                matches!(
                    grant.state,
                    HostingGrantState::Granted | HostingGrantState::Active
                ) && grant.expires_at_ms > now
                    && grant.subject_node == assignment.node_id
                    && grant.tenant_id == assignment.tenant_id
                    && grant.instance_generation == node.instance_generation
                    && assignment
                        .actions
                        .iter()
                        .all(|action| grant.actions.iter().any(|allowed| allowed == action))
                    && match grant.kind {
                        HostingGrantKind::DeviceAllow => true,
                        HostingGrantKind::GroupDelegation | HostingGrantKind::RuntimePermit => {
                            grant.group_id == Some(assignment.group_id)
                        }
                    }
            })
            .collect();
        if active_grants.is_empty() {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "hosting assignment has no active grants",
            ));
        }
        Ok(active_grants)
    }

    fn charge_hosting_bandwidth(
        &self,
        assignment: &HostingAssignment,
        delivered_bytes: u64,
        now: u64,
        max_bps_cap: Option<u64>,
    ) -> AppResult<()> {
        let active_grants = self.active_hosting_grants(assignment, now)?;
        let mut updates = Vec::with_capacity(active_grants.len());
        for grant in &active_grants {
            let ledger_id =
                hosting_resource_ledger_id(HostingResourceScope::GrantBandwidth, grant.grant_id);
            let existing = self
                .hosting
                .load_resource_ledger(ledger_id)
                .map_err(map_hosting_error)?;
            let (window_started_ms, used_before, revision, created_ms) = match existing {
                Some(existing) => {
                    if existing.scope != HostingResourceScope::GrantBandwidth
                        || existing.scope_id != grant.grant_id
                        || existing.tenant_id != grant.tenant_id
                    {
                        return Err(AppError::internal(
                            "CORRUPT_HOSTING",
                            "bandwidth resource ledger scope does not match grant",
                        ));
                    }
                    if now < existing.window_started_ms {
                        return Err(AppError::conflict(
                            "HOSTING_BANDWIDTH_WINDOW_INVALID",
                            "wall clock moved before the active bandwidth window",
                        ));
                    }
                    if now
                        >= existing
                            .window_started_ms
                            .saturating_add(HOSTING_BANDWIDTH_WINDOW_MS)
                    {
                        (now, 0, existing.revision + 1, existing.created_ms)
                    } else {
                        (
                            existing.window_started_ms,
                            existing.used_bytes,
                            existing.revision + 1,
                            existing.created_ms,
                        )
                    }
                }
                None => (now, 0, 1, now),
            };
            let effective_bps = max_bps_cap
                .map(|cap| grant.bandwidth_limit_bps.min(cap))
                .unwrap_or(grant.bandwidth_limit_bps);
            let capacity_bytes = effective_bps / 8;
            let total = used_before.checked_add(delivered_bytes).ok_or_else(|| {
                AppError::conflict(
                    "HOSTING_BANDWIDTH_LIMIT_EXCEEDED",
                    "bandwidth limit for the active grant window is exhausted; no automatic expansion",
                )
            })?;
            if total > capacity_bytes {
                return Err(AppError::conflict(
                    "HOSTING_BANDWIDTH_LIMIT_EXCEEDED",
                    "bandwidth limit for the active grant window is exhausted; no automatic expansion",
                ));
            }
            let updated = HostingResourceLedger {
                ledger_id,
                scope: HostingResourceScope::GrantBandwidth,
                scope_id: grant.grant_id,
                tenant_id: grant.tenant_id,
                window_started_ms,
                used_bytes: total,
                revision,
                created_ms,
                updated_ms: now,
            };
            updated.validate().map_err(map_hosting_error)?;
            updates.push(updated);
        }
        for ledger in updates {
            self.hosting
                .save_resource_ledger(&ledger)
                .map_err(map_hosting_error)?;
        }
        Ok(())
    }

    pub fn admit_hosting_capacity(
        &self,
        request: &HostingCapacityAdmissionRequest,
    ) -> AppResult<HostingCapacityAdmission> {
        validate_caller(&request.caller)?;
        let assignment = self.load_hosting_assignment(request.assignment_id)?;
        self.authorize_group_operator(assignment.group_id, &request.caller)?;
        let authorized = self.authorize_hosting_write(
            request.assignment_id,
            request.lease_id,
            request.writer_generation,
        )?;
        let assignment = authorized.assignment;
        let node = self.load_hosting_node(assignment.node_id)?;
        match node.state {
            HostingNodeState::Revoked => {
                return Err(AppError::forbidden(
                    "HOSTING_NODE_REVOKED",
                    "hosting node is revoked",
                ));
            }
            HostingNodeState::Unavailable => {
                return Err(AppError::forbidden(
                    "HOSTING_NODE_UNAVAILABLE",
                    "hosting node is unavailable",
                ));
            }
            HostingNodeState::Registered | HostingNodeState::Available => {}
        }
        let snapshot = self
            .hosting_storage
            .probe(&self.data_dir)
            .map_err(map_storage_probe_error)?;
        if snapshot.read_only {
            return Err(AppError::forbidden(
                "HOSTING_STORAGE_READ_ONLY",
                "hosting storage is read-only",
            ));
        }
        let ledger = self.sync_assignment_storage_ledger(&assignment, self.now_ms())?;
        let used_bytes = ledger.used_bytes;
        let budget = HostingCapacityBudget {
            free_bytes: snapshot.free_bytes,
            reserved_bytes: request.reserved_bytes,
            worst_case_bytes: request.worst_case_bytes,
            reserve_floor_bytes: request.reserve_floor_bytes,
            quota_bytes: assignment.quota_bytes,
            used_bytes,
        };
        match check_hosting_capacity(budget) {
            Ok(()) => {}
            Err(HostingCapacityDenial::StorageInsufficient) => {
                return Err(AppError::conflict(
                    "HOSTING_CAPACITY_INSUFFICIENT",
                    "hosting capacity is insufficient for reserved, worst-case and floor bytes",
                ));
            }
            Err(HostingCapacityDenial::QuotaInsufficient) => {
                return Err(AppError::conflict(
                    "HOSTING_QUOTA_EXCEEDED",
                    "hosting assignment quota is insufficient for worst-case bytes",
                ));
            }
        }
        Ok(HostingCapacityAdmission {
            assignment_id: assignment.assignment_id,
            lease_id: request.lease_id,
            writer_generation: request.writer_generation,
            free_bytes: snapshot.free_bytes,
            reserved_bytes: request.reserved_bytes,
            worst_case_bytes: request.worst_case_bytes,
            reserve_floor_bytes: request.reserve_floor_bytes,
            quota_bytes: assignment.quota_bytes,
            used_bytes,
            remaining_quota_bytes: assignment.quota_bytes.saturating_sub(used_bytes),
        })
    }

    pub fn hosting_health(&self) -> AppResult<HostingHealthProjection> {
        self.hosting_health_scoped(HostingTenantScope::SelfHosted)
    }

    pub fn hosting_workspace(&self) -> AppResult<HostingWorkspaceProjection> {
        let health = self.hosting_health_scoped(HostingTenantScope::SelfHosted)?;
        let now = self.now_ms();
        let mut objects =
            match self
                .hosting
                .list_objects(HostingTenantScope::SelfHosted, None, None)
            {
                Ok(items) => items,
                Err(HostingError::Storage(_)) => {
                    return Ok(HostingWorkspaceProjection {
                        health: unavailable_hosting_health(now, "HOSTING_STORAGE_UNAVAILABLE"),
                        objects: Vec::new(),
                        contributions: Vec::new(),
                    });
                }
                Err(error) => return Err(map_hosting_error(error)),
            };
        let mut contributions = match self
            .hosting
            .list_contributions(HostingTenantScope::SelfHosted, None)
        {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(HostingWorkspaceProjection {
                    health: unavailable_hosting_health(now, "HOSTING_STORAGE_UNAVAILABLE"),
                    objects: Vec::new(),
                    contributions: Vec::new(),
                });
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        objects.sort_by_key(|object| object.object_id);
        contributions.sort_by_key(|contribution| contribution.contribution_id);
        Ok(HostingWorkspaceProjection {
            health,
            objects: objects.into_iter().map(hosting_object_summary).collect(),
            contributions: contributions
                .into_iter()
                .map(hosting_contribution_summary)
                .collect(),
        })
    }

    pub fn hosting_platform_health(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
    ) -> AppResult<HostingHealthProjection> {
        self.authorize_platform_operator(caller, tenant_id)?;
        self.hosting_health_scoped(HostingTenantScope::Tenant(tenant_id))
    }

    fn hosting_health_scoped(
        &self,
        scope: HostingTenantScope,
    ) -> AppResult<HostingHealthProjection> {
        let now = self.now_ms();
        let nodes = match self.hosting.list_nodes(scope) {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(unavailable_hosting_health(
                    now,
                    "HOSTING_STORAGE_UNAVAILABLE",
                ));
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        let grants = match self.hosting.list_grants(scope, None, None) {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(unavailable_hosting_health(
                    now,
                    "HOSTING_STORAGE_UNAVAILABLE",
                ));
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        let mut assignments = match self.hosting.list_assignments(scope, None, None) {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(unavailable_hosting_health(
                    now,
                    "HOSTING_STORAGE_UNAVAILABLE",
                ));
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        let objects = match self.hosting.list_objects(scope, None, None) {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(unavailable_hosting_health(
                    now,
                    "HOSTING_STORAGE_UNAVAILABLE",
                ));
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        let replicas = match self.hosting.list_replicas(scope, None) {
            Ok(items) => items,
            Err(HostingError::Storage(_)) => {
                return Ok(unavailable_hosting_health(
                    now,
                    "HOSTING_STORAGE_UNAVAILABLE",
                ));
            }
            Err(error) => return Err(map_hosting_error(error)),
        };
        let bindings = self.bindings.load().ok();
        let probe = self.hosting_storage.probe(&self.data_dir);
        assignments.sort_by_key(|assignment| assignment.assignment_id);
        let items: Vec<HostingAssignmentHealth> = assignments
            .iter()
            .map(|assignment| {
                let used_bytes = compute_assignment_used_bytes(assignment, &objects, &replicas);
                hosting_assignment_health(
                    now,
                    assignment,
                    used_bytes,
                    &nodes,
                    &grants,
                    &objects,
                    &replicas,
                    &probe,
                    bindings.as_ref(),
                )
            })
            .collect();
        let mut grant_summaries: Vec<HostingGrantSummary> = grants
            .iter()
            .map(|grant| HostingGrantSummary {
                grant_id: grant.grant_id,
                kind: grant.kind,
                subject_node: grant.subject_node,
                group_id: grant.group_id,
                actions: grant.actions.clone(),
                state: grant.state,
                revision: grant.revision,
                expires_at_ms: grant.expires_at_ms,
            })
            .collect();
        grant_summaries.sort_by_key(|grant| grant.grant_id);
        Ok(hosting_health_projection(now, items, grant_summaries))
    }

    fn load_hosting_contribution(
        &self,
        contribution_id: [u8; 16],
    ) -> AppResult<HostingContribution> {
        if contribution_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero contribution_id",
            ));
        }
        self.hosting
            .load_contribution(contribution_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| {
                AppError::not_found(
                    "HOSTING_CONTRIBUTION_NOT_FOUND",
                    "hosting contribution not found",
                )
            })
    }

    fn load_hosted_object(&self, object_id: [u8; 16]) -> AppResult<HostedObject> {
        if object_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero object_id",
            ));
        }
        self.hosting
            .load_object(object_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| {
                AppError::not_found("HOSTING_OBJECT_NOT_FOUND", "hosted object not found")
            })
    }

    fn verify_hosted_content(
        &self,
        object: &HostedObject,
        replica: &HostedReplica,
        actor: Subject,
        now: u64,
    ) -> AppResult<()> {
        let bytes = match self
            .hosting_content
            .read_object(&self.data_dir, &replica.storage_ref)
        {
            Ok(bytes) => bytes,
            Err(HostingContentStoreError::NotFound | HostingContentStoreError::InvalidRef) => {
                self.degrade_hosted_content(object, replica, actor, now, "MISSING")?;
                return Err(AppError::conflict(
                    "HOSTING_CONTENT_MISSING",
                    "hosted content bytes are missing",
                ));
            }
            Err(HostingContentStoreError::Io) => {
                self.degrade_hosted_content(object, replica, actor, now, "READ_FAILED")?;
                return Err(AppError::unavailable(
                    "HOSTING_CONTENT_READ_FAILED",
                    "hosted content bytes could not be read",
                ));
            }
        };
        let computed = compute_final_digest(&object.manifest_id, &[blake3_32(&bytes)]);
        if bytes.len() as u64 != object.size_bytes || computed != object.final_digest {
            self.degrade_hosted_content(object, replica, actor, now, "DIGEST_MISMATCH")?;
            return Err(AppError::conflict(
                "HOSTING_CONTENT_DIGEST_MISMATCH",
                "hosted content digest does not match the published object",
            ));
        }
        Ok(())
    }

    fn degrade_hosted_content(
        &self,
        object: &HostedObject,
        replica: &HostedReplica,
        actor: Subject,
        now: u64,
        replica_result: &'static str,
    ) -> AppResult<()> {
        let replica_operation = derived_operation_id(
            &format!("{}:{}", hex(&replica.replica_id), replica.revision),
            "replica.degrade",
        );
        let degraded_replica = HostedReplica {
            state: HostingReplicaState::Degraded,
            verified_at_ms: None,
            revision: replica.revision + 1,
            operation_id: replica_operation,
            updated_ms: now,
            ..replica.clone()
        };
        degraded_replica.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_replica(&degraded_replica)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ReplicaRecorded,
            actor,
            HostingTargetKind::Replica,
            degraded_replica.replica_id,
            replica_result,
            degraded_replica.revision,
            degraded_replica.tenant_id,
            now,
        )?;
        let object_operation = derived_operation_id(
            &format!("{}:{}", hex(&object.object_id), object.revision),
            "object.degrade",
        );
        let degraded_object = HostedObject {
            state: HostingObjectState::Degraded,
            revision: object.revision + 1,
            operation_id: object_operation,
            updated_ms: now,
            ..object.clone()
        };
        degraded_object.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_object(&degraded_object)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ObjectUpdated,
            actor,
            HostingTargetKind::Object,
            degraded_object.object_id,
            "DEGRADED",
            degraded_object.revision,
            degraded_object.tenant_id,
            now,
        )?;
        self.expire_contributions_for_object(degraded_object.object_id, actor, now)?;
        Ok(())
    }

    fn authorize_grant_revocation(
        &self,
        grant: &HostingGrant,
        caller: &CallerContext,
    ) -> AppResult<()> {
        self.reject_platform_service_subject(caller)?;
        match grant.kind {
            HostingGrantKind::DeviceAllow => {
                if grant.issuer != caller.subject {
                    return Err(AppError::forbidden(
                        "HOSTING_NOT_AUTHORIZED",
                        "only the device grant issuer can revoke it",
                    ));
                }
            }
            HostingGrantKind::GroupDelegation | HostingGrantKind::RuntimePermit => {
                let group_id = grant.group_id.ok_or_else(|| {
                    AppError::forbidden(
                        "HOSTING_NOT_AUTHORIZED",
                        "hosting grant has no group scope",
                    )
                })?;
                self.authorize_group_operator(group_id, caller)?;
            }
        }
        Ok(())
    }

    fn ensure_assignment_grants_current(
        &self,
        assignment: &HostingAssignment,
        now: u64,
    ) -> AppResult<()> {
        let node = self.load_hosting_node(assignment.node_id)?;
        let grants = self
            .hosting
            .list_grants(
                tenant_scope(assignment.tenant_id),
                Some(assignment.node_id),
                None,
            )
            .map_err(map_hosting_error)?;
        for kind in [
            HostingGrantKind::DeviceAllow,
            HostingGrantKind::GroupDelegation,
            HostingGrantKind::RuntimePermit,
        ] {
            let check = hosting_grant_check(
                &grants,
                assignment,
                kind,
                now,
                Some(node.instance_generation),
            );
            if check.state == HostingHealthState::Healthy {
                continue;
            }
            return Err(match check.reason_code.as_str() {
                "HOSTING_GRANT_REVOKED" => {
                    AppError::forbidden("HOSTING_GRANT_REVOKED", "hosting grant is revoked")
                }
                "HOSTING_GRANT_EXPIRED" => {
                    AppError::forbidden("HOSTING_GRANT_EXPIRED", "hosting grant is expired")
                }
                "HOSTING_GENERATION_STALE" => AppError::conflict(
                    "HOSTING_GENERATION_STALE",
                    "hosting grant generation is stale for the current node instance",
                ),
                "HOSTING_SCOPE_EMPTY" => AppError::forbidden(
                    "HOSTING_SCOPE_EMPTY",
                    "hosting grant scope no longer covers the assignment",
                ),
                _ => AppError::forbidden(
                    "HOSTING_NOT_AUTHORIZED",
                    "hosting assignment has no valid grant chain",
                ),
            });
        }
        Ok(())
    }

    fn revoke_assignment_record(
        &self,
        assignment: HostingAssignment,
        actor: Subject,
        operation_id: &str,
        now: u64,
        result_code: &'static str,
    ) -> AppResult<HostingAssignment> {
        if assignment.state == HostingAssignmentState::Revoked {
            self.freeze_assignment_lease_for_stop(&assignment, actor, operation_id, now)?;
            self.expire_contributions_for_assignment(assignment.assignment_id, actor, now)?;
            return Ok(assignment);
        }
        let updated = HostingAssignment {
            state: HostingAssignmentState::Revoked,
            revision: assignment.revision + 1,
            operation_id: operation_id.to_string(),
            updated_ms: now,
            ..assignment
        };
        updated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_assignment(&updated)
            .map_err(map_hosting_error)?;
        self.freeze_assignment_lease_for_stop(&updated, actor, operation_id, now)?;
        self.append_hosting_event(
            HostingEventKind::AssignmentUpdated,
            actor,
            HostingTargetKind::Assignment,
            updated.assignment_id,
            result_code,
            updated.revision,
            updated.tenant_id,
            now,
        )?;
        self.expire_contributions_for_assignment(updated.assignment_id, actor, now)?;
        Ok(updated)
    }

    fn expire_contribution_record(
        &self,
        contribution: &HostingContribution,
        actor: Subject,
        operation_tag: &str,
        now: u64,
    ) -> AppResult<HostingContribution> {
        if contribution.state != HostingContributionState::Active {
            return Ok(contribution.clone());
        }
        let operation_id = derived_operation_id(
            &format!(
                "{}:{}",
                hex(&contribution.contribution_id),
                contribution.revision
            ),
            operation_tag,
        );
        let expired = HostingContribution {
            state: HostingContributionState::Expired,
            revision: contribution.revision + 1,
            operation_id,
            updated_ms: now,
            ..contribution.clone()
        };
        expired.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_contribution(&expired)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::ContributionUpdated,
            actor,
            HostingTargetKind::Contribution,
            expired.contribution_id,
            "CONTRIBUTION_EXPIRED",
            expired.revision,
            expired.tenant_id,
            now,
        )?;
        Ok(expired)
    }

    fn persist_expired_lease(
        &self,
        lease: &HostingLease,
        actor: Subject,
        now: u64,
    ) -> AppResult<HostingLease> {
        if lease.state != HostingLeaseState::Held || lease.expires_ms > now {
            return Ok(lease.clone());
        }
        let operation_id = derived_operation_id(
            &format!("{}:{}", hex(&lease.lease_id), lease.revision),
            "lease.expire",
        );
        let frozen = HostingLease {
            state: HostingLeaseState::Expired,
            revision: lease.revision + 1,
            operation_id,
            updated_ms: now,
            ..lease.clone()
        };
        frozen.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&frozen)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::LeaseChanged,
            actor,
            HostingTargetKind::Lease,
            frozen.lease_id,
            "EXPIRED",
            frozen.revision,
            frozen.tenant_id,
            now,
        )?;
        Ok(frozen)
    }

    fn expire_contributions_for_assignment(
        &self,
        assignment_id: [u8; 16],
        actor: Subject,
        now: u64,
    ) -> AppResult<usize> {
        let contributions = self
            .hosting
            .list_contributions(HostingTenantScope::Any, None)
            .map_err(map_hosting_error)?;
        let mut expired = 0usize;
        for contribution in contributions {
            if contribution.assignment_id != assignment_id
                || contribution.state != HostingContributionState::Active
            {
                continue;
            }
            self.expire_contribution_record(&contribution, actor, "contribution.expire", now)?;
            expired += 1;
        }
        Ok(expired)
    }

    fn expire_contributions_for_object(
        &self,
        object_id: [u8; 16],
        actor: Subject,
        now: u64,
    ) -> AppResult<usize> {
        let contributions = self
            .hosting
            .list_contributions(HostingTenantScope::Any, None)
            .map_err(map_hosting_error)?;
        let mut expired = 0usize;
        for contribution in contributions {
            if contribution.object_id != object_id
                || contribution.state != HostingContributionState::Active
            {
                continue;
            }
            self.expire_contribution_record(&contribution, actor, "contribution.expire", now)?;
            expired += 1;
        }
        Ok(expired)
    }

    fn freeze_assignment_lease_for_stop(
        &self,
        assignment: &HostingAssignment,
        actor: Subject,
        base_operation_id: &str,
        now: u64,
    ) -> AppResult<()> {
        let Some(lease_id) = assignment.lease_id else {
            return Ok(());
        };
        let lease = self.load_hosting_lease(lease_id)?;
        if lease.state != HostingLeaseState::Held {
            return Ok(());
        }
        let operation_id = derived_operation_id(
            base_operation_id,
            &format!("lease.freeze.stop:{}", hex(&lease.lease_id)),
        );
        let frozen = HostingLease {
            state: HostingLeaseState::Frozen,
            revision: lease.revision + 1,
            operation_id,
            updated_ms: now,
            ..lease
        };
        frozen.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_lease(&frozen)
            .map_err(map_hosting_error)?;
        self.append_hosting_event(
            HostingEventKind::LeaseChanged,
            actor,
            HostingTargetKind::Lease,
            frozen.lease_id,
            "FROZEN",
            frozen.revision,
            frozen.tenant_id,
            now,
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn append_hosting_event(
        &self,
        kind: HostingEventKind,
        actor: Subject,
        target_kind: HostingTargetKind,
        target_id: [u8; 16],
        result_code: &'static str,
        revision: u64,
        tenant_id: Option<[u8; 16]>,
        at_ms: u64,
    ) -> AppResult<()> {
        let service_subject = self.platform_service_subject_for_tenant(tenant_id);
        let event = HostingEvent {
            event_id: 0,
            kind,
            actor,
            service_subject,
            target_kind,
            target_id,
            result_code: result_code.to_string(),
            revision,
            tenant_id,
            at_ms,
        };
        event.validate_draft().map_err(map_hosting_error)?;
        self.hosting
            .append_event(&event)
            .map_err(map_hosting_error)?;
        Ok(())
    }

    fn activate_assignment_lease(
        &self,
        assignment: &HostingAssignment,
        lease: &HostingLease,
        operation_id: &str,
        now: u64,
    ) -> AppResult<HostingAssignment> {
        let updated = HostingAssignment {
            state: HostingAssignmentState::Active,
            lease_id: Some(lease.lease_id),
            lease_until_ms: lease.expires_ms,
            writer_generation: lease.writer_generation,
            revision: assignment.revision + 1,
            operation_id: operation_id.to_string(),
            updated_ms: now,
            ..assignment.clone()
        };
        updated.validate().map_err(map_hosting_error)?;
        self.hosting
            .save_assignment(&updated)
            .map_err(map_hosting_error)?;
        Ok(updated)
    }

    fn load_hosting_assignment(&self, assignment_id: [u8; 16]) -> AppResult<HostingAssignment> {
        if assignment_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero assignment_id",
            ));
        }
        self.hosting
            .load_assignment(assignment_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| {
                AppError::not_found(
                    "HOSTING_ASSIGNMENT_NOT_FOUND",
                    "hosting assignment not found",
                )
            })
    }

    fn load_hosting_lease(&self, lease_id: [u8; 16]) -> AppResult<HostingLease> {
        if lease_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero lease_id",
            ));
        }
        self.hosting
            .load_lease(lease_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| {
                AppError::not_found("HOSTING_LEASE_NOT_FOUND", "hosting lease not found")
            })
    }

    fn load_hosting_node(&self, node_id: [u8; 16]) -> AppResult<HostNode> {
        if node_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid("INVALID_HOSTING_REQUEST", "zero node_id"));
        }
        self.hosting
            .load_node(node_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| AppError::not_found("HOSTING_NODE_NOT_FOUND", "hosting node not found"))
    }

    fn load_hosting_grant(&self, grant_id: [u8; 16]) -> AppResult<HostingGrant> {
        if grant_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero grant_id",
            ));
        }
        self.hosting
            .load_grant(grant_id)
            .map_err(map_hosting_error)?
            .ok_or_else(|| {
                AppError::not_found("HOSTING_GRANT_NOT_FOUND", "hosting grant not found")
            })
    }

    fn reject_platform_service_subject(&self, caller: &CallerContext) -> AppResult<()> {
        if self.caller_is_platform_service_subject(caller.subject)? {
            return Err(AppError::forbidden(
                "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN",
                "platform service subject cannot use group owner or device owner credentials",
            ));
        }
        Ok(())
    }

    fn caller_is_platform_service_subject(&self, subject: Subject) -> AppResult<bool> {
        if self.hosting_platform.service_subject() == Some(subject) {
            return Ok(true);
        }
        let nodes = self
            .hosting
            .list_nodes(HostingTenantScope::Any)
            .map_err(map_hosting_error)?;
        Ok(nodes.iter().any(|node| {
            node.provider_kind == HostingProviderKind::Platform && node.service_subject == subject
        }))
    }

    fn authorize_platform_operator(
        &self,
        caller: &CallerContext,
        tenant_id: [u8; 16],
    ) -> AppResult<()> {
        validate_caller(caller)?;
        if !self.hosting_platform.is_enabled() {
            return Err(AppError::forbidden(
                "HOSTING_PLATFORM_DISABLED",
                "platform hosting mode is disabled; enable it explicitly via typed CLI configuration",
            ));
        }
        if tenant_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero tenant_id",
            ));
        }
        if self.hosting_platform.tenant_id() != Some(tenant_id) {
            return Err(AppError::forbidden(
                "HOSTING_TENANT_MISMATCH",
                "platform tenant scope does not match the configured tenant",
            ));
        }
        if self.hosting_platform.service_subject() != Some(caller.subject) {
            return Err(AppError::forbidden(
                "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED",
                "caller is not the configured independent platform service subject",
            ));
        }
        Ok(())
    }

    fn platform_service_subject_for_tenant(&self, tenant_id: Option<[u8; 16]>) -> Option<Subject> {
        let tenant_id = tenant_id?;
        if self.hosting_platform.is_enabled()
            && self.hosting_platform.tenant_id() == Some(tenant_id)
        {
            return self.hosting_platform.service_subject();
        }
        self.hosting
            .list_nodes(HostingTenantScope::Tenant(tenant_id))
            .ok()?
            .into_iter()
            .find(|node| node.provider_kind == HostingProviderKind::Platform)
            .map(|node| node.service_subject)
    }

    fn authorize_group_operator(
        &self,
        group_id: [u8; 16],
        caller: &CallerContext,
    ) -> AppResult<()> {
        self.reject_platform_service_subject(caller)?;
        if group_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_HOSTING_REQUEST",
                "zero group_id",
            ));
        }
        let group = self.load_group(group_id)?.ok_or_else(|| {
            AppError::not_found("HOSTING_GROUP_NOT_FOUND", "hosting group not found")
        })?;
        let active_member = group
            .members
            .iter()
            .any(|member| member.subject == caller.subject && !member.revoked);
        if !active_member {
            return Err(AppError::forbidden(
                "HOSTING_NOT_AUTHORIZED",
                "caller is not an active member of the group",
            ));
        }
        Ok(())
    }
}

const HOSTING_HEALTH_CHECKS: [&str; 8] = [
    "discovery",
    "reachability",
    "trust",
    "device_allow",
    "group_delegation",
    "capacity",
    "replica_verification",
    "retrieval_path",
];

fn health_check(state: HostingHealthState, reason_code: &str) -> HostingHealthCheck {
    HostingHealthCheck {
        state,
        reason_code: reason_code.to_string(),
        free_bytes: None,
    }
}

fn health_check_with_free(
    state: HostingHealthState,
    reason_code: &str,
    free_bytes: u64,
) -> HostingHealthCheck {
    HostingHealthCheck {
        state,
        reason_code: reason_code.to_string(),
        free_bytes: Some(free_bytes),
    }
}

fn merge_health_state(current: HostingHealthState, next: HostingHealthState) -> HostingHealthState {
    fn rank(state: HostingHealthState) -> u8 {
        match state {
            HostingHealthState::Healthy => 0,
            HostingHealthState::Unknown => 1,
            HostingHealthState::Degraded => 2,
            HostingHealthState::Unavailable => 3,
        }
    }
    if rank(next) > rank(current) {
        next
    } else {
        current
    }
}

fn unavailable_hosting_health(now: u64, reason_code: &str) -> HostingHealthProjection {
    let mut checks = BTreeMap::new();
    for key in HOSTING_HEALTH_CHECKS {
        checks.insert(
            key.to_string(),
            health_check(HostingHealthState::Unavailable, reason_code),
        );
    }
    HostingHealthProjection {
        checked_at_ms: now,
        available: false,
        state: HostingProjectionState::Unavailable,
        reason_code: reason_code.to_string(),
        missing: vec![reason_code.to_string()],
        checks,
        grants: Vec::new(),
        items: Vec::new(),
    }
}

fn hosting_object_summary(object: HostedObject) -> HostingObjectSummary {
    HostingObjectSummary {
        object_id: object.object_id,
        manifest_id: object.manifest_id,
        final_digest: object.final_digest,
        size_bytes: object.size_bytes,
        group_id: object.group_id,
        assignment_id: object.assignment_id,
        state: object.state,
        retention_until_ms: object.retention_until_ms,
        replica_count: object.replica_count,
        verified_at_ms: object.verified_at_ms,
        revision: object.revision,
    }
}

fn hosting_contribution_summary(contribution: HostingContribution) -> HostingContributionSummary {
    HostingContributionSummary {
        contribution_id: contribution.contribution_id,
        object_id: contribution.object_id,
        assignment_id: contribution.assignment_id,
        group_id: contribution.group_id,
        node_id: contribution.node_id,
        member: contribution.member,
        max_bandwidth_bps: contribution.max_bandwidth_bps,
        expires_at_ms: contribution.expires_at_ms,
        uploaded_bytes: contribution.uploaded_bytes,
        state: contribution.state,
        revision: contribution.revision,
        created_ms: contribution.created_ms,
        updated_ms: contribution.updated_ms,
    }
}

fn hosting_health_projection(
    now: u64,
    items: Vec<HostingAssignmentHealth>,
    grants: Vec<HostingGrantSummary>,
) -> HostingHealthProjection {
    if items.is_empty() {
        let projection = unavailable_hosting_health(now, "HOSTING_NOT_CONFIGURED");
        return projection;
    }
    let mut aggregate: BTreeMap<String, HostingHealthCheck> = BTreeMap::new();
    for key in HOSTING_HEALTH_CHECKS {
        let mut worst = HostingHealthState::Healthy;
        let mut reason = String::new();
        for item in &items {
            let Some(check) = item.checks.get(key) else {
                continue;
            };
            let next = merge_health_state(worst, check.state);
            if next != worst || (reason.is_empty() && check.state != HostingHealthState::Healthy) {
                reason = check.reason_code.clone();
            }
            worst = next;
        }
        let reason = if worst == HostingHealthState::Healthy && reason.is_empty() {
            items
                .first()
                .and_then(|item| item.checks.get(key))
                .map(|check| check.reason_code.clone())
                .unwrap_or_else(|| "OK".to_string())
        } else {
            reason
        };
        aggregate.insert(
            key.to_string(),
            HostingHealthCheck {
                state: worst,
                reason_code: reason,
                free_bytes: items
                    .first()
                    .and_then(|item| item.checks.get(key))
                    .and_then(|check| check.free_bytes),
            },
        );
    }
    let available = items.iter().all(|item| item.available);
    let missing: Vec<String> = {
        let mut set = BTreeSet::new();
        for item in &items {
            for check in item.checks.values() {
                if check.state != HostingHealthState::Healthy {
                    set.insert(check.reason_code.clone());
                }
            }
        }
        set.into_iter().collect()
    };
    let (state, reason_code) = if available {
        (
            HostingProjectionState::Available,
            "HOSTING_READY".to_string(),
        )
    } else {
        (
            HostingProjectionState::Degraded,
            missing
                .first()
                .cloned()
                .unwrap_or_else(|| "HOSTING_NOT_READY".to_string()),
        )
    };
    HostingHealthProjection {
        checked_at_ms: now,
        available,
        state,
        reason_code,
        missing,
        checks: aggregate,
        grants,
        items,
    }
}

fn hosting_grant_check(
    grants: &[HostingGrant],
    assignment: &HostingAssignment,
    kind: HostingGrantKind,
    now: u64,
    node_instance_generation: Option<u64>,
) -> HostingHealthCheck {
    let group_id = match kind {
        HostingGrantKind::DeviceAllow => None,
        HostingGrantKind::GroupDelegation | HostingGrantKind::RuntimePermit => {
            Some(assignment.group_id)
        }
    };
    let matching: Vec<&HostingGrant> = grants
        .iter()
        .filter(|grant| {
            grant.kind == kind
                && grant.subject_node == assignment.node_id
                && grant.group_id == group_id
                && grant.tenant_id == assignment.tenant_id
        })
        .collect();
    if matching.is_empty() {
        return health_check(
            HostingHealthState::Unavailable,
            match kind {
                HostingGrantKind::DeviceAllow => "HOSTING_DEVICE_ALLOW_MISSING",
                HostingGrantKind::GroupDelegation => "HOSTING_GROUP_DELEGATION_MISSING",
                HostingGrantKind::RuntimePermit => "HOSTING_RUNTIME_PERMIT_MISSING",
            },
        );
    }
    let mut saw_revoked = false;
    let mut saw_expired = false;
    let mut saw_stale = false;
    let mut saw_scope = false;
    for grant in matching {
        if grant.state == HostingGrantState::Revoked {
            saw_revoked = true;
            continue;
        }
        if grant.state == HostingGrantState::Expired || grant.expires_at_ms <= now {
            saw_expired = true;
            continue;
        }
        if node_instance_generation
            .is_some_and(|generation| grant.instance_generation != generation)
        {
            saw_stale = true;
            continue;
        }
        if assignment
            .actions
            .iter()
            .any(|action| !grant.actions.iter().any(|allowed| allowed == action))
        {
            saw_scope = true;
            continue;
        }
        return health_check(
            HostingHealthState::Healthy,
            match kind {
                HostingGrantKind::DeviceAllow => "HOSTING_DEVICE_ALLOW_ACTIVE",
                HostingGrantKind::GroupDelegation => "HOSTING_GROUP_DELEGATION_ACTIVE",
                HostingGrantKind::RuntimePermit => "HOSTING_RUNTIME_PERMIT_ACTIVE",
            },
        );
    }
    health_check(
        HostingHealthState::Unavailable,
        if saw_revoked {
            "HOSTING_GRANT_REVOKED"
        } else if saw_expired {
            "HOSTING_GRANT_EXPIRED"
        } else if saw_stale {
            "HOSTING_GENERATION_STALE"
        } else if saw_scope {
            "HOSTING_SCOPE_EMPTY"
        } else {
            "HOSTING_GRANT_MISSING"
        },
    )
}

fn hosting_capacity_check(
    probe: &Result<HostingStorageSnapshot, HostingStorageProbeError>,
    assignment: &HostingAssignment,
    used_bytes: u64,
) -> HostingHealthCheck {
    let snapshot = match probe {
        Ok(snapshot) => snapshot,
        Err(error) => {
            let reason = match error {
                HostingStorageProbeError::Full => "HOSTING_STORAGE_ENOSPC",
                HostingStorageProbeError::ReadOnly => "HOSTING_STORAGE_READ_ONLY",
                HostingStorageProbeError::PermissionDenied => "HOSTING_STORAGE_PERMISSION_DENIED",
                HostingStorageProbeError::Unavailable => "HOSTING_STORAGE_UNAVAILABLE",
            };
            return health_check(HostingHealthState::Unavailable, reason);
        }
    };
    if snapshot.read_only {
        return health_check_with_free(
            HostingHealthState::Unavailable,
            "HOSTING_STORAGE_READ_ONLY",
            snapshot.free_bytes,
        );
    }
    if used_bytes > assignment.quota_bytes {
        return health_check_with_free(
            HostingHealthState::Unavailable,
            "HOSTING_QUOTA_EXCEEDED",
            snapshot.free_bytes,
        );
    }
    let remaining = assignment.quota_bytes.saturating_sub(used_bytes);
    if snapshot.free_bytes < remaining {
        return health_check_with_free(
            HostingHealthState::Degraded,
            "HOSTING_CAPACITY_INSUFFICIENT",
            snapshot.free_bytes,
        );
    }
    health_check_with_free(
        HostingHealthState::Healthy,
        "HOSTING_CAPACITY_AVAILABLE",
        snapshot.free_bytes,
    )
}

fn hosting_replica_check(
    now: u64,
    assignment: &HostingAssignment,
    objects: &[HostedObject],
    replicas: &[HostedReplica],
) -> HostingHealthCheck {
    let matching_objects: Vec<&HostedObject> = objects
        .iter()
        .filter(|object| {
            object.assignment_id == assignment.assignment_id
                && object.tenant_id == assignment.tenant_id
        })
        .collect();
    if matching_objects.is_empty() {
        return health_check(HostingHealthState::Unknown, "HOSTING_NO_HOSTED_OBJECTS");
    }
    let mut worst = HostingHealthState::Healthy;
    let mut reason = "HOSTING_REPLICAS_VERIFIED".to_string();
    for object in matching_objects {
        if object.state == HostingObjectState::Revoked {
            return health_check(HostingHealthState::Unavailable, "HOSTING_OBJECT_REVOKED");
        }
        if object.state == HostingObjectState::Expired || object.retention_until_ms <= now {
            return health_check(HostingHealthState::Unavailable, "HOSTING_OBJECT_EXPIRED");
        }
        let object_replicas: Vec<&HostedReplica> = replicas
            .iter()
            .filter(|replica| {
                replica.object_id == object.object_id && replica.tenant_id == assignment.tenant_id
            })
            .collect();
        let unverified = object_replicas.iter().any(|replica| {
            replica.state != HostingReplicaState::Verified
                || replica.verified_at_ms.is_none()
                || replica.bytes_verified != object.size_bytes
        }) || object_replicas.len()
            < usize::try_from(object.replica_count.max(1)).unwrap_or(usize::MAX);
        if unverified {
            let next = merge_health_state(worst, HostingHealthState::Degraded);
            if next != worst {
                worst = next;
                reason = "HOSTING_REPLICA_UNVERIFIED".to_string();
            } else if worst == HostingHealthState::Healthy {
                worst = HostingHealthState::Degraded;
                reason = "HOSTING_REPLICA_UNVERIFIED".to_string();
            }
            continue;
        }
        if object.state == HostingObjectState::Preparing {
            let next = merge_health_state(worst, HostingHealthState::Degraded);
            if next != worst || worst == HostingHealthState::Healthy {
                worst = HostingHealthState::Degraded;
                reason = "HOSTING_OBJECT_PREPARING".to_string();
            }
            continue;
        }
        if object.state == HostingObjectState::Degraded {
            let next = merge_health_state(worst, HostingHealthState::Degraded);
            if next != worst || worst == HostingHealthState::Healthy {
                worst = HostingHealthState::Degraded;
                reason = "HOSTING_OBJECT_DEGRADED".to_string();
            }
        }
    }
    health_check(worst, &reason)
}

fn hosting_retrieval_check(
    now: u64,
    assignment: &HostingAssignment,
    node: Option<&HostNode>,
    objects: &[HostedObject],
    checks: &BTreeMap<String, HostingHealthCheck>,
) -> HostingHealthCheck {
    match assignment.state {
        HostingAssignmentState::Revoked => {
            return health_check(
                HostingHealthState::Unavailable,
                "HOSTING_ASSIGNMENT_REVOKED",
            );
        }
        HostingAssignmentState::Expired => {
            return health_check(
                HostingHealthState::Unavailable,
                "HOSTING_ASSIGNMENT_EXPIRED",
            );
        }
        HostingAssignmentState::Blocked => {
            return health_check(
                HostingHealthState::Unavailable,
                "HOSTING_ASSIGNMENT_BLOCKED",
            );
        }
        HostingAssignmentState::Preparing => {
            return health_check(HostingHealthState::Unknown, "HOSTING_ASSIGNMENT_PREPARING");
        }
        HostingAssignmentState::Degraded => {
            return health_check(HostingHealthState::Degraded, "HOSTING_ASSIGNMENT_DEGRADED");
        }
        HostingAssignmentState::Active => {}
    }
    let published = objects.iter().any(|object| {
        object.assignment_id == assignment.assignment_id
            && object.tenant_id == assignment.tenant_id
            && object.state == HostingObjectState::Published
            && object.retention_until_ms > now
    });
    if !published {
        return health_check(
            HostingHealthState::Unknown,
            "HOSTING_RETRIEVAL_NOT_VERIFIED",
        );
    }
    let Some(node) = node else {
        return health_check(HostingHealthState::Unavailable, "HOSTING_NODE_NOT_FOUND");
    };
    if !node
        .capabilities
        .iter()
        .any(|capability| capability == "retrieve")
    {
        return health_check(
            HostingHealthState::Unavailable,
            "HOSTING_RETRIEVE_CAPABILITY_MISSING",
        );
    }
    if checks
        .get("device_allow")
        .is_some_and(|check| check.reason_code == "HOSTING_GENERATION_STALE")
        || checks
            .get("group_delegation")
            .is_some_and(|check| check.reason_code == "HOSTING_GENERATION_STALE")
    {
        return health_check(HostingHealthState::Unavailable, "HOSTING_GENERATION_STALE");
    }
    if let Some(check) = checks.get("replica_verification") {
        if check.state != HostingHealthState::Healthy {
            return health_check(HostingHealthState::Unavailable, &check.reason_code);
        }
    }
    if let Some(check) = checks.get("reachability") {
        if check.state != HostingHealthState::Healthy {
            return health_check(
                HostingHealthState::Unavailable,
                "HOSTING_SOURCE_UNREACHABLE",
            );
        }
    }
    if let Some(check) = checks.get("trust") {
        if check.state != HostingHealthState::Healthy {
            return health_check(HostingHealthState::Unavailable, &check.reason_code);
        }
    }
    let authorized = |key: &str| {
        checks
            .get(key)
            .is_none_or(|check| check.state == HostingHealthState::Healthy)
    };
    if !authorized("device_allow") || !authorized("group_delegation") {
        return health_check(
            HostingHealthState::Unavailable,
            "HOSTING_RETRIEVAL_NOT_AUTHORIZED",
        );
    }
    health_check(HostingHealthState::Healthy, "HOSTING_RETRIEVAL_AVAILABLE")
}

#[allow(clippy::too_many_arguments)]
fn hosting_assignment_health(
    now: u64,
    assignment: &HostingAssignment,
    used_bytes: u64,
    nodes: &[HostNode],
    grants: &[HostingGrant],
    objects: &[HostedObject],
    replicas: &[HostedReplica],
    probe: &Result<HostingStorageSnapshot, HostingStorageProbeError>,
    bindings: Option<&asend_kernel::BindingSnapshot>,
) -> HostingAssignmentHealth {
    let node = nodes.iter().find(|node| node.node_id == assignment.node_id);
    let discovery = match node {
        None => health_check(HostingHealthState::Unavailable, "HOSTING_NODE_NOT_FOUND"),
        Some(node) if node.state == HostingNodeState::Revoked => {
            health_check(HostingHealthState::Unavailable, "HOSTING_NODE_REVOKED")
        }
        Some(_) => health_check(HostingHealthState::Healthy, "HOSTING_NODE_REGISTERED"),
    };
    let reachability = match node {
        None => health_check(HostingHealthState::Unavailable, "HOSTING_NODE_NOT_FOUND"),
        Some(node) => match node.state {
            HostingNodeState::Revoked => {
                health_check(HostingHealthState::Unavailable, "HOSTING_NODE_REVOKED")
            }
            HostingNodeState::Unavailable => {
                health_check(HostingHealthState::Unavailable, "HOSTING_NODE_UNAVAILABLE")
            }
            HostingNodeState::Available => {
                if node.last_seen_ms == 0 {
                    health_check(
                        HostingHealthState::Unknown,
                        "HOSTING_NODE_REACHABILITY_UNKNOWN",
                    )
                } else if now.saturating_sub(node.last_seen_ms) <= HOSTING_NODE_FRESH_MS {
                    health_check(HostingHealthState::Healthy, "HOSTING_NODE_REACHABLE")
                } else {
                    health_check(HostingHealthState::Unknown, "HOSTING_NODE_LAST_SEEN_STALE")
                }
            }
            HostingNodeState::Registered => health_check(
                HostingHealthState::Unknown,
                "HOSTING_NODE_REACHABILITY_UNKNOWN",
            ),
        },
    };
    let trust = match node {
        None => health_check(HostingHealthState::Unavailable, "HOSTING_NODE_NOT_FOUND"),
        Some(node) => match bindings {
            None => health_check(
                HostingHealthState::Unknown,
                "HOSTING_NODE_TRUST_UNAVAILABLE",
            ),
            Some(snapshot) => {
                if snapshot.store.revoked().contains(&node.endpoint_id) {
                    health_check(
                        HostingHealthState::Unavailable,
                        "HOSTING_NODE_BINDING_REVOKED",
                    )
                } else if snapshot.store.is_active(node.endpoint_id, self_time(now)) {
                    health_check(HostingHealthState::Healthy, "HOSTING_NODE_TRUSTED")
                } else {
                    health_check(HostingHealthState::Unknown, "HOSTING_NODE_TRUST_UNVERIFIED")
                }
            }
        },
    };
    let node_generation = node.map(|node| node.instance_generation);
    let device_allow = hosting_grant_check(
        grants,
        assignment,
        HostingGrantKind::DeviceAllow,
        now,
        node_generation,
    );
    let group_delegation = hosting_grant_check(
        grants,
        assignment,
        HostingGrantKind::GroupDelegation,
        now,
        node_generation,
    );
    let capacity = hosting_capacity_check(probe, assignment, used_bytes);
    let replica_verification = hosting_replica_check(now, assignment, objects, replicas);
    let mut checks = BTreeMap::new();
    checks.insert("discovery".to_string(), discovery);
    checks.insert("reachability".to_string(), reachability);
    checks.insert("trust".to_string(), trust);
    checks.insert("device_allow".to_string(), device_allow);
    checks.insert("group_delegation".to_string(), group_delegation);
    checks.insert("capacity".to_string(), capacity);
    checks.insert("replica_verification".to_string(), replica_verification);
    let retrieval_path = hosting_retrieval_check(now, assignment, node, objects, &checks);
    checks.insert("retrieval_path".to_string(), retrieval_path);
    let mut overall = HostingHealthState::Healthy;
    let mut reasons = BTreeSet::new();
    for check in checks.values() {
        overall = merge_health_state(overall, check.state);
        if check.state != HostingHealthState::Healthy {
            reasons.insert(check.reason_code.clone());
        }
    }
    HostingAssignmentHealth {
        assignment_id: assignment.assignment_id,
        group_id: assignment.group_id,
        node_id: assignment.node_id,
        assignment_state: assignment.state,
        lease_id: assignment.lease_id,
        writer_generation: assignment.writer_generation,
        revision: assignment.revision,
        quota_bytes: assignment.quota_bytes,
        used_bytes,
        available: overall == HostingHealthState::Healthy,
        health: overall,
        reason_codes: reasons.into_iter().collect(),
        checks,
    }
}

fn self_time(now_ms: u64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_millis(now_ms)
}

fn map_storage_probe_error(error: HostingStorageProbeError) -> AppError {
    match error {
        HostingStorageProbeError::Full => AppError::conflict(
            "HOSTING_STORAGE_ENOSPC",
            "hosting storage has no space left",
        ),
        HostingStorageProbeError::ReadOnly => {
            AppError::forbidden("HOSTING_STORAGE_READ_ONLY", "hosting storage is read-only")
        }
        HostingStorageProbeError::PermissionDenied => AppError::forbidden(
            "HOSTING_STORAGE_PERMISSION_DENIED",
            "hosting storage permission denied",
        ),
        HostingStorageProbeError::Unavailable => AppError::unavailable(
            "HOSTING_STORAGE_UNAVAILABLE",
            "hosting storage capacity probe unavailable",
        ),
    }
}

fn compute_assignment_used_bytes(
    assignment: &HostingAssignment,
    objects: &[HostedObject],
    replicas: &[HostedReplica],
) -> u64 {
    let object_ids: BTreeSet<[u8; 16]> = objects
        .iter()
        .filter(|object| {
            object.assignment_id == assignment.assignment_id
                && object.tenant_id == assignment.tenant_id
        })
        .map(|object| object.object_id)
        .collect();
    replicas
        .iter()
        .filter(|replica| {
            replica.tenant_id == assignment.tenant_id
                && object_ids.contains(&replica.object_id)
                && matches!(
                    replica.state,
                    HostingReplicaState::Verified | HostingReplicaState::Degraded
                )
                && replica.bytes_verified > 0
        })
        .fold(0u64, |total, replica| {
            total.saturating_add(replica.bytes_verified)
        })
}

fn object_matches_prepare(
    existing: &HostedObject,
    request: &HostingObjectPrepareRequest,
    assignment: &HostingAssignment,
    clamp_retention: bool,
) -> bool {
    // Reconstruct the retention computed on the original attempt from the
    // stored created_ms so a retry after wall-clock drift stays idempotent.
    let expected_retention = existing
        .created_ms
        .checked_add(request.retention_ms)
        .map(|until| {
            if clamp_retention {
                until.min(assignment.retention_until_ms)
            } else {
                until
            }
        });
    existing.manifest_id == request.manifest_id
        && existing.final_digest == request.final_digest
        && existing.size_bytes == request.size_bytes
        && existing.group_id == assignment.group_id
        && existing.source_publisher == request.caller.subject
        && existing.assignment_id == assignment.assignment_id
        && expected_retention == Some(existing.retention_until_ms)
        && existing.tenant_id == assignment.tenant_id
}

fn read_hosting_source(path: &std::path::Path, max_bytes: u64) -> AppResult<Vec<u8>> {
    let metadata = std::fs::metadata(path).map_err(|_| {
        AppError::conflict(
            "HOSTING_SOURCE_UNAVAILABLE",
            "hosted object source is not accessible",
        )
    })?;
    if !metadata.is_file() {
        return Err(AppError::conflict(
            "HOSTING_SOURCE_UNAVAILABLE",
            "hosted object source is not a regular file",
        ));
    }
    if metadata.len() > max_bytes {
        return Err(AppError::invalid(
            "HOSTING_OBJECT_TOO_LARGE",
            "hosted object source exceeds the configured size limit",
        ));
    }
    std::fs::read(path).map_err(|_| {
        AppError::conflict(
            "HOSTING_SOURCE_UNAVAILABLE",
            "hosted object source could not be read",
        )
    })
}

fn map_content_store_write_error(error: HostingContentStoreError) -> AppError {
    match error {
        HostingContentStoreError::NotFound | HostingContentStoreError::InvalidRef => {
            AppError::internal(
                "CORRUPT_HOSTING",
                "invalid hosted content storage reference",
            )
        }
        HostingContentStoreError::Io => AppError::unavailable(
            "HOSTING_CONTENT_WRITE_FAILED",
            "hosted content bytes could not be stored",
        ),
    }
}

fn system_hosting_actor() -> Subject {
    Subject::new([0x53; 16], [0x59; 16])
}

fn assignment_grant_chain_expired<'a>(
    grants: impl Iterator<Item = &'a HostingGrant>,
    assignment: &HostingAssignment,
    now: u64,
) -> bool {
    let grants: Vec<&HostingGrant> = grants
        .filter(|grant| {
            grant.subject_node == assignment.node_id
                && grant.tenant_id == assignment.tenant_id
                && match grant.kind {
                    HostingGrantKind::DeviceAllow => true,
                    HostingGrantKind::GroupDelegation | HostingGrantKind::RuntimePermit => {
                        grant.group_id == Some(assignment.group_id)
                    }
                }
                && assignment
                    .actions
                    .iter()
                    .all(|action| grant.actions.iter().any(|allowed| allowed == action))
        })
        .collect();
    if grants.is_empty() {
        return false;
    }
    let usable = grants.iter().any(|grant| {
        matches!(
            grant.state,
            HostingGrantState::Granted | HostingGrantState::Active
        ) && grant.expires_at_ms > now
    });
    let saw_expired = grants
        .iter()
        .any(|grant| grant.state == HostingGrantState::Expired || grant.expires_at_ms <= now);
    !usable && saw_expired
}

fn derived_operation_id(main_operation_id: &str, tag: &str) -> String {
    let digest = asend_kernel::blake3_32(format!("{tag}:{main_operation_id}").as_bytes());
    format!("op-{}", hex(&digest))
}

fn recovery_operation_id(assignment_id: &[u8; 16], revision: u64, tag: &str) -> String {
    derived_operation_id(&format!("{}:{revision}", hex(assignment_id)), tag)
}

fn tenant_scope(tenant_id: Option<[u8; 16]>) -> HostingTenantScope {
    match tenant_id {
        Some(tenant_id) => HostingTenantScope::Tenant(tenant_id),
        None => HostingTenantScope::SelfHosted,
    }
}

fn lease_conflict(message: &'static str) -> AppError {
    AppError::conflict("HOSTING_LEASE_CONFLICT", message)
}

fn lease_expired() -> AppError {
    AppError::conflict("HOSTING_LEASE_EXPIRED", "hosting lease is expired")
}

fn assignment_matches_request(
    existing: &HostingAssignment,
    _request: &HostingAssignmentCreateRequest,
    permit: &HostingGrant,
) -> bool {
    existing.group_id == permit.group_id.unwrap_or([0; 16])
        && existing.node_id == permit.subject_node
        && existing.tenant_id == permit.tenant_id
        && existing.actions == permit.actions
        && existing.quota_bytes == permit.storage_limit_bytes
        && existing.writer_generation == 1
        && existing.used_bytes == 0
}

fn validate_caller(caller: &CallerContext) -> AppResult<()> {
    if !valid_subject(caller.subject) || caller.endpoint_id.iter().all(|byte| *byte == 0) {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    Ok(())
}

fn validate_hosting_event_limit(limit: usize) -> AppResult<()> {
    if limit == 0 || limit > HOSTING_MAX_EVENT_PAGE {
        return Err(AppError::invalid(
            "INVALID_HOSTING_REQUEST",
            "event limit must be in 1..=200",
        ));
    }
    Ok(())
}

fn validate_operation_id(operation_id: &str) -> AppResult<()> {
    if !valid_operation_id(operation_id) {
        return Err(AppError::invalid(
            "INVALID_HOSTING_REQUEST",
            "invalid operation_id",
        ));
    }
    Ok(())
}

fn validate_future_expiry(expires_at_ms: u64, now_ms: u64) -> AppResult<()> {
    if expires_at_ms <= now_ms {
        return Err(AppError::invalid(
            "INVALID_HOSTING_REQUEST",
            "expires_at_ms must be in the future",
        ));
    }
    Ok(())
}

fn ensure_node_usable(node: &HostNode) -> AppResult<()> {
    match node.state {
        HostingNodeState::Revoked => Err(AppError::forbidden(
            "HOSTING_NODE_REVOKED",
            "hosting node is revoked",
        )),
        HostingNodeState::Unavailable => Err(AppError::forbidden(
            "HOSTING_NOT_AUTHORIZED",
            "hosting node is unavailable",
        )),
        HostingNodeState::Registered | HostingNodeState::Available => Ok(()),
    }
}

fn ensure_grant_usable(grant: &HostingGrant, now_ms: u64) -> AppResult<()> {
    match grant.state {
        HostingGrantState::Revoked => {
            return Err(AppError::forbidden(
                "HOSTING_GRANT_REVOKED",
                "hosting grant is revoked",
            ));
        }
        HostingGrantState::Expired => {
            return Err(AppError::forbidden(
                "HOSTING_GRANT_EXPIRED",
                "hosting grant is expired",
            ));
        }
        HostingGrantState::Granted | HostingGrantState::Active => {}
    }
    if grant.expires_at_ms <= now_ms {
        return Err(AppError::forbidden(
            "HOSTING_GRANT_EXPIRED",
            "hosting grant is expired",
        ));
    }
    Ok(())
}

fn hosting_id(seed: &str) -> [u8; 16] {
    let digest = asend_kernel::blake3_32(seed.as_bytes());
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    if id.iter().all(|byte| *byte == 0) {
        id = [0x48; 16];
    }
    id
}

fn valid_action(action: &str) -> bool {
    !action.is_empty()
        && action.len() <= 64
        && action.chars().all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '.' | '-')
        })
}

fn node_matches_request(existing: &HostNode, request: &HostingNodeRegisterRequest) -> bool {
    existing.operation_id == request.operation_id
        && existing.endpoint_id == request.endpoint_id
        && existing.service_subject == request.service_subject
        && existing.provider_kind == request.provider_kind
        && existing.tenant_id == request.tenant_id
        && existing.instance_generation == request.instance_generation
        && existing.capabilities == request.capabilities
}

fn grant_matches_device_request(
    existing: &HostingGrant,
    request: &HostingDeviceGrantRequest,
    node: &HostNode,
) -> bool {
    existing.operation_id == request.operation_id
        && existing.kind == HostingGrantKind::DeviceAllow
        && existing.issuer == request.caller.subject
        && existing.subject_node == request.node_id
        && existing.group_id.is_none()
        && existing.parent_grant_id.is_none()
        && existing.device_parent_grant_id.is_none()
        && existing.actions == request.actions
        && existing.storage_limit_bytes == request.storage_limit_bytes
        && existing.bandwidth_limit_bps == request.bandwidth_limit_bps
        && existing.retention_ms == request.retention_ms
        && existing.expires_at_ms == request.expires_at_ms
        && existing.device_generation == request.device_generation
        && existing.instance_generation == node.instance_generation
        && existing.tenant_id == node.tenant_id
}

fn grant_matches_group_request(
    existing: &HostingGrant,
    request: &HostingGroupGrantRequest,
    node: &HostNode,
) -> bool {
    existing.operation_id == request.operation_id
        && existing.kind == HostingGrantKind::GroupDelegation
        && existing.issuer == request.caller.subject
        && existing.subject_node == request.node_id
        && existing.group_id == Some(request.group_id)
        && existing.parent_grant_id.is_none()
        && existing.device_parent_grant_id.is_none()
        && existing.actions == request.actions
        && existing.storage_limit_bytes == request.storage_limit_bytes
        && existing.bandwidth_limit_bps == request.bandwidth_limit_bps
        && existing.retention_ms == request.retention_ms
        && existing.expires_at_ms == request.expires_at_ms
        && existing.device_generation == request.device_generation
        && existing.instance_generation == node.instance_generation
        && existing.tenant_id == node.tenant_id
}

fn permit_matches_request(
    existing: &HostingGrant,
    computed: &HostingGrant,
    request: &HostingPermitRequest,
) -> bool {
    existing.operation_id == request.operation_id
        && existing.kind == HostingGrantKind::RuntimePermit
        && existing.issuer == computed.issuer
        && existing.subject_node == computed.subject_node
        && existing.group_id == computed.group_id
        && existing.actions == computed.actions
        && existing.storage_limit_bytes == computed.storage_limit_bytes
        && existing.bandwidth_limit_bps == computed.bandwidth_limit_bps
        && existing.retention_ms == computed.retention_ms
        && existing.expires_at_ms == computed.expires_at_ms
        && existing.device_generation == computed.device_generation
        && existing.instance_generation == computed.instance_generation
        && existing.parent_grant_id == computed.parent_grant_id
        && existing.device_parent_grant_id == computed.device_parent_grant_id
        && existing.tenant_id == computed.tenant_id
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableHostingRepository;

macro_rules! unavailable_hosting {
    ($($method:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {
        $(
            fn $method(&self, $($arg: $ty),*) -> $ret {
                $(let _ = $arg;)*
                Err(HostingError::Storage("hosting storage is unavailable".into()))
            }
        )*
    };
}

impl HostingRepository for UnavailableHostingRepository {
    unavailable_hosting! {
        save_node(node: &HostNode) -> Result<(), HostingError>;
        load_node(node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError>;
        list_nodes(tenant: HostingTenantScope) -> Result<Vec<HostNode>, HostingError>;
        save_grant(grant: &HostingGrant) -> Result<(), HostingError>;
        load_grant(grant_id: [u8; 16]) -> Result<Option<HostingGrant>, HostingError>;
        list_grants(
            tenant: HostingTenantScope,
            node_id: Option<[u8; 16]>,
            group_id: Option<[u8; 16]>
        ) -> Result<Vec<HostingGrant>, HostingError>;
        save_assignment(assignment: &asend_kernel::HostingAssignment) -> Result<(), HostingError>;
        load_assignment(
            assignment_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostingAssignment>, HostingError>;
        list_assignments(
            tenant: HostingTenantScope,
            group_id: Option<[u8; 16]>,
            node_id: Option<[u8; 16]>
        ) -> Result<Vec<asend_kernel::HostingAssignment>, HostingError>;
        save_lease(lease: &asend_kernel::HostingLease) -> Result<(), HostingError>;
        load_lease(
            lease_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostingLease>, HostingError>;
        list_leases(
            tenant: HostingTenantScope,
            assignment_id: Option<[u8; 16]>
        ) -> Result<Vec<asend_kernel::HostingLease>, HostingError>;
        save_object(object: &asend_kernel::HostedObject) -> Result<(), HostingError>;
        load_object(
            object_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostedObject>, HostingError>;
        list_objects(
            tenant: HostingTenantScope,
            group_id: Option<[u8; 16]>,
            assignment_id: Option<[u8; 16]>
        ) -> Result<Vec<asend_kernel::HostedObject>, HostingError>;
        save_replica(replica: &asend_kernel::HostedReplica) -> Result<(), HostingError>;
        load_replica(
            replica_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostedReplica>, HostingError>;
        list_replicas(
            tenant: HostingTenantScope,
            object_id: Option<[u8; 16]>
        ) -> Result<Vec<asend_kernel::HostedReplica>, HostingError>;
        append_event(event: &asend_kernel::HostingEvent) -> Result<u64, HostingError>;
        list_events(
            tenant: HostingTenantScope,
            limit: usize
        ) -> Result<Vec<asend_kernel::HostingEvent>, HostingError>;
        save_contribution(
            contribution: &asend_kernel::HostingContribution
        ) -> Result<(), HostingError>;
        load_contribution(
            contribution_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostingContribution>, HostingError>;
        list_contributions(
            tenant: HostingTenantScope,
            object_id: Option<[u8; 16]>
        ) -> Result<Vec<asend_kernel::HostingContribution>, HostingError>;
        load_resource_ledger(
            ledger_id: [u8; 16]
        ) -> Result<Option<asend_kernel::HostingResourceLedger>, HostingError>;
        save_resource_ledger(
            ledger: &asend_kernel::HostingResourceLedger
        ) -> Result<(), HostingError>;
        save_remote_request(
            record: &asend_kernel::HostingRemoteRequestRecord
        ) -> Result<(), HostingError>;
        save_remote_request_with_event(
            record: &asend_kernel::HostingRemoteRequestRecord,
            event: &asend_kernel::HostingEvent
        ) -> Result<Option<u64>, HostingError>;
        load_remote_request(
            tenant_id: [u8; 16],
            operation_id: &str
        ) -> Result<Option<asend_kernel::HostingRemoteRequestRecord>, HostingError>;
    }
}

fn map_platform_control_approval_error(error: HostingPlatformControlApprovalError) -> AppError {
    match error {
        HostingPlatformControlApprovalError::TakeoverBlocked => AppError::conflict(
            error.as_reason_code(),
            "old writer isolation was not proven; platform control remains blocked",
        ),
        _ => AppError::forbidden(
            error.as_reason_code(),
            "independent platform control approval was rejected",
        ),
    }
}

pub(crate) fn map_hosting_error(error: HostingError) -> AppError {
    match error {
        HostingError::InvalidRequest(message) => {
            AppError::invalid("INVALID_HOSTING_REQUEST", message)
        }
        HostingError::Unauthorized => AppError::forbidden(
            "HOSTING_NOT_AUTHORIZED",
            "hosting operation is not authorized",
        ),
        HostingError::Revoked => {
            AppError::forbidden("HOSTING_GRANT_REVOKED", "hosting grant is revoked")
        }
        HostingError::Expired => {
            AppError::forbidden("HOSTING_GRANT_EXPIRED", "hosting grant is expired")
        }
        HostingError::NotFound => {
            AppError::not_found("HOSTING_GRANT_NOT_FOUND", "hosting record not found")
        }
        HostingError::Conflict(message) => AppError::conflict("HOSTING_CONFLICT", message),
        HostingError::OperationConflict => AppError::conflict(
            "OPERATION_CONFLICT",
            "operation_id is already used for a different request",
        ),
        HostingError::RevisionConflict { expected, actual } => AppError::conflict(
            "HOSTING_VERSION_CONFLICT",
            format!("hosting revision conflict: expected {expected}, actual {actual}"),
        ),
        HostingError::StaleGeneration { expected, actual } => AppError::conflict(
            "HOSTING_GENERATION_STALE",
            format!("hosting generation is stale: expected at least {expected}, actual {actual}"),
        ),
        HostingError::LeaseConflict => {
            AppError::conflict("HOSTING_LEASE_CONFLICT", "hosting lease conflict")
        }
        HostingError::TenantMismatch => {
            AppError::forbidden("HOSTING_TENANT_MISMATCH", "hosting tenant does not match")
        }
        HostingError::TakeoverBlocked => AppError::conflict(
            "HOSTING_TAKEOVER_BLOCKED",
            "hosting takeover blocked: old writer isolation not proven",
        ),
        HostingError::CapacityInsufficient => AppError::conflict(
            "HOSTING_CAPACITY_INSUFFICIENT",
            "hosting capacity is insufficient",
        ),
        HostingError::ReadOnly => {
            AppError::forbidden("HOSTING_STORAGE_READ_ONLY", "hosting storage is read-only")
        }
        HostingError::Busy => AppError::in_progress("HOSTING_BUSY", "hosting storage is busy"),
        HostingError::SchemaUnsupported { found, expected } => AppError::internal(
            "CORRUPT_HOSTING",
            format!("unsupported hosting schema version: found {found}, expected {expected}"),
        ),
        HostingError::ClockUntrusted => AppError::conflict(
            "CLOCK_UNTRUSTED",
            "hosting clock rollback detected while replaying request",
        ),
        HostingError::Storage(message) => AppError::internal("CORRUPT_HOSTING", message),
    }
}
