use std::path::PathBuf;

use asend_core::app::{
    HostingAssignmentCreateRequest, HostingAssignmentHealth, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingContributionEnableRequest, HostingContributionStopRequest,
    HostingContributionSummary, HostingContributionUploadRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGrantRevokeRequest, HostingGroupGrantRequest,
    HostingHealthCheck, HostingHealthProjection, HostingLeaseAcquireRequest,
    HostingLocalSaveRequest, HostingNodeRegisterRequest, HostingObjectSummary,
    HostingPermitRequest,
};
use asend_kernel::{
    HostNode, HostedObject, HostingAssignment, HostingContribution, HostingGrant, HostingLease,
};

use crate::prelude::*;
use crate::*;

fn optional_hex16(value: Option<[u8; 16]>) -> serde_json::Value {
    match value {
        Some(id) => serde_json::json!(hex(&id)),
        None => serde_json::Value::Null,
    }
}

fn node_json(node: &HostNode) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "node",
        "node_id": hex(&node.node_id),
        "endpoint_id": hex(&node.endpoint_id),
        "service_domain": hex(&node.service_subject.domain_id),
        "service_peer": hex(&node.service_subject.peer_id),
        "provider_kind": node.provider_kind.as_str(),
        "tenant_id": optional_hex16(node.tenant_id),
        "instance_generation": node.instance_generation,
        "capabilities": node.capabilities,
        "state": node.state.as_str(),
        "last_seen_ms": node.last_seen_ms,
        "revision": node.revision,
        "operation_id": node.operation_id,
        "created_ms": node.created_ms,
        "updated_ms": node.updated_ms,
    })
}

fn grant_json(grant: &HostingGrant) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "grant",
        "grant_id": hex(&grant.grant_id),
        "grant_kind": grant.kind.as_str(),
        "issuer_domain": hex(&grant.issuer.domain_id),
        "issuer_peer": hex(&grant.issuer.peer_id),
        "subject_node": hex(&grant.subject_node),
        "group_id": optional_hex16(grant.group_id),
        "actions": grant.actions,
        "storage_limit_bytes": grant.storage_limit_bytes,
        "bandwidth_limit_bps": grant.bandwidth_limit_bps,
        "retention_ms": grant.retention_ms,
        "expires_at_ms": grant.expires_at_ms,
        "revision": grant.revision,
        "device_generation": grant.device_generation,
        "instance_generation": grant.instance_generation,
        "parent_grant_id": optional_hex16(grant.parent_grant_id),
        "device_parent_grant_id": optional_hex16(grant.device_parent_grant_id),
        "tenant_id": optional_hex16(grant.tenant_id),
        "state": grant.state.as_str(),
        "operation_id": grant.operation_id,
        "created_ms": grant.created_ms,
        "updated_ms": grant.updated_ms,
    })
}

fn assignment_json(assignment: &HostingAssignment, status: &str) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "status": status,
        "kind": "assignment",
        "assignment_id": hex(&assignment.assignment_id),
        "group_id": hex(&assignment.group_id),
        "node_id": hex(&assignment.node_id),
        "provider_kind": assignment.provider_kind.as_str(),
        "tenant_id": optional_hex16(assignment.tenant_id),
        "actions": assignment.actions,
        "state": assignment.state.as_str(),
        "lease_id": optional_hex16(assignment.lease_id),
        "lease_until_ms": assignment.lease_until_ms,
        "writer_generation": assignment.writer_generation,
        "revision": assignment.revision,
        "quota_bytes": assignment.quota_bytes,
        "used_bytes": assignment.used_bytes,
        "retention_until_ms": assignment.retention_until_ms,
        "operation_id": assignment.operation_id,
        "created_ms": assignment.created_ms,
        "updated_ms": assignment.updated_ms,
    })
}

fn lease_json(lease: &HostingLease) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "lease_id": hex(&lease.lease_id),
        "assignment_id": hex(&lease.assignment_id),
        "owner_node_id": hex(&lease.owner_node_id),
        "writer_generation": lease.writer_generation,
        "state": lease.state.as_str(),
        "acquired_ms": lease.acquired_ms,
        "renewed_ms": lease.renewed_ms,
        "expires_ms": lease.expires_ms,
        "revision": lease.revision,
        "tenant_id": optional_hex16(lease.tenant_id),
        "blocked_reason": lease.blocked_reason,
        "operation_id": lease.operation_id,
        "created_ms": lease.created_ms,
        "updated_ms": lease.updated_ms,
    })
}

