use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGrantRevokeRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingObjectCopyRequest, HostingObjectPrepareRequest,
    HostingObjectRetrieveRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::{
    ConfigError, ConfigSource, HostingPlatformConfig, HostingPlatformKey, HostingPlatformOverrides,
};
use asend_kernel::{
    Clock, HostingAssignmentState, HostingGrantState, HostingLeaseState, HostingObjectState,
    HostingProviderKind, HostingReplicaState, HostingRepository, Subject,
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
    operator_a: Subject,
    operator_b: Subject,
    service_a: Subject,
    service_b: Subject,
    member: Subject,
    tenant_a: [u8; 16],
    tenant_b: [u8; 16],
    group_a: [u8; 16],
    group_b: [u8; 16],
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
    Fixture {
        dir,
        _guard: guard,
        hosting,
        clock,
        operator_a: Subject::new([0x11; 16], [0x12; 16]),
        operator_b: Subject::new([0x21; 16], [0x22; 16]),
        service_a: Subject::new([0x51; 16], [0x52; 16]),
        service_b: Subject::new([0x61; 16], [0x62; 16]),
        member: Subject::new([0x31; 16], [0x32; 16]),
        tenant_a: [0xa1; 16],
        tenant_b: [0xb2; 16],
        group_a: [0xc1; 16],
        group_b: [0xc2; 16],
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

fn explicit_config(
    tenant: [u8; 16],
    service_subject: Subject,
    location: &str,
) -> HostingPlatformConfig {
    HostingPlatformConfig::explicit(tenant, service_subject, location).unwrap()
}

struct PlatformChain {
    node_id: [u8; 16],
    device_grant_id: [u8; 16],
    group_grant_id: [u8; 16],
    permit_id: [u8; 16],
    assignment_id: [u8; 16],
    assignment_revision: u64,
    lease_id: [u8; 16],
    object_id: [u8; 16],
}

fn register_node(
    app: &AppService,
    operator: Subject,
    service_subject: Subject,
    tenant: [u8; 16],
    endpoint_byte: u8,
    operation_id: &str,
) -> asend_kernel::HostNode {
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    app.register_hosting_node(&HostingNodeRegisterRequest {
        operation_id: operation_id.into(),
        caller,
        endpoint_id: [endpoint_byte; 32],
        service_subject,
        provider_kind: HostingProviderKind::Platform,
        tenant_id: Some(tenant),
        instance_generation: 1,
        capabilities: vec!["storage".into(), "retrieve".into()],
    })
    .unwrap()
}

fn setup_chain(
    app: &AppService,
    operator: Subject,
    service_subject: Subject,
    tenant: [u8; 16],
    group_id: [u8; 16],
    prefix: &str,
    source_path: &Path,
) -> PlatformChain {
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let now_ms = app.now_ms();
    let node = register_node(
        app,
        operator,
        service_subject,
        tenant,
        0x91,
        &format!("{prefix}-node"),
    );
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: format!("{prefix}-device"),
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
            operation_id: format!("{prefix}-group"),
            caller,
            node_id: node.node_id,
            group_id,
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
            operation_id: format!("{prefix}-permit"),
            caller,
            node_id: node.node_id,
            group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: device.revision,
            expected_group_revision: group.revision,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 5_000_000,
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
            lease_until_ms: now_ms + 2_000_000,
        })
        .unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: format!("{prefix}-import"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: lease.assignment.writer_generation,
            source_path: source_path.to_path_buf(),
            retention_ms: 500_000,
        })
        .unwrap();
    PlatformChain {
        node_id: node.node_id,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        permit_id: permit.grant_id,
        assignment_id: assignment.assignment_id,
        assignment_revision: lease.assignment.revision,
        lease_id: lease.lease.lease_id,
        object_id: object.object_id,
    }
}

