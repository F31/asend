use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingContributionEnableRequest,
    HostingContributionStopRequest, HostingContributionUploadRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingLocalSaveRequest, HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::HostingPlatformConfig;
use asend_kernel::{
    Clock, HostingContributionState, HostingObjectState, HostingProviderKind, HostingRepository,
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
    guard: DataDir,
    app: AppService,
    hosting: Arc<HostingManager>,
    operator: Subject,
    member: Subject,
    service: Subject,
    tenant: [u8; 16],
    group_id: [u8; 16],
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
    let tenant = [0xa1; 16];
    let service = Subject::new([0x51; 16], [0x52; 16]);
    let app = AppService::open(
        &guard,
        Arc::new(JsonBindingRepository::from_data_dir(&guard)),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        clock,
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting.clone(),
    )
    .with_hosting_platform_config(
        HostingPlatformConfig::explicit(tenant, service, "local-platform").unwrap(),
    );
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x21; 16], [0x22; 16]);
    let group_id = [0xc1; 16];
    app.save_group(group_id, 1, &[(operator, [0x91; 32]), (member, [0x92; 32])])
        .unwrap();
    Fixture {
        dir,
        guard,
        app,
        hosting,
        operator,
        member,
        service,
        tenant,
        group_id,
    }
}

struct Chain {
    object_id: [u8; 16],
    assignment_id: [u8; 16],
    contribution_id: [u8; 16],
    size_bytes: u64,
}

#[allow(clippy::too_many_arguments)]
fn setup_chain(
    app: &AppService,
    dir: &Path,
    operator: Subject,
    member: Subject,
    group_id: [u8; 16],
    prefix: &str,
    provider_kind: HostingProviderKind,
    tenant_id: Option<[u8; 16]>,
    service_subject: Subject,
    source_bytes: &[u8],
) -> Chain {
    let now_ms = app.now_ms();
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let source = dir.join(format!("{prefix}-source.bin"));
    std::fs::write(&source, source_bytes).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: format!("{prefix}-node"),
            caller,
            endpoint_id: [0x91; 32],
            service_subject,
            provider_kind,
            tenant_id,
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
            operation_id: format!("{prefix}-device"),
            caller,
            node_id: node.node_id,
            actions: actions.clone(),
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 2_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: format!("{prefix}-group"),
            caller,
            node_id: node.node_id,
            group_id,
            actions: actions.clone(),
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 2_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: format!("{prefix}-permit"),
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
            operation_id: format!("{prefix}-assignment"),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("{prefix}-lease"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 1_500_000,
        })
        .unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: format!("{prefix}-import"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: 1,
            source_path: source,
            retention_ms: 500_000,
        })
        .unwrap();
    assert_eq!(object.state, HostingObjectState::Published);
    let member_caller = app.caller(CallerKind::Desktop, member).unwrap();
    let contribution = app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: format!("{prefix}-contribution"),
            caller: member_caller,
            object_id: object.object_id,
            device_owner_consent: true,
            max_bandwidth_bps: 100_000,
            expires_at_ms: now_ms + 200_000,
        })
        .unwrap();
    assert_eq!(contribution.state, HostingContributionState::Active);
    let uploaded = app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: format!("{prefix}-upload"),
            caller: member_caller,
            contribution_id: contribution.contribution_id,
            bytes: 20,
        })
        .unwrap();
    assert_eq!(uploaded.uploaded_bytes, 20);
    Chain {
        object_id: object.object_id,
        assignment_id: assignment.assignment_id,
        contribution_id: contribution.contribution_id,
        size_bytes: object.size_bytes,
    }
}

