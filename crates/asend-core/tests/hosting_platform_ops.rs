use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, HostingPlatformAccessAction, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::HostingPlatformConfig;
use asend_kernel::{
    Clock, HostingEventKind, HostingLeaseState, HostingProviderKind, HostingRepository,
    HostingTargetKind, Subject,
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
    hosting: Arc<HostingManager>,
    clock: Arc<TestClock>,
    operator: Subject,
    service: Subject,
    other_service: Subject,
    tenant: [u8; 16],
    other_tenant: [u8; 16],
    group_id: [u8; 16],
    assignment_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn app(&self, config: HostingPlatformConfig) -> AppService {
        AppService::open(
            &self._guard,
            Arc::new(JsonBindingRepository::from_data_dir(&self._guard)),
            Arc::new(OperationRepository::from_data_dir(
                &self._guard,
                OPERATIONS_FILE,
            )),
            self.clock.clone(),
            Arc::new(SqliteMessageStoreFactory::new(self._guard.root())),
            Arc::new(SqliteTransferFactory::new(self._guard.root())),
            self.hosting.clone(),
        )
        .with_hosting_platform_config(config)
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-platform-ops");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000),
    ));
    Fixture {
        dir,
        _guard: guard,
        hosting,
        clock,
        operator: Subject::new([0x11; 16], [0x12; 16]),
        service: Subject::new([0x51; 16], [0x52; 16]),
        other_service: Subject::new([0x61; 16], [0x62; 16]),
        tenant: [0xa1; 16],
        other_tenant: [0xb2; 16],
        group_id: [0xc1; 16],
        assignment_id: [0u8; 16],
    }
}

fn setup_platform_chain(fx: &mut Fixture, app: &AppService, source_path: &Path) {
    let now_ms = app.now_ms();
    app.save_group(fx.group_id, 1, &[(fx.operator, [0x91; 32])])
        .unwrap();
    let caller = app.caller(CallerKind::Desktop, fx.operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "ops-node-1".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: fx.service,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(fx.tenant),
            instance_generation: 1,
            capabilities: vec!["storage".into(), "retrieve".into()],
        })
        .unwrap();
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: "ops-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "ops-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id: fx.group_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "ops-permit-1".into(),
            caller,
            node_id: node.node_id,
            group_id: fx.group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 5_000_000,
        })
        .unwrap();
    let assignment = app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "ops-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "ops-lease-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 2_000_000,
        })
        .unwrap();
    app.import_hosting_file(&HostingFileImportRequest {
        operation_id: "ops-import-1".into(),
        caller,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
        writer_generation: lease.assignment.writer_generation,
        source_path: source_path.to_path_buf(),
        retention_ms: 500_000,
    })
    .unwrap();
    fx.assignment_id = assignment.assignment_id;
}