#[test]
fn platform_mode_defaults_disabled_and_requires_explicit_typed_cli_opt_in() {
    assert!(!HostingPlatformConfig::default().is_enabled());
    assert_eq!(
        HostingPlatformKey::from_cli_flag("--platform-enable"),
        Some(HostingPlatformKey::Enabled)
    );
    assert_eq!(
        HostingPlatformKey::from_cli_flag("--platform-tenant"),
        Some(HostingPlatformKey::TenantId)
    );
    assert_eq!(
        HostingPlatformKey::from_cli_flag("--platform-data-location"),
        Some(HostingPlatformKey::DataLocation)
    );
    assert_eq!(
        HostingPlatformKey::from_cli_flag("--platform-unknown"),
        None
    );

    let mut env_overrides = HostingPlatformOverrides::new();
    assert_eq!(
        env_overrides.set(
            HostingPlatformKey::Enabled,
            "true",
            ConfigSource::Environment
        ),
        Err(ConfigError::UnsupportedSource(ConfigSource::Environment))
    );
    assert_eq!(
        env_overrides.set(HostingPlatformKey::Enabled, "true", ConfigSource::File),
        Err(ConfigError::UnsupportedSource(ConfigSource::File))
    );
    assert_eq!(
        env_overrides.resolve().unwrap(),
        HostingPlatformConfig::default()
    );

    let mut only_enable = HostingPlatformOverrides::new();
    only_enable
        .apply_cli_flag("--platform-enable", "false")
        .unwrap();
    assert_eq!(
        only_enable.resolve().unwrap(),
        HostingPlatformConfig::default()
    );

    let mut incomplete = HostingPlatformOverrides::new();
    incomplete
        .apply_cli_flag("--platform-enable", "true")
        .unwrap();
    incomplete
        .apply_cli_flag("--platform-tenant", &"a1".repeat(16))
        .unwrap();
    assert!(incomplete.resolve().is_err());

    let mut bad_hex = HostingPlatformOverrides::new();
    bad_hex.apply_cli_flag("--platform-enable", "true").unwrap();
    bad_hex.apply_cli_flag("--platform-tenant", "zz").unwrap();
    bad_hex
        .apply_cli_flag("--platform-service-domain", &"51".repeat(16))
        .unwrap();
    bad_hex
        .apply_cli_flag("--platform-service-peer", &"52".repeat(16))
        .unwrap();
    bad_hex
        .apply_cli_flag("--platform-data-location", "local-a")
        .unwrap();
    assert!(matches!(
        bad_hex.resolve(),
        Err(ConfigError::InvalidValue { .. })
    ));

    let mut valid = HostingPlatformOverrides::new();
    for (flag, value) in [
        ("--platform-enable", "true".to_string()),
        ("--platform-tenant", "a1".repeat(16)),
        ("--platform-service-domain", "51".repeat(16)),
        ("--platform-service-peer", "52".repeat(16)),
        ("--platform-data-location", "local-a".to_string()),
    ] {
        valid.apply_cli_flag(flag, &value).unwrap();
    }
    let config = valid.resolve().unwrap();
    assert!(config.is_enabled());
    assert_eq!(config.tenant_id(), Some([0xa1; 16]));
    assert_eq!(
        config.service_subject(),
        Some(Subject::new([0x51; 16], [0x52; 16]))
    );
    assert_eq!(config.data_location(), Some("local-a"));
    assert!(HostingPlatformConfig::explicit([0; 16], Subject::new([1; 16], [2; 16]), "x").is_err());
    assert!(HostingPlatformConfig::explicit([1; 16], Subject::new([1; 16], [0; 16]), "x").is_err());
    assert!(HostingPlatformConfig::explicit(
        [1; 16],
        Subject::new([1; 16], [2; 16]),
        "bad location"
    )
    .is_err());

    let fx = fixture("hosting-platform-default");
    let default_app = fx.app(HostingPlatformConfig::default());
    default_app
        .save_group(fx.group_a, 1, &[(fx.operator_a, [0x91; 32])])
        .unwrap();
    let caller = default_app
        .caller(CallerKind::Desktop, fx.operator_a)
        .unwrap();
    let disabled = default_app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "platform-disabled-node".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: fx.service_a,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(fx.tenant_a),
            instance_generation: 1,
            capabilities: vec!["storage".into()],
        })
        .unwrap_err();
    assert_eq!(disabled.code, "HOSTING_PLATFORM_DISABLED");
    assert!(fx
        .hosting
        .list_nodes(asend_kernel::HostingTenantScope::Any)
        .unwrap()
        .is_empty());

    let config = explicit_config(fx.tenant_a, fx.service_a, "local-a");
    let app = fx.app(config);
    let caller = app.caller(CallerKind::Desktop, fx.operator_a).unwrap();
    let mismatch_tenant = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "platform-wrong-tenant".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: fx.service_a,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(fx.tenant_b),
            instance_generation: 1,
            capabilities: vec!["storage".into()],
        })
        .unwrap_err();
    assert_eq!(mismatch_tenant.code, "HOSTING_TENANT_MISMATCH");
    let mismatch_subject = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "platform-wrong-subject".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: fx.service_b,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(fx.tenant_a),
            instance_generation: 1,
            capabilities: vec!["storage".into()],
        })
        .unwrap_err();
    assert_eq!(
        mismatch_subject.code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH"
    );
    let reused_owner = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "platform-owner-subject".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: fx.operator_a,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(fx.tenant_a),
            instance_generation: 1,
            capabilities: vec!["storage".into()],
        })
        .unwrap_err();
    assert_eq!(
        reused_owner.code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH"
    );
    let node = register_node(
        &app,
        fx.operator_a,
        fx.service_a,
        fx.tenant_a,
        0x91,
        "platform-opt-in-node",
    );
    assert_eq!(node.provider_kind, HostingProviderKind::Platform);
    assert_eq!(node.tenant_id, Some(fx.tenant_a));
    assert_eq!(node.service_subject, fx.service_a);
    assert_eq!(app.hosting_health().unwrap().items.len(), 0);
    assert!(app.hosting_events(200).unwrap().is_empty());
}

