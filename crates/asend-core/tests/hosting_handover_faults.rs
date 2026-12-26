use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingLeaseActivateRequest,
    HostingLeaseFreezeRequest, HostingLeaseReconcileRequest, HostingLeaseStageRequest,
    HostingLeaseUnfreezeRequest, HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingEventKind, HostingLease, HostingLeaseState,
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
    node_id: [u8; 16],
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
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
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-handover-faults");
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
    let now_ms = app.now_ms();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "handover-node-1".into(),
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
            operation_id: "handover-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "handover-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "handover-permit-1".into(),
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
            operation_id: "handover-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "handover-lease-1".into(),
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
        clock,
        operator,
        node_id: node.node_id,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

fn freeze(fx: &Fixture, operation_id: &str) -> HostingLease {
    let lease = fx.hosting.load_lease(fx.lease_id).unwrap().unwrap();
    fx.app
        .freeze_hosting_lease(&HostingLeaseFreezeRequest {
            operation_id: operation_id.into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: lease.revision,
        })
        .unwrap()
        .lease
}

fn stage(fx: &Fixture, operation_id: &str) -> asend_kernel::HostingLease {
    let old = fx.hosting.load_lease(fx.lease_id).unwrap().unwrap();
    fx.app
        .stage_hosting_lease(&HostingLeaseStageRequest {
            operation_id: operation_id.into(),
            caller: fx.caller(),
            assignment_id: fx.assignment_id,
            previous_lease_id: fx.lease_id,
            expected_previous_revision: old.revision,
            target_node_id: fx.node_id,
            lease_until_ms: fx.app.now_ms() + 700_000,
        })
        .unwrap()
        .lease
}

#[test]
fn nd12_explicit_unfreeze_allowed_only_before_registration_without_active_target() {
    let fx = fixture();
    let frozen = freeze(&fx, "nd12-freeze");
    assert_eq!(frozen.state, HostingLeaseState::Frozen);
    assert_eq!(
        fx.app
            .authorize_hosting_write(fx.assignment_id, fx.lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_LEASE_CONFLICT"
    );

    let mut request = HostingLeaseUnfreezeRequest {
        operation_id: "nd12-unfreeze".into(),
        caller: fx.caller(),
        lease_id: fx.lease_id,
        expected_revision: frozen.revision,
    };
    let unauthorized = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            caller: fx
                .app
                .caller(CallerKind::Desktop, Subject::new([0x31; 16], [0x32; 16]))
                .unwrap(),
            ..request.clone()
        })
        .unwrap_err();
    assert_eq!(unauthorized.code, "HOSTING_NOT_AUTHORIZED");
    request.expected_revision = frozen.revision + 1;
    assert_eq!(
        fx.app.unfreeze_hosting_lease(&request).unwrap_err().code,
        "HOSTING_VERSION_CONFLICT"
    );
    request.expected_revision = frozen.revision;
    let unfrozen = fx.app.unfreeze_hosting_lease(&request).unwrap();
    assert_eq!(unfrozen.lease.state, HostingLeaseState::Held);
    assert_eq!(unfrozen.lease.revision, frozen.revision + 1);
    assert_eq!(unfrozen.assignment.state, HostingAssignmentState::Active);
    assert_eq!(unfrozen.assignment.lease_id, Some(fx.lease_id));
    assert_eq!(unfrozen.assignment.writer_generation, 1);
    assert!(fx
        .app
        .authorize_hosting_write(fx.assignment_id, fx.lease_id, 1)
        .is_ok());
    let replay = fx.app.unfreeze_hosting_lease(&request).unwrap();
    assert_eq!(replay.lease.lease_id, fx.lease_id);
    assert_eq!(replay.lease.state, HostingLeaseState::Held);
    let events = fx.app.hosting_events(200).unwrap();
    assert!(events
        .iter()
        .any(|event| event.kind == HostingEventKind::LeaseChanged
            && event.result_code == "UNFROZEN"
            && event.target_id == fx.lease_id));

    let frozen = freeze(&fx, "nd12-freeze-staged");
    let staged = stage(&fx, "nd12-stage");
    assert_eq!(staged.state, HostingLeaseState::Staged);
    let unfrozen_with_target = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "nd12-unfreeze-staged".into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: frozen.revision,
        })
        .unwrap();
    assert_eq!(unfrozen_with_target.lease.state, HostingLeaseState::Held);
    assert_eq!(unfrozen_with_target.assignment.lease_id, Some(fx.lease_id));
    let cancelled = fx.hosting.load_lease(staged.lease_id).unwrap().unwrap();
    assert_eq!(cancelled.state, HostingLeaseState::Blocked);
    assert_eq!(
        cancelled.blocked_reason.as_deref(),
        Some("ROLLED_BACK_TARGET_NOT_ACTIVATED")
    );
    let stage_after_rollback = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "nd12-activate-stale-target".into(),
            caller: fx.caller(),
            lease_id: staged.lease_id,
            previous_lease_id: fx.lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap_err();
    assert_eq!(stage_after_rollback.code, "HOSTING_LEASE_CONFLICT");
    assert!(fx
        .app
        .authorize_hosting_write(fx.assignment_id, fx.lease_id, 1)
        .is_ok());
    let events = fx.app.hosting_events(200).unwrap();
    assert!(events
        .iter()
        .any(|event| event.kind == HostingEventKind::LeaseChanged
            && event.result_code == "ROLLED_BACK"
            && event.target_id == staged.lease_id));

    // Expired frozen lease cannot be revived by unfreezing.
    let frozen = freeze(&fx, "nd12-freeze-expired");
    fx.clock.advance(Duration::from_millis(800_000));
    let expired = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "nd12-unfreeze-expired".into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: frozen.revision,
        })
        .unwrap_err();
    assert_eq!(expired.code, "HOSTING_LEASE_EXPIRED");
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
}

