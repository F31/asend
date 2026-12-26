use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingCapacityAdmissionRequest,
    HostingDeviceGrantRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::hosting_storage::SystemHostingStorageProbe;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    check_hosting_capacity, BindingStore, Clock, HostNode, HostedObject, HostedReplica,
    HostingAssignmentState, HostingCapacityBudget, HostingCapacityDenial, HostingHealthState,
    HostingNodeState, HostingObjectState, HostingProjectionState, HostingProviderKind,
    HostingReplicaState, HostingRepository, HostingStorageProbe, HostingStorageProbeError,
    HostingStorageSnapshot, Subject,
};
use asend_store_sqlite::{HostingManager, SqliteMessageStoreFactory, SqliteTransferFactory};

const HEALTH_CHECKS: [&str; 8] = [
    "discovery",
    "reachability",
    "trust",
    "device_allow",
    "group_delegation",
    "capacity",
    "replica_verification",
    "retrieval_path",
];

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

#[derive(Clone)]
struct TestProbe {
    state: Arc<Mutex<Result<HostingStorageSnapshot, HostingStorageProbeError>>>,
}

impl TestProbe {
    fn new(result: Result<HostingStorageSnapshot, HostingStorageProbeError>) -> Self {
        Self {
            state: Arc::new(Mutex::new(result)),
        }
    }

    fn set(&self, result: Result<HostingStorageSnapshot, HostingStorageProbeError>) {
        *self.state.lock().unwrap() = result;
    }
}

impl HostingStorageProbe for TestProbe {
    fn probe(&self, _data_dir: &Path) -> Result<HostingStorageSnapshot, HostingStorageProbeError> {
        *self.state.lock().unwrap()
    }
}

struct Fixture {
    dir: PathBuf,
    _guard: DataDir,
    app: AppService,
    hosting: Arc<HostingManager>,
    clock: Arc<TestClock>,
    probe: TestProbe,
    operator: Subject,
    node_id: [u8; 16],
    group_id: [u8; 16],
    permit_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(probe_result: Result<HostingStorageSnapshot, HostingStorageProbeError>) -> Fixture {
    let dir = temp_dir("hosting-capacity-health");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let now = SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000);
    let clock = Arc::new(TestClock::new(now));
    let bindings = JsonBindingRepository::from_data_dir(&guard);
    let mut binding_store = BindingStore::new();
    binding_store
        .register_pending(
            [0x81; 16],
            [0x82; 16],
            [0x91; 32],
            now,
            now + Duration::from_secs(60),
        )
        .unwrap();
    binding_store
        .activate_after_agree([0x91; 32], now, true)
        .unwrap();
    bindings.save(0, &binding_store).unwrap();
    let probe = TestProbe::new(probe_result);
    let app = AppService::open(
        &guard,
        Arc::new(bindings),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        clock.clone(),
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting.clone(),
    )
    .with_hosting_storage_probe(Arc::new(probe.clone()));
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x21; 16], [0x22; 16]);
    let group_id = [0xc1; 16];
    app.save_group(group_id, 1, &[(operator, [0x91; 32]), (member, [0x92; 32])])
        .unwrap();
    let now_ms = 1_000_000;
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "health-node-1".into(),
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
            operation_id: "health-device-1".into(),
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
            operation_id: "health-group-1".into(),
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
            operation_id: "health-permit-1".into(),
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
        probe,
        operator,
        node_id: node.node_id,
        group_id,
        permit_id: permit.grant_id,
    }
}