fn contribution_json(contribution: &HostingContribution) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "contribution",
        "contribution_id": hex(&contribution.contribution_id),
        "object_id": hex(&contribution.object_id),
        "assignment_id": hex(&contribution.assignment_id),
        "group_id": hex(&contribution.group_id),
        "node_id": hex(&contribution.node_id),
        "member_domain": hex(&contribution.member.domain_id),
        "member_peer": hex(&contribution.member.peer_id),
        "tenant_id": optional_hex16(contribution.tenant_id),
        "max_bandwidth_bps": contribution.max_bandwidth_bps,
        "expires_at_ms": contribution.expires_at_ms,
        "uploaded_bytes": contribution.uploaded_bytes,
        "state": contribution.state.as_str(),
        "revision": contribution.revision,
        "operation_id": contribution.operation_id,
        "created_ms": contribution.created_ms,
        "updated_ms": contribution.updated_ms,
    })
}

fn hosted_object_json(object: &HostedObject) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "object",
        "object_id": hex(&object.object_id),
        "manifest_id": hex(&object.manifest_id),
        "final_digest": hex(&object.final_digest),
        "size_bytes": object.size_bytes,
        "group_id": hex(&object.group_id),
        "source_publisher_domain": hex(&object.source_publisher.domain_id),
        "source_publisher_peer": hex(&object.source_publisher.peer_id),
        "assignment_id": hex(&object.assignment_id),
        "state": object.state.as_str(),
        "retention_until_ms": object.retention_until_ms,
        "replica_count": object.replica_count,
        "verified_at_ms": object.verified_at_ms,
        "revision": object.revision,
        "tenant_id": optional_hex16(object.tenant_id),
        "operation_id": object.operation_id,
        "created_ms": object.created_ms,
        "updated_ms": object.updated_ms,
    })
}

pub(crate) fn register_hosting_node(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_node_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let node = state
        .app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: parsed.operation_id,
            caller,
            endpoint_id: parsed.endpoint_id,
            service_subject: Subject::new(parsed.service_domain, parsed.service_peer),
            provider_kind: parsed.provider_kind,
            tenant_id: parsed.tenant_id,
            instance_generation: parsed.instance_generation,
            capabilities: parsed.capabilities,
        })
        .map_err(api_failure)?;
    Ok(node_json(&node))
}

pub(crate) fn create_hosting_device_grant(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_device_grant_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let grant = state
        .app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: parsed.operation_id,
            caller,
            node_id: parsed.node_id,
            actions: parsed.actions,
            storage_limit_bytes: parsed.storage_limit_bytes,
            bandwidth_limit_bps: parsed.bandwidth_limit_bps,
            retention_ms: parsed.retention_ms,
            expires_at_ms: parsed.expires_at_ms,
            device_generation: parsed.device_generation,
        })
        .map_err(api_failure)?;
    Ok(grant_json(&grant))
}

pub(crate) fn create_hosting_group_grant(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_group_grant_body(body)?;
    let group_id = parsed.group_id.ok_or_else(|| {
        (
            400,
            "INVALID_HOSTING_REQUEST",
            "group_id required".to_string(),
        )
    })?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let grant = state
        .app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: parsed.operation_id,
            caller,
            node_id: parsed.node_id,
            group_id,
            actions: parsed.actions,
            storage_limit_bytes: parsed.storage_limit_bytes,
            bandwidth_limit_bps: parsed.bandwidth_limit_bps,
            retention_ms: parsed.retention_ms,
            expires_at_ms: parsed.expires_at_ms,
            device_generation: parsed.device_generation,
        })
        .map_err(api_failure)?;
    Ok(grant_json(&grant))
}

pub(crate) fn issue_hosting_permit(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_permit_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let permit = state
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: parsed.operation_id,
            caller,
            node_id: parsed.node_id,
            group_id: parsed.group_id,
            device_grant_id: parsed.device_grant_id,
            group_grant_id: parsed.group_grant_id,
            expected_device_revision: parsed.expected_device_revision,
            expected_group_revision: parsed.expected_group_revision,
            expected_device_generation: parsed.expected_device_generation,
            expected_instance_generation: parsed.expected_instance_generation,
            expires_at_ms: parsed.expires_at_ms,
        })
        .map_err(api_failure)?;
    Ok(grant_json(&permit))
}

pub(crate) fn authorize_hosting_action(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_authorize_body(body)?;
    let permit = state
        .app
        .authorize_hosting_action(parsed.permit_id, &parsed.action)
        .map_err(api_failure)?;
    let mut value = grant_json(&permit);
    if let Some(object) = value.as_object_mut() {
        object.insert("status".to_string(), serde_json::json!("authorized"));
        object.insert("action".to_string(), serde_json::json!(parsed.action));
    }
    Ok(value)
}

pub(crate) fn create_hosting_assignment(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_assignment_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let assignment = state
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: parsed.operation_id,
            caller,
            permit_id: parsed.permit_id,
        })
        .map_err(api_failure)?;
    Ok(assignment_json(&assignment, "applied"))
}

