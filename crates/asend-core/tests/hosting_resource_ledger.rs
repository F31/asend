use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCapacityAdmissionRequest, HostingCleanupRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingObjectRetrieveRequest, HostingPermitRequest,
    OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    hosting_resource_ledger_id, Clock, HostingAssignmentState, HostingProviderKind,
    HostingRepository, HostingResourceLedger, HostingResourceScope, Subject,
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

    fn rewind(&self, duration: Duration) {
        let mut now = self.now.lock().unwrap();
        *now -= duration;
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }
}

struct Fixture {
    dir: PathBuf,
    guard: DataDir,
    app: AppService,
    hosting: Arc<HostingManager>,
    clock: Arc<TestClock>,
    operator: Subject,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
    device_grant_id: [u8; 16],
    group_grant_id: [u8; 16],
    permit_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn caller(&self) -> asend_core::app::CallerContext {
        self.app.caller(CallerKind::Desktop, self.operator).unwrap()
    }

    fn source(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn import(&self, operation_id: &str, source_path: &Path) -> asend_kernel::HostedObject {
        self.app
            .import_hosting_file(&HostingFileImportRequest {
                operation_id: operation_id.into(),
                caller: self.caller(),
                assignment_id: self.assignment_id,
                lease_id: self.lease_id,
                writer_generation: 1,
                source_path: source_path.to_path_buf(),
                retention_ms: 500_000,
            })
            .unwrap()
    }

    fn retrieve(&self, object_id: [u8; 16]) -> asend_core::app::HostingRetrieveOutcome {
        self.app
            .retrieve_hosting_object(&HostingObjectRetrieveRequest {
                caller: self.caller(),
                object_id,
            })
            .unwrap()
    }

    fn ledger(&self, scope: HostingResourceScope, scope_id: [u8; 16]) -> HostingResourceLedger {
        self.hosting
            .load_resource_ledger(hosting_resource_ledger_id(scope, scope_id))
            .unwrap()
            .unwrap()
    }

    fn admission(&self, worst_case_bytes: u64) -> asend_core::app::HostingCapacityAdmissionRequest {
        HostingCapacityAdmissionRequest {
            caller: self.caller(),
            assignment_id: self.assignment_id,
            lease_id: self.lease_id,
            writer_generation: 1,
            reserved_bytes: 0,
            worst_case_bytes,
            reserve_floor_bytes: 0,
        }
    }
}

fn fixture(name: &str, storage_limit_bytes: u64, device_bps: u64, group_bps: u64) -> Fixture {
    let dir = temp_dir(name);
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let now = SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000);
    let clock = Arc::new(TestClock::new(now));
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
            operation_id: format!("{name}-node-1"),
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
            operation_id: format!("{name}-device-1"),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes,
            bandwidth_limit_bps: device_bps,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: format!("{name}-group-1"),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes,
            bandwidth_limit_bps: group_bps,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: format!("{name}-permit-1"),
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
    let assignment = app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: format!("{name}-assignment-1"),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("{name}-lease-1"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 500_000,
        })
        .unwrap();
    assert_eq!(lease.assignment.state, HostingAssignmentState::Active);
    Fixture {
        dir,
        guard,
        app,
        hosting,
        clock,
        operator,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        permit_id: permit.grant_id,
    }
}

#[test]
fn nd42_storage_resource_ledger_tracks_used_bytes_enforces_quota_and_reclaims_after_cleanup() {
    let fx = fixture("hosting-ledger-storage", 64, 1_000_000, 1_000_000);
    let first = fx.source("first.bin", &[0x41; 40]);
    let imported = fx.import("ledger-import-1", &first);
    // Wall-clock drift between retries must not turn an idempotent import replay
    // into an OPERATION_CONFLICT or allow a different retention request.
    fx.clock.rewind(Duration::from_millis(500));
    let replay = fx.import("ledger-import-1", &first);
    assert_eq!(replay.object_id, imported.object_id);
    fx.clock.advance(Duration::from_millis(500));
    let health = fx.app.hosting_health().unwrap();
    let item = health.items.first().unwrap();
    assert_eq!(item.used_bytes, 40);
    let ledger = fx.ledger(HostingResourceScope::AssignmentStorage, fx.assignment_id);
    assert_eq!(ledger.used_bytes, 40);
    assert_eq!(ledger.tenant_id, None);

    let replay_ledger = fx
        .app
        .admit_hosting_capacity(&fx.admission(25))
        .unwrap_err();
    assert_eq!(replay_ledger.code, "HOSTING_QUOTA_EXCEEDED");
    let admitted = fx.app.admit_hosting_capacity(&fx.admission(24)).unwrap();
    assert_eq!(admitted.used_bytes, 40);
    assert_eq!(admitted.remaining_quota_bytes, 24);

    let second = fx.source("second.bin", &[0x42; 20]);
    let second_object = fx.import("ledger-import-2", &second);
    let item = fx.app.hosting_health().unwrap().items[0].clone();
    assert_eq!(item.used_bytes, 60);
    assert_eq!(
        fx.ledger(HostingResourceScope::AssignmentStorage, fx.assignment_id)
            .used_bytes,
        60
    );

    // A stale ledger (simulating a crash between durable replica and ledger
    // updates) is repaired from the authoritative objects/replicas on recovery.
    let ledger_id =
        hosting_resource_ledger_id(HostingResourceScope::AssignmentStorage, fx.assignment_id);
    let current = fx.ledger(HostingResourceScope::AssignmentStorage, fx.assignment_id);
    let stale = HostingResourceLedger {
        used_bytes: 0,
        revision: current.revision + 1,
        updated_ms: current.updated_ms + 1,
        ..current.clone()
    };
    fx.hosting.save_resource_ledger(&stale).unwrap();
    fx.app.recover_hosting_state().unwrap();
    let repaired = fx.hosting.load_resource_ledger(ledger_id).unwrap().unwrap();
    assert_eq!(repaired.used_bytes, 60);
    assert_eq!(repaired.revision, stale.revision + 1);

    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    fx.app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "ledger-revoke-assignment".into(),
            caller: fx.caller(),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    fx.app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "ledger-cleanup-assignment".into(),
            caller: fx.caller(),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    let reclaimed = fx.ledger(HostingResourceScope::AssignmentStorage, fx.assignment_id);
    assert_eq!(reclaimed.used_bytes, 0);
    let item = fx.app.hosting_health().unwrap().items[0].clone();
    assert_eq!(item.used_bytes, 0);
    let _ = second_object;
}