fn default_probe() -> Result<HostingStorageSnapshot, HostingStorageProbeError> {
    Ok(HostingStorageSnapshot {
        free_bytes: 1_000_000_000,
        read_only: false,
    })
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn create_active_assignment(fx: &Fixture) -> ([u8; 16], [u8; 16]) {
    let assignment = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "health-assignment-1".into(),
            caller: caller(fx, fx.operator),
            permit_id: fx.permit_id,
        })
        .unwrap();
    let outcome = fx
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "health-acquire-1".into(),
            caller: caller(fx, fx.operator),
            assignment_id: assignment.assignment_id,
            lease_until_ms: 1_060_000,
        })
        .unwrap();
    assert_eq!(outcome.assignment.state, HostingAssignmentState::Active);
    (assignment.assignment_id, outcome.lease.lease_id)
}

fn admission_request(
    fx: &Fixture,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
) -> HostingCapacityAdmissionRequest {
    HostingCapacityAdmissionRequest {
        caller: caller(fx, fx.operator),
        assignment_id,
        lease_id,
        writer_generation: 1,
        reserved_bytes: 2_000,
        worst_case_bytes: 3_000,
        reserve_floor_bytes: 1_000,
    }
}

fn available_node(fx: &Fixture) -> HostNode {
    let mut node = fx.hosting.load_node(fx.node_id).unwrap().unwrap();
    node.state = HostingNodeState::Available;
    node.last_seen_ms = 1_000_000;
    node.revision += 1;
    node.operation_id = "health-node-available".into();
    node.updated_ms = 1_000_000;
    fx.hosting.save_node(&node).unwrap();
    node
}

fn preparing_object(fx: &Fixture, assignment_id: [u8; 16]) -> HostedObject {
    let object = HostedObject {
        object_id: [0x51; 16],
        manifest_id: [0x52; 32],
        final_digest: [0x53; 32],
        size_bytes: 1_024,
        group_id: fx.group_id,
        source_publisher: fx.operator,
        assignment_id,
        state: HostingObjectState::Preparing,
        retention_until_ms: 10_000_000,
        replica_count: 0,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "health-object-prepare".into(),
        created_ms: 1_000_000,
        updated_ms: 1_000_000,
    };
    fx.hosting.save_object(&object).unwrap();
    object
}

fn preparing_replica(fx: &Fixture) -> HostedReplica {
    let replica = HostedReplica {
        replica_id: [0x61; 16],
        object_id: [0x51; 16],
        node_id: fx.node_id,
        storage_ref: "hosting/object/replica".into(),
        bytes_verified: 0,
        state: HostingReplicaState::Preparing,
        verified_at_ms: None,
        revision: 1,
        tenant_id: None,
        operation_id: "health-replica-prepare".into(),
        created_ms: 1_000_000,
        updated_ms: 1_000_000,
    };
    fx.hosting.save_replica(&replica).unwrap();
    replica
}

#[test]
fn capacity_formula_requires_free_bytes_to_cover_reserve_worst_case_and_floor() {
    let budget = HostingCapacityBudget {
        free_bytes: 6_000,
        reserved_bytes: 2_000,
        worst_case_bytes: 3_000,
        reserve_floor_bytes: 1_000,
        quota_bytes: 4_000,
        used_bytes: 1_000,
    };
    assert!(check_hosting_capacity(budget).is_ok());
    assert_eq!(
        check_hosting_capacity(HostingCapacityBudget {
            free_bytes: 5_999,
            ..budget
        }),
        Err(HostingCapacityDenial::StorageInsufficient)
    );
    assert_eq!(
        check_hosting_capacity(HostingCapacityBudget {
            free_bytes: u64::MAX,
            reserved_bytes: u64::MAX,
            worst_case_bytes: 1,
            ..budget
        }),
        Err(HostingCapacityDenial::StorageInsufficient)
    );
    assert_eq!(
        check_hosting_capacity(HostingCapacityBudget {
            used_bytes: 3_000,
            worst_case_bytes: 1_001,
            ..budget
        }),
        Err(HostingCapacityDenial::QuotaInsufficient)
    );
}

