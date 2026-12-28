use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingContributionEnableRequest, HostingContributionStopRequest,
    HostingContributionUploadRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingLocalSaveRequest,
    HostingNodeRegisterRequest, HostingObjectRetrieveRequest, HostingPermitRequest,
    OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::HOSTING_CONTENT_DIR;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingContributionState, HostingEventKind, HostingObjectState,
    HostingProviderKind, HostingRepository, HostingTargetKind, HostingTenantScope, Subject,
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
    member: Subject,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
    object_id: [u8; 16],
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
    let source = dir.join("lifecycle-source.bin");
    std::fs::write(&source, b"contribution lifecycle hosted bytes").unwrap();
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
    assert_eq!(object.state, HostingObjectState::Published);
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator,
        member,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
        object_id: object.object_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn enable_and_upload(fx: &Fixture, expires_at_ms: u64, bytes: u64) -> [u8; 16] {
    let contribution = fx
        .app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: "lifecycle-contribution-enable".into(),
            caller: caller(fx, fx.member),
            object_id: fx.object_id,
            device_owner_consent: true,
            max_bandwidth_bps: 100_000,
            expires_at_ms,
        })
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Active);
    let uploaded = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "lifecycle-contribution-upload".into(),
            caller: caller(fx, fx.member),
            contribution_id: contribution.contribution_id,
            bytes,
        })
        .unwrap();
    assert_eq!(uploaded.uploaded_bytes, bytes);
    assert_eq!(uploaded.revision, 2);
    contribution.contribution_id
}

#[test]
fn contribution_expiry_sweep_marks_expired_keeps_bytes_and_rejects_new_upload_or_stop() {
    let fx = fixture("hosting-contribution-expiry");
    let contribution_id = enable_and_upload(&fx, 1_200_000, 40);
    fx.clock.advance(Duration::from_millis(250_000));

    let sweep = fx.app.expire_hosting_records().unwrap();
    assert_eq!(sweep.expired_contributions, 1);
    assert_eq!(sweep.expired_objects, 0);
    assert_eq!(sweep.expired_assignments, 0);
    let contribution = fx
        .hosting
        .load_contribution(contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Expired);
    assert_eq!(contribution.revision, 3);
    assert_eq!(contribution.uploaded_bytes, 40);
    let workspace = fx.app.hosting_workspace().unwrap();
    assert_eq!(
        workspace.contributions[0].state,
        HostingContributionState::Expired
    );
    let events = fx.app.hosting_events(200).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == HostingEventKind::ContributionUpdated
                && event.target_kind == HostingTargetKind::Contribution
                && event.target_id == contribution_id
                && event.result_code == "CONTRIBUTION_EXPIRED")
            .count(),
        1,
        "{events:?}"
    );
    let events_before = events.len();
    let replay = fx.app.expire_hosting_records().unwrap();
    assert_eq!(replay.expired_contributions, 0);
    assert_eq!(fx.app.hosting_events(200).unwrap().len(), events_before);

    let upload = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "lifecycle-upload-after-expiry".into(),
            caller: caller(&fx, fx.member),
            contribution_id,
            bytes: 1,
        })
        .unwrap_err();
    assert_eq!(upload.code, "HOSTING_CONTRIBUTION_EXPIRED");
    let stop = fx
        .app
        .stop_hosting_contribution(&HostingContributionStopRequest {
            operation_id: "lifecycle-stop-after-expiry".into(),
            caller: caller(&fx, fx.member),
            contribution_id,
            expected_revision: 3,
        })
        .unwrap_err();
    assert_eq!(stop.code, "HOSTING_CONTRIBUTION_EXPIRED");
    assert_eq!(
        fx.hosting
            .load_contribution(contribution_id)
            .unwrap()
            .unwrap()
            .uploaded_bytes,
        40
    );
}

