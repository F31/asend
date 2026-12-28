use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingContributionEnableRequest, HostingContributionUploadRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGrantRevokeRequest, HostingGroupGrantRequest,
    HostingLeaseAcquireRequest, HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingContributionState, HostingGrantState, HostingLeaseState,
    HostingProviderKind, HostingRepository, Subject,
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
    device_grant_id: [u8; 16],
    permit_id: [u8; 16],
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
    contribution_id: [u8; 16],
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
            expires_at_ms: now_ms + 2_000_000,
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
            expires_at_ms: now_ms + 2_000_000,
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
            expires_at_ms: now_ms + 2_000_000,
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
            lease_until_ms: now_ms + 1_500_000,
        })
        .unwrap();
    let source = dir.join("recovery-source.bin");
    std::fs::write(&source, b"revocation recovery hosted bytes").unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: format!("{name}-import-1"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: 1,
            source_path: source,
            retention_ms: 500_000,
        })
        .unwrap();
    let member_caller = app.caller(CallerKind::Desktop, member).unwrap();
    let contribution = app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: format!("{name}-contribution-1"),
            caller: member_caller,
            object_id: object.object_id,
            device_owner_consent: true,
            max_bandwidth_bps: 100_000,
            expires_at_ms: now_ms + 400_000,
        })
        .unwrap();
    app.record_hosting_contribution_upload(&HostingContributionUploadRequest {
        operation_id: format!("{name}-upload-1"),
        caller: member_caller,
        contribution_id: contribution.contribution_id,
        bytes: 16,
    })
    .unwrap();
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        operator,
        device_grant_id: device.grant_id,
        permit_id: permit.grant_id,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
        contribution_id: contribution.contribution_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

#[test]
fn already_revoked_grant_retry_with_new_operation_still_cascades_children_and_assignment() {
    let fx = fixture("hosting-recovery-grant-retry");
    let mut grant = fx.hosting.load_grant(fx.device_grant_id).unwrap().unwrap();
    assert_eq!(grant.state, HostingGrantState::Granted);
    // Simulate a crash after the parent grant state was persisted but before
    // runtime permits, assignments, leases and contributions were cascaded.
    grant.state = HostingGrantState::Revoked;
    grant.revision += 1;
    grant.operation_id = "crashed-parent-revoke".into();
    fx.hosting.save_grant(&grant).unwrap();
    assert_eq!(
        fx.hosting.load_grant(fx.permit_id).unwrap().unwrap().state,
        HostingGrantState::Active
    );
    assert_eq!(
        fx.hosting
            .load_assignment(fx.assignment_id)
            .unwrap()
            .unwrap()
            .state,
        HostingAssignmentState::Active
    );

    let retried = fx
        .app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "operator-retry-with-new-operation".into(),
            caller: caller(&fx, fx.operator),
            grant_id: fx.device_grant_id,
            expected_revision: grant.revision,
        })
        .unwrap();
    assert_eq!(retried.state, HostingGrantState::Revoked);
    assert_eq!(retried.revision, grant.revision);
    assert_eq!(
        fx.hosting.load_grant(fx.permit_id).unwrap().unwrap().state,
        HostingGrantState::Revoked
    );
    assert_eq!(
        fx.hosting
            .load_assignment(fx.assignment_id)
            .unwrap()
            .unwrap()
            .state,
        HostingAssignmentState::Revoked
    );
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    let contribution = fx
        .hosting
        .load_contribution(fx.contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Expired);
    assert_eq!(contribution.uploaded_bytes, 16);
}

#[test]
fn already_revoked_assignment_retry_expires_contributions_and_freezes_lease() {
    let fx = fixture("hosting-recovery-assignment-retry");
    let mut assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    assert_eq!(assignment.state, HostingAssignmentState::Active);
    // Simulate a crash after the assignment state was persisted but before its
    // lease was frozen and member contributions were expired.
    assignment.state = HostingAssignmentState::Revoked;
    assignment.revision += 1;
    assignment.operation_id = "crashed-assignment-revoke".into();
    fx.hosting.save_assignment(&assignment).unwrap();
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Held
    );
    assert_eq!(
        fx.hosting
            .load_contribution(fx.contribution_id)
            .unwrap()
            .unwrap()
            .state,
        HostingContributionState::Active
    );

    let retried = fx
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "operator-retry-assignment-new-operation".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    assert_eq!(retried.state, HostingAssignmentState::Revoked);
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    let contribution = fx
        .hosting
        .load_contribution(fx.contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Expired);
    assert_eq!(contribution.uploaded_bytes, 16);
    let events = fx.app.hosting_events(200).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| {
                event.target_id == fx.contribution_id && event.result_code == "CONTRIBUTION_EXPIRED"
            })
            .count(),
        1,
        "{events:?}"
    );
}