#[test]
fn capacity_admission_rejects_enospc_read_only_quota_overflow_and_revocation() {
    let fx = fixture(default_probe());
    let (assignment_id, lease_id) = create_active_assignment(&fx);

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: 6_000,
        read_only: false,
    }));
    let admitted = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap();
    assert_eq!(admitted.free_bytes, 6_000);
    assert_eq!(admitted.reserved_bytes, 2_000);
    assert_eq!(admitted.worst_case_bytes, 3_000);
    assert_eq!(admitted.reserve_floor_bytes, 1_000);
    assert_eq!(admitted.quota_bytes, 4_000);
    assert_eq!(admitted.remaining_quota_bytes, 4_000);

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: 5_999,
        read_only: false,
    }));
    let insufficient = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(insufficient.code, "HOSTING_CAPACITY_INSUFFICIENT");

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: u64::MAX,
        read_only: false,
    }));
    let mut overflow = admission_request(&fx, assignment_id, lease_id);
    overflow.reserved_bytes = u64::MAX;
    let overflow_error = fx.app.admit_hosting_capacity(&overflow).unwrap_err();
    assert_eq!(overflow_error.code, "HOSTING_CAPACITY_INSUFFICIENT");

    let mut quota = admission_request(&fx, assignment_id, lease_id);
    quota.worst_case_bytes = 4_001;
    let quota_error = fx.app.admit_hosting_capacity(&quota).unwrap_err();
    assert_eq!(quota_error.code, "HOSTING_QUOTA_EXCEEDED");

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: 1_000_000,
        read_only: true,
    }));
    let read_only = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(read_only.code, "HOSTING_STORAGE_READ_ONLY");

    fx.probe.set(Err(HostingStorageProbeError::Full));
    let full = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(full.code, "HOSTING_STORAGE_ENOSPC");

    fx.probe
        .set(Err(HostingStorageProbeError::PermissionDenied));
    let denied = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(denied.code, "HOSTING_STORAGE_PERMISSION_DENIED");

    fx.probe.set(Err(HostingStorageProbeError::Unavailable));
    let unavailable = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(unavailable.code, "HOSTING_STORAGE_UNAVAILABLE");

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: 1_000_000,
        read_only: false,
    }));
    let outsider = Subject::new([0x31; 16], [0x32; 16]);
    let nonmember = fx
        .app
        .admit_hosting_capacity(&HostingCapacityAdmissionRequest {
            caller: caller(&fx, outsider),
            ..admission_request(&fx, assignment_id, lease_id)
        })
        .unwrap_err();
    assert_eq!(nonmember.code, "HOSTING_NOT_AUTHORIZED");

    let stale = fx
        .app
        .admit_hosting_capacity(&HostingCapacityAdmissionRequest {
            writer_generation: 2,
            ..admission_request(&fx, assignment_id, lease_id)
        })
        .unwrap_err();
    assert_eq!(stale.code, "HOSTING_GENERATION_STALE");

    let mut node = available_node(&fx);
    node.state = HostingNodeState::Unavailable;
    node.revision += 1;
    node.operation_id = "health-node-unavailable".into();
    node.updated_ms = 1_000_001;
    fx.hosting.save_node(&node).unwrap();
    let node_unavailable = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(node_unavailable.code, "HOSTING_NODE_UNAVAILABLE");

    fx.clock.advance(Duration::from_millis(100_000));
    let mut node = fx.hosting.load_node(fx.node_id).unwrap().unwrap();
    node.state = HostingNodeState::Available;
    node.revision += 1;
    node.operation_id = "health-node-restored".into();
    node.updated_ms = 1_100_000;
    fx.hosting.save_node(&node).unwrap();
    let expired = fx
        .app
        .admit_hosting_capacity(&admission_request(&fx, assignment_id, lease_id))
        .unwrap_err();
    assert_eq!(expired.code, "HOSTING_LEASE_EXPIRED");
}