#[test]
fn assignment_revocation_expires_contribution_and_preserves_upload_and_local_copies() {
    let fx = fixture("hosting-contribution-revoke");
    // A member local SAVED copy and personal source stay outside hosting cleanup.
    let member_saved = fx
        .app
        .save_hosting_object_local(&HostingLocalSaveRequest {
            operation_id: "lifecycle-member-save".into(),
            caller: caller(&fx, fx.member),
            object_id: fx.object_id,
            file_name: "member-original.bin".into(),
            conversation_id: None,
        })
        .unwrap();
    assert_eq!(member_saved.state, "SAVED");
    let member_original = fx
        .dir
        .join("files")
        .join("output")
        .join("member-original.bin");
    let original_bytes = std::fs::read(&member_original).unwrap();
    let contribution_id = enable_and_upload(&fx, 1_400_000, 64);

    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    assert_eq!(assignment.state, HostingAssignmentState::Active);
    let revoked = fx
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "lifecycle-revoke-assignment".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingAssignmentState::Revoked);
    let contribution = fx
        .hosting
        .load_contribution(contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Expired);
    assert_eq!(contribution.revision, 3);
    assert_eq!(contribution.uploaded_bytes, 64);
    let events = fx.app.hosting_events(200).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == HostingEventKind::ContributionUpdated
                && event.target_id == contribution_id
                && event.result_code == "CONTRIBUTION_EXPIRED")
            .count(),
        1,
        "{events:?}"
    );

    let upload = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "lifecycle-upload-after-revoke".into(),
            caller: caller(&fx, fx.member),
            contribution_id,
            bytes: 1,
        })
        .unwrap_err();
    assert_eq!(upload.code, "HOSTING_CONTRIBUTION_EXPIRED");
    let workspace = fx.app.hosting_workspace().unwrap();
    assert_eq!(
        workspace.contributions[0].state,
        HostingContributionState::Expired
    );
    assert_eq!(workspace.contributions[0].uploaded_bytes, 64);

    let cleanup = fx
        .app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "lifecycle-cleanup".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup.controlled_replicas_erased, 1);
    assert_eq!(std::fs::read(&member_original).unwrap(), original_bytes);
    let after_cleanup = fx
        .hosting
        .load_contribution(contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(after_cleanup.state, HostingContributionState::Expired);
    assert_eq!(after_cleanup.revision, 3);
    assert_eq!(after_cleanup.uploaded_bytes, 64);
    assert_eq!(
        fx.app
            .hosting_events(200)
            .unwrap()
            .iter()
            .filter(|event| event.kind == HostingEventKind::ContributionUpdated
                && event.target_id == contribution_id
                && event.result_code == "CONTRIBUTION_EXPIRED")
            .count(),
        1
    );
    let _ = fx.lease_id;
    fx.clock.advance(Duration::from_millis(1));
}

#[test]
fn degrading_hosted_content_immediately_expires_active_member_contribution() {
    let fx = fixture("hosting-contribution-degrade");
    let contribution_id = enable_and_upload(&fx, 1_400_000, 64);
    let replica = fx
        .hosting
        .list_replicas(HostingTenantScope::SelfHosted, Some(fx.object_id))
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let hosted_path = fx.dir.join(HOSTING_CONTENT_DIR).join(&replica.storage_ref);
    std::fs::remove_file(&hosted_path).unwrap();
    std::fs::create_dir(&hosted_path).unwrap();

    let failed = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: fx.object_id,
        })
        .unwrap_err();
    assert_eq!(failed.code, "HOSTING_CONTENT_READ_FAILED");
    let object = fx.hosting.load_object(fx.object_id).unwrap().unwrap();
    assert_eq!(object.state, HostingObjectState::Degraded);
    let contribution = fx
        .hosting
        .load_contribution(contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Expired);
    assert_eq!(contribution.uploaded_bytes, 64);
    let workspace = fx.app.hosting_workspace().unwrap();
    assert_eq!(
        workspace.contributions[0].state,
        HostingContributionState::Expired
    );
    assert_eq!(workspace.contributions[0].uploaded_bytes, 64);
    let events = fx.app.hosting_events(200).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == HostingEventKind::ContributionUpdated
                && event.target_id == contribution_id
                && event.result_code == "CONTRIBUTION_EXPIRED")
            .count(),
        1,
        "{events:?}"
    );

    let upload = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "lifecycle-upload-after-degrade".into(),
            caller: caller(&fx, fx.member),
            contribution_id,
            bytes: 1,
        })
        .unwrap_err();
    assert_eq!(upload.code, "HOSTING_CONTRIBUTION_EXPIRED");
}
