use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingDeviceGrantRequest, HostingGroupGrantRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::HostingPlatformConfig;
use asend_kernel::{
    Clock, HostingGrantKind, HostingGrantState, HostingNodeState, HostingProviderKind,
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
    member: Subject,
    nonmember: Subject,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-grants");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000),
    ));
    let app = AppService::open(
        &guard,
        Arc::new(JsonBindingRepository::from_data_dir(&guard)),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        clock.clone(),
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting.clone(),
    )
    .with_hosting_platform_config(
        HostingPlatformConfig::explicit(
            [0x77; 16],
            Subject::new([0xa1; 16], [0xa2; 16]),
            "hosting-grants-test",
        )
        .unwrap(),
    );
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator: Subject::new([0x11; 16], [0x12; 16]),
        member: Subject::new([0x21; 16], [0x22; 16]),
        nonmember: Subject::new([0x31; 16], [0x32; 16]),
    }
}

fn register_node(
    app: &AppService,
    operation_id: &str,
    provider: HostingProviderKind,
    tenant: Option<[u8; 16]>,
) -> asend_kernel::HostNode {
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    app.register_hosting_node(&HostingNodeRegisterRequest {
        operation_id: operation_id.into(),
        caller,
        endpoint_id: [0x91; 32],
        service_subject: Subject::new([0xa1; 16], [0xa2; 16]),
        provider_kind: provider,
        tenant_id: tenant,
        instance_generation: 1,
        capabilities: vec!["storage".into(), "retrieve".into()],
    })
    .unwrap()
}

fn device_grant_request(
    app: &AppService,
    operation_id: &str,
    node_id: [u8; 16],
    actions: Vec<&str>,
    expires_at_ms: u64,
) -> HostingDeviceGrantRequest {
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    HostingDeviceGrantRequest {
        operation_id: operation_id.into(),
        caller,
        node_id,
        actions: actions.into_iter().map(str::to_string).collect(),
        storage_limit_bytes: 1_000,
        bandwidth_limit_bps: 500,
        retention_ms: 60_000,
        expires_at_ms,
        device_generation: 2,
    }
}

fn group_grant_request(
    app: &AppService,
    caller_subject: Subject,
    operation_id: &str,
    group_id: [u8; 16],
    node_id: [u8; 16],
    actions: Vec<&str>,
    expires_at_ms: u64,
) -> HostingGroupGrantRequest {
    let caller = app.caller(CallerKind::Desktop, caller_subject).unwrap();
    HostingGroupGrantRequest {
        operation_id: operation_id.into(),
        caller,
        node_id,
        group_id,
        actions: actions.into_iter().map(str::to_string).collect(),
        storage_limit_bytes: 800,
        bandwidth_limit_bps: 1_000,
        retention_ms: 90_000,
        expires_at_ms,
        device_generation: 2,
    }
}