#[test]
fn nd42_bandwidth_resource_ledger_limits_retrieval_persists_across_restart_and_resets_by_window() {
    // Device allows 160 bps (20 bytes/s); group/permit only allow 80 bps
    // (10 bytes/s). The 8-byte object consumes 8 bytes of each ledger.
    let fx = fixture("hosting-ledger-bandwidth", 4096, 160, 80);
    let source = fx.source("bandwidth.bin", b"12345678");
    let object = fx.import("bandwidth-import-1", &source);

    let first = fx.retrieve(object.object_id);
    assert_eq!(first.delivered_bytes, 8);
    assert!(!first.member_saved);
    for (scope, scope_id, expected) in [
        (HostingResourceScope::GrantBandwidth, fx.device_grant_id, 8),
        (HostingResourceScope::GrantBandwidth, fx.group_grant_id, 8),
        (HostingResourceScope::GrantBandwidth, fx.permit_id, 8),
    ] {
        let ledger = fx.ledger(scope, scope_id);
        assert_eq!(ledger.used_bytes, expected);
        assert_eq!(ledger.window_started_ms, 1_000_000);
    }

    let exceeded = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: fx.caller(),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(exceeded.code, "HOSTING_BANDWIDTH_LIMIT_EXCEEDED");
    assert_eq!(
        fx.ledger(HostingResourceScope::GrantBandwidth, fx.group_grant_id)
            .used_bytes,
        8
    );
    assert_eq!(
        fx.ledger(HostingResourceScope::GrantBandwidth, fx.group_grant_id)
            .window_started_ms,
        1_000_000
    );

    // Reopen the SQLite adapter as a new process would: the consumed ledger
    // must still deny the second retrieval in the same window.
    let reopened_hosting = Arc::new(HostingManager::open(&fx.dir.join("hosting.sqlite")).unwrap());
    let reopened_app = AppService::open(
        &fx.guard,
        Arc::new(JsonBindingRepository::from_data_dir(&fx.guard)),
        Arc::new(OperationRepository::from_data_dir(
            &fx.guard,
            OPERATIONS_FILE,
        )),
        fx.clock.clone(),
        Arc::new(SqliteMessageStoreFactory::new(fx.guard.root())),
        Arc::new(SqliteTransferFactory::new(fx.guard.root())),
        reopened_hosting,
    );
    let after_reopen = reopened_app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: fx.caller(),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(after_reopen.code, "HOSTING_BANDWIDTH_LIMIT_EXCEEDED");

    fx.clock.advance(Duration::from_millis(1_000));
    let next_window = fx.retrieve(object.object_id);
    assert_eq!(next_window.delivered_bytes, 8);
    let reset = fx.ledger(HostingResourceScope::GrantBandwidth, fx.group_grant_id);
    assert_eq!(reset.used_bytes, 8);
    assert_eq!(reset.window_started_ms, 1_001_000);

    // Wall-clock rollback must not grant a fresh traffic window.
    fx.clock.rewind(Duration::from_millis(500));
    let rollback = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: fx.caller(),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(rollback.code, "HOSTING_BANDWIDTH_WINDOW_INVALID");
    let unchanged = fx.ledger(HostingResourceScope::GrantBandwidth, fx.group_grant_id);
    assert_eq!(unchanged.used_bytes, 8);
    assert_eq!(unchanged.window_started_ms, 1_001_000);
    let events = fx.app.hosting_events(200).unwrap();
    assert!(!events.iter().any(|event| event.result_code == "SAVED"));
}
