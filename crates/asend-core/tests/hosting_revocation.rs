use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingDeviceGrantRequest, HostingGrantRevokeRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingNodeRegisterRequest,
    HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostedObject, HostedReplica, HostingAssignmentState, HostingGrantState,
    HostingLeaseState, HostingObjectState, HostingProviderKind, HostingReplicaState,
    HostingRepository, Subject,
};
use asend_store_sqlite::{HostingManager, SqliteMessageStoreFactory, SqliteTransferFactory};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct TestClock {
    now: Mutex<SystemTime>,
}

impl TestClock {
    fn new(now: SystemTime) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    fn advance(&self, duration: Duration) {
        let mut now = self.now.lock().unwrap();
        *now += duration;
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }
}

struct Fixture {
    dir: PathBuf,
    _guard: DataDir,
    app: AppService,
    hosting: Arc<HostingManager>,
    clock: Arc<TestClock>,
    operator: Subject,
    node_id: [u8; 16],
    group_id: [u8; 16],
    device_grant_id: [u8; 16],
    group_grant_id: [u8; 16],
    permit_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-revocation");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000),
    ));
    let app = AppService::open(
        &guard,
        Arc::new(JsonBindingRepository::from_data_dir(&guard)),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        clock.clone(),
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting.clone(),
    );
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x21; 16], [0x22; 16]);
    let group_id = [0xc1; 16];
    app.save_group(group_id, 1, &[(operator, [0x91; 32]), (member, [0x92; 32])])
        .unwrap();
    let now_ms = 1_000_000;
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "rev-node-1".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: Subject::new([0xa1; 16], [0xa2; 16]),
            provider_kind: HostingProviderKind::SelfHosted,
            tenant_id: None,
            instance_generation: 1,
            capabilities: vec!["storage".into(), "retrieve".into()],
        })
        .unwrap();
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: "rev-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "rev-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "rev-permit-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 1_000_000,
        })
        .unwrap();
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator,
        node_id: node.node_id,
        group_id,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        permit_id: permit.grant_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn create_active_assignment(fx: &Fixture, suffix: &str) -> ([u8; 16], [u8; 16]) {
    let assignment = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: format!("rev-assignment-{suffix}"),
            caller: caller(fx, fx.operator),
            permit_id: fx.permit_id,
        })
        .unwrap();
    let outcome = fx
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("rev-acquire-{suffix}"),
            caller: caller(fx, fx.operator),
            assignment_id: assignment.assignment_id,
            lease_until_ms: 1_060_000,
        })
        .unwrap();
    assert_eq!(outcome.assignment.state, HostingAssignmentState::Active);
    (assignment.assignment_id, outcome.lease.lease_id)
}

fn published_object(fx: &Fixture, assignment_id: [u8; 16], retention_until_ms: u64) {
    let object = HostedObject {
        object_id: [0x51; 16],
        manifest_id: [0x52; 32],
        final_digest: [0x53; 32],
        size_bytes: 1_024,
        group_id: fx.group_id,
        source_publisher: fx.operator,
        assignment_id,
        state: HostingObjectState::Preparing,
        retention_until_ms,
        replica_count: 0,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "rev-object-prepare".into(),
        created_ms: 1_000_000,
        updated_ms: 1_000_000,
    };
    fx.hosting.save_object(&object).unwrap();
    let replica = HostedReplica {
        replica_id: [0x61; 16],
        object_id: object.object_id,
        node_id: fx.node_id,
        storage_ref: "hosting/object/replica-secret-ref".into(),
        bytes_verified: 0,
        state: HostingReplicaState::Preparing,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "rev-replica-prepare".into(),
        created_ms: 1_000_000,
        updated_ms: 1_000_000,
    };
    fx.hosting.save_replica(&replica).unwrap();
    let published = HostedObject {
        state: HostingObjectState::Published,
        replica_count: 1,
        verified_at_ms: Some(1_000_000),
        revision: 2,
        operation_id: "rev-object-published".into(),
        updated_ms: 1_000_000,
        ..object
    };
    fx.hosting.save_object(&published).unwrap();
    let verified = HostedReplica {
        bytes_verified: 1_024,
        state: HostingReplicaState::Verified,
        verified_at_ms: Some(1_000_000),
        revision: 2,
        operation_id: "rev-replica-verified".into(),
        updated_ms: 1_000_000,
        ..replica
    };
    fx.hosting.save_replica(&verified).unwrap();
}