pub(crate) fn acquire_hosting_lease(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_lease_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let outcome = state
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: parsed.operation_id,
            caller,
            assignment_id: parsed.assignment_id,
            lease_until_ms: parsed.lease_until_ms,
        })
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "lease",
        "assignment": assignment_json(&outcome.assignment, "applied"),
        "lease": lease_json(&outcome.lease),
    }))
}

pub(crate) fn import_hosting_object(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_object_import_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let object = state
        .app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: parsed.operation_id,
            caller,
            assignment_id: parsed.assignment_id,
            lease_id: parsed.lease_id,
            writer_generation: parsed.writer_generation,
            source_path: PathBuf::from(parsed.source_path),
            retention_ms: parsed.retention_ms,
        })
        .map_err(api_failure)?;
    Ok(hosted_object_json(&object))
}

pub(crate) fn save_hosting_object_local(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_object_save_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let outcome = state
        .app
        .save_hosting_object_local(&HostingLocalSaveRequest {
            operation_id: parsed.operation_id,
            caller,
            object_id: parsed.object_id,
            file_name: parsed.file_name,
            conversation_id: parsed.conversation_id,
        })
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "status": "applied",
        "kind": "local_save",
        "operation_id": outcome.operation_id,
        "object_id": hex(&outcome.object_id),
        "transfer_id": hex(&outcome.transfer_id),
        "manifest_id": hex(&outcome.manifest_id),
        "hosted_final_digest": hex(&outcome.hosted_final_digest),
        "final_digest": hex(&outcome.final_digest),
        "delivered_bytes": outcome.delivered_bytes,
        "state": outcome.state,
        "member_saved": outcome.member_saved,
        "saved_evidence": outcome.saved_evidence,
        "saved_barrier": outcome.saved_barrier,
    }))
}

pub(crate) fn enable_hosting_contribution(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_contribution_enable_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let contribution = state
        .app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: parsed.operation_id,
            caller,
            object_id: parsed.object_id,
            device_owner_consent: parsed.device_owner_consent,
            max_bandwidth_bps: parsed.max_bandwidth_bps,
            expires_at_ms: parsed.expires_at_ms,
        })
        .map_err(api_failure)?;
    Ok(contribution_json(&contribution))
}

pub(crate) fn record_hosting_contribution_upload(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_contribution_upload_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let contribution = state
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: parsed.operation_id,
            caller,
            contribution_id: parsed.contribution_id,
            bytes: parsed.bytes,
        })
        .map_err(api_failure)?;
    Ok(contribution_json(&contribution))
}

pub(crate) fn stop_hosting_contribution(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_contribution_stop_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let contribution = state
        .app
        .stop_hosting_contribution(&HostingContributionStopRequest {
            operation_id: parsed.operation_id,
            caller,
            contribution_id: parsed.contribution_id,
            expected_revision: parsed.expected_revision,
        })
        .map_err(api_failure)?;
    let mut value = contribution_json(&contribution);
    if let Some(object) = value.as_object_mut() {
        object.insert("status".to_string(), serde_json::json!("stopped"));
    }
    Ok(value)
}

pub(crate) fn revoke_hosting_grant(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_grant_revoke_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let grant = state
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: parsed.operation_id,
            caller,
            grant_id: parsed.grant_id,
            expected_revision: parsed.expected_revision,
        })
        .map_err(api_failure)?;
    let mut value = grant_json(&grant);
    if let Some(object) = value.as_object_mut() {
        object.insert("status".to_string(), serde_json::json!("revoked"));
    }
    Ok(value)
}

pub(crate) fn revoke_hosting_assignment(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_assignment_revoke_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let assignment = state
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: parsed.operation_id,
            caller,
            assignment_id: parsed.assignment_id,
            expected_revision: parsed.expected_revision,
        })
        .map_err(api_failure)?;
    Ok(assignment_json(&assignment, "revoked"))
}

pub(crate) fn cleanup_hosting_assignment(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let parsed = parse_hosting_cleanup_body(body)?;
    let subject = Subject::new(parsed.local_domain, parsed.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, subject)
        .map_err(api_failure)?;
    let outcome = state
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: parsed.operation_id,
            caller,
            assignment_id: parsed.assignment_id,
        })
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "status": "partial",
        "kind": "cleanup",
        "assignment_id": hex(&outcome.assignment.assignment_id),
        "assignment_state": outcome.assignment.state.as_str(),
        "objects_stopped": outcome.objects_stopped,
        "replicas_marked_removed": outcome.replicas_marked_removed,
        "controlled_replicas_erased": outcome.controlled_replicas_erased,
        "user_local_copies_removed": outcome.user_local_copies_removed,
        "complete": outcome.complete,
        "remaining_obligations": outcome.remaining_obligations,
    }))
}