#[test]
fn platform_service_subject_cannot_use_group_owner_credentials_or_permits() {
    let fx = fixture("hosting-platform-subject");
    let app = fx.app(explicit_config(fx.tenant_a, fx.service_a, "local-a"));
    app.save_group(
        fx.group_a,
        1,
        &[
            (fx.operator_a, [0x91; 32]),
            (fx.member, [0x92; 32]),
            (fx.service_a, [0x93; 32]),
        ],
    )
    .unwrap();
    let source = fx.dir.join("platform-subject-source.bin");
    std::fs::write(&source, b"platform subject isolation bytes").unwrap();
    let chain = setup_chain(
        &app,
        fx.operator_a,
        fx.service_a,
        fx.tenant_a,
        fx.group_a,
        "platform-subject",
        &source,
    );
    let service_caller = app.caller(CallerKind::Desktop, fx.service_a).unwrap();
    let now_ms = app.now_ms();
    let current_object = fx.hosting.load_object(chain.object_id).unwrap().unwrap();

    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: "service-own-device".into(),
            caller: service_caller,
            node_id: chain.node_id,
            actions: vec!["storage".into()],
            storage_limit_bytes: 1_000,
            bandwidth_limit_bps: 100,
            retention_ms: 1_000,
            expires_at_ms: now_ms + 100_000,
            device_generation: 2,
        })
        .unwrap_err();
    assert_eq!(device.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "service-own-group".into(),
            caller: service_caller,
            node_id: chain.node_id,
            group_id: fx.group_a,
            actions: vec!["storage".into()],
            storage_limit_bytes: 1_000,
            bandwidth_limit_bps: 100,
            retention_ms: 1_000,
            expires_at_ms: now_ms + 100_000,
            device_generation: 2,
        })
        .unwrap_err();
    assert_eq!(group.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "service-own-permit".into(),
            caller: service_caller,
            node_id: chain.node_id,
            group_id: fx.group_a,
            device_grant_id: chain.device_grant_id,
            group_grant_id: chain.group_grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 100_000,
        })
        .unwrap_err();
    assert_eq!(permit.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let assignment = app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "service-use-owner-permit".into(),
            caller: service_caller,
            permit_id: chain.permit_id,
        })
        .unwrap_err();
    assert_eq!(
        assignment.code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "service-acquire".into(),
            caller: service_caller,
            assignment_id: chain.assignment_id,
            lease_until_ms: now_ms + 100_000,
        })
        .unwrap_err();
    assert_eq!(lease.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let revoke_grant = app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "service-revoke-grant".into(),
            caller: service_caller,
            grant_id: chain.device_grant_id,
            expected_revision: 1,
        })
        .unwrap_err();
    assert_eq!(
        revoke_grant.code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    let revoke_assignment = app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "service-revoke-assignment".into(),
            caller: service_caller,
            assignment_id: chain.assignment_id,
            expected_revision: chain.assignment_revision,
        })
        .unwrap_err();
    assert_eq!(
        revoke_assignment.code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );
    let cleanup = app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "service-cleanup".into(),
            caller: service_caller,
            assignment_id: chain.assignment_id,
        })
        .unwrap_err();
    assert_eq!(cleanup.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let retrieve = app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: service_caller,
            object_id: chain.object_id,
        })
        .unwrap_err();
    assert_eq!(retrieve.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let import = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: "service-import".into(),
            caller: service_caller,
            assignment_id: chain.assignment_id,
            lease_id: chain.lease_id,
            writer_generation: 1,
            source_path: source.clone(),
            retention_ms: 1_000,
        })
        .unwrap_err();
    assert_eq!(import.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let prepare = app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "service-prepare".into(),
            caller: service_caller,
            assignment_id: chain.assignment_id,
            lease_id: chain.lease_id,
            writer_generation: 1,
            manifest_id: [1; 32],
            final_digest: [2; 32],
            size_bytes: 1,
            retention_ms: 1_000,
        })
        .unwrap_err();
    assert_eq!(prepare.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");
    let copy = app
        .copy_hosting_object_replica(&HostingObjectCopyRequest {
            operation_id: "service-copy".into(),
            caller: service_caller,
            object_id: chain.object_id,
            lease_id: chain.lease_id,
            writer_generation: 1,
            source_path: source.clone(),
        })
        .unwrap_err();
    assert_eq!(copy.code, "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN");

    let grants = fx
        .hosting
        .list_grants(
            asend_kernel::HostingTenantScope::Tenant(fx.tenant_a),
            None,
            None,
        )
        .unwrap();
    assert_eq!(grants.len(), 3);
    assert!(grants.iter().all(|grant| grant.issuer == fx.operator_a));
    let assignments = fx
        .hosting
        .list_assignments(
            asend_kernel::HostingTenantScope::Tenant(fx.tenant_a),
            None,
            None,
        )
        .unwrap();
    assert_eq!(assignments.len(), 1);
    assert_eq!(assignments[0].state, HostingAssignmentState::Active);
    assert_eq!(
        fx.hosting
            .load_object(chain.object_id)
            .unwrap()
            .unwrap()
            .state,
        HostingObjectState::Published
    );
    assert_eq!(
        fx.hosting
            .load_object(current_object.object_id)
            .unwrap()
            .unwrap()
            .revision,
        current_object.revision
    );
}