#[test]
fn grant_revocation_stops_new_permits_assignments_and_existing_submissions_without_fallback() {
    let fx = fixture();
    let (assignment_id, lease_id) = create_active_assignment(&fx, "grant");
    assert!(fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .is_ok());
    let device_before = fx.hosting.load_grant(fx.device_grant_id).unwrap().unwrap();
    assert_eq!(device_before.state, HostingGrantState::Granted);

    let revoked = fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "rev-grant-device".into(),
            caller: caller(&fx, fx.operator),
            grant_id: fx.device_grant_id,
            expected_revision: 1,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingGrantState::Revoked);
    assert_eq!(revoked.revision, 2);

    let permit = fx.hosting.load_grant(fx.permit_id).unwrap().unwrap();
    assert_eq!(permit.state, HostingGrantState::Revoked);
    let assignment = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(assignment.state, HostingAssignmentState::Revoked);
    let lease = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    assert_eq!(lease.state, HostingLeaseState::Frozen);

    let write = fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(write.code, "HOSTING_ASSIGNMENT_REVOKED");

    let new_permit = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "rev-permit-after-revoke".into(),
            caller: caller(&fx, fx.operator),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id: fx.device_grant_id,
            group_grant_id: fx.group_grant_id,
            expected_device_revision: 2,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: 1_500_000,
        })
        .unwrap_err();
    assert_eq!(new_permit.code, "HOSTING_GRANT_REVOKED");

    let new_assignment = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "rev-assignment-after-revoke".into(),
            caller: caller(&fx, fx.operator),
            permit_id: fx.permit_id,
        })
        .unwrap_err();
    assert_eq!(new_assignment.code, "HOSTING_GRANT_REVOKED");

    // Revocation never falls back to another source: there is still one assignment/lease.
    let assignments = fx
        .hosting
        .list_assignments(asend_kernel::HostingTenantScope::Any, None, None)
        .unwrap();
    assert_eq!(assignments.len(), 1);
    let leases = fx
        .hosting
        .list_leases(asend_kernel::HostingTenantScope::Any, None)
        .unwrap();
    assert_eq!(leases.len(), 1);
    assert_eq!(leases[0].lease_id, lease_id);

    let replay = fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "rev-grant-device".into(),
            caller: caller(&fx, fx.operator),
            grant_id: fx.device_grant_id,
            expected_revision: 1,
        })
        .unwrap();
    assert_eq!(replay.revision, revoked.revision);
}

