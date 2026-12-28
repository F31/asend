use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingLeaseActivateRequest,
    HostingLeaseFreezeRequest, HostingLeaseReconcileRequest, HostingLeaseRenewRequest,
    HostingLeaseStageRequest, HostingLeaseUnfreezeRequest, HostingNodeRegisterRequest,
    HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingAssignmentState, HostingLeaseState, HostingProviderKind, HostingRepository,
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

    fn advance(&self, duration: Duration) {
        let mut now = self.now.lock().unwrap();
        *now += duration;
    }

    fn rewind(&self, duration: Duration) {
        let mut now = self.now.lock().unwrap();
        *now -= duration;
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
    node_id: [u8; 16],
    group_id: [u8; 16],
    permit_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-migration");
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
            operation_id: "mig-node-1".into(),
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
            operation_id: "mig-device-1".into(),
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
            operation_id: "mig-group-1".into(),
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
            operation_id: "mig-permit-1".into(),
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
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator,
        member,
        node_id: node.node_id,
        group_id,
        permit_id: permit.grant_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn create_assignment(fx: &Fixture, operation_id: &str) -> asend_kernel::HostingAssignment {
    fx.app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: operation_id.into(),
            caller: caller(fx, fx.operator),
            permit_id: fx.permit_id,
        })
        .unwrap()
}

fn acquire(fx: &Fixture, operation_id: &str, assignment_id: [u8; 16], until: u64) -> [u8; 16] {
    let outcome = fx
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: operation_id.into(),
            caller: caller(fx, fx.operator),
            assignment_id,
            lease_until_ms: until,
        })
        .unwrap();
    assert_eq!(outcome.lease.state, HostingLeaseState::Held);
    assert_eq!(outcome.assignment.state, HostingAssignmentState::Active);
    outcome.lease.lease_id
}