#[test]
fn platform_ops_snapshot_is_public_tenant_scoped_and_access_is_audited() {
    let mut fx = fixture();
    let config = HostingPlatformConfig::explicit(fx.tenant, fx.service, "local-a").unwrap();
    let app = fx.app(config.clone());
    let source = fx.dir.join("ops-secret-source.bin");
    let secret = "platform-ops-sensitive-source-bytes-should-not-export";
    std::fs::write(&source, secret).unwrap();
    setup_platform_chain(&mut fx, &app, &source);
    let service_caller = app.caller(CallerKind::Desktop, fx.service).unwrap();
    let operator_caller = app.caller(CallerKind::Desktop, fx.operator).unwrap();

    let snapshot = app
        .hosting_platform_ops_snapshot(&service_caller, fx.tenant, 100)
        .unwrap();
    assert_eq!(snapshot.tenant_id, fx.tenant);
    assert_eq!(snapshot.service_subject, fx.service);
    assert_eq!(snapshot.data_location, "local-a");
    assert_eq!(snapshot.health.items.len(), 1);
    assert_eq!(snapshot.health.items[0].assignment_id, fx.assignment_id);
    assert_eq!(snapshot.health.grants.len(), 3);
    assert_eq!(snapshot.leases.len(), 1);
    assert_eq!(snapshot.leases[0].assignment_id, fx.assignment_id);
    assert_eq!(snapshot.leases[0].state, HostingLeaseState::Held);
    assert_eq!(snapshot.leases[0].writer_generation, 1);
    assert!(!snapshot.leases[0].expired);
    assert_eq!(snapshot.remote_control_contract, "NOT_FROZEN");
    assert!(!snapshot.remote_control_enabled);
    assert!(!snapshot.content_bytes_accessible);
    assert!(!snapshot.bypasses_user_grants);
    assert!(!snapshot.force_takeover_enabled);
    assert!(snapshot.audit.events_included > 0);
    assert!(snapshot
        .audit
        .result_codes
        .contains(&"PUBLISHED".to_string()));
    let debug = format!("{snapshot:?}");
    assert!(!debug.contains("storage_ref"), "{debug}");
    assert!(!debug.contains("hosting-objects"), "{debug}");
    assert!(!debug.contains(secret), "{debug}");

    let before = app
        .hosting_platform_events(&service_caller, fx.tenant, 200)
        .unwrap()
        .len();
    app.record_platform_operator_access(
        &service_caller,
        fx.tenant,
        HostingPlatformAccessAction::StatusRead,
    )
    .unwrap();
    let events = app
        .hosting_platform_events(&service_caller, fx.tenant, 200)
        .unwrap();
    assert_eq!(events.len(), before + 1);
    let last = events.last().unwrap();
    assert_eq!(last.kind, HostingEventKind::PlatformAccess);
    assert_eq!(last.target_kind, HostingTargetKind::Platform);
    assert_eq!(last.target_id, fx.tenant);
    assert_eq!(last.result_code, "PLATFORM_STATUS_READ");
    assert_eq!(last.actor, fx.service);
    assert_eq!(last.service_subject, Some(fx.service));
    assert_eq!(last.tenant_id, Some(fx.tenant));

    app.record_platform_operator_access(
        &service_caller,
        fx.tenant,
        HostingPlatformAccessAction::EventsRead,
    )
    .unwrap();
    let events = app
        .hosting_platform_events(&service_caller, fx.tenant, 200)
        .unwrap();
    let last = events.last().unwrap();
    assert_eq!(last.result_code, "PLATFORM_EVENTS_READ");
    assert_eq!(last.kind, HostingEventKind::PlatformAccess);

    let unchanged = events.len();
    assert_eq!(
        app.hosting_platform_ops_snapshot(&service_caller, fx.other_tenant, 100)
            .unwrap_err()
            .code,
        "HOSTING_TENANT_MISMATCH"
    );
    assert_eq!(
        app.hosting_platform_ops_snapshot(&operator_caller, fx.tenant, 100)
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );
    assert_eq!(
        app.record_platform_operator_access(
            &service_caller,
            fx.other_tenant,
            HostingPlatformAccessAction::StatusRead
        )
        .unwrap_err()
        .code,
        "HOSTING_TENANT_MISMATCH"
    );
    assert_eq!(
        app.record_platform_operator_access(
            &operator_caller,
            fx.tenant,
            HostingPlatformAccessAction::StatusRead
        )
        .unwrap_err()
        .code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );
    assert_eq!(
        app.hosting_platform_events(&service_caller, fx.tenant, 200)
            .unwrap()
            .len(),
        unchanged
    );
    assert_eq!(
        app.hosting_platform_events(&service_caller, fx.tenant, 0)
            .unwrap_err()
            .code,
        "INVALID_HOSTING_REQUEST"
    );

    let disabled = fx.app(HostingPlatformConfig::default());
    let disabled_caller = disabled.caller(CallerKind::Desktop, fx.service).unwrap();
    assert_eq!(
        disabled
            .hosting_platform_ops_snapshot(&disabled_caller, fx.tenant, 100)
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_DISABLED"
    );
    assert_eq!(
        disabled
            .record_platform_operator_access(
                &disabled_caller,
                fx.tenant,
                HostingPlatformAccessAction::StatusRead
            )
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_DISABLED"
    );
    let _ = fx.other_service;
}

#[test]
fn platform_ops_cannot_bypass_group_owner_credentials_or_force_takeover() {
    let mut fx = fixture();
    let app = fx.app(HostingPlatformConfig::explicit(fx.tenant, fx.service, "local-a").unwrap());
    let source = fx.dir.join("ops-force-source.bin");
    std::fs::write(&source, b"force takeover bytes").unwrap();
    setup_platform_chain(&mut fx, &app, &source);
    let service_caller = app.caller(CallerKind::Desktop, fx.service).unwrap();
    let snapshot = app
        .hosting_platform_ops_snapshot(&service_caller, fx.tenant, 100)
        .unwrap();
    assert!(!snapshot.force_takeover_enabled);
    let lease_id = snapshot.leases[0].lease_id;
    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    let activate = app
        .activate_hosting_lease(&asend_core::app::HostingLeaseActivateRequest {
            operation_id: "ops-force-activate".into(),
            caller: service_caller,
            lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap_err();
    assert_eq!(activate.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    assert_eq!(assignment.state.as_str(), "ACTIVE");
}