#[test]
fn platform_ops_and_self_hosted_workspace_stay_tenant_isolated_and_service_cannot_use_files101_actions(
) {
    let fx = fixture("hosting-platform-workspace");
    let platform_bytes = b"platform tenant public bytes";
    let self_hosted_bytes = b"self hosted public bytes";
    let platform = setup_chain(
        &fx.app,
        &fx.dir,
        fx.operator,
        fx.member,
        fx.group_id,
        "platform",
        HostingProviderKind::Platform,
        Some(fx.tenant),
        fx.service,
        platform_bytes,
    );
    let self_hosted = setup_chain(
        &fx.app,
        &fx.dir,
        fx.operator,
        fx.member,
        fx.group_id,
        "selfhosted",
        HostingProviderKind::SelfHosted,
        None,
        Subject::new([0xa3; 16], [0xa4; 16]),
        self_hosted_bytes,
    );

    let service_caller = fx.app.caller(CallerKind::Desktop, fx.service).unwrap();
    let snapshot = fx
        .app
        .hosting_platform_ops_snapshot(&service_caller, fx.tenant, 100)
        .unwrap();
    assert_eq!(snapshot.objects.len(), 1, "{snapshot:?}");
    let object = &snapshot.objects[0];
    assert_eq!(object.object_id, platform.object_id);
    assert_eq!(object.assignment_id, platform.assignment_id);
    assert_eq!(object.group_id, fx.group_id);
    assert_eq!(object.state, HostingObjectState::Published);
    assert_eq!(object.size_bytes, platform.size_bytes);
    assert_eq!(object.replica_count, 1);
    assert_ne!(object.object_id, self_hosted.object_id);
    assert_eq!(snapshot.contributions.len(), 1, "{snapshot:?}");
    let contribution = &snapshot.contributions[0];
    assert_eq!(contribution.contribution_id, platform.contribution_id);
    assert_eq!(contribution.object_id, platform.object_id);
    assert_eq!(contribution.uploaded_bytes, 20);
    assert_eq!(contribution.state, HostingContributionState::Active);
    assert_ne!(contribution.contribution_id, self_hosted.contribution_id);
    assert!(!snapshot.content_bytes_accessible);
    assert!(!snapshot.bypasses_user_grants);
    assert!(!snapshot.force_takeover_enabled);

    let workspace = fx.app.hosting_workspace().unwrap();
    assert_eq!(workspace.objects.len(), 1, "{workspace:?}");
    assert_eq!(workspace.objects[0].object_id, self_hosted.object_id);
    assert_ne!(workspace.objects[0].object_id, platform.object_id);
    assert_eq!(workspace.contributions.len(), 1, "{workspace:?}");
    assert_eq!(
        workspace.contributions[0].contribution_id,
        self_hosted.contribution_id
    );
    assert_ne!(
        workspace.contributions[0].contribution_id,
        platform.contribution_id
    );

    // The platform service subject remains forbidden from member/owner files101 actions.
    assert_eq!(
        fx.app
            .save_hosting_object_local(&HostingLocalSaveRequest {
                operation_id: "service-save".into(),
                caller: service_caller,
                object_id: platform.object_id,
                file_name: "blocked.bin".into(),
                conversation_id: None,
            })
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    assert_eq!(
        fx.app
            .enable_hosting_contribution(&HostingContributionEnableRequest {
                operation_id: "service-enable".into(),
                caller: service_caller,
                object_id: platform.object_id,
                device_owner_consent: true,
                max_bandwidth_bps: 1000,
                expires_at_ms: fx.app.now_ms() + 100_000,
            })
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    assert_eq!(
        fx.app
            .record_hosting_contribution_upload(&HostingContributionUploadRequest {
                operation_id: "service-upload".into(),
                caller: service_caller,
                contribution_id: platform.contribution_id,
                bytes: 1,
            })
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    assert_eq!(
        fx.app
            .stop_hosting_contribution(&HostingContributionStopRequest {
                operation_id: "service-stop".into(),
                caller: service_caller,
                contribution_id: platform.contribution_id,
                expected_revision: 2,
            })
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    let stored = fx
        .hosting
        .load_contribution(platform.contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.uploaded_bytes, 20);
    assert_eq!(stored.state, HostingContributionState::Active);
    let _ = fx.guard;
    let _ = fx.app.hosting_events(200).unwrap();
}