#[test]
fn assignment_lease_single_writer_and_migration_require_isolated_old_writer() {
    let fx = fixture();
    let now_ms = 1_000_000;

    let unauthorized_assignment = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "mig-assignment-nonmember".into(),
            caller: caller(&fx, fx.member),
            permit_id: fx.permit_id,
        })
        .unwrap_err();
    assert_eq!(unauthorized_assignment.code, "HOSTING_NOT_AUTHORIZED");

    let assignment = create_assignment(&fx, "mig-assignment-1");
    assert_eq!(assignment.state, HostingAssignmentState::Preparing);
    assert_eq!(assignment.group_id, fx.group_id);
    assert_eq!(assignment.node_id, fx.node_id);
    assert_eq!(assignment.quota_bytes, 4_000);
    assert_eq!(assignment.writer_generation, 1);
    assert_eq!(assignment.lease_id, None);
    let replay_assignment = create_assignment(&fx, "mig-assignment-1");
    assert_eq!(replay_assignment.assignment_id, assignment.assignment_id);
    let missing_permit = fx
        .app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "mig-assignment-missing-permit".into(),
            caller: caller(&fx, fx.operator),
            permit_id: [0xee; 16],
        })
        .unwrap_err();
    assert_eq!(missing_permit.code, "HOSTING_GRANT_NOT_FOUND");

    let lease_id = acquire(
        &fx,
        "mig-acquire-1",
        assignment.assignment_id,
        now_ms + 60_000,
    );
    let acquired = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 1);
    assert!(acquired.is_ok());
    assert_eq!(acquired.unwrap().lease.state, HostingLeaseState::Held);
    let replay_acquire = fx
        .app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "mig-acquire-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 60_000,
        })
        .unwrap();
    assert_eq!(replay_acquire.lease.lease_id, lease_id);
    assert!(fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 1)
        .is_ok());
    let old_generation_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 2)
        .unwrap_err();
    assert_eq!(old_generation_write.code, "HOSTING_GENERATION_STALE");
    let no_lease_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, [0xef; 16], 1)
        .unwrap_err();
    assert_eq!(no_lease_write.code, "HOSTING_LEASE_NOT_FOUND");

    let renewed = fx
        .app
        .renew_hosting_lease(&HostingLeaseRenewRequest {
            operation_id: "mig-renew-1".into(),
            caller: caller(&fx, fx.operator),
            lease_id,
            expected_revision: 1,
            lease_until_ms: now_ms + 90_000,
        })
        .unwrap();
    assert_eq!(renewed.lease.revision, 2);
    assert_eq!(renewed.lease.expires_ms, now_ms + 90_000);
    assert_eq!(renewed.assignment.lease_until_ms, now_ms + 90_000);
    let stale_renew = fx
        .app
        .renew_hosting_lease(&HostingLeaseRenewRequest {
            operation_id: "mig-renew-stale".into(),
            caller: caller(&fx, fx.operator),
            lease_id,
            expected_revision: 1,
            lease_until_ms: now_ms + 120_000,
        })
        .unwrap_err();
    assert_eq!(stale_renew.code, "HOSTING_VERSION_CONFLICT");

    // Stage while the old lease is still active must fail.
    let premature_stage = fx
        .app
        .stage_hosting_lease(&HostingLeaseStageRequest {
            operation_id: "mig-stage-premature".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: assignment.assignment_id,
            previous_lease_id: lease_id,
            expected_previous_revision: 2,
            target_node_id: fx.node_id,
            lease_until_ms: now_ms + 200_000,
        })
        .unwrap_err();
    assert_eq!(premature_stage.code, "HOSTING_LEASE_CONFLICT");

    let frozen = fx
        .app
        .freeze_hosting_lease(&HostingLeaseFreezeRequest {
            operation_id: "mig-freeze-1".into(),
            caller: caller(&fx, fx.operator),
            lease_id,
            expected_revision: 2,
        })
        .unwrap();
    assert_eq!(frozen.lease.state, HostingLeaseState::Frozen);
    assert_eq!(frozen.lease.revision, 3);
    let frozen_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(frozen_write.code, "HOSTING_LEASE_CONFLICT");
    let frozen_renew = fx
        .app
        .renew_hosting_lease(&HostingLeaseRenewRequest {
            operation_id: "mig-renew-frozen".into(),
            caller: caller(&fx, fx.operator),
            lease_id,
            expected_revision: 3,
            lease_until_ms: now_ms + 150_000,
        })
        .unwrap_err();
    assert_eq!(frozen_renew.code, "HOSTING_LEASE_CONFLICT");

    let staged = fx
        .app
        .stage_hosting_lease(&HostingLeaseStageRequest {
            operation_id: "mig-stage-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: assignment.assignment_id,
            previous_lease_id: lease_id,
            expected_previous_revision: 3,
            target_node_id: fx.node_id,
            lease_until_ms: now_ms + 200_000,
        })
        .unwrap();
    let new_lease_id = staged.lease.lease_id;
    assert_eq!(staged.lease.state, HostingLeaseState::Staged);
    assert_eq!(staged.lease.writer_generation, 2);
    assert_eq!(staged.assignment.lease_id, Some(lease_id));
    let staged_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, new_lease_id, 2)
        .unwrap_err();
    assert_eq!(staged_write.code, "HOSTING_LEASE_CONFLICT");

    let blocked = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "mig-activate-blocked".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: false,
        })
        .unwrap_err();
    assert_eq!(blocked.code, "HOSTING_TAKEOVER_BLOCKED");
    let still_staged = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(still_staged.code, "HOSTING_LEASE_CONFLICT");

    let activated = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "mig-activate-1".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap();
    assert_eq!(activated.lease.state, HostingLeaseState::Activated);
    assert_eq!(activated.assignment.lease_id, Some(new_lease_id));
    assert_eq!(activated.assignment.writer_generation, 2);
    let old_lease_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(old_lease_write.code, "HOSTING_LEASE_CONFLICT");
    let activated_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, new_lease_id, 2)
        .unwrap_err();
    assert_eq!(activated_write.code, "HOSTING_LEASE_CONFLICT");

    let reconciling = fx
        .app
        .begin_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "mig-reconcile-begin".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            expected_revision: 2,
        })
        .unwrap();
    assert_eq!(reconciling.lease.state, HostingLeaseState::Reconciling);
    let reconciling_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, new_lease_id, 2)
        .unwrap_err();
    assert_eq!(reconciling_write.code, "HOSTING_LEASE_CONFLICT");
    let completed = fx
        .app
        .complete_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "mig-reconcile-complete".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            expected_revision: 3,
        })
        .unwrap();
    assert_eq!(completed.lease.state, HostingLeaseState::Held);
    assert_eq!(completed.lease.revision, 4);
    let new_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, new_lease_id, 2)
        .unwrap();
    assert_eq!(new_write.lease.lease_id, new_lease_id);
    assert_eq!(new_write.assignment.writer_generation, 2);

    // Expired leases block writes and renewal.
    fx.clock.advance(Duration::from_millis(200_001));
    let expired_write = fx
        .app
        .authorize_hosting_write(assignment.assignment_id, new_lease_id, 2)
        .unwrap_err();
    assert_eq!(expired_write.code, "HOSTING_LEASE_EXPIRED");
    let expired_now = fx
        .clock
        .now
        .lock()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expired_renew = fx
        .app
        .renew_hosting_lease(&HostingLeaseRenewRequest {
            operation_id: "mig-renew-expired".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            expected_revision: 4,
            lease_until_ms: expired_now + 30_000,
        })
        .unwrap_err();
    assert_eq!(expired_renew.code, "HOSTING_LEASE_EXPIRED");
}

