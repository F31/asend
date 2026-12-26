use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingGrantRevokeRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingLeaseActivateRequest, HostingLeaseFreezeRequest, HostingLeaseReconcileRequest,
    HostingLeaseStageRequest, HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingGrantKind, HostingHealthState, HostingLeaseState,
    HostingNodeState, HostingProviderKind, HostingRepository, Subject,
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
    group_id: [u8; 16],
    node_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-acceptance");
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
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "accept-node-1".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: Subject::new([0xa1; 16], [0xa2; 16]),
            provider_kind: HostingProviderKind::SelfHosted,
            tenant_id: None,
            instance_generation: 1,
            capabilities: vec!["storage".into(), "retrieve".into()],
        })
        .unwrap();
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator,
        group_id,
        node_id: node.node_id,
    }
}

fn caller(fx: &Fixture) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, fx.operator).unwrap()
}

fn device_grant(
    fx: &Fixture,
    operation_id: &str,
    actions: Vec<&str>,
) -> asend_kernel::HostingGrant {
    fx.app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: operation_id.into(),
            caller: caller(fx),
            node_id: fx.node_id,
            actions: actions.into_iter().map(str::to_string).collect(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
            device_generation: 2,
        })
        .unwrap()
}

fn group_grant(fx: &Fixture, operation_id: &str, actions: Vec<&str>) -> asend_kernel::HostingGrant {
    fx.app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: operation_id.into(),
            caller: caller(fx),
            node_id: fx.node_id,
            group_id: fx.group_id,
            actions: actions.into_iter().map(str::to_string).collect(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
            device_generation: 2,
        })
        .unwrap()
}

fn permit(
    fx: &Fixture,
    operation_id: &str,
    device: &asend_kernel::HostingGrant,
    group: &asend_kernel::HostingGrant,
    expected_instance_generation: u64,
) -> asend_kernel::HostingGrant {
    fx.app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: operation_id.into(),
            caller: caller(fx),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: device.revision,
            expected_group_revision: group.revision,
            expected_device_generation: 2,
            expected_instance_generation,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
        })
        .unwrap()
}

fn active_assignment(fx: &Fixture, suffix: &str) -> ([u8; 16], [u8; 16], [u8; 16]) {
    let device = device_grant(fx, &format!("accept-device-{suffix}"), vec!["storage"]);
    let group = group_grant(fx, &format!("accept-group-{suffix}"), vec!["storage"]);
    let permit = permit(fx, &format!("accept-permit-{suffix}"), &device, &group, 1);
    let assignment = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: format!("accept-assignment-{suffix}"),
            caller: caller(fx),
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = fx
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("accept-lease-{suffix}"),
            caller: caller(fx),
            assignment_id: assignment.assignment_id,
            lease_until_ms: fx.app.now_ms() + 500_000,
        })
        .unwrap();
    (
        device.grant_id,
        assignment.assignment_id,
        lease.lease.lease_id,
    )
}

#[test]
fn nd06_device_allow_without_group_delegation_scope_is_rejected() {
    let fx = fixture();
    let device = device_grant(&fx, "nd06-device", vec!["storage"]);
    let group = group_grant(&fx, "nd06-group-retrieve-only", vec!["retrieve"]);
    let empty = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "nd06-permit-empty".into(),
            caller: caller(&fx),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
        })
        .unwrap_err();
    assert_eq!(empty.code, "HOSTING_SCOPE_EMPTY");
    let missing = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "nd06-permit-missing-group".into(),
            caller: caller(&fx),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id: device.grant_id,
            group_grant_id: [0xee; 16],
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
        })
        .unwrap_err();
    assert_eq!(missing.code, "HOSTING_GRANT_NOT_FOUND");
    assert!(fx
        .hosting
        .list_assignments(asend_kernel::HostingTenantScope::Any, None, None)
        .unwrap()
        .is_empty());
    assert!(fx
        .hosting
        .list_leases(asend_kernel::HostingTenantScope::Any, None)
        .unwrap()
        .is_empty());
}

