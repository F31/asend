use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingContributionEnableRequest,
    HostingContributionUploadRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingNodeRegisterRequest,
    HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingContributionState, HostingEventKind, HostingObjectState, HostingProviderKind,
    HostingRepository, HostingTenantScope, Subject,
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

    fn set_ms(&self, ms: u64) {
        *self.now.lock().unwrap() = SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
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
    _operator: Subject,
    member: Subject,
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
            operation_id: format!("{name}-node"),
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
    // Device/group outlive the permit bound: the effective contribution expiry
    // must respect the narrowest active grant (the runtime permit).
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: format!("{name}-device"),
            caller,
            node_id: node.node_id,
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 500_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: format!("{name}-group"),
            caller,
            node_id: node.node_id,
            group_id,
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 500_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: format!("{name}-permit"),
            caller,
            node_id: node.node_id,
            group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 300_000,
        })
        .unwrap();
    let assignment = app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: format!("{name}-assignment"),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("{name}-lease"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 1_500_000,
        })
        .unwrap();
    let source = dir.join("bounds-source.bin");
    std::fs::write(&source, b"contribution expiry bound hosted bytes").unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: format!("{name}-import"),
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
        _operator: operator,
        member,
        object_id: object.object_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

#[test]
fn contribution_expiry_cannot_outlive_the_narrowest_active_grant_and_expires_at_the_boundary() {
    let fx = fixture("hosting-contribution-bounds");
    // Object retention reaches 1_500_000 and assignment retention reaches
    // 2_000_000, but the runtime permit (narrowest active grant) ends at
    // 1_300_000. Contribution expiry must not promise beyond that authority.
    let too_long = fx
        .app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: "bounds-enable-too-long".into(),
            caller: caller(&fx, fx.member),
            object_id: fx.object_id,
            device_owner_consent: true,
            max_bandwidth_bps: 100_000,
            expires_at_ms: 1_300_001,
        })
        .unwrap_err();
    assert_eq!(too_long.code, "HOSTING_RETENTION_EXCEEDED");
    assert!(fx
        .hosting
        .list_contributions(HostingTenantScope::SelfHosted, None)
        .unwrap()
        .is_empty());
    assert!(!fx
        .app
        .hosting_events(200)
        .unwrap()
        .iter()
        .any(|event| event.kind == HostingEventKind::ContributionUpdated));

    let enable = HostingContributionEnableRequest {
        operation_id: "bounds-enable-at-limit".into(),
        caller: caller(&fx, fx.member),
        object_id: fx.object_id,
        device_owner_consent: true,
        max_bandwidth_bps: 100_000,
        expires_at_ms: 1_300_000,
    };
    let contribution = fx.app.enable_hosting_contribution(&enable).unwrap();
    assert_eq!(contribution.state, HostingContributionState::Active);
    assert_eq!(contribution.expires_at_ms, 1_300_000);
    let uploaded = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "bounds-upload-before-limit".into(),
            caller: caller(&fx, fx.member),
            contribution_id: contribution.contribution_id,
            bytes: 32,
        })
        .unwrap();
    assert_eq!(uploaded.uploaded_bytes, 32);

    // At/after the shared grant+contribution boundary, the next upload
    // converges the record to EXPIRED instead of reporting a fake Active
    // contribution or a stale grant-only error.
    fx.clock.set_ms(1_300_000);
    let expired = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "bounds-upload-after-limit".into(),
            caller: caller(&fx, fx.member),
            contribution_id: contribution.contribution_id,
            bytes: 1,
        })
        .unwrap_err();
    assert_eq!(expired.code, "HOSTING_CONTRIBUTION_EXPIRED");
    let stored = fx
        .hosting
        .load_contribution(contribution.contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.state, HostingContributionState::Expired);
    assert_eq!(stored.uploaded_bytes, 32);
}