#[test]
fn hosting_restart_recovery_adopts_orphan_lease_and_repairs_partial_activation() {
    let fx = fixture();
    let now_ms = 1_000_000;
    let assignment = create_assignment(&fx, "mig-recover-assignment");
    let assignment_id = assignment.assignment_id;

    // Crash after initial lease save, before assignment switch: orphan Held lease is adopted.
    let orphan_lease = asend_kernel::HostingLease {
        lease_id: [0x71; 16],
        assignment_id,
        owner_node_id: fx.node_id,
        writer_generation: 1,
        state: HostingLeaseState::Held,
        acquired_ms: now_ms,
        renewed_ms: now_ms,
        expires_ms: now_ms + 60_000,
        revision: 1,
        tenant_id: None,
        blocked_reason: None,
        operation_id: "mig-orphan-lease-op".into(),
        created_ms: now_ms,
        updated_ms: now_ms,
    };
    fx.hosting.save_lease(&orphan_lease).unwrap();
    let repaired = fx.app.recover_hosting_state().unwrap();
    assert_eq!(repaired, 1);
    let adopted = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(adopted.state, HostingAssignmentState::Active);
    assert_eq!(adopted.lease_id, Some(orphan_lease.lease_id));
    assert!(fx
        .app
        .authorize_hosting_write(assignment_id, orphan_lease.lease_id, 1)
        .is_ok());

    // Crash after renew lease, before assignment lease_until sync: recovery syncs expiry.
    let renewed_lease = asend_kernel::HostingLease {
        state: HostingLeaseState::Held,
        renewed_ms: now_ms + 5_000,
        expires_ms: now_ms + 90_000,
        revision: 2,
        operation_id: "mig-orphan-renew-op".into(),
        updated_ms: now_ms + 5_000,
        ..orphan_lease.clone()
    };
    fx.hosting.save_lease(&renewed_lease).unwrap();
    assert_eq!(fx.app.recover_hosting_state().unwrap(), 1);
    let synced = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(synced.lease_until_ms, now_ms + 90_000);
    assert!(synced.revision > adopted.revision);

    // Crash after activating new lease, before assignment switch: recovery switches to Activated.
    let frozen_old = asend_kernel::HostingLease {
        state: HostingLeaseState::Frozen,
        revision: 3,
        operation_id: "mig-orphan-freeze-op".into(),
        updated_ms: now_ms + 10_000,
        ..renewed_lease.clone()
    };
    fx.hosting.save_lease(&frozen_old).unwrap();
    let new_activated = asend_kernel::HostingLease {
        lease_id: [0x72; 16],
        assignment_id,
        owner_node_id: fx.node_id,
        writer_generation: 2,
        state: HostingLeaseState::Activated,
        acquired_ms: now_ms + 11_000,
        renewed_ms: now_ms + 11_000,
        expires_ms: now_ms + 200_000,
        revision: 1,
        tenant_id: None,
        blocked_reason: None,
        operation_id: "mig-orphan-activate-op".into(),
        created_ms: now_ms + 11_000,
        updated_ms: now_ms + 11_000,
    };
    fx.hosting.save_lease(&new_activated).unwrap();
    assert_eq!(fx.app.recover_hosting_state().unwrap(), 1);
    let switched = fx.hosting.load_assignment(assignment_id).unwrap().unwrap();
    assert_eq!(switched.lease_id, Some(new_activated.lease_id));
    assert_eq!(switched.writer_generation, 2);
    assert_eq!(
        fx.hosting
            .load_lease(new_activated.lease_id)
            .unwrap()
            .unwrap()
            .state,
        HostingLeaseState::Activated
    );
    let old_write = fx
        .app
        .authorize_hosting_write(assignment_id, orphan_lease.lease_id, 1)
        .unwrap_err();
    assert_eq!(old_write.code, "HOSTING_LEASE_CONFLICT");
    let blocked_write = fx
        .app
        .authorize_hosting_write(assignment_id, new_activated.lease_id, 2)
        .unwrap_err();
    assert_eq!(blocked_write.code, "HOSTING_LEASE_CONFLICT");
}

