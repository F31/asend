#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::{
    blake3_32, HostNode, HostedObject, HostedReplica, HostingAssignment, HostingAssignmentState,
    HostingContribution, HostingContributionState, HostingError, HostingEvent, HostingEventKind,
    HostingFactory, HostingGrant, HostingGrantKind, HostingGrantState, HostingLease,
    HostingLeaseState, HostingNodeState, HostingObjectState, HostingProviderKind,
    HostingRemoteRequestRecord, HostingRemoteResultClass, HostingReplicaState, HostingRepository,
    HostingResourceLedger, HostingResourceScope, HostingTargetKind, HostingTenantScope, Subject,
};
use asend_store_sqlite::{HostingManager, SqliteHostingFactory};
use rusqlite::Connection;
use serde::Serialize;

const MAX_EVENT_PAGE: usize = 200;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-hosting-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn subject(tag: u8) -> Subject {
    Subject::new([tag; 16], [tag + 1; 16])
}

fn request_hash<T: Serialize>(value: &T) -> String {
    let bytes = serde_json::to_vec(value).unwrap();
    blake3_32(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn node(
    node_id: [u8; 16],
    provider_kind: HostingProviderKind,
    tenant_id: Option<[u8; 16]>,
    instance_generation: u64,
    revision: u64,
    operation_id: &str,
) -> HostNode {
    HostNode {
        node_id,
        endpoint_id: [node_id[0].wrapping_add(1); 32],
        service_subject: Subject::new(
            [node_id[0].wrapping_add(2); 16],
            [node_id[0].wrapping_add(3); 16],
        ),
        provider_kind,
        tenant_id,
        instance_generation,
        capabilities: vec!["storage".into(), "retrieve".into()],
        state: if revision == 1 {
            HostingNodeState::Registered
        } else {
            HostingNodeState::Available
        },
        last_seen_ms: 1_000 * revision,
        revision,
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn grant(
    grant_id: [u8; 16],
    kind: HostingGrantKind,
    node_id: [u8; 16],
    group_id: Option<[u8; 16]>,
    parent_grant_id: Option<[u8; 16]>,
    tenant_id: Option<[u8; 16]>,
    revision: u64,
    operation_id: &str,
) -> HostingGrant {
    HostingGrant {
        grant_id,
        kind,
        issuer: subject(0x22),
        subject_node: node_id,
        group_id,
        actions: vec!["storage".into(), "retrieve".into()],
        storage_limit_bytes: 1024,
        bandwidth_limit_bps: 2048,
        retention_ms: 60_000,
        expires_at_ms: 10_000,
        revision,
        device_generation: 2,
        instance_generation: 3,
        parent_grant_id,
        device_parent_grant_id: if kind == HostingGrantKind::RuntimePermit {
            Some([0xc0; 16])
        } else {
            None
        },
        tenant_id,
        state: if revision == 1 {
            HostingGrantState::Granted
        } else {
            HostingGrantState::Revoked
        },
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn assignment(
    assignment_id: [u8; 16],
    group_id: [u8; 16],
    node_id: [u8; 16],
    provider_kind: HostingProviderKind,
    tenant_id: Option<[u8; 16]>,
    lease_id: Option<[u8; 16]>,
    revision: u64,
    operation_id: &str,
) -> HostingAssignment {
    HostingAssignment {
        assignment_id,
        group_id,
        node_id,
        provider_kind,
        tenant_id,
        actions: vec!["storage".into()],
        state: if revision == 1 {
            HostingAssignmentState::Preparing
        } else {
            HostingAssignmentState::Active
        },
        lease_id,
        lease_until_ms: if lease_id.is_some() { 20_000 } else { 0 },
        writer_generation: 1,
        revision,
        quota_bytes: 4_096,
        used_bytes: 1_024 * revision.saturating_sub(1),
        retention_until_ms: 30_000,
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn lease(
    lease_id: [u8; 16],
    assignment_id: [u8; 16],
    owner_node_id: [u8; 16],
    tenant_id: Option<[u8; 16]>,
    revision: u64,
    operation_id: &str,
) -> HostingLease {
    HostingLease {
        lease_id,
        assignment_id,
        owner_node_id,
        writer_generation: 1,
        state: if revision == 1 {
            HostingLeaseState::Held
        } else {
            HostingLeaseState::Frozen
        },
        acquired_ms: 1_000,
        renewed_ms: 1_000,
        expires_ms: 20_000,
        revision,
        tenant_id,
        blocked_reason: None,
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn object(
    object_id: [u8; 16],
    group_id: [u8; 16],
    assignment_id: [u8; 16],
    tenant_id: Option<[u8; 16]>,
    revision: u64,
    operation_id: &str,
) -> HostedObject {
    HostedObject {
        object_id,
        manifest_id: [object_id[0].wrapping_add(1); 32],
        final_digest: [object_id[0].wrapping_add(2); 32],
        size_bytes: 1_024,
        group_id,
        source_publisher: subject(0x54),
        assignment_id,
        state: match revision {
            1 => HostingObjectState::Preparing,
            2 => HostingObjectState::Hosted,
            _ => HostingObjectState::Published,
        },
        retention_until_ms: 30_000,
        replica_count: revision.saturating_sub(1) as u32,
        verified_at_ms: if revision >= 2 { Some(2_000) } else { None },
        revision,
        tenant_id,
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn replica(
    replica_id: [u8; 16],
    object_id: [u8; 16],
    node_id: [u8; 16],
    tenant_id: Option<[u8; 16]>,
    revision: u64,
    operation_id: &str,
) -> HostedReplica {
    HostedReplica {
        replica_id,
        object_id,
        node_id,
        storage_ref: "tenant/object/replica".into(),
        bytes_verified: 1_024,
        state: if revision == 1 {
            HostingReplicaState::Preparing
        } else {
            HostingReplicaState::Verified
        },
        verified_at_ms: if revision >= 2 { Some(2_000) } else { None },
        revision,
        tenant_id,
        operation_id: operation_id.into(),
        created_ms: 1_000,
        updated_ms: 1_000 * revision,
    }
}

fn event(
    kind: HostingEventKind,
    target_kind: HostingTargetKind,
    target_id: [u8; 16],
    tenant_id: Option<[u8; 16]>,
    revision: u64,
) -> HostingEvent {
    HostingEvent {
        event_id: 0,
        kind,
        actor: subject(0x71),
        service_subject: Some(subject(0x13)),
        target_kind,
        target_id,
        result_code: "APPLIED".into(),
        revision,
        tenant_id,
        at_ms: 1_000 + revision,
    }
}

fn op_record(
    operations: &mut HashMap<String, (String, [u8; 16], String)>,
    operation_id: &str,
    kind: &str,
    id: [u8; 16],
    hash: &str,
) -> Result<(), HostingError> {
    if let Some((existing_kind, existing_id, existing_hash)) = operations.get(operation_id) {
        if existing_kind == kind && *existing_id == id && existing_hash == hash {
            return Ok(());
        }
        return Err(HostingError::OperationConflict);
    }
    operations.insert(
        operation_id.to_string(),
        (kind.to_string(), id, hash.to_string()),
    );
    Ok(())
}

fn tenant_matches(scope: HostingTenantScope, tenant_id: Option<[u8; 16]>) -> bool {
    match scope {
        HostingTenantScope::Any => true,
        HostingTenantScope::SelfHosted => tenant_id.is_none(),
        HostingTenantScope::Tenant(id) => tenant_id == Some(id),
    }
}

struct MemState {
    nodes: HashMap<[u8; 16], HostNode>,
    grants: HashMap<[u8; 16], HostingGrant>,
    assignments: HashMap<[u8; 16], HostingAssignment>,
    leases: HashMap<[u8; 16], HostingLease>,
    objects: HashMap<[u8; 16], HostedObject>,
    replicas: HashMap<[u8; 16], HostedReplica>,
    ledgers: HashMap<[u8; 16], HostingResourceLedger>,
    contributions: HashMap<[u8; 16], HostingContribution>,
    remote_requests: HashMap<([u8; 16], String), HostingRemoteRequestRecord>,
    events: Vec<HostingEvent>,
    operations: HashMap<String, (String, [u8; 16], String)>,
    next_event_id: u64,
}

impl Default for MemState {
    fn default() -> Self {
        Self {
            nodes: HashMap::new(),
            grants: HashMap::new(),
            assignments: HashMap::new(),
            leases: HashMap::new(),
            objects: HashMap::new(),
            replicas: HashMap::new(),
            ledgers: HashMap::new(),
            contributions: HashMap::new(),
            remote_requests: HashMap::new(),
            events: Vec::new(),
            operations: HashMap::new(),
            next_event_id: 1,
        }
    }
}

struct MemHostingRepository {
    state: Mutex<MemState>,
}

impl MemHostingRepository {
    fn new() -> Self {
        Self {
            state: Mutex::new(MemState::default()),
        }
    }
}

impl HostingRepository for MemHostingRepository {
    fn save_node(&self, value: &HostNode) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "node" && *id == value.node_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        if let Some(existing) = state.nodes.get(&value.node_id).cloned() {
            if existing.endpoint_id != value.endpoint_id
                || existing.service_subject != value.service_subject
                || existing.provider_kind != value.provider_kind
                || existing.tenant_id != value.tenant_id
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable node field changed"));
            }
            if value.instance_generation < existing.instance_generation {
                return Err(HostingError::StaleGeneration {
                    expected: existing.instance_generation,
                    actual: value.instance_generation,
                });
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "node",
                value.node_id,
                &hash,
            )?;
            state.nodes.insert(value.node_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "node",
                value.node_id,
                &hash,
            )?;
            state.nodes.insert(value.node_id, value.clone());
        }
        Ok(())
    }

    fn load_node(&self, node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError> {
        Ok(self.state.lock().unwrap().nodes.get(&node_id).cloned())
    }

    fn list_nodes(&self, tenant: HostingTenantScope) -> Result<Vec<HostNode>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .nodes
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.node_id);
        Ok(items)
    }

    fn save_grant(&self, value: &HostingGrant) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "grant" && *id == value.grant_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let node = state
            .nodes
            .get(&value.subject_node)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if node.tenant_id != value.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if let Some(existing) = state.grants.get(&value.grant_id).cloned() {
            if existing.kind != value.kind
                || existing.issuer != value.issuer
                || existing.subject_node != value.subject_node
                || existing.group_id != value.group_id
                || existing.parent_grant_id != value.parent_grant_id
                || existing.device_parent_grant_id != value.device_parent_grant_id
                || existing.tenant_id != value.tenant_id
                || existing.actions != value.actions
                || existing.storage_limit_bytes != value.storage_limit_bytes
                || existing.bandwidth_limit_bps != value.bandwidth_limit_bps
                || existing.retention_ms != value.retention_ms
                || existing.expires_at_ms != value.expires_at_ms
                || existing.device_generation != value.device_generation
                || existing.instance_generation != value.instance_generation
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable grant field changed"));
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "grant",
                value.grant_id,
                &hash,
            )?;
            state.grants.insert(value.grant_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "grant",
                value.grant_id,
                &hash,
            )?;
            state.grants.insert(value.grant_id, value.clone());
        }
        Ok(())
    }

    fn load_grant(&self, grant_id: [u8; 16]) -> Result<Option<HostingGrant>, HostingError> {
        Ok(self.state.lock().unwrap().grants.get(&grant_id).cloned())
    }

    fn list_grants(
        &self,
        tenant: HostingTenantScope,
        node_id: Option<[u8; 16]>,
        group_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingGrant>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .grants
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| node_id.is_none_or(|id| item.subject_node == id))
            .filter(|item| group_id.is_none_or(|id| item.group_id == Some(id)))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.grant_id);
        Ok(items)
    }

    fn save_assignment(&self, value: &HostingAssignment) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "assignment" && *id == value.assignment_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let node = state
            .nodes
            .get(&value.node_id)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if node.tenant_id != value.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if let Some(existing) = state.assignments.get(&value.assignment_id).cloned() {
            if existing.group_id != value.group_id
                || existing.node_id != value.node_id
                || existing.provider_kind != value.provider_kind
                || existing.tenant_id != value.tenant_id
                || existing.actions != value.actions
                || existing.quota_bytes != value.quota_bytes
                || existing.retention_until_ms != value.retention_until_ms
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable assignment field changed"));
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "assignment",
                value.assignment_id,
                &hash,
            )?;
            state.assignments.insert(value.assignment_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "assignment",
                value.assignment_id,
                &hash,
            )?;
            state.assignments.insert(value.assignment_id, value.clone());
        }
        Ok(())
    }

    fn load_assignment(
        &self,
        assignment_id: [u8; 16],
    ) -> Result<Option<HostingAssignment>, HostingError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .assignments
            .get(&assignment_id)
            .cloned())
    }

    fn list_assignments(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        node_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingAssignment>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .assignments
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| group_id.is_none_or(|id| item.group_id == id))
            .filter(|item| node_id.is_none_or(|id| item.node_id == id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.assignment_id);
        Ok(items)
    }

    fn save_lease(&self, value: &HostingLease) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "lease" && *id == value.lease_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let assignment = state
            .assignments
            .get(&value.assignment_id)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if assignment.tenant_id != value.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if let Some(existing) = state.leases.get(&value.lease_id).cloned() {
            if existing.assignment_id != value.assignment_id
                || existing.owner_node_id != value.owner_node_id
                || existing.writer_generation != value.writer_generation
                || existing.tenant_id != value.tenant_id
                || existing.acquired_ms != value.acquired_ms
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable lease field changed"));
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "lease",
                value.lease_id,
                &hash,
            )?;
            state.leases.insert(value.lease_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "lease",
                value.lease_id,
                &hash,
            )?;
            state.leases.insert(value.lease_id, value.clone());
        }
        Ok(())
    }

    fn load_lease(&self, lease_id: [u8; 16]) -> Result<Option<HostingLease>, HostingError> {
        Ok(self.state.lock().unwrap().leases.get(&lease_id).cloned())
    }

    fn list_leases(
        &self,
        tenant: HostingTenantScope,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingLease>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .leases
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| assignment_id.is_none_or(|id| item.assignment_id == id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.lease_id);
        Ok(items)
    }

    fn save_object(&self, value: &HostedObject) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "object" && *id == value.object_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let assignment = state
            .assignments
            .get(&value.assignment_id)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if assignment.tenant_id != value.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if assignment.group_id != value.group_id {
            return Err(HostingError::Conflict(
                "object group does not match assignment",
            ));
        }
        if let Some(existing) = state.objects.get(&value.object_id).cloned() {
            if existing.manifest_id != value.manifest_id
                || existing.final_digest != value.final_digest
                || existing.size_bytes != value.size_bytes
                || existing.group_id != value.group_id
                || existing.source_publisher != value.source_publisher
                || existing.assignment_id != value.assignment_id
                || existing.retention_until_ms != value.retention_until_ms
                || existing.tenant_id != value.tenant_id
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable object field changed"));
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "object",
                value.object_id,
                &hash,
            )?;
            state.objects.insert(value.object_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "object",
                value.object_id,
                &hash,
            )?;
            state.objects.insert(value.object_id, value.clone());
        }
        Ok(())
    }

    fn load_object(&self, object_id: [u8; 16]) -> Result<Option<HostedObject>, HostingError> {
        Ok(self.state.lock().unwrap().objects.get(&object_id).cloned())
    }

    fn list_objects(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedObject>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .objects
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| group_id.is_none_or(|id| item.group_id == id))
            .filter(|item| assignment_id.is_none_or(|id| item.assignment_id == id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.object_id);
        Ok(items)
    }

    fn save_replica(&self, value: &HostedReplica) -> Result<(), HostingError> {
        value.validate()?;
        let hash = request_hash(value);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&value.operation_id) {
            return if kind == "replica" && *id == value.replica_id && stored_hash == &hash {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let object = state
            .objects
            .get(&value.object_id)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if object.tenant_id != value.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if let Some(existing) = state.replicas.get(&value.replica_id).cloned() {
            if existing.object_id != value.object_id
                || existing.node_id != value.node_id
                || existing.storage_ref != value.storage_ref
                || existing.tenant_id != value.tenant_id
                || existing.created_ms != value.created_ms
            {
                return Err(HostingError::Conflict("immutable replica field changed"));
            }
            if value.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "replica",
                value.replica_id,
                &hash,
            )?;
            state.replicas.insert(value.replica_id, value.clone());
        } else {
            if value.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: value.revision,
                });
            }
            op_record(
                &mut state.operations,
                &value.operation_id,
                "replica",
                value.replica_id,
                &hash,
            )?;
            state.replicas.insert(value.replica_id, value.clone());
        }
        Ok(())
    }

    fn load_replica(&self, replica_id: [u8; 16]) -> Result<Option<HostedReplica>, HostingError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .replicas
            .get(&replica_id)
            .cloned())
    }

    fn list_replicas(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedReplica>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .replicas
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| object_id.is_none_or(|id| item.object_id == id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.replica_id);
        Ok(items)
    }

    fn append_event(&self, value: &HostingEvent) -> Result<u64, HostingError> {
        value.validate_draft()?;
        let mut state = self.state.lock().unwrap();
        let id = state.next_event_id;
        state.next_event_id += 1;
        let mut stored = value.clone();
        stored.event_id = id;
        state.events.push(stored);
        Ok(id)
    }

    fn list_events(
        &self,
        tenant: HostingTenantScope,
        limit: usize,
    ) -> Result<Vec<HostingEvent>, HostingError> {
        tenant.validate()?;
        if limit == 0 || limit > MAX_EVENT_PAGE {
            return Err(HostingError::InvalidRequest(
                "event limit must be in 1..=200",
            ));
        }
        let state = self.state.lock().unwrap();
        let mut items: Vec<_> = state
            .events
            .iter()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .take(limit)
            .cloned()
            .collect();
        items.sort_by_key(|item| item.event_id);
        Ok(items)
    }

    fn save_contribution(&self, contribution: &HostingContribution) -> Result<(), HostingError> {
        contribution.validate()?;
        let hash = request_hash(contribution);
        let mut state = self.state.lock().unwrap();
        if let Some((kind, id, stored_hash)) = state.operations.get(&contribution.operation_id) {
            return if kind == "contribution"
                && *id == contribution.contribution_id
                && stored_hash == &hash
            {
                Ok(())
            } else {
                Err(HostingError::OperationConflict)
            };
        }
        let object = state
            .objects
            .get(&contribution.object_id)
            .cloned()
            .ok_or(HostingError::NotFound)?;
        if object.tenant_id != contribution.tenant_id {
            return Err(HostingError::TenantMismatch);
        }
        if object.assignment_id != contribution.assignment_id
            || object.group_id != contribution.group_id
        {
            return Err(HostingError::Conflict(
                "contribution does not match hosted object scope",
            ));
        }
        if let Some(existing) = state
            .contributions
            .get(&contribution.contribution_id)
            .cloned()
        {
            if existing.object_id != contribution.object_id
                || existing.assignment_id != contribution.assignment_id
                || existing.group_id != contribution.group_id
                || existing.node_id != contribution.node_id
                || existing.member != contribution.member
                || existing.tenant_id != contribution.tenant_id
                || existing.max_bandwidth_bps != contribution.max_bandwidth_bps
                || existing.expires_at_ms != contribution.expires_at_ms
                || existing.created_ms != contribution.created_ms
            {
                return Err(HostingError::Conflict(
                    "immutable contribution field changed",
                ));
            }
            if contribution.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: contribution.revision,
                });
            }
            op_record(
                &mut state.operations,
                &contribution.operation_id,
                "contribution",
                contribution.contribution_id,
                &hash,
            )?;
            state
                .contributions
                .insert(contribution.contribution_id, contribution.clone());
        } else {
            if contribution.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: contribution.revision,
                });
            }
            op_record(
                &mut state.operations,
                &contribution.operation_id,
                "contribution",
                contribution.contribution_id,
                &hash,
            )?;
            state
                .contributions
                .insert(contribution.contribution_id, contribution.clone());
        }
        Ok(())
    }

    fn load_contribution(
        &self,
        contribution_id: [u8; 16],
    ) -> Result<Option<HostingContribution>, HostingError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .contributions
            .get(&contribution_id)
            .cloned())
    }

    fn list_contributions(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingContribution>, HostingError> {
        tenant.validate()?;
        let mut items: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .contributions
            .values()
            .filter(|item| tenant_matches(tenant, item.tenant_id))
            .filter(|item| object_id.is_none_or(|id| item.object_id == id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.contribution_id);
        Ok(items)
    }

    fn load_resource_ledger(
        &self,
        ledger_id: [u8; 16],
    ) -> Result<Option<HostingResourceLedger>, HostingError> {
        Ok(self.state.lock().unwrap().ledgers.get(&ledger_id).cloned())
    }

    fn save_resource_ledger(&self, ledger: &HostingResourceLedger) -> Result<(), HostingError> {
        ledger.validate()?;
        let mut state = self.state.lock().unwrap();
        if let Some(existing) = state.ledgers.get(&ledger.ledger_id).cloned() {
            if existing.scope != ledger.scope
                || existing.scope_id != ledger.scope_id
                || existing.tenant_id != ledger.tenant_id
                || existing.created_ms != ledger.created_ms
            {
                return Err(HostingError::Conflict(
                    "immutable resource ledger field changed",
                ));
            }
            if ledger.revision != existing.revision + 1 {
                return Err(HostingError::RevisionConflict {
                    expected: existing.revision + 1,
                    actual: ledger.revision,
                });
            }
        } else {
            if ledger.revision != 1 {
                return Err(HostingError::RevisionConflict {
                    expected: 1,
                    actual: ledger.revision,
                });
            }
            if state.ledgers.values().any(|existing| {
                existing.scope == ledger.scope && existing.scope_id == ledger.scope_id
            }) {
                return Err(HostingError::Conflict("duplicate resource ledger scope"));
            }
        }
        state.ledgers.insert(ledger.ledger_id, ledger.clone());
        Ok(())
    }

    fn save_remote_request(&self, record: &HostingRemoteRequestRecord) -> Result<(), HostingError> {
        record.validate()?;
        let mut state = self.state.lock().unwrap();
        let key = (record.tenant_id, record.operation_id.clone());
        if let Some(existing) = state.remote_requests.get(&key) {
            return existing.verify_replay(record);
        }
        if state.remote_requests.values().any(|existing| {
            existing.tenant_id == record.tenant_id && existing.replay_nonce == record.replay_nonce
        }) {
            return Err(HostingError::OperationConflict);
        }
        state.remote_requests.insert(key, record.clone());
        Ok(())
    }

    fn save_remote_request_with_event(
        &self,
        record: &HostingRemoteRequestRecord,
        event: &HostingEvent,
    ) -> Result<Option<u64>, HostingError> {
        record.validate()?;
        event.validate_draft()?;
        let mut state = self.state.lock().unwrap();
        let key = (record.tenant_id, record.operation_id.clone());
        if let Some(existing) = state.remote_requests.get(&key) {
            existing.verify_replay(record)?;
            return Ok(None);
        }
        if state.remote_requests.values().any(|existing| {
            existing.tenant_id == record.tenant_id && existing.replay_nonce == record.replay_nonce
        }) {
            return Err(HostingError::OperationConflict);
        }
        let id = state.next_event_id;
        state.next_event_id += 1;
        let mut stored_event = event.clone();
        stored_event.event_id = id;
        state.events.push(stored_event);
        state.remote_requests.insert(key, record.clone());
        Ok(Some(id))
    }

    fn load_remote_request(
        &self,
        tenant_id: [u8; 16],
        operation_id: &str,
    ) -> Result<Option<HostingRemoteRequestRecord>, HostingError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .remote_requests
            .get(&(tenant_id, operation_id.to_string()))
            .cloned())
    }
}