#[test]
fn expiry_sweep_marks_grants_assignments_and_objects_expired_and_blocks_new_work() {
    let fx = fixture();
    let (assignment_id, lease_id) = create_active_assignment(&fx, "expiry");
    published_object(&fx, assignment_id, 1_500_000);
    fx.clock.advance(Duration::from_millis(1_000_001));

    let outcome = fx.app.expire_hosting_records().unwrap();
    assert!(outcome.expired_grants >= 3, "{outcome:?}");
    assert!(outcome.expired_assignments >= 1, "{outcome:?}");
    assert!(outcome.expired_objects >= 1, "{outcome:?}");

    assert_eq!(
        fx.hosting
            .load_grant(fx.device_grant_id)
            .unwrap()
            .unwrap()
            .state,
        HostingGrantState::Expired
    );
    assert_eq!(
        fx.hosting
            .load_grant(fx.group_grant_id)
            .unwrap()
            .unwrap()
            .state,
        HostingGrantState::Expired
    );
    assert_eq!(
        fx.hosting.load_grant(fx.permit_id).unwrap().unwrap().state,
        HostingGrantState::Expired
    );
    let assignment = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(assignment.state, HostingAssignmentState::Expired);
    assert_eq!(
        fx.hosting.load_object([0x51; 16]).unwrap().unwrap().state,
        HostingObjectState::Expired
    );
    let lease = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    assert_eq!(lease.state, HostingLeaseState::Frozen);

    let write = fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(write.code, "HOSTING_ASSIGNMENT_EXPIRED");
    let new_permit = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "rev-permit-after-expiry".into(),
            caller: caller(&fx, fx.operator),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id: fx.device_grant_id,
            group_grant_id: fx.group_grant_id,
            expected_device_revision: 2,
            expected_group_revision: 2,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: 2_500_000,
        })
        .unwrap_err();
    assert_eq!(new_permit.code, "HOSTING_GRANT_EXPIRED");

    let events_before = fx.app.hosting_events(200).unwrap().len();
    let second = fx.app.expire_hosting_records().unwrap();
    assert_eq!(second.expired_grants, 0);
    assert_eq!(second.expired_assignments, 0);
    assert_eq!(second.expired_objects, 0);
    assert_eq!(fx.app.hosting_events(200).unwrap().len(), events_before);

    let cleanup = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "rev-cleanup-expired".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup.assignment.state, HostingAssignmentState::Expired);
    assert_eq!(cleanup.objects_stopped, 1);
    assert_eq!(cleanup.replicas_marked_removed, 1);
    assert!(!cleanup.user_local_copies_removed);
    assert!(!cleanup.complete);
    assert_eq!(
        fx.hosting.load_object([0x51; 16]).unwrap().unwrap().state,
        HostingObjectState::Expired
    );
    assert_eq!(
        fx.hosting.load_replica([0x61; 16]).unwrap().unwrap().state,
        HostingReplicaState::Removed
    );
}

#[test]
fn group_and_runtime_permit_revocation_cascade_and_write_audit_events() {
    let group_fx = fixture();
    let (assignment_id, lease_id) = create_active_assignment(&group_fx, "group-revoke");
    let group_grant = group_fx
        .hosting
        .load_grant(group_fx.group_grant_id)
        .unwrap()
        .unwrap();
    let revoked = group_fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "rev-group-grant".into(),
            caller: caller(&group_fx, group_fx.operator),
            grant_id: group_fx.group_grant_id,
            expected_revision: group_grant.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingGrantState::Revoked);
    assert_eq!(
        group_fx
            .hosting
            .load_grant(group_fx.permit_id)
            .unwrap()
            .unwrap()
            .state,
        HostingGrantState::Revoked
    );
    assert_eq!(
        group_fx
            .hosting
            .load_assignment(assignment_id)
            .unwrap()
            .unwrap()
            .state,
        HostingAssignmentState::Revoked
    );
    assert_eq!(
        group_fx
            .hosting
            .load_lease(lease_id)
            .unwrap()
            .unwrap()
            .state,
        HostingLeaseState::Frozen
    );
    assert_eq!(
        group_fx
            .app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_ASSIGNMENT_REVOKED"
    );
    let events = group_fx.app.hosting_events(200).unwrap();
    assert!(events.iter().any(|event| event.result_code == "REVOKED"));
    assert!(events
        .iter()
        .any(|event| event.result_code == "PARENT_REVOKED"));

    let fx = fixture();
    let (assignment_id, lease_id) = create_active_assignment(&fx, "permit-revoke");
    let permit = fx.hosting.load_grant(fx.permit_id).unwrap().unwrap();
    let revoked = fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "rev-permit-direct".into(),
            caller: caller(&fx, fx.operator),
            grant_id: fx.permit_id,
            expected_revision: permit.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingGrantState::Revoked);
    assert_eq!(
        fx.app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_ASSIGNMENT_REVOKED"
    );

    let device = fx.hosting.load_grant(fx.device_grant_id).unwrap().unwrap();
    let outsider = Subject::new([0x31; 16], [0x32; 16]);
    let denied = fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "rev-device-outsider".into(),
            caller: caller(&fx, outsider),
            grant_id: fx.device_grant_id,
            expected_revision: device.revision,
        })
        .unwrap_err();
    assert_eq!(denied.code, "HOSTING_NOT_AUTHORIZED");
}