#[test]
fn expired_held_lease_is_persisted_frozen_and_clock_rollback_cannot_revive_write() {
    let fx = fixture();
    let now_ms = 1_000_000;
    let assignment = create_assignment(&fx, "mig-expire-sweep-assignment");
    let assignment_id = assignment.assignment_id;
    let lease_id = acquire(
        &fx,
        "mig-expire-sweep-lease",
        assignment_id,
        now_ms + 60_000,
    );
    assert!(fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .is_ok());

    fx.clock.advance(Duration::from_millis(60_000));
    let sweep = fx.app.expire_hosting_records().unwrap();
    assert_eq!(sweep.expired_leases, 1);
    let expired = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    assert_eq!(expired.state, HostingLeaseState::Expired);
    assert_eq!(expired.revision, 2);
    let events = fx.app.hosting_events(200).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.target_id == lease_id && event.result_code == "EXPIRED")
            .count(),
        1,
        "{events:?}"
    );
    let events_after_sweep = events.len();
    let replay = fx.app.expire_hosting_records().unwrap();
    assert_eq!(replay.expired_leases, 0);
    assert_eq!(
        fx.app.hosting_events(200).unwrap().len(),
        events_after_sweep
    );

    // Rolling the wall clock back before the recorded expiry must not silently
    // revive the old writer lease.
    fx.clock.rewind(Duration::from_millis(2_000));
    let write = fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(write.code, "HOSTING_LEASE_EXPIRED");
    assert_eq!(
        fx.hosting.load_lease(lease_id).unwrap().unwrap().state,
        HostingLeaseState::Expired
    );
    let unfreeze = fx
        .app
        .unfreeze_hosting_lease(&HostingLeaseUnfreezeRequest {
            operation_id: "mig-expire-unfreeze-attempt".into(),
            caller: caller(&fx, fx.operator),
            lease_id,
            expected_revision: expired.revision,
        })
        .unwrap_err();
    assert_eq!(unfreeze.code, "HOSTING_LEASE_EXPIRED");
    assert_eq!(
        fx.hosting.load_lease(lease_id).unwrap().unwrap().state,
        HostingLeaseState::Expired
    );

    // Recovery remains possible through explicit operator migration with
    // old-writer isolation and reconciliation, incrementing generation/revision.
    let previous = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    let staged = fx
        .app
        .stage_hosting_lease(&HostingLeaseStageRequest {
            operation_id: "mig-expire-stage-new".into(),
            caller: caller(&fx, fx.operator),
            assignment_id,
            previous_lease_id: lease_id,
            expected_previous_revision: previous.revision,
            target_node_id: fx.node_id,
            lease_until_ms: 1_159_000,
        })
        .unwrap();
    let new_lease_id = staged.lease.lease_id;
    assert_eq!(staged.lease.writer_generation, 2);
    let activated = fx
        .app
        .activate_hosting_lease(&HostingLeaseActivateRequest {
            operation_id: "mig-expire-activate-new".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            previous_lease_id: lease_id,
            expected_revision: 1,
            old_writer_isolated: true,
        })
        .unwrap();
    assert_eq!(activated.lease.state, HostingLeaseState::Activated);
    fx.app
        .begin_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "mig-expire-reconcile-begin".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            expected_revision: 2,
        })
        .unwrap();
    let completed = fx
        .app
        .complete_hosting_reconcile(&HostingLeaseReconcileRequest {
            operation_id: "mig-expire-reconcile-complete".into(),
            caller: caller(&fx, fx.operator),
            lease_id: new_lease_id,
            expected_revision: 3,
        })
        .unwrap();
    assert_eq!(completed.lease.state, HostingLeaseState::Held);
    let new_write = fx
        .app
        .authorize_hosting_write(assignment_id, new_lease_id, 2)
        .unwrap();
    assert_eq!(new_write.lease.lease_id, new_lease_id);
    assert_eq!(new_write.assignment.writer_generation, 2);
}