#[test]
fn tenant_isolation_scopes_health_events_cleanup_and_rejects_cross_tenant_access() {
    let fx = fixture("hosting-platform-tenants");
    let app_a = fx.app(explicit_config(fx.tenant_a, fx.service_a, "local-a"));
    let app_b = fx.app(explicit_config(fx.tenant_b, fx.service_b, "local-b"));
    app_a
        .save_group(fx.group_a, 1, &[(fx.operator_a, [0x91; 32])])
        .unwrap();
    app_a
        .save_group(fx.group_b, 1, &[(fx.operator_b, [0x92; 32])])
        .unwrap();
    let source_a = fx.dir.join("tenant-a-source.bin");
    let source_b = fx.dir.join("tenant-b-source.bin");
    std::fs::write(&source_a, b"tenant a bytes").unwrap();
    std::fs::write(&source_b, b"tenant b bytes").unwrap();
    let chain_a = setup_chain(
        &app_a,
        fx.operator_a,
        fx.service_a,
        fx.tenant_a,
        fx.group_a,
        "tenant-a",
        &source_a,
    );
    let chain_b = setup_chain(
        &app_b,
        fx.operator_b,
        fx.service_b,
        fx.tenant_b,
        fx.group_b,
        "tenant-b",
        &source_b,
    );
    let caller_service_a = app_a.caller(CallerKind::Desktop, fx.service_a).unwrap();
    let caller_service_b = app_b.caller(CallerKind::Desktop, fx.service_b).unwrap();

    assert!(app_a.hosting_health().unwrap().items.is_empty());
    assert!(app_a.hosting_health().unwrap().grants.is_empty());
    assert!(app_a.hosting_events(200).unwrap().is_empty());
    assert!(app_b.hosting_health().unwrap().items.is_empty());
    assert!(app_b.hosting_events(200).unwrap().is_empty());

    let health_a = app_a
        .hosting_platform_health(&caller_service_a, fx.tenant_a)
        .unwrap();
    assert_eq!(health_a.items.len(), 1);
    assert_eq!(health_a.items[0].assignment_id, chain_a.assignment_id);
    assert_eq!(health_a.grants.len(), 3);
    assert!(health_a
        .grants
        .iter()
        .all(|grant| grant.subject_node == chain_a.node_id));
    let health_b = app_b
        .hosting_platform_health(&caller_service_b, fx.tenant_b)
        .unwrap();
    assert_eq!(health_b.items.len(), 1);
    assert_eq!(health_b.items[0].assignment_id, chain_b.assignment_id);
    assert_ne!(chain_a.assignment_id, chain_b.assignment_id);

    let wrong_tenant = app_a
        .hosting_platform_health(&caller_service_a, fx.tenant_b)
        .unwrap_err();
    assert_eq!(wrong_tenant.code, "HOSTING_TENANT_MISMATCH");
    let wrong_operator = app_a
        .hosting_platform_health(&caller_service_b, fx.tenant_a)
        .unwrap_err();
    assert_eq!(
        wrong_operator.code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );
    let other_operator = app_b
        .hosting_platform_health(&caller_service_a, fx.tenant_b)
        .unwrap_err();
    assert_eq!(
        other_operator.code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );

    let events_a = app_a
        .hosting_platform_events(&caller_service_a, fx.tenant_a, 200)
        .unwrap();
    let events_b = app_b
        .hosting_platform_events(&caller_service_b, fx.tenant_b, 200)
        .unwrap();
    assert!(!events_a.is_empty());
    assert!(!events_b.is_empty());
    assert!(events_a
        .iter()
        .all(|event| event.tenant_id == Some(fx.tenant_a)
            && event.service_subject == Some(fx.service_a)));
    assert!(events_b
        .iter()
        .all(|event| event.tenant_id == Some(fx.tenant_b)
            && event.service_subject == Some(fx.service_b)));
    assert_eq!(
        app_a
            .hosting_platform_events(&caller_service_a, fx.tenant_b, 200)
            .unwrap_err()
            .code,
        "HOSTING_TENANT_MISMATCH"
    );
    assert_eq!(
        app_a
            .hosting_platform_events(&caller_service_b, fx.tenant_a, 200)
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );

    let disabled_app = fx.app(HostingPlatformConfig::default());
    let caller_service_a_disabled = disabled_app
        .caller(CallerKind::Desktop, fx.service_a)
        .unwrap();
    assert_eq!(
        disabled_app
            .hosting_platform_health(&caller_service_a_disabled, fx.tenant_a)
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_DISABLED"
    );
    assert_eq!(
        disabled_app
            .hosting_platform_events(&caller_service_a_disabled, fx.tenant_a, 200)
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_DISABLED"
    );

    // User/group operators are isolated to their own group membership.
    let caller_operator_a = app_a.caller(CallerKind::Desktop, fx.operator_a).unwrap();
    assert_eq!(
        app_a
            .cleanup_hosting_assignment(&HostingCleanupRequest {
                operation_id: "cross-tenant-cleanup-user".into(),
                caller: caller_operator_a,
                assignment_id: chain_b.assignment_id,
            })
            .unwrap_err()
            .code,
        "HOSTING_NOT_AUTHORIZED"
    );
    assert_eq!(
        app_a
            .cleanup_hosting_assignment(&HostingCleanupRequest {
                operation_id: "cross-tenant-cleanup-service".into(),
                caller: caller_service_a,
                assignment_id: chain_b.assignment_id,
            })
            .unwrap_err()
            .code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"
    );

    let revoked = app_a
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "tenant-a-revoke".into(),
            caller: caller_operator_a,
            assignment_id: chain_a.assignment_id,
            expected_revision: chain_a.assignment_revision,
        })
        .unwrap();
    assert_eq!(revoked.state, HostingAssignmentState::Revoked);
    assert_eq!(
        fx.hosting
            .load_lease(chain_a.lease_id)
            .unwrap()
            .unwrap()
            .state,
        HostingLeaseState::Frozen
    );
    let cleanup = app_a
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "tenant-a-cleanup".into(),
            caller: caller_operator_a,
            assignment_id: chain_a.assignment_id,
        })
        .unwrap();
    assert!(!cleanup.complete);
    assert!(!cleanup.user_local_copies_removed);
    assert_eq!(cleanup.objects_stopped, 1);
    assert_eq!(cleanup.replicas_marked_removed, 1);
    assert_eq!(
        fx.hosting
            .load_object(chain_a.object_id)
            .unwrap()
            .unwrap()
            .state,
        HostingObjectState::Revoked
    );
    assert_eq!(
        fx.hosting
            .load_replica(
                fx.hosting
                    .list_replicas(
                        asend_kernel::HostingTenantScope::Tenant(fx.tenant_a),
                        Some(chain_a.object_id),
                    )
                    .unwrap()[0]
                    .replica_id
            )
            .unwrap()
            .unwrap()
            .state,
        HostingReplicaState::Removed
    );

    let assignment_b = fx
        .hosting
        .load_assignment(chain_b.assignment_id)
        .unwrap()
        .unwrap();
    assert_eq!(assignment_b.state, HostingAssignmentState::Active);
    assert_eq!(
        fx.hosting
            .load_object(chain_b.object_id)
            .unwrap()
            .unwrap()
            .state,
        HostingObjectState::Published
    );
    let replicas_b = fx
        .hosting
        .list_replicas(
            asend_kernel::HostingTenantScope::Tenant(fx.tenant_b),
            Some(chain_b.object_id),
        )
        .unwrap();
    assert_eq!(replicas_b.len(), 1);
    assert_eq!(replicas_b[0].state, HostingReplicaState::Verified);

    let events_a_after = app_a
        .hosting_platform_events(&caller_service_a, fx.tenant_a, 200)
        .unwrap();
    let events_b_after = app_b
        .hosting_platform_events(&caller_service_b, fx.tenant_b, 200)
        .unwrap();
    assert!(events_a_after.iter().any(
        |event| event.result_code == "CLEANUP_PARTIAL" && event.tenant_id == Some(fx.tenant_a)
    ));
    assert!(events_b_after.iter().all(
        |event| event.tenant_id == Some(fx.tenant_b) && event.result_code != "CLEANUP_PARTIAL"
    ));
    assert!(events_b_after
        .iter()
        .all(|event| event.service_subject == Some(fx.service_b)));

    // Direct cross-tenant repository references remain rejected.
    let mut wrong_tenant_object = fx.hosting.load_object(chain_b.object_id).unwrap().unwrap();
    wrong_tenant_object.object_id = [0xee; 16];
    wrong_tenant_object.operation_id = "tenant-cross-object".into();
    wrong_tenant_object.revision = 1;
    wrong_tenant_object.tenant_id = Some(fx.tenant_a);
    assert_eq!(
        fx.hosting.save_object(&wrong_tenant_object).unwrap_err(),
        asend_kernel::HostingError::TenantMismatch
    );

    let _ = (
        chain_a.device_grant_id,
        chain_a.group_grant_id,
        chain_a.permit_id,
        chain_b.device_grant_id,
        chain_b.group_grant_id,
        chain_b.permit_id,
    );
    let _ = (HostingGrantState::Granted, HostingProviderKind::Platform);
}
