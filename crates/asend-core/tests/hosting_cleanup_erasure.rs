use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingLocalSaveRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::HOSTING_CONTENT_DIR;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingObjectState, HostingProviderKind, HostingRepository,
    Subject,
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
    operator: Subject,
    member: Subject,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = temp_dir(name);
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000),
    ));
    let app = AppService::open(
        &guard,
        Arc::new(JsonBindingRepository::from_data_dir(&guard)),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        clock,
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
    let actions = vec![
        "storage".to_string(),
        "retrieve".to_string(),
        "contribute".to_string(),
    ];
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: format!("{name}-device-1"),
            caller,
            node_id: node.node_id,
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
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
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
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
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        operator,
        member,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn import_object(fx: &Fixture, name: &str, bytes: &[u8]) -> (asend_kernel::HostedObject, PathBuf) {
    let source = fx.dir.join(format!("{name}-source.bin"));
    std::fs::write(&source, bytes).unwrap();
    let object = fx
        .app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: format!("{name}-import"),
            caller: caller(fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source.clone(),
            retention_ms: 500_000,
        })
        .unwrap();
    assert_eq!(object.state, HostingObjectState::Published);
    let replicas = fx
        .hosting
        .list_replicas(
            asend_kernel::HostingTenantScope::SelfHosted,
            Some(object.object_id),
        )
        .unwrap();
    assert_eq!(replicas.len(), 1);
    let hosted_path = fx
        .dir
        .join(HOSTING_CONTENT_DIR)
        .join(&replicas[0].storage_ref);
    assert_eq!(std::fs::read(&hosted_path).unwrap(), bytes);
    (object, hosted_path)
}

fn revoke_assignment(fx: &Fixture) {
    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    let revoked = fx
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "cleanup-revoke-assignment".into(),
            caller: caller(fx, fx.operator),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingAssignmentState::Revoked);
}

#[test]
fn cleanup_erases_controlled_hosted_bytes_but_preserves_user_local_copies() {
    let fx = fixture("hosting-cleanup-erasure");
    let bytes = b"controlled hosted bytes to erase";
    let (object, hosted_path) = import_object(&fx, "cleanup-erasure", bytes);
    let source = fx.dir.join("cleanup-erasure-source.bin");
    let saved = fx
        .app
        .save_hosting_object_local(&HostingLocalSaveRequest {
            operation_id: "cleanup-erasure-save".into(),
            caller: caller(&fx, fx.member),
            object_id: object.object_id,
            file_name: "member-copy.bin".into(),
            conversation_id: None,
        })
        .unwrap();
    assert_eq!(saved.state, "SAVED");
    let saved_path = fx.dir.join("files").join("output").join("member-copy.bin");
    assert_eq!(std::fs::read(&saved_path).unwrap(), bytes);

    revoke_assignment(&fx);
    let cleanup = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "cleanup-erasure-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup.assignment.state, HostingAssignmentState::Revoked);
    assert_eq!(cleanup.objects_stopped, 1);
    assert_eq!(cleanup.replicas_marked_removed, 1);
    assert_eq!(cleanup.controlled_replicas_erased, 1);
    assert!(!cleanup.complete);
    assert!(!cleanup.user_local_copies_removed);
    assert_eq!(
        cleanup.remaining_obligations,
        vec!["USER_LOCAL_COPIES_NOT_VERIFIED".to_string()]
    );
    assert!(
        !hosted_path.exists(),
        "controlled hosted bytes must be erased from hosting-objects"
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(std::fs::read(&saved_path).unwrap(), bytes);
    assert_eq!(
        fx.hosting
            .load_object(object.object_id)
            .unwrap()
            .unwrap()
            .state,
        HostingObjectState::Revoked
    );

    let events_before_replay = fx.app.hosting_events(200).unwrap().len();
    let replay = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "cleanup-erasure-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(replay.objects_stopped, cleanup.objects_stopped);
    assert_eq!(
        replay.replicas_marked_removed,
        cleanup.replicas_marked_removed
    );
    assert_eq!(
        replay.controlled_replicas_erased,
        cleanup.controlled_replicas_erased
    );
    assert_eq!(replay.remaining_obligations, cleanup.remaining_obligations);
    assert_eq!(
        fx.app.hosting_events(200).unwrap().len(),
        events_before_replay
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(std::fs::read(&saved_path).unwrap(), bytes);
}

#[test]
fn cleanup_reports_controlled_erasure_failure_and_recovers_on_retry() {
    let fx = fixture("hosting-cleanup-erasure-retry");
    let bytes = b"bytes that fail first erase attempt";
    let (_object, hosted_path) = import_object(&fx, "cleanup-erasure-retry", bytes);
    // Replace the hosted file with a directory so the real local remove_file
    // fails with an IO error, while metadata cleanup still proceeds.
    std::fs::remove_file(&hosted_path).unwrap();
    std::fs::create_dir(&hosted_path).unwrap();
    revoke_assignment(&fx);

    let failed = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "cleanup-erasure-retry-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(failed.controlled_replicas_erased, 0);
    assert!(!failed.complete);
    assert!(!failed.user_local_copies_removed);
    assert!(failed
        .remaining_obligations
        .iter()
        .any(|item| item == "USER_LOCAL_COPIES_NOT_VERIFIED"));
    assert!(failed
        .remaining_obligations
        .iter()
        .any(|item| item == "CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED"));
    assert!(hosted_path.is_dir());

    std::fs::remove_dir(&hosted_path).unwrap();
    std::fs::write(&hosted_path, bytes).unwrap();
    let retried = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "cleanup-erasure-retry-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(retried.controlled_replicas_erased, 1);
    assert!(!retried.complete);
    assert!(!retried.user_local_copies_removed);
    assert_eq!(
        retried.remaining_obligations,
        vec!["USER_LOCAL_COPIES_NOT_VERIFIED".to_string()]
    );
    assert!(!hosted_path.exists());
}