#[test]
fn hosting_health_is_dynamic_honest_and_never_claims_unverified_or_unreachable_state() {
    let fx = fixture(default_probe());

    let empty = fx.app.hosting_health().unwrap();
    assert!(!empty.available);
    assert_eq!(empty.state, HostingProjectionState::Unavailable);
    assert_eq!(empty.reason_code, "HOSTING_NOT_CONFIGURED");
    assert!(empty
        .missing
        .iter()
        .any(|item| item == "HOSTING_NOT_CONFIGURED"));
    assert!(empty.items.is_empty());
    for key in HEALTH_CHECKS {
        let check = empty.checks.get(key).unwrap();
        assert_eq!(check.state, HostingHealthState::Unavailable, "{key}");
        assert_eq!(check.reason_code, "HOSTING_NOT_CONFIGURED", "{key}");
    }

    let (assignment_id, lease_id) = create_active_assignment(&fx);
    let preparing = preparing_object(&fx, assignment_id);
    let mut replica = preparing_replica(&fx);
    let projection = fx.app.hosting_health().unwrap();
    let item = projection.items.first().unwrap();
    assert_eq!(item.assignment_id, assignment_id);
    assert_eq!(item.lease_id, Some(lease_id));
    assert_eq!(item.health, HostingHealthState::Degraded);
    assert!(!item.available);
    assert_eq!(item.checks["discovery"].state, HostingHealthState::Healthy);
    assert_eq!(
        item.checks["reachability"].state,
        HostingHealthState::Unknown
    );
    assert_eq!(item.checks["trust"].state, HostingHealthState::Healthy);
    assert_eq!(
        item.checks["device_allow"].state,
        HostingHealthState::Healthy
    );
    assert_eq!(
        item.checks["group_delegation"].state,
        HostingHealthState::Healthy
    );
    assert_eq!(item.checks["capacity"].state, HostingHealthState::Healthy);
    assert_eq!(item.checks["capacity"].free_bytes, Some(1_000_000_000));
    assert_eq!(
        item.checks["replica_verification"].state,
        HostingHealthState::Degraded
    );
    assert_eq!(
        item.checks["replica_verification"].reason_code,
        "HOSTING_REPLICA_UNVERIFIED"
    );
    assert_eq!(
        item.checks["retrieval_path"].state,
        HostingHealthState::Unknown
    );
    assert_eq!(
        item.checks["retrieval_path"].reason_code,
        "HOSTING_RETRIEVAL_NOT_VERIFIED"
    );
    assert!(!projection.available);
    assert_eq!(projection.state, HostingProjectionState::Degraded);

    available_node(&fx);
    let mut hosted = preparing.clone();
    hosted.state = HostingObjectState::Published;
    hosted.replica_count = 1;
    hosted.verified_at_ms = Some(1_000_000);
    hosted.revision = 2;
    hosted.operation_id = "health-object-publish".into();
    hosted.updated_ms = 1_000_000;
    fx.hosting.save_object(&hosted).unwrap();
    replica.state = HostingReplicaState::Verified;
    replica.bytes_verified = hosted.size_bytes;
    replica.verified_at_ms = Some(1_000_000);
    replica.revision = 2;
    replica.operation_id = "health-replica-verify".into();
    replica.updated_ms = 1_000_000;
    fx.hosting.save_replica(&replica).unwrap();
    let healthy = fx.app.hosting_health().unwrap();
    assert!(healthy.available, "{healthy:?}");
    assert_eq!(healthy.state, HostingProjectionState::Available);
    assert_eq!(healthy.reason_code, "HOSTING_READY");
    assert!(healthy.missing.is_empty());
    let item = healthy.items.first().unwrap();
    assert!(item.available);
    assert_eq!(item.health, HostingHealthState::Healthy);
    for key in HEALTH_CHECKS {
        assert_eq!(
            item.checks[key].state,
            HostingHealthState::Healthy,
            "{key}: {:?}",
            item.checks[key]
        );
    }

    // Present a verified-looking replica that is no longer verified: never healthy.
    replica.state = HostingReplicaState::Degraded;
    replica.verified_at_ms = None;
    replica.revision = 3;
    replica.operation_id = "health-replica-degrade".into();
    replica.updated_ms = 1_000_001;
    fx.hosting.save_replica(&replica).unwrap();
    let unverified = fx.app.hosting_health().unwrap();
    assert!(!unverified.available);
    let item = unverified.items.first().unwrap();
    assert_ne!(item.health, HostingHealthState::Healthy);
    assert_eq!(
        item.checks["replica_verification"].state,
        HostingHealthState::Degraded
    );
    assert_eq!(
        item.checks["replica_verification"].reason_code,
        "HOSTING_REPLICA_UNVERIFIED"
    );
    assert_eq!(
        item.checks["retrieval_path"].state,
        HostingHealthState::Unavailable
    );
    assert_eq!(
        item.checks["retrieval_path"].reason_code,
        "HOSTING_REPLICA_UNVERIFIED"
    );
    assert!(unverified
        .missing
        .iter()
        .any(|reason| reason == "HOSTING_REPLICA_UNVERIFIED"));

    // Restore verification, then make the source node unreachable.
    replica.state = HostingReplicaState::Verified;
    replica.verified_at_ms = Some(1_000_000);
    replica.revision = 4;
    replica.operation_id = "health-replica-restore".into();
    replica.updated_ms = 1_000_002;
    fx.hosting.save_replica(&replica).unwrap();
    let mut node = fx.hosting.load_node(fx.node_id).unwrap().unwrap();
    node.state = HostingNodeState::Unavailable;
    node.revision += 1;
    node.operation_id = "health-node-offline".into();
    node.updated_ms = 1_000_003;
    fx.hosting.save_node(&node).unwrap();
    let unreachable = fx.app.hosting_health().unwrap();
    assert!(!unreachable.available);
    let item = unreachable.items.first().unwrap();
    assert_eq!(
        item.checks["reachability"].state,
        HostingHealthState::Unavailable
    );
    assert_eq!(
        item.checks["reachability"].reason_code,
        "HOSTING_NODE_UNAVAILABLE"
    );
    assert_eq!(
        item.checks["retrieval_path"].state,
        HostingHealthState::Unavailable
    );
    assert_eq!(
        item.checks["retrieval_path"].reason_code,
        "HOSTING_SOURCE_UNREACHABLE"
    );
    assert!(!item.checks["capacity"]
        .state
        .eq(&HostingHealthState::Unavailable));

    fx.probe.set(Ok(HostingStorageSnapshot {
        free_bytes: 1_000_000,
        read_only: true,
    }));
    let read_only = fx.app.hosting_health().unwrap();
    let item = read_only.items.first().unwrap();
    assert_eq!(
        item.checks["capacity"].state,
        HostingHealthState::Unavailable
    );
    assert_eq!(
        item.checks["capacity"].reason_code,
        "HOSTING_STORAGE_READ_ONLY"
    );
    assert!(!read_only.available);

    fx.probe.set(Err(HostingStorageProbeError::Full));
    let full = fx.app.hosting_health().unwrap();
    let item = full.items.first().unwrap();
    assert_eq!(
        item.checks["capacity"].state,
        HostingHealthState::Unavailable
    );
    assert_eq!(
        item.checks["capacity"].reason_code,
        "HOSTING_STORAGE_ENOSPC"
    );
    assert!(!full.available);
}

#[test]
fn system_storage_probe_reports_real_free_bytes_and_read_only_directory() {
    let dir = temp_dir("hosting-system-probe");
    let probe = SystemHostingStorageProbe;
    let snapshot = probe.probe(&dir).unwrap();
    assert!(!snapshot.read_only);
    assert!(snapshot.free_bytes > 0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let read_only = probe.probe(&dir).unwrap();
        assert!(read_only.read_only);
        assert_eq!(read_only.free_bytes, 0);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