fn exercise_remote_request_with_event_atomic(repo: &dyn HostingRepository) {
    let tenant = [0x33; 16];
    let record = HostingRemoteRequestRecord {
        tenant_id: tenant,
        operation_id: "atomic-op-1".into(),
        request_id: [0x11; 16],
        request_digest: [0x22; 32],
        replay_nonce: [0x55; 16],
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(1),
        state: Some("PUBLISHED".into()),
        created_ms: 1_000,
        expires_at_ms: 61_000,
    };
    let member_event = event(
        HostingEventKind::MemberAccess,
        HostingTargetKind::Object,
        [0x91; 16],
        Some(tenant),
        1,
    );
    let stored_event_id = repo
        .save_remote_request_with_event(&record, &member_event)
        .unwrap()
        .expect("new record returns persisted audit event id");
    assert!(stored_event_id > 0);
    assert_eq!(
        repo.load_remote_request(tenant, "atomic-op-1").unwrap(),
        Some(record.clone())
    );
    let events = repo
        .list_events(HostingTenantScope::Tenant(tenant), 10)
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, HostingEventKind::MemberAccess);
    assert_eq!(events[0].target_id, [0x91; 16]);

    // Same record replayed with the same event does not duplicate the event
    // and reports that no new event was persisted.
    assert_eq!(
        repo.save_remote_request_with_event(&record, &member_event)
            .unwrap(),
        None
    );
    assert_eq!(
        repo.list_events(HostingTenantScope::Tenant(tenant), 10)
            .unwrap()
            .len(),
        1
    );

    // A conflicting record must not persist its accompanying event.
    let mut conflicting = record.clone();
    conflicting.request_digest = [0x99; 32];
    let conflict_event = event(
        HostingEventKind::MemberAccess,
        HostingTargetKind::Object,
        [0x92; 16],
        Some(tenant),
        1,
    );
    assert_eq!(
        repo.save_remote_request_with_event(&conflicting, &conflict_event),
        Err(HostingError::OperationConflict)
    );
    assert_eq!(
        repo.list_events(HostingTenantScope::Tenant(tenant), 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        repo.load_remote_request(tenant, "atomic-op-1").unwrap(),
        Some(record.clone())
    );

    // Reused nonce with a new operation must not persist its event.
    let mut reused_nonce = record.clone();
    reused_nonce.operation_id = "atomic-op-2".into();
    let reused_event = event(
        HostingEventKind::MemberAccess,
        HostingTargetKind::Object,
        [0x93; 16],
        Some(tenant),
        1,
    );
    assert_eq!(
        repo.save_remote_request_with_event(&reused_nonce, &reused_event),
        Err(HostingError::OperationConflict)
    );
    assert_eq!(
        repo.list_events(HostingTenantScope::Tenant(tenant), 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        repo.load_remote_request(tenant, "atomic-op-2").unwrap(),
        None
    );

    // Invalid event or invalid record rejects before writing either row.
    let mut invalid_event = event(
        HostingEventKind::MemberAccess,
        HostingTargetKind::Object,
        [0x94; 16],
        Some(tenant),
        1,
    );
    invalid_event.event_id = 7;
    let mut third_record = record.clone();
    third_record.operation_id = "atomic-op-3".into();
    third_record.replay_nonce = [0x66; 16];
    assert!(matches!(
        repo.save_remote_request_with_event(&third_record, &invalid_event),
        Err(HostingError::InvalidRequest(_))
    ));
    let mut invalid_record = record.clone();
    invalid_record.operation_id = "atomic-op-4".into();
    invalid_record.replay_nonce = [0x77; 16];
    invalid_record.expires_at_ms = invalid_record.created_ms;
    let valid_event = event(
        HostingEventKind::MemberAccess,
        HostingTargetKind::Object,
        [0x95; 16],
        Some(tenant),
        1,
    );
    assert!(matches!(
        repo.save_remote_request_with_event(&invalid_record, &valid_event),
        Err(HostingError::InvalidRequest(_))
    ));
    assert_eq!(
        repo.list_events(HostingTenantScope::Tenant(tenant), 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        repo.load_remote_request(tenant, "atomic-op-3").unwrap(),
        None
    );
    assert_eq!(
        repo.load_remote_request(tenant, "atomic-op-4").unwrap(),
        None
    );
}

#[test]
fn memory_and_sqlite_remote_request_with_event_are_atomic() {
    let memory = MemHostingRepository::new();
    exercise_remote_request_with_event_atomic(&memory);

    let dir = temp_dir("remote-event-atomic");
    let db_path = dir.join("hosting.sqlite");
    let sqlite = HostingManager::open(&db_path).unwrap();
    exercise_remote_request_with_event_atomic(&sqlite);
    drop(sqlite);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn memory_remote_request_replay_matches_sqlite_contract() {
    let repo = MemHostingRepository::new();
    let record = HostingRemoteRequestRecord {
        tenant_id: [0x33; 16],
        operation_id: "remote-op-1".into(),
        request_id: [0x11; 16],
        request_digest: [0x22; 32],
        replay_nonce: [0x55; 16],
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(1),
        state: Some("PUBLISHED".into()),
        created_ms: 1_000,
        expires_at_ms: 61_000,
    };
    repo.save_remote_request(&record).unwrap();
    repo.save_remote_request(&record).unwrap();
    let mut later = record.clone();
    later.created_ms += 10;
    later.expires_at_ms += 10;
    repo.save_remote_request(&later).unwrap();
    assert_eq!(
        repo.load_remote_request([0x33; 16], "remote-op-1").unwrap(),
        Some(record.clone())
    );
    let mut different = record.clone();
    different.request_digest = [0x23; 32];
    assert_eq!(
        repo.save_remote_request(&different),
        Err(HostingError::OperationConflict)
    );
    let mut reused_nonce = record.clone();
    reused_nonce.operation_id = "remote-op-2".into();
    assert_eq!(
        repo.save_remote_request(&reused_nonce),
        Err(HostingError::OperationConflict)
    );
    let mut rollback = record.clone();
    rollback.created_ms = 999;
    rollback.expires_at_ms = 60_999;
    assert_eq!(
        repo.save_remote_request(&rollback),
        Err(HostingError::ClockUntrusted)
    );
}

fn exercise_repository_contract(repo: &dyn HostingRepository) {
    let node_a_id = [0xa1; 16];
    let node_b_id = [0xb1; 16];
    let node_a = node(
        node_a_id,
        HostingProviderKind::SelfHosted,
        None,
        2,
        1,
        "op-node-a-1",
    );
    repo.save_node(&node_a).unwrap();
    repo.save_node(&node_a).unwrap();
    assert_eq!(repo.load_node(node_a_id).unwrap(), Some(node_a.clone()));
    assert!(matches!(
        repo.save_node(&HostNode {
            state: HostingNodeState::Available,
            ..node_a.clone()
        }),
        Err(HostingError::OperationConflict)
    ));
    assert!(matches!(
        repo.save_node(&node(
            node_a_id,
            HostingProviderKind::SelfHosted,
            None,
            2,
            1,
            "op-node-a-same-revision"
        )),
        Err(HostingError::RevisionConflict {
            expected: 2,
            actual: 1
        })
    ));
    let node_a_v2 = node(
        node_a_id,
        HostingProviderKind::SelfHosted,
        None,
        2,
        2,
        "op-node-a-2",
    );
    repo.save_node(&node_a_v2).unwrap();
    repo.save_node(&node_a_v2).unwrap();
    assert_eq!(
        repo.load_node(node_a_id).unwrap().unwrap().state,
        HostingNodeState::Available
    );
    let mut node_stale = node(
        node_a_id,
        HostingProviderKind::SelfHosted,
        None,
        1,
        3,
        "op-node-a-stale",
    );
    assert!(matches!(
        repo.save_node(&node_stale),
        Err(HostingError::StaleGeneration {
            expected: 2,
            actual: 1
        })
    ));
    node_stale.instance_generation = 2;
    node_stale.endpoint_id = [0xee; 32];
    assert!(matches!(
        repo.save_node(&node_stale),
        Err(HostingError::Conflict(_))
    ));

    let tenant_b = [0xb2; 16];
    let node_b = node(
        node_b_id,
        HostingProviderKind::Platform,
        Some(tenant_b),
        1,
        1,
        "op-node-b-1",
    );
    repo.save_node(&node_b).unwrap();
    assert_eq!(repo.list_nodes(HostingTenantScope::Any).unwrap().len(), 2);
    assert_eq!(
        repo.list_nodes(HostingTenantScope::SelfHosted)
            .unwrap()
            .into_iter()
            .map(|item| item.node_id)
            .collect::<Vec<_>>(),
        vec![node_a_id]
    );
    assert_eq!(
        repo.list_nodes(HostingTenantScope::Tenant(tenant_b))
            .unwrap()
            .into_iter()
            .map(|item| item.node_id)
            .collect::<Vec<_>>(),
        vec![node_b_id]
    );
    assert!(repo
        .list_nodes(HostingTenantScope::Tenant([0xa9; 16]))
        .unwrap()
        .is_empty());

    let device_grant_id = [0xc1; 16];
    let device_grant = grant(
        device_grant_id,
        HostingGrantKind::DeviceAllow,
        node_a_id,
        None,
        None,
        None,
        1,
        "op-grant-device-1",
    );
    repo.save_grant(&device_grant).unwrap();
    repo.save_grant(&device_grant).unwrap();
    assert!(matches!(
        repo.save_grant(&HostingGrant {
            state: HostingGrantState::Active,
            ..device_grant.clone()
        }),
        Err(HostingError::OperationConflict)
    ));
    assert!(matches!(
        repo.save_grant(&grant(
            device_grant_id,
            HostingGrantKind::DeviceAllow,
            node_a_id,
            None,
            None,
            None,
            1,
            "op-grant-device-same-revision"
        )),
        Err(HostingError::RevisionConflict {
            expected: 2,
            actual: 1
        })
    ));
    let device_revoked = grant(
        device_grant_id,
        HostingGrantKind::DeviceAllow,
        node_a_id,
        None,
        None,
        None,
        2,
        "op-grant-device-2",
    );
    repo.save_grant(&device_revoked).unwrap();
    repo.save_grant(&device_revoked).unwrap();
    assert_eq!(
        repo.load_grant(device_grant_id).unwrap().unwrap().state,
        HostingGrantState::Revoked
    );
    let mut tampered = device_revoked.clone();
    tampered.revision = 3;
    tampered.operation_id = "op-grant-device-tamper".into();
    tampered.actions = vec!["storage".into()];
    assert!(matches!(
        repo.save_grant(&tampered),
        Err(HostingError::Conflict(_))
    ));
    let mut cross_entity = grant(
        [0xc9; 16],
        HostingGrantKind::DeviceAllow,
        node_a_id,
        None,
        None,
        None,
        1,
        "op-node-a-1",
    );
    assert!(matches!(
        repo.save_grant(&cross_entity),
        Err(HostingError::OperationConflict)
    ));
    cross_entity.operation_id = "op-grant-cross-ok".into();
    repo.save_grant(&cross_entity).unwrap();

    let group_id = [0xd1; 16];
    let group_grant = grant(
        [0xc2; 16],
        HostingGrantKind::GroupDelegation,
        node_a_id,
        Some(group_id),
        None,
        None,
        1,
        "op-grant-group-1",
    );
    repo.save_grant(&group_grant).unwrap();
    let permit = grant(
        [0xc3; 16],
        HostingGrantKind::RuntimePermit,
        node_a_id,
        Some(group_id),
        Some([0xc2; 16]),
        None,
        1,
        "op-grant-permit-1",
    );
    repo.save_grant(&permit).unwrap();
    let platform_grant = grant(
        [0xc4; 16],
        HostingGrantKind::DeviceAllow,
        node_b_id,
        None,
        None,
        Some(tenant_b),
        1,
        "op-grant-platform-1",
    );
    repo.save_grant(&platform_grant).unwrap();
    let wrong_tenant_grant = grant(
        [0xc5; 16],
        HostingGrantKind::DeviceAllow,
        node_a_id,
        None,
        None,
        Some(tenant_b),
        1,
        "op-grant-tenant-mismatch",
    );
    assert!(matches!(
        repo.save_grant(&wrong_tenant_grant),
        Err(HostingError::TenantMismatch)
    ));
    assert_eq!(
        repo.list_grants(HostingTenantScope::SelfHosted, None, None)
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        repo.list_grants(HostingTenantScope::Tenant(tenant_b), None, None)
            .unwrap()
            .into_iter()
            .map(|item| item.grant_id)
            .collect::<Vec<_>>(),
        vec![[0xc4; 16]]
    );
    assert_eq!(
        repo.list_grants(
            HostingTenantScope::SelfHosted,
            Some(node_a_id),
            Some(group_id)
        )
        .unwrap()
        .into_iter()
        .map(|item| item.grant_id)
        .collect::<Vec<_>>(),
        vec![[0xc2; 16], [0xc3; 16]]
    );

    let assignment_id = [0xe1; 16];
    let lease_id = [0xf1; 16];
    let assignment_preparing = assignment(
        assignment_id,
        group_id,
        node_a_id,
        HostingProviderKind::SelfHosted,
        None,
        None,
        1,
        "op-assignment-1",
    );
    repo.save_assignment(&assignment_preparing).unwrap();
    repo.save_assignment(&assignment_preparing).unwrap();
    let assignment_active = assignment(
        assignment_id,
        group_id,
        node_a_id,
        HostingProviderKind::SelfHosted,
        None,
        Some(lease_id),
        2,
        "op-assignment-2",
    );
    repo.save_assignment(&assignment_active).unwrap();
    repo.save_assignment(&assignment_active).unwrap();
    assert_eq!(
        repo.load_assignment(assignment_id).unwrap().unwrap().state,
        HostingAssignmentState::Active
    );
    let mut assignment_conflict = assignment_active.clone();
    assignment_conflict.revision = 2;
    assignment_conflict.operation_id = "op-assignment-same-rev".into();
    assert!(matches!(
        repo.save_assignment(&assignment_conflict),
        Err(HostingError::RevisionConflict {
            expected: 3,
            actual: 2
        })
    ));
    let mut assignment_tampered = assignment_active.clone();
    assignment_tampered.revision = 3;
    assignment_tampered.operation_id = "op-assignment-tamper".into();
    assignment_tampered.group_id = [0xd2; 16];
    assert!(matches!(
        repo.save_assignment(&assignment_tampered),
        Err(HostingError::Conflict(_))
    ));
    let platform_assignment = assignment(
        [0xe2; 16],
        [0xd3; 16],
        node_b_id,
        HostingProviderKind::Platform,
        Some(tenant_b),
        None,
        1,
        "op-assignment-platform-1",
    );
    repo.save_assignment(&platform_assignment).unwrap();
    let wrong_tenant_assignment = assignment(
        [0xe3; 16],
        [0xd4; 16],
        node_a_id,
        HostingProviderKind::Platform,
        Some(tenant_b),
        None,
        1,
        "op-assignment-tenant-mismatch",
    );
    assert!(matches!(
        repo.save_assignment(&wrong_tenant_assignment),
        Err(HostingError::TenantMismatch)
    ));
    assert_eq!(
        repo.list_assignments(HostingTenantScope::Tenant(tenant_b), None, None)
            .unwrap()
            .into_iter()
            .map(|item| item.assignment_id)
            .collect::<Vec<_>>(),
        vec![[0xe2; 16]]
    );
    assert_eq!(
        repo.list_assignments(
            HostingTenantScope::SelfHosted,
            Some(group_id),
            Some(node_a_id)
        )
        .unwrap()
        .into_iter()
        .map(|item| item.assignment_id)
        .collect::<Vec<_>>(),
        vec![assignment_id]
    );

    let lease_held = lease(lease_id, assignment_id, node_a_id, None, 1, "op-lease-1");
    repo.save_lease(&lease_held).unwrap();
    repo.save_lease(&lease_held).unwrap();
    let lease_frozen = lease(lease_id, assignment_id, node_a_id, None, 2, "op-lease-2");
    repo.save_lease(&lease_frozen).unwrap();
    repo.save_lease(&lease_frozen).unwrap();
    assert_eq!(
        repo.load_lease(lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    let mut lease_tampered = lease_frozen.clone();
    lease_tampered.revision = 3;
    lease_tampered.operation_id = "op-lease-tamper".into();
    lease_tampered.owner_node_id = node_b_id;
    assert!(matches!(
        repo.save_lease(&lease_tampered),
        Err(HostingError::Conflict(_))
    ));
    assert_eq!(
        repo.list_leases(HostingTenantScope::SelfHosted, Some(assignment_id))
            .unwrap()
            .len(),
        1
    );
    assert!(repo
        .list_leases(HostingTenantScope::Tenant(tenant_b), Some(assignment_id))
        .unwrap()
        .is_empty());
    let wrong_tenant_lease = lease(
        [0xf9; 16],
        assignment_id,
        node_a_id,
        Some(tenant_b),
        1,
        "op-lease-tenant-mismatch",
    );
    assert!(matches!(
        repo.save_lease(&wrong_tenant_lease),
        Err(HostingError::TenantMismatch)
    ));

    let object_id = [0x1a; 16];
    repo.save_object(&object(
        object_id,
        group_id,
        assignment_id,
        None,
        1,
        "op-object-1",
    ))
    .unwrap();
    repo.save_object(&object(
        object_id,
        group_id,
        assignment_id,
        None,
        2,
        "op-object-2",
    ))
    .unwrap();
    let published = object(object_id, group_id, assignment_id, None, 3, "op-object-3");
    repo.save_object(&published).unwrap();
    repo.save_object(&published).unwrap();
    assert_eq!(
        repo.load_object(object_id).unwrap().unwrap().state,
        HostingObjectState::Published
    );
    let mut object_tampered = published.clone();
    object_tampered.revision = 4;
    object_tampered.operation_id = "op-object-tamper".into();
    object_tampered.group_id = [0xd2; 16];
    assert!(matches!(
        repo.save_object(&object_tampered),
        Err(HostingError::Conflict(_))
    ));
    repo.save_object(&object(
        [0x1b; 16],
        [0xd3; 16],
        [0xe2; 16],
        Some(tenant_b),
        1,
        "op-object-platform-1",
    ))
    .unwrap();
    let wrong_tenant_object = object(
        [0x1c; 16],
        group_id,
        assignment_id,
        Some(tenant_b),
        1,
        "op-object-tenant-mismatch",
    );
    assert!(matches!(
        repo.save_object(&wrong_tenant_object),
        Err(HostingError::TenantMismatch)
    ));
    assert_eq!(
        repo.list_objects(HostingTenantScope::Tenant(tenant_b), None, None)
            .unwrap()
            .into_iter()
            .map(|item| item.object_id)
            .collect::<Vec<_>>(),
        vec![[0x1b; 16]]
    );
    assert_eq!(
        repo.list_objects(
            HostingTenantScope::SelfHosted,
            Some(group_id),
            Some(assignment_id)
        )
        .unwrap()
        .into_iter()
        .map(|item| item.object_id)
        .collect::<Vec<_>>(),
        vec![object_id]
    );

    let replica_id = [0x2a; 16];
    repo.save_replica(&replica(
        replica_id,
        object_id,
        node_a_id,
        None,
        1,
        "op-replica-1",
    ))
    .unwrap();
    let verified_replica = replica(replica_id, object_id, node_a_id, None, 2, "op-replica-2");
    repo.save_replica(&verified_replica).unwrap();
    repo.save_replica(&verified_replica).unwrap();
    let wrong_tenant_replica = replica(
        [0x2b; 16],
        object_id,
        node_a_id,
        Some(tenant_b),
        1,
        "op-replica-tenant-mismatch",
    );
    assert!(matches!(
        repo.save_replica(&wrong_tenant_replica),
        Err(HostingError::TenantMismatch)
    ));
    assert_eq!(
        repo.load_replica(replica_id).unwrap().unwrap().state,
        HostingReplicaState::Verified
    );
    let mut replica_tampered = verified_replica.clone();
    replica_tampered.revision = 3;
    replica_tampered.operation_id = "op-replica-tamper".into();
    replica_tampered.storage_ref = "other/ref".into();
    assert!(matches!(
        repo.save_replica(&replica_tampered),
        Err(HostingError::Conflict(_))
    ));
    assert_eq!(
        repo.list_replicas(HostingTenantScope::SelfHosted, Some(object_id))
            .unwrap()
            .len(),
        1
    );
    assert!(repo
        .list_replicas(HostingTenantScope::Tenant(tenant_b), Some(object_id))
        .unwrap()
        .is_empty());

    let ledger_id = [0x3a; 16];
    let storage_ledger = HostingResourceLedger {
        ledger_id,
        scope: HostingResourceScope::AssignmentStorage,
        scope_id: assignment_id,
        tenant_id: None,
        window_started_ms: 0,
        used_bytes: 1_024,
        revision: 1,
        created_ms: 1_000,
        updated_ms: 1_000,
    };
    repo.save_resource_ledger(&storage_ledger).unwrap();
    assert_eq!(
        repo.load_resource_ledger(ledger_id).unwrap(),
        Some(storage_ledger.clone())
    );
    let mut ledger_tampered = storage_ledger.clone();
    ledger_tampered.scope_id = [0x3b; 16];
    ledger_tampered.revision = 2;
    ledger_tampered.updated_ms = 2_000;
    assert!(matches!(
        repo.save_resource_ledger(&ledger_tampered),
        Err(HostingError::Conflict(_))
    ));
    let mut ledger_same_revision = storage_ledger.clone();
    ledger_same_revision.used_bytes = 0;
    assert!(matches!(
        repo.save_resource_ledger(&ledger_same_revision),
        Err(HostingError::RevisionConflict {
            expected: 2,
            actual: 1
        })
    ));
    let mut ledger_v2 = storage_ledger.clone();
    ledger_v2.revision = 2;
    ledger_v2.used_bytes = 512;
    ledger_v2.updated_ms = 2_000;
    repo.save_resource_ledger(&ledger_v2).unwrap();
    assert_eq!(
        repo.load_resource_ledger(ledger_id)
            .unwrap()
            .unwrap()
            .used_bytes,
        512
    );
    let bandwidth_ledger = HostingResourceLedger {
        ledger_id: [0x3c; 16],
        scope: HostingResourceScope::GrantBandwidth,
        scope_id: device_grant_id,
        tenant_id: Some(tenant_b),
        window_started_ms: 2_000,
        used_bytes: 128,
        revision: 1,
        created_ms: 2_000,
        updated_ms: 2_000,
    };
    repo.save_resource_ledger(&bandwidth_ledger).unwrap();
    assert_eq!(
        repo.load_resource_ledger([0x3c; 16]).unwrap(),
        Some(bandwidth_ledger)
    );
    let mut invalid_ledger = storage_ledger;
    invalid_ledger.ledger_id = [0x3d; 16];
    invalid_ledger.window_started_ms = 1;
    assert!(matches!(
        repo.save_resource_ledger(&invalid_ledger),
        Err(HostingError::InvalidRequest(_))
    ));

    let contribution = HostingContribution {
        contribution_id: [0x4a; 16],
        object_id,
        assignment_id,
        group_id,
        node_id: node_a_id,
        member: subject(0x44),
        tenant_id: None,
        max_bandwidth_bps: 2_048,
        expires_at_ms: 25_000,
        uploaded_bytes: 0,
        state: HostingContributionState::Active,
        revision: 1,
        operation_id: "op-contribution-1".into(),
        created_ms: 3_000,
        updated_ms: 3_000,
    };
    repo.save_contribution(&contribution).unwrap();
    repo.save_contribution(&contribution).unwrap();
    assert_eq!(
        repo.load_contribution(contribution.contribution_id)
            .unwrap(),
        Some(contribution.clone())
    );
    let mut contribution_stopped = contribution.clone();
    contribution_stopped.state = HostingContributionState::Stopped;
    contribution_stopped.revision = 2;
    contribution_stopped.operation_id = "op-contribution-2".into();
    contribution_stopped.updated_ms = 4_000;
    repo.save_contribution(&contribution_stopped).unwrap();
    assert_eq!(
        repo.list_contributions(HostingTenantScope::SelfHosted, Some(object_id))
            .unwrap()
            .len(),
        1
    );

    let event1 = repo
        .append_event(&event(
            HostingEventKind::NodeRegistered,
            HostingTargetKind::Node,
            node_a_id,
            None,
            1,
        ))
        .unwrap();
    let event2 = repo
        .append_event(&event(
            HostingEventKind::GrantCreated,
            HostingTargetKind::Grant,
            device_grant_id,
            Some(tenant_b),
            1,
        ))
        .unwrap();
    let event3 = repo
        .append_event(&event(
            HostingEventKind::GrantUpdated,
            HostingTargetKind::Grant,
            device_grant_id,
            None,
            2,
        ))
        .unwrap();
    assert_eq!((event1, event2, event3), (1, 2, 3));
    let self_events = repo
        .list_events(HostingTenantScope::SelfHosted, 10)
        .unwrap();
    assert_eq!(
        self_events
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
    let tenant_events = repo
        .list_events(HostingTenantScope::Tenant(tenant_b), 10)
        .unwrap();
    assert_eq!(
        tenant_events
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![2]
    );
    assert_eq!(
        repo.list_events(HostingTenantScope::Any, 2)
            .unwrap()
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(matches!(
        repo.list_events(HostingTenantScope::Any, 0),
        Err(HostingError::InvalidRequest(_))
    ));
    assert!(matches!(
        repo.list_events(HostingTenantScope::Any, MAX_EVENT_PAGE + 1),
        Err(HostingError::InvalidRequest(_))
    ));
    let mut invalid_event = event(
        HostingEventKind::NodeUpdated,
        HostingTargetKind::Node,
        node_a_id,
        None,
        1,
    );
    invalid_event.event_id = 1;
    assert!(matches!(
        repo.append_event(&invalid_event),
        Err(HostingError::InvalidRequest(_))
    ));
}

#[test]
fn memory_and_sqlite_hosting_repositories_share_contract() {
    let memory = MemHostingRepository::new();
    exercise_repository_contract(&memory);

    let dir = temp_dir("contract-sqlite");
    let db_path = dir.join("hosting.sqlite");
    let sqlite = HostingManager::open(&db_path).unwrap();
    exercise_repository_contract(&sqlite);
    drop(sqlite);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sqlite_hosting_schema_is_independent_versioned_and_rejects_corruption() {
    let dir = temp_dir("schema");
    let db_path = dir.join("hosting.sqlite");
    {
        let manager = HostingManager::open(&db_path).unwrap();
        assert_eq!(
            manager.list_nodes(HostingTenantScope::Any).unwrap().len(),
            0
        );
    }
    assert!(db_path.exists());
    assert!(!dir.join("messages.db").exists());
    assert!(!dir.join("files.sqlite").exists());
    {
        let conn = Connection::open(&db_path).unwrap();
        let version: u32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 2);
        for table in [
            "hosting_nodes",
            "hosting_grants",
            "hosting_assignments",
            "hosting_leases",
            "hosted_objects",
            "hosted_replicas",
            "hosting_events",
            "hosting_operations",
            "hosting_resource_ledger",
            "hosting_contributions",
            "hosting_remote_requests",
        ] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "missing table {table}");
        }
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    let before_unknown = std::fs::read(&db_path).unwrap();
    assert!(matches!(
        HostingManager::open(&db_path),
        Err(HostingError::SchemaUnsupported {
            found: 99,
            expected: 2
        })
    ));
    assert!(matches!(
        HostingManager::open_read_only(&db_path),
        Err(HostingError::SchemaUnsupported {
            found: 99,
            expected: 2
        })
    ));
    assert_eq!(std::fs::read(&db_path).unwrap(), before_unknown);

    let corrupt_path = dir.join("corrupt.sqlite");
    std::fs::write(&corrupt_path, b"not a sqlite database").unwrap();
    let before_corrupt = std::fs::read(&corrupt_path).unwrap();
    assert!(matches!(
        HostingManager::open(&corrupt_path),
        Err(HostingError::Storage(_))
    ));
    assert_eq!(std::fs::read(&corrupt_path).unwrap(), before_corrupt);

    let partial_path = dir.join("partial.sqlite");
    {
        let conn = Connection::open(&partial_path).unwrap();
        conn.execute_batch("CREATE TABLE hosting_nodes (node_id BLOB PRIMARY KEY);")
            .unwrap();
    }
    let before_partial = std::fs::read(&partial_path).unwrap();
    assert!(matches!(
        HostingManager::open(&partial_path),
        Err(HostingError::SchemaUnsupported {
            found: 0,
            expected: 2
        })
    ));
    assert_eq!(std::fs::read(&partial_path).unwrap(), before_partial);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sqlite_hosting_read_only_reads_existing_and_rejects_writes() {
    let dir = temp_dir("read-only");
    let db_path = dir.join("hosting.sqlite");
    let node_a = node(
        [0xa1; 16],
        HostingProviderKind::SelfHosted,
        None,
        1,
        1,
        "op-node-ro-1",
    );
    {
        let manager = HostingManager::open(&db_path).unwrap();
        manager.save_node(&node_a).unwrap();
    }
    let before = std::fs::read(&db_path).unwrap();
    let read_only = HostingManager::open_read_only(&db_path).unwrap();
    assert_eq!(
        read_only.load_node([0xa1; 16]).unwrap(),
        Some(node_a.clone())
    );
    let mut updated = node(
        [0xa1; 16],
        HostingProviderKind::SelfHosted,
        None,
        1,
        2,
        "op-node-ro-2",
    );
    updated.state = HostingNodeState::Available;
    assert!(matches!(
        read_only.save_node(&updated),
        Err(HostingError::ReadOnly)
    ));
    assert_eq!(std::fs::read(&db_path).unwrap(), before);
    drop(read_only);

    let factory = SqliteHostingFactory::new(&dir);
    let via_factory = factory.open().unwrap();
    let loaded = via_factory.load_node([0xa1; 16]).unwrap().unwrap();
    assert_eq!(loaded.revision, 1);
    drop(via_factory);
    let read_factory = factory.open_read_only().unwrap();
    assert_eq!(
        read_factory.load_node([0xa1; 16]).unwrap().unwrap().node_id,
        [0xa1; 16]
    );
    drop(read_factory);
    std::fs::remove_dir_all(&dir).unwrap();
}