#[test]
fn nd07_device_revocation_after_group_delegation_stops_new_permits_and_writes_without_fallback() {
    let fx = fixture();
    let (device_grant_id, assignment_id, lease_id) = active_assignment(&fx, "nd07");
    let device = fx.hosting.load_grant(device_grant_id).unwrap().unwrap();
    let group_id = fx
        .hosting
        .list_grants(asend_kernel::HostingTenantScope::Any, None, None)
        .unwrap()
        .into_iter()
        .find(|grant| grant.kind == HostingGrantKind::GroupDelegation)
        .unwrap()
        .grant_id;
    fx.app
        .revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: "nd07-revoke-device".into(),
            caller: caller(&fx),
            grant_id: device_grant_id,
            expected_revision: device.revision,
        })
        .unwrap();
    let new_permit = fx
        .app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "nd07-new-permit".into(),
            caller: caller(&fx),
            node_id: fx.node_id,
            group_id: fx.group_id,
            device_grant_id,
            group_grant_id: group_id,
            expected_device_revision: 2,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: fx.app.now_ms() + 1_000_000,
        })
        .unwrap_err();
    assert_eq!(new_permit.code, "HOSTING_GRANT_REVOKED");
    assert_eq!(
        fx.app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_ASSIGNMENT_REVOKED"
    );
    assert_eq!(
        fx.hosting
            .load_assignment(assignment_id)
            .unwrap()
            .unwrap()
            .state,
        HostingAssignmentState::Revoked
    );
    assert_eq!(
        fx.hosting.load_lease(lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    assert_eq!(
        fx.hosting
            .list_assignments(asend_kernel::HostingTenantScope::Any, None, None)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        fx.hosting
            .list_leases(asend_kernel::HostingTenantScope::Any, None)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn nd08_old_instance_generation_is_unavailable_for_writes_and_health_until_revalidated() {
    let fx = fixture();
    let (device_grant_id, assignment_id, lease_id) = active_assignment(&fx, "nd08");
    assert!(fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .is_ok());

    let mut node = fx.hosting.load_node(fx.node_id).unwrap().unwrap();
    node.instance_generation = 2;
    node.state = HostingNodeState::Available;
    node.last_seen_ms = fx.app.now_ms();
    node.revision += 1;
    node.operation_id = "nd08-node-restart".into();
    fx.hosting.save_node(&node).unwrap();

    assert_eq!(
        fx.app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_GENERATION_STALE"
    );
    let health = fx.app.hosting_health().unwrap();
    let item = health.items.first().unwrap();
    assert!(!item.available);
    assert_ne!(item.health, HostingHealthState::Healthy);
    assert_eq!(
        item.checks["device_allow"].reason_code,
        "HOSTING_GENERATION_STALE"
    );
    assert_eq!(
        item.checks["group_delegation"].reason_code,
        "HOSTING_GENERATION_STALE"
    );
    assert!(health
        .missing
        .iter()
        .any(|reason| reason == "HOSTING_GENERATION_STALE"));

    let device = fx.hosting.load_grant(device_grant_id).unwrap().unwrap();
    let old_permit = fx
        .app
        .authorize_hosting_action(
            fx.hosting
                .list_grants(asend_kernel::HostingTenantScope::Any, None, None)
                .unwrap()
                .into_iter()
                .find(|grant| grant.kind == HostingGrantKind::RuntimePermit)
                .unwrap()
                .grant_id,
            "storage",
        )
        .unwrap_err();
    assert_eq!(old_permit.code, "HOSTING_GENERATION_STALE");
    assert_eq!(device.instance_generation, 1);

    let new_device = device_grant(&fx, "nd08-device-gen2", vec!["storage"]);
    let new_group = group_grant(&fx, "nd08-group-gen2", vec!["storage"]);
    assert_eq!(new_device.instance_generation, 2);
    assert_eq!(new_group.instance_generation, 2);
    let new_permit = permit(&fx, "nd08-permit-gen2", &new_device, &new_group, 2);
    assert_eq!(new_permit.instance_generation, 2);
    assert_eq!(
        fx.hosting
            .load_assignment(assignment_id)
            .unwrap()
            .unwrap()
            .writer_generation,
        1
    );
    assert_eq!(lease_id.len(), 16);
}

#[test]
fn nd13_after_switch_old_writer_restart_and_old_generation_are_rejected() {
    let fx = fixture();
    let (_device_grant_id, assignment_id, lease_id) = active_assignment(&fx, "nd13");
    let lease = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    fx.app
        .freeze_hosting_lease(&HostingLeaseFreezeRequest {
            operation_id: "nd13-freeze".into(),
            caller: caller(&fx),
            lease_id,
            expected_revision: lease.revision,
        })
        .unwrap();
    let staged = fx
        .app
        .stage_hosting_lease(&HostingLeaseStageRequest {
            operation_id: "nd13-stage".into(),
            caller: caller(&fx),
            assignment_id,
            previous_lease_id: lease_id,
            expected_previous_revision: lease.revision + 1,
            target_node_id: fx.node_id,
            lease_until_ms: fx.app.now_ms() + 700_000,
        })
        .unwrap();
    let new_lease_id = staged.lease.lease_id;
    let blocked = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "nd13-activate-blocked".into(),
            caller: caller(&fx),
            lease_id: new_lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: false,
        })
        .unwrap_err();
    assert_eq!(blocked.code, "HOSTING_TAKEOVER_BLOCKED");
    assert_eq!(
        fx.hosting
            .load_assignment(assignment_id)
            .unwrap()
            .unwrap()
            .lease_id,
        Some(lease_id)
    );
    let activated = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "nd13-activate".into(),
            caller: caller(&fx),
            lease_id: new_lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap();
    assert_eq!(activated.assignment.writer_generation, 2);
    let reconciling = fx
        .app
        .begin_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "nd13-reconcile-begin".into(),
            caller: caller(&fx),
            lease_id: new_lease_id,
            expected_revision: activated.lease.revision,
        })
        .unwrap();
    fx.app
        .complete_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "nd13-reconcile-complete".into(),
            caller: caller(&fx),
            lease_id: new_lease_id,
            expected_revision: reconciling.lease.revision,
        })
        .unwrap();

    // Simulate restart/recovery after the switch; old writer remains rejected.
    fx.clock.advance(Duration::from_millis(1_000));
    let repaired = fx.app.recover_hosting_state().unwrap();
    assert_eq!(repaired, 0);
    assert_eq!(
        fx.app
            .authorize_hosting_write(assignment_id, lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_LEASE_CONFLICT"
    );
    let active = fx
        .app
        .authorize_hosting_write(assignment_id, new_lease_id, 2)
        .unwrap();
    assert_eq!(active.lease.lease_id, new_lease_id);
    let assignment = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(assignment.lease_id, Some(new_lease_id));
    assert_eq!(assignment.writer_generation, 2);
}