#[test]
fn expired_lease_observed_by_write_or_renew_persists_frozen_without_sweep() {
    let fx = fixture();
    let now_ms = 1_000_000;
    let assignment = create_assignment(&fx, "mig-expire-write-assignment");
    let assignment_id = assignment.assignment_id;
    let lease_id = acquire(
        &fx,
        "mig-expire-write-lease",
        assignment_id,
        now_ms + 60_000,
    );
    fx.clock.advance(Duration::from_millis(60_001));
    let write = fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(write.code, "HOSTING_LEASE_EXPIRED");
    let expired = fx.hosting.load_lease(lease_id).unwrap().unwrap();
    assert_eq!(expired.state, HostingLeaseState::Expired);
    assert_eq!(expired.revision, 2);
    fx.clock.rewind(Duration::from_millis(2_000));
    let rolled_back = fx
        .app
        .authorize_hosting_write(assignment_id, lease_id, 1)
        .unwrap_err();
    assert_eq!(rolled_back.code, "HOSTING_LEASE_EXPIRED");

    let fx2 = fixture();
    let assignment = create_assignment(&fx2, "mig-expire-renew-assignment");
    let assignment_id = assignment.assignment_id;
    let lease_id = acquire(
        &fx2,
        "mig-expire-renew-lease",
        assignment_id,
        now_ms + 60_000,
    );
    fx2.clock.advance(Duration::from_millis(60_001));
    let renew = fx2
        .app
        .renew_hosting_lease(&HostingLeaseRenewRequest {
            operation_id: "mig-expire-renew-attempt".into(),
            caller: caller(&fx2, fx2.operator),
            lease_id,
            expected_revision: 1,
            lease_until_ms: 1_200_000,
        })
        .unwrap_err();
    assert_eq!(renew.code, "HOSTING_LEASE_EXPIRED");
    let expired = fx2.hosting.load_lease(lease_id).unwrap().unwrap();
    assert_eq!(expired.state, HostingLeaseState::Expired);
    assert_eq!(expired.revision, 2);
    assert_eq!(
        fx2.app
            .hosting_events(200)
            .unwrap()
            .iter()
            .filter(|event| event.target_id == lease_id && event.result_code == "EXPIRED")
            .count(),
        1
    );
}