#[test]
fn nd12_unfreeze_rejected_after_activation_registration() {
    let fx = fixture();
    let frozen = freeze(&fx, "nd12-reg-freeze");
    let staged = stage(&fx, "nd12-reg-stage");
    let activated = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "nd12-reg-activate".into(),
            caller: fx.caller(),
            lease_id: staged.lease_id,
            previous_lease_id: fx.lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap();
    assert_eq!(activated.assignment.lease_id, Some(staged.lease_id));
    assert_eq!(activated.assignment.writer_generation, 2);
    let denied = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "nd12-reg-unfreeze-old".into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: frozen.revision,
        })
        .unwrap_err();
    assert_eq!(denied.code, "HOSTING_LEASE_CONFLICT");
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );
    assert_eq!(
        fx.hosting
            .load_assignment(fx.assignment_id)
            .unwrap()
            .unwrap()
            .lease_id,
        Some(staged.lease_id)
    );
}

#[test]
fn nd14_response_lost_partial_activation_blocks_dual_unfreeze_and_recovers_authoritatively() {
    let fx = fixture();
    let _frozen = freeze(&fx, "nd14-freeze");
    let staged = stage(&fx, "nd14-stage");
    let mut activated = staged.clone();
    activated.state = HostingLeaseState::Activated;
    activated.revision = staged.revision + 1;
    activated.operation_id = "nd14-activated-response-lost".into();
    activated.updated_ms = activated.created_ms;
    fx.hosting.save_lease(&activated).unwrap();
    assert_eq!(
        fx.hosting
            .load_assignment(fx.assignment_id)
            .unwrap()
            .unwrap()
            .lease_id,
        Some(fx.lease_id)
    );

    // Switch registration response is unknown: new target is activated but
    // assignment still points at the frozen old lease. Dual unfreeze must fail.
    let unfreeze = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "nd14-unfreeze-old".into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: 2,
        })
        .unwrap_err();
    assert_eq!(unfreeze.code, "HOSTING_LEASE_CONFLICT");
    assert_eq!(
        fx.hosting.load_lease(fx.lease_id).unwrap().unwrap().state,
        HostingLeaseState::Frozen
    );

    // Authoritative recovery repairs the assignment switch, never rolls back.
    assert_eq!(fx.app.recover_hosting_state().unwrap(), 1);
    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    assert_eq!(assignment.lease_id, Some(staged.lease_id));
    assert_eq!(assignment.writer_generation, 2);
    let retry_unfreeze = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "nd14-unfreeze-old-after-recover".into(),
            caller: fx.caller(),
            lease_id: fx.lease_id,
            expected_revision: 2,
        })
        .unwrap_err();
    assert_eq!(retry_unfreeze.code, "HOSTING_LEASE_CONFLICT");
    assert_eq!(
        fx.app
            .authorize_hosting_write(fx.assignment_id, fx.lease_id, 1)
            .unwrap_err()
            .code,
        "HOSTING_LEASE_CONFLICT"
    );
    let activated = fx.hosting.load_lease(staged.lease_id).unwrap().unwrap();
    assert_eq!(activated.state, HostingLeaseState::Activated);
    let reconciling = fx
        .app
        .begin_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "nd14-reconcile-begin".into(),
            caller: fx.caller(),
            lease_id: staged.lease_id,
            expected_revision: activated.revision,
        })
        .unwrap();
    assert_eq!(reconciling.lease.state, HostingLeaseState::Reconciling);
    fx.app
        .complete_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "nd14-reconcile-complete".into(),
            caller: fx.caller(),
            lease_id: staged.lease_id,
            expected_revision: reconciling.lease.revision,
        })
        .unwrap();
    assert!(fx
        .app
        .authorize_hosting_write(fx.assignment_id, staged.lease_id, 2)
        .is_ok());
}
