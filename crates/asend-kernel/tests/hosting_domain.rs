use asend_kernel::config::{HOSTING_DB_FILE, HOSTING_SCHEMA_VERSION};
use asend_kernel::{
    HostNode, HostedObject, HostedReplica, HostingAssignment, HostingAssignmentState,
    HostingCapabilities, HostingError, HostingEvent, HostingEventKind, HostingGrant,
    HostingGrantKind, HostingGrantState, HostingLease, HostingLeaseState, HostingNodeState,
    HostingObjectState, HostingProviderKind, HostingReplicaState, HostingTargetKind,
    HostingTenantScope, Subject,
};

fn subject(tag: u8) -> Subject {
    Subject::new([tag; 16], [tag + 1; 16])
}

fn valid_node(provider: HostingProviderKind, tenant: Option<[u8; 16]>) -> HostNode {
    HostNode {
        node_id: [0x11; 16],
        endpoint_id: [0x12; 32],
        service_subject: subject(0x13),
        provider_kind: provider,
        tenant_id: tenant,
        instance_generation: 1,
        capabilities: vec!["storage".into(), "retrieve".into()],
        state: HostingNodeState::Registered,
        last_seen_ms: 1_000,
        revision: 1,
        operation_id: "op-node-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_grant(kind: HostingGrantKind) -> HostingGrant {
    HostingGrant {
        grant_id: [0x21; 16],
        kind,
        issuer: subject(0x22),
        subject_node: [0x11; 16],
        group_id: match kind {
            HostingGrantKind::DeviceAllow => None,
            _ => Some([0x23; 16]),
        },
        actions: vec!["storage".into(), "retrieve".into()],
        storage_limit_bytes: 1024,
        bandwidth_limit_bps: 2048,
        retention_ms: 60_000,
        expires_at_ms: 10_000,
        revision: 1,
        device_generation: 2,
        instance_generation: 3,
        parent_grant_id: if kind == HostingGrantKind::RuntimePermit {
            Some([0x24; 16])
        } else {
            None
        },
        device_parent_grant_id: if kind == HostingGrantKind::RuntimePermit {
            Some([0x25; 16])
        } else {
            None
        },
        tenant_id: None,
        state: HostingGrantState::Granted,
        operation_id: "op-grant-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_assignment() -> HostingAssignment {
    HostingAssignment {
        assignment_id: [0x31; 16],
        group_id: [0x32; 16],
        node_id: [0x11; 16],
        provider_kind: HostingProviderKind::SelfHosted,
        tenant_id: None,
        actions: vec!["storage".into()],
        state: HostingAssignmentState::Active,
        lease_id: Some([0x41; 16]),
        lease_until_ms: 20_000,
        writer_generation: 1,
        revision: 1,
        quota_bytes: 4_096,
        used_bytes: 1_024,
        retention_until_ms: 30_000,
        operation_id: "op-assignment-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_lease() -> HostingLease {
    HostingLease {
        lease_id: [0x41; 16],
        assignment_id: [0x31; 16],
        owner_node_id: [0x11; 16],
        writer_generation: 1,
        state: HostingLeaseState::Held,
        acquired_ms: 1_000,
        renewed_ms: 1_000,
        expires_ms: 20_000,
        revision: 1,
        tenant_id: None,
        blocked_reason: None,
        operation_id: "op-lease-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_object() -> HostedObject {
    HostedObject {
        object_id: [0x51; 16],
        manifest_id: [0x52; 32],
        final_digest: [0x53; 32],
        size_bytes: 1_024,
        group_id: [0x32; 16],
        source_publisher: subject(0x54),
        assignment_id: [0x31; 16],
        state: HostingObjectState::Preparing,
        retention_until_ms: 30_000,
        replica_count: 0,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "op-object-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_replica() -> HostedReplica {
    HostedReplica {
        replica_id: [0x61; 16],
        object_id: [0x51; 16],
        node_id: [0x11; 16],
        storage_ref: "tenant/object/replica".into(),
        bytes_verified: 1_024,
        state: HostingReplicaState::Preparing,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "op-replica-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

fn valid_event() -> HostingEvent {
    HostingEvent {
        event_id: 0,
        kind: HostingEventKind::NodeRegistered,
        actor: subject(0x71),
        service_subject: Some(subject(0x13)),
        target_kind: HostingTargetKind::Node,
        target_id: [0x11; 16],
        result_code: "APPLIED".into(),
        revision: 1,
        tenant_id: None,
        at_ms: 1_000,
    }
}

#[test]
fn hosting_domain_enums_and_config_constants_are_strict() {
    assert_eq!(HOSTING_DB_FILE, "hosting.sqlite");
    assert_eq!(HOSTING_SCHEMA_VERSION, 2);

    for kind in [
        HostingProviderKind::SelfHosted,
        HostingProviderKind::Platform,
    ] {
        assert_eq!(
            HostingProviderKind::parse(kind.as_str()),
            Some(kind),
            "provider roundtrip"
        );
    }
    for state in [
        HostingNodeState::Registered,
        HostingNodeState::Available,
        HostingNodeState::Unavailable,
        HostingNodeState::Revoked,
    ] {
        assert_eq!(HostingNodeState::parse(state.as_str()), Some(state));
    }
    for kind in [
        HostingGrantKind::DeviceAllow,
        HostingGrantKind::GroupDelegation,
        HostingGrantKind::RuntimePermit,
    ] {
        assert_eq!(HostingGrantKind::parse(kind.as_str()), Some(kind));
    }
    for state in [
        HostingGrantState::Granted,
        HostingGrantState::Active,
        HostingGrantState::Revoked,
        HostingGrantState::Expired,
    ] {
        assert_eq!(HostingGrantState::parse(state.as_str()), Some(state));
    }
    for state in [
        HostingAssignmentState::Preparing,
        HostingAssignmentState::Active,
        HostingAssignmentState::Degraded,
        HostingAssignmentState::Revoked,
        HostingAssignmentState::Expired,
        HostingAssignmentState::Blocked,
    ] {
        assert_eq!(HostingAssignmentState::parse(state.as_str()), Some(state));
    }
    for state in [
        HostingLeaseState::Held,
        HostingLeaseState::Frozen,
        HostingLeaseState::Expired,
        HostingLeaseState::Staged,
        HostingLeaseState::Activated,
        HostingLeaseState::Reconciling,
        HostingLeaseState::Blocked,
    ] {
        assert_eq!(HostingLeaseState::parse(state.as_str()), Some(state));
    }
    for state in [
        HostingObjectState::Preparing,
        HostingObjectState::Hosted,
        HostingObjectState::Published,
        HostingObjectState::Degraded,
        HostingObjectState::Revoked,
        HostingObjectState::Expired,
    ] {
        assert_eq!(HostingObjectState::parse(state.as_str()), Some(state));
    }
    for state in [
        HostingReplicaState::Preparing,
        HostingReplicaState::Verified,
        HostingReplicaState::Degraded,
        HostingReplicaState::Removed,
    ] {
        assert_eq!(HostingReplicaState::parse(state.as_str()), Some(state));
    }
    assert!(HostingProviderKind::parse("self").is_none());
    assert!(HostingLeaseState::parse("active").is_none());

    let capabilities = HostingCapabilities::new(vec!["storage".into(), "retrieve".into()])
        .expect("valid capabilities");
    assert!(capabilities.contains("storage"));
    assert!(HostingCapabilities::new(vec![]).is_err());
    assert!(HostingCapabilities::new(vec!["storage".into(), "storage".into()]).is_err());
    assert!(HostingCapabilities::new(vec!["Bad Action".into()]).is_err());
}

#[test]
fn hosting_domain_valid_models_validate_and_tenant_scope_is_strict() {
    valid_node(HostingProviderKind::SelfHosted, None)
        .validate()
        .unwrap();
    valid_node(HostingProviderKind::Platform, Some([0xa1; 16]))
        .validate()
        .unwrap();
    for kind in [
        HostingGrantKind::DeviceAllow,
        HostingGrantKind::GroupDelegation,
        HostingGrantKind::RuntimePermit,
    ] {
        valid_grant(kind).validate().unwrap();
    }
    valid_assignment().validate().unwrap();
    valid_lease().validate().unwrap();
    valid_object().validate().unwrap();
    valid_replica().validate().unwrap();
    let event = valid_event();
    event.validate_draft().unwrap();
    let mut stored = valid_event();
    stored.event_id = 7;
    stored.validate_stored().unwrap();

    assert!(HostingTenantScope::Any.validate().is_ok());
    assert!(HostingTenantScope::SelfHosted.validate().is_ok());
    assert!(HostingTenantScope::Tenant([0xa1; 16]).validate().is_ok());
    assert!(matches!(
        HostingTenantScope::Tenant([0; 16]).validate(),
        Err(HostingError::InvalidRequest(_))
    ));
}

#[test]
fn hosting_domain_rejects_invalid_identity_tenant_grants_and_timestamps() {
    let mut node = valid_node(HostingProviderKind::Platform, None);
    assert!(matches!(
        node.validate(),
        Err(HostingError::InvalidRequest(_))
    ));
    node = valid_node(HostingProviderKind::SelfHosted, Some([0xa1; 16]));
    assert!(matches!(
        node.validate(),
        Err(HostingError::InvalidRequest(_))
    ));
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.node_id = [0; 16];
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.endpoint_id = [0; 32];
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.service_subject = Subject::new([0; 16], [1; 16]);
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.instance_generation = 0;
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.revision = 0;
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.operation_id = "bad\nop".into();
    assert!(node.validate().is_err());
    node = valid_node(HostingProviderKind::SelfHosted, None);
    node.updated_ms = 999;
    assert!(node.validate().is_err());

    let mut grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.group_id = Some([0x23; 16]);
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::GroupDelegation);
    grant.group_id = None;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::RuntimePermit);
    grant.parent_grant_id = None;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::RuntimePermit);
    grant.device_parent_grant_id = None;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::RuntimePermit);
    grant.device_parent_grant_id = grant.parent_grant_id;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.device_parent_grant_id = Some([0x25; 16]);
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.expires_at_ms = 0;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.device_generation = 0;
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.actions = vec![];
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.actions = vec!["Storage".into()];
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.tenant_id = Some([0; 16]);
    assert!(grant.validate().is_err());
    grant = valid_grant(HostingGrantKind::DeviceAllow);
    grant.operation_id = "x".repeat(129);
    assert!(grant.validate().is_err());
}

#[test]
fn hosting_domain_rejects_invalid_state_invariants() {
    let mut assignment = valid_assignment();
    assignment.lease_id = None;
    assert!(assignment.validate().is_err());
    assignment = valid_assignment();
    assignment.lease_until_ms = 0;
    assert!(assignment.validate().is_err());
    assignment = valid_assignment();
    assignment.used_bytes = assignment.quota_bytes + 1;
    assert!(assignment.validate().is_err());
    assignment = valid_assignment();
    assignment.writer_generation = 0;
    assert!(assignment.validate().is_err());
    assignment = valid_assignment();
    assignment.retention_until_ms = 0;
    assert!(assignment.validate().is_err());

    let mut lease = valid_lease();
    lease.expires_ms = lease.acquired_ms - 1;
    assert!(lease.validate().is_err());
    lease = valid_lease();
    lease.state = HostingLeaseState::Blocked;
    lease.blocked_reason = None;
    assert!(lease.validate().is_err());
    lease = valid_lease();
    lease.blocked_reason = Some("unexpected".into());
    assert!(lease.validate().is_err());
    lease = valid_lease();
    lease.writer_generation = 0;
    assert!(lease.validate().is_err());

    let mut object = valid_object();
    object.state = HostingObjectState::Published;
    assert!(object.validate().is_err());
    object = valid_object();
    object.replica_count = 1;
    object.state = HostingObjectState::Preparing;
    assert!(object.validate().is_err());
    object = valid_object();
    object.manifest_id = [0; 32];
    assert!(object.validate().is_err());
    object = valid_object();
    object.final_digest = [0; 32];
    assert!(object.validate().is_err());
    object = valid_object();
    object.retention_until_ms = 0;
    assert!(object.validate().is_err());

    let mut replica = valid_replica();
    replica.state = HostingReplicaState::Verified;
    assert!(replica.validate().is_err());
    replica = valid_replica();
    replica.storage_ref = "bad\nref".into();
    assert!(replica.validate().is_err());
    replica = valid_replica();
    replica.state = HostingReplicaState::Preparing;
    replica.verified_at_ms = Some(1_000);
    assert!(replica.validate().is_err());
    replica = valid_replica();
    replica.storage_ref.clear();
    assert!(replica.validate().is_err());

    let mut event = valid_event();
    event.event_id = 1;
    assert!(event.validate_draft().is_err());
    event = valid_event();
    event.result_code = "applied".into();
    assert!(event.validate_draft().is_err());
    event = valid_event();
    event.actor = Subject::new([0; 16], [1; 16]);
    assert!(event.validate_draft().is_err());
    event = valid_event();
    event.target_id = [0; 16];
    assert!(event.validate_draft().is_err());
    event = valid_event();
    event.at_ms = 0;
    assert!(event.validate_draft().is_err());
}