fn hosting_check_json(check: &HostingHealthCheck) -> serde_json::Value {
    let mut value = serde_json::json!({
        "state": check.state.as_str(),
        "reason_code": check.reason_code,
    });
    if let Some(free_bytes) = check.free_bytes {
        value["free_bytes"] = serde_json::json!(free_bytes);
    }
    value
}

fn hosting_checks_json(
    checks: &std::collections::BTreeMap<String, HostingHealthCheck>,
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (key, check) in checks {
        map.insert(key.clone(), hosting_check_json(check));
    }
    serde_json::Value::Object(map)
}

fn hosting_assignment_health_json(item: &HostingAssignmentHealth) -> serde_json::Value {
    serde_json::json!({
        "assignment_id": hex(&item.assignment_id),
        "group_id": hex(&item.group_id),
        "node_id": hex(&item.node_id),
        "assignment_state": item.assignment_state.as_str(),
        "lease_id": optional_hex16(item.lease_id),
        "writer_generation": item.writer_generation,
        "revision": item.revision,
        "quota_bytes": item.quota_bytes,
        "used_bytes": item.used_bytes,
        "available": item.available,
        "health": item.health.as_str(),
        "reason_codes": item.reason_codes,
        "checks": hosting_checks_json(&item.checks),
    })
}

fn hosting_health_projection_json(projection: &HostingHealthProjection) -> serde_json::Value {
    let items: Vec<serde_json::Value> = projection
        .items
        .iter()
        .map(hosting_assignment_health_json)
        .collect();
    let grants: Vec<serde_json::Value> = projection
        .grants
        .iter()
        .map(|grant| {
            serde_json::json!({
                "grant_id": hex(&grant.grant_id),
                "kind": grant.kind.as_str(),
                "node_id": hex(&grant.subject_node),
                "group_id": optional_hex16(grant.group_id),
                "actions": grant.actions,
                "state": grant.state.as_str(),
                "revision": grant.revision,
                "expires_at_ms": grant.expires_at_ms,
            })
        })
        .collect();
    serde_json::json!({
        "api_version": 1,
        "available": projection.available,
        "state": projection.state.as_str(),
        "reason_code": projection.reason_code,
        "missing": projection.missing,
        "promised_auto_takeover": false,
        "checked_at_ms": projection.checked_at_ms,
        "checks": hosting_checks_json(&projection.checks),
        "grants": grants,
        "items": items,
    })
}

fn hosting_object_summary_json(object: &HostingObjectSummary) -> serde_json::Value {
    serde_json::json!({
        "object_id": hex(&object.object_id),
        "manifest_id": hex(&object.manifest_id),
        "final_digest": hex(&object.final_digest),
        "size_bytes": object.size_bytes,
        "group_id": hex(&object.group_id),
        "assignment_id": hex(&object.assignment_id),
        "state": object.state.as_str(),
        "retention_until_ms": object.retention_until_ms,
        "replica_count": object.replica_count,
        "verified_at_ms": object.verified_at_ms,
        "revision": object.revision,
    })
}

fn hosting_contribution_summary_json(
    contribution: &HostingContributionSummary,
) -> serde_json::Value {
    serde_json::json!({
        "contribution_id": hex(&contribution.contribution_id),
        "object_id": hex(&contribution.object_id),
        "assignment_id": hex(&contribution.assignment_id),
        "group_id": hex(&contribution.group_id),
        "node_id": hex(&contribution.node_id),
        "member_domain": hex(&contribution.member.domain_id),
        "member_peer": hex(&contribution.member.peer_id),
        "max_bandwidth_bps": contribution.max_bandwidth_bps,
        "expires_at_ms": contribution.expires_at_ms,
        "uploaded_bytes": contribution.uploaded_bytes,
        "state": contribution.state.as_str(),
        "revision": contribution.revision,
        "created_ms": contribution.created_ms,
        "updated_ms": contribution.updated_ms,
    })
}

pub(crate) fn hosting_health_json(state: &ServerState) -> Result<serde_json::Value, ApiFailure> {
    let workspace = state.app.hosting_workspace().map_err(api_failure)?;
    let mut value = hosting_health_projection_json(&workspace.health);
    value["objects"] = serde_json::Value::Array(
        workspace
            .objects
            .iter()
            .map(hosting_object_summary_json)
            .collect(),
    );
    value["contributions"] = serde_json::Value::Array(
        workspace
            .contributions
            .iter()
            .map(hosting_contribution_summary_json)
            .collect(),
    );
    Ok(value)
}