#[test]
fn assignment_revocation_and_cleanup_are_partial_honest_audited_and_idempotent() {
    let fx = fixture();
    let (assignment_id, lease_id) = create_active_assignment(&fx, "cleanup");
    published_object(&fx, assignment_id, 10_000_000);
    let assignment = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();

    let too_early = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "rev-cleanup-too-early".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
        })
        .unwrap_err();
    assert_eq!(too_early.code, "HOSTING_CLEANUP_BLOCKED");

    let outsider = Subject::new([0x31; 16], [0x32; 16]);
    let unauthorized = fx
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "rev-assignment-outsider".into(),
            caller: caller(&fx, outsider),
            assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap_err();
    assert_eq!(unauthorized.code, "HOSTING_NOT_AUTHORIZED");

    let revoked = fx
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "rev-assignment-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingAssignmentState::Revoked);
    assert_eq!(
        fx.hosting.load_lease(lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    assert_eq!(
        fx.app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_ASSIGNMENT_REVOKED"
    );
    let health = fx.app.hosting_health().unwrap();
    let item = health.items.first().unwrap();
    assert!(!item.available);
    assert_ne!(item.health, asend_kernel::HostingHealthState::Healthy);
    assert_eq!(
        item.checks["retrieval_path"].reason_code,
        "HOSTING_ASSIGNMENT_REVOKED"
    );

    let cleanup = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "rev-cleanup-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup.assignment.state, HostingAssignmentState::Revoked);
    assert_eq!(cleanup.objects_stopped, 1);
    assert_eq!(cleanup.replicas_marked_removed, 1);
    assert!(!cleanup.user_local_copies_removed);
    assert!(!cleanup.complete);
    assert!(cleanup
        .remaining_obligations
        .iter()
        .any(|item| item == "USER_LOCAL_COPIES_NOT_VERIFIED"));
    assert_eq!(
        fx.hosting.load_object([0x51; 16]).unwrap().unwrap().state,
        HostingObjectState::Revoked
    );
    let replica = fx.hosting.load_replica([0x61; 16]).unwrap().unwrap();
    assert_eq!(replica.state, HostingReplicaState::Removed);
    assert_eq!(replica.verified_at_ms, None);

    let events = fx.app.hosting_events(200).unwrap();
    assert!(events.iter().any(|event| event.kind
        == asend_kernel::HostingEventKind::AssignmentUpdated
        && event.result_code == "REVOKED"));
    assert!(events.iter().any(|event| event.kind
        == asend_kernel::HostingEventKind::CleanupRecorded
        && event.result_code == "CLEANUP_PARTIAL"));
    let events_before_replay = events.len();
    let cleanup_replay = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "rev-cleanup-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup_replay.objects_stopped, cleanup.objects_stopped);
    assert_eq!(
        cleanup_replay.replicas_marked_removed,
        cleanup.replicas_marked_removed
    );
    assert!(!cleanup_replay.complete);
    assert_eq!(
        fx.app.hosting_events(200).unwrap().len(),
        events_before_replay
    );

    let serialized = serde_json::to_string(&events).unwrap();
    assert!(!serialized.contains("replica-secret-ref"));
    assert!(!serialized.contains("operation_id"));
    assert!(!serialized.contains("hosting/object"));

    let assignments = fx
        .hosting
        .list_assignments(asend_kernel::HostingTenantScope::Any, None, None)
        .unwrap();
    assert_eq!(assignments.len(), 1);
    let leases = fx
        .hosting
        .list_leases(asend_kernel::HostingTenantScope::Any, None)
        .unwrap();
    assert_eq!(leases.len(), 1);
    assert_eq!(leases[0].state, HostingLeaseState::Frozen);
    assert!(fx.app.hosting_events(0).is_err());
}