#[test]
fn device_and_group_grants_require_double_authorization_and_reject_expiry_revocation_revisions() {
    let fx = fixture();
    let now_ms = 1_000_000;
    *fx.clock.now.lock().unwrap() = SystemTime::UNIX_EPOCH + Duration::from_millis(now_ms);
    let group_id = [0xc1; 16];
    let other_group_id = [0xc2; 16];
    fx.app
        .save_group(
            group_id,
            1,
            &[(fx.operator, [0x91; 32]), (fx.member, [0x92; 32])],
        )
        .unwrap();
    fx.app
        .save_group(other_group_id, 1, &[(fx.operator, [0x91; 32])])
        .unwrap();
    // Registering a node is idempotent by operation_id and rejects changed replay.
    let operator_caller = fx.app.caller(CallerKind::Desktop, fx.operator).unwrap();
    let node_request = HostingNodeRegisterRequest {
        operation_id: "host-node-1".into(),
        caller: operator_caller,
        endpoint_id: [0x91; 32],
        service_subject: Subject::new([0xa1; 16], [0xa2; 16]),
        provider_kind: HostingProviderKind::SelfHosted,
        tenant_id: None,
        instance_generation: 1,
        capabilities: vec!["storage".into(), "retrieve".into()],
    };
    let node = fx.app.register_hosting_node(&node_request).unwrap();
    assert_eq!(node.state, HostingNodeState::Registered);
    assert_eq!(node.provider_kind, HostingProviderKind::SelfHosted);
    assert_eq!(
        fx.app.register_hosting_node(&node_request).unwrap().node_id,
        node.node_id
    );
    let mut changed_node = node_request.clone();
    changed_node.instance_generation = 2;
    let error = fx.app.register_hosting_node(&changed_node).unwrap_err();
    assert_eq!(error.code, "OPERATION_CONFLICT");

    // Invalid expiration and malformed requests fail before creating a grant.
    let expired = fx
        .app
        .create_hosting_device_grant(&device_grant_request(
            &fx.app,
            "host-device-expired",
            node.node_id,
            vec!["storage"],
            now_ms,
        ))
        .unwrap_err();
    assert_eq!(expired.code, "INVALID_HOSTING_REQUEST");
    let zero_capability = fx
        .app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "host-node-bad-cap".into(),
            caller: operator_caller,
            endpoint_id: [0x93; 32],
            service_subject: fx.operator,
            provider_kind: HostingProviderKind::SelfHosted,
            tenant_id: None,
            instance_generation: 1,
            capabilities: vec![],
        })
        .unwrap_err();
    assert_eq!(zero_capability.code, "INVALID_HOSTING_REQUEST");

    // Device allow: idempotent replay, changed replay conflict, immutable fields.
    let device_request = device_grant_request(
        &fx.app,
        "host-device-1",
        node.node_id,
        vec!["storage", "retrieve"],
        now_ms + 100_000,
    );
    let device = fx.app.create_hosting_device_grant(&device_request).unwrap();
    assert_eq!(device.kind, HostingGrantKind::DeviceAllow);
    assert_eq!(device.state, HostingGrantState::Granted);
    assert_eq!(device.issuer, fx.operator);
    assert_eq!(device.subject_node, node.node_id);
    assert_eq!(device.group_id, None);
    assert_eq!(device.parent_grant_id, None);
    assert_eq!(device.device_parent_grant_id, None);
    assert_eq!(device.revision, 1);
    assert_eq!(
        fx.app
            .create_hosting_device_grant(&device_request)
            .unwrap()
            .grant_id,
        device.grant_id
    );
    let mut changed_device = device_request.clone();
    changed_device.storage_limit_bytes = 2_000;
    let changed_error = fx
        .app
        .create_hosting_device_grant(&changed_device)
        .unwrap_err();
    assert_eq!(changed_error.code, "OPERATION_CONFLICT");

    // Group delegation is restricted to active members of a real group.
    let nonmember_error = fx
        .app
        .create_hosting_group_grant(&group_grant_request(
            &fx.app,
            fx.nonmember,
            "host-group-nonmember",
            group_id,
            node.node_id,
            vec!["storage"],
            now_ms + 90_000,
        ))
        .unwrap_err();
    assert_eq!(nonmember_error.code, "HOSTING_NOT_AUTHORIZED");
    let unknown_group_error = fx
        .app
        .create_hosting_group_grant(&group_grant_request(
            &fx.app,
            fx.operator,
            "host-group-unknown",
            [0xcf; 16],
            node.node_id,
            vec!["storage"],
            now_ms + 90_000,
        ))
        .unwrap_err();
    assert_eq!(unknown_group_error.code, "HOSTING_GROUP_NOT_FOUND");
    assert!(fx.app.revoke_group_member(group_id, fx.member).unwrap());
    let revoked_member_error = fx
        .app
        .create_hosting_group_grant(&group_grant_request(
            &fx.app,
            fx.member,
            "host-group-revoked-member",
            group_id,
            node.node_id,
            vec!["storage"],
            now_ms + 90_000,
        ))
        .unwrap_err();
    assert_eq!(revoked_member_error.code, "HOSTING_NOT_AUTHORIZED");

    let group_request = group_grant_request(
        &fx.app,
        fx.operator,
        "host-group-1",
        group_id,
        node.node_id,
        vec!["storage"],
        now_ms + 80_000,
    );
    let group = fx.app.create_hosting_group_grant(&group_request).unwrap();
    assert_eq!(group.kind, HostingGrantKind::GroupDelegation);
    assert_eq!(group.group_id, Some(group_id));
    assert_eq!(group.issuer, fx.operator);
    assert_eq!(group.subject_node, node.node_id);
    assert_eq!(group.parent_grant_id, None);
    assert_eq!(group.device_parent_grant_id, None);
    assert_eq!(
        fx.app
            .create_hosting_group_grant(&group_request)
            .unwrap()
            .grant_id,
        group.grant_id
    );

    // Empty action intersection and missing layers are rejected.
    let disjoint_group_request = group_grant_request(
        &fx.app,
        fx.operator,
        "host-group-disjoint",
        group_id,
        node.node_id,
        vec!["governance"],
        now_ms + 80_000,
    );
    let disjoint_group = fx
        .app
        .create_hosting_group_grant(&disjoint_group_request)
        .unwrap();
    let call_permit = |operation_id: &str,
                       caller_subject: Subject,
                       group_id: [u8; 16],
                       device_grant_id: [u8; 16],
                       group_grant_id: [u8; 16],
                       expected_device_revision: u64,
                       expected_group_revision: u64,
                       expected_device_generation: u64,
                       expected_instance_generation: u64,
                       expires_at_ms: u64| {
        let caller = fx.app.caller(CallerKind::Desktop, caller_subject).unwrap();
        fx.app.issue_hosting_permit(&HostingPermitRequest {
            operation_id: operation_id.into(),
            caller,
            node_id: node.node_id,
            group_id,
            device_grant_id,
            group_grant_id,
            expected_device_revision,
            expected_group_revision,
            expected_device_generation,
            expected_instance_generation,
            expires_at_ms,
        })
    };
    let missing_device = call_permit(
        "host-permit-missing-device",
        fx.operator,
        group_id,
        [0xef; 16],
        group.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(missing_device.code, "HOSTING_GRANT_NOT_FOUND");
    let wrong_group_kind = call_permit(
        "host-permit-wrong-kind",
        fx.operator,
        group_id,
        device.grant_id,
        device.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(wrong_group_kind.code, "HOSTING_NOT_AUTHORIZED");
    let stale_revision = call_permit(
        "host-permit-stale-revision",
        fx.operator,
        group_id,
        device.grant_id,
        group.grant_id,
        99,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(stale_revision.code, "HOSTING_VERSION_CONFLICT");
    let stale_generation = call_permit(
        "host-permit-stale-generation",
        fx.operator,
        group_id,
        device.grant_id,
        group.grant_id,
        1,
        1,
        2,
        99,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(stale_generation.code, "HOSTING_GENERATION_STALE");
    let nonmember_permit = call_permit(
        "host-permit-nonmember",
        fx.nonmember,
        group_id,
        device.grant_id,
        group.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(nonmember_permit.code, "HOSTING_NOT_AUTHORIZED");
    let wrong_group = call_permit(
        "host-permit-wrong-group",
        fx.operator,
        other_group_id,
        device.grant_id,
        group.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(wrong_group.code, "HOSTING_NOT_AUTHORIZED");
    let empty_scope = call_permit(
        "host-permit-empty-scope",
        fx.operator,
        group_id,
        device.grant_id,
        disjoint_group.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(empty_scope.code, "HOSTING_SCOPE_EMPTY");

    // Platform provider tenant mismatch: device grant belongs to self-hosted node.
    let platform_tenant = [0x77; 16];
    let platform_node = register_node(
        &fx.app,
        "host-node-platform",
        HostingProviderKind::Platform,
        Some(platform_tenant),
    );
    assert_eq!(platform_node.tenant_id, Some(platform_tenant));
    let platform_group_request = HostingGroupGrantRequest {
        device_generation: 2,
        ..group_grant_request(
            &fx.app,
            fx.operator,
            "host-group-platform",
            group_id,
            platform_node.node_id,
            vec!["storage"],
            now_ms + 80_000,
        )
    };
    let platform_group = fx
        .app
        .create_hosting_group_grant(&platform_group_request)
        .unwrap();
    let tenant_mismatch = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "host-permit-tenant-mismatch".into(),
            caller: fx.app.caller(CallerKind::Desktop, fx.operator).unwrap(),
            node_id: platform_node.node_id,
            group_id,
            device_grant_id: device.grant_id,
            group_grant_id: platform_group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 120_000,
        })
        .unwrap_err();
    assert_eq!(tenant_mismatch.code, "HOSTING_TENANT_MISMATCH");

    // Valid intersection: limits/expiry clamp to the narrower grant and permit.
    let permit_request = HostingPermitRequest {
        operation_id: "host-permit-1".into(),
        caller: fx.app.caller(CallerKind::Desktop, fx.operator).unwrap(),
        node_id: node.node_id,
        group_id,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        expected_device_revision: 1,
        expected_group_revision: 1,
        expected_device_generation: 2,
        expected_instance_generation: 1,
        expires_at_ms: now_ms + 120_000,
    };
    let permit = fx.app.issue_hosting_permit(&permit_request).unwrap();
    assert_eq!(permit.kind, HostingGrantKind::RuntimePermit);
    assert_eq!(permit.state, HostingGrantState::Active);
    assert_eq!(permit.actions, vec!["storage".to_string()]);
    assert_eq!(permit.storage_limit_bytes, 800);
    assert_eq!(permit.bandwidth_limit_bps, 500);
    assert_eq!(permit.retention_ms, 60_000);
    assert_eq!(permit.expires_at_ms, now_ms + 80_000);
    assert_eq!(permit.parent_grant_id, Some(group.grant_id));
    assert_eq!(permit.device_parent_grant_id, Some(device.grant_id));
    assert_eq!(
        fx.app
            .issue_hosting_permit(&permit_request)
            .unwrap()
            .grant_id,
        permit.grant_id
    );
    let authorized = fx
        .app
        .authorize_hosting_action(permit.grant_id, "storage")
        .unwrap();
    assert_eq!(authorized.grant_id, permit.grant_id);
    let action_denied = fx
        .app
        .authorize_hosting_action(permit.grant_id, "governance")
        .unwrap_err();
    assert_eq!(action_denied.code, "HOSTING_NOT_AUTHORIZED");

    // Expiry is re-evaluated against the real clock on every authorization.
    let short_device = fx
        .app
        .create_hosting_device_grant(&device_grant_request(
            &fx.app,
            "host-device-short",
            node.node_id,
            vec!["storage"],
            now_ms + 50_000,
        ))
        .unwrap();
    let short_group_request = group_grant_request(
        &fx.app,
        fx.operator,
        "host-group-short",
        group_id,
        node.node_id,
        vec!["storage"],
        now_ms + 70_000,
    );
    let short_group = fx
        .app
        .create_hosting_group_grant(&short_group_request)
        .unwrap();
    let short_permit = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "host-permit-short".into(),
            caller: fx.app.caller(CallerKind::Desktop, fx.operator).unwrap(),
            node_id: node.node_id,
            group_id,
            device_grant_id: short_device.grant_id,
            group_grant_id: short_group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 40_000,
        })
        .unwrap();
    assert_eq!(short_permit.expires_at_ms, now_ms + 40_000);
    fx.clock.advance(Duration::from_millis(40_001));
    let expired_permit = fx
        .app
        .authorize_hosting_action(short_permit.grant_id, "storage")
        .unwrap_err();
    assert_eq!(expired_permit.code, "HOSTING_GRANT_EXPIRED");
    assert!(fx
        .app
        .authorize_hosting_action(permit.grant_id, "storage")
        .is_ok());

    // Revocation of a parent invalidates the previously issued runtime permit.
    let revoke_device = asend_kernel::HostingGrant {
        state: HostingGrantState::Revoked,
        revision: 2,
        operation_id: "host-device-revoke".into(),
        updated_ms: now_ms + 50_000,
        ..device.clone()
    };
    fx.hosting.save_grant(&revoke_device).unwrap();
    let revoked_permit = fx
        .app
        .authorize_hosting_action(permit.grant_id, "storage")
        .unwrap_err();
    assert_eq!(revoked_permit.code, "HOSTING_GRANT_REVOKED");

    // Node instance generation changes invalidate old permits and grants.
    let node_v2 = asend_kernel::HostNode {
        state: HostingNodeState::Available,
        instance_generation: 2,
        revision: 2,
        operation_id: "host-node-2".into(),
        updated_ms: now_ms + 50_000,
        ..node.clone()
    };
    fx.hosting.save_node(&node_v2).unwrap();
    let stale_after_update = call_permit(
        "host-permit-after-node-update",
        fx.operator,
        group_id,
        short_device.grant_id,
        short_group.grant_id,
        1,
        1,
        2,
        1,
        now_ms + 120_000,
    )
    .unwrap_err();
    assert_eq!(stale_after_update.code, "HOSTING_GENERATION_STALE");
}
