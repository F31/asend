use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGroupGrantRequest, HostingLeaseAcquireRequest, HostingNodeRegisterRequest,
    HostingObjectRetrieveRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingContentStore, HostingContentStoreError, HostingProviderKind, HostingRepository,
    HostingStorageAccessControl, HostingStorageCapabilities, HostingStorageDecisionDenial,
    HostingStoragePlaintextVisibility, HostingStorageRevocationPropagation, HostingTenantScope,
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

#[derive(Clone, Default)]
struct RejectingExternalStore {
    writes: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
    erases: Arc<AtomicUsize>,
}

impl RejectingExternalStore {
    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn erases(&self) -> usize {
        self.erases.load(Ordering::SeqCst)
    }
}

impl HostingContentStore for RejectingExternalStore {
    fn capabilities(&self) -> HostingStorageCapabilities {
        HostingStorageCapabilities {
            external_object_storage: true,
            access_control: HostingStorageAccessControl::PerRequestAuthorization,
            revocation_propagation: HostingStorageRevocationPropagation::None,
            max_cache_ttl_ms: 60_000,
            region: "external-provider".into(),
            plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
        }
    }

    fn write_object(
        &self,
        _data_dir: &Path,
        _object_id: [u8; 16],
        _bytes: &[u8],
    ) -> Result<String, HostingContentStoreError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(HostingContentStoreError::Io)
    }

    fn read_object(
        &self,
        _data_dir: &Path,
        _storage_ref: &str,
    ) -> Result<Vec<u8>, HostingContentStoreError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Err(HostingContentStoreError::Io)
    }

    fn erase_object(
        &self,
        _data_dir: &Path,
        _storage_ref: &str,
    ) -> Result<bool, HostingContentStoreError> {
        self.erases.fetch_add(1, Ordering::SeqCst);
        Err(HostingContentStoreError::Io)
    }
}

struct Fixture {
    dir: PathBuf,
    guard: DataDir,
    clock: Arc<TestClock>,
    hosting: Arc<HostingManager>,
    app: AppService,
    store: RejectingExternalStore,
    operator: Subject,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open_app(
    guard: &DataDir,
    clock: Arc<TestClock>,
    hosting: Arc<HostingManager>,
    store: Option<Arc<dyn HostingContentStore>>,
) -> AppService {
    let app = AppService::open(
        guard,
        Arc::new(JsonBindingRepository::from_data_dir(guard)),
        Arc::new(OperationRepository::from_data_dir(guard, OPERATIONS_FILE)),
        clock,
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting,
    );
    match store {
        Some(store) => app.with_hosting_content_store(store),
        None => app,
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-storage-adapter");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000),
    ));
    let store = RejectingExternalStore::default();
    let app = open_app(
        &guard,
        clock.clone(),
        hosting.clone(),
        Some(Arc::new(store.clone())),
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
            operation_id: "adapter-node-1".into(),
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
            operation_id: "adapter-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "adapter-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "adapter-permit-1".into(),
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
            operation_id: "adapter-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "adapter-lease-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 500_000,
        })
        .unwrap();
    Fixture {
        dir,
        guard,
        clock,
        hosting,
        app,
        store,
        operator,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

fn caller(fx: &Fixture) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, fx.operator).unwrap()
}

#[test]
fn nd39_external_storage_without_strict_revocation_is_not_selected_for_write_or_read() {
    let fx = fixture();
    assert_eq!(
        fx.app.hosting_storage_adapter_decision(),
        Err(HostingStorageDecisionDenial::RevocationUnproven)
    );
    let source = fx.dir.join("adapter-source.bin");
    std::fs::write(&source, b"strict revocation candidate bytes").unwrap();
    let rejected = fx
        .app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: "adapter-import-rejected".into(),
            caller: caller(&fx),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source.clone(),
            retention_ms: 500_000,
        })
        .unwrap_err();
    assert_eq!(rejected.code, "HOSTING_STORAGE_REVOCATION_UNPROVEN");
    assert_eq!(fx.store.writes(), 0);
    assert_eq!(fx.store.reads(), 0);
    assert!(fx
        .hosting
        .list_objects(HostingTenantScope::SelfHosted, None, None)
        .unwrap()
        .is_empty());

    // A local controlled store remains eligible and can publish a real object.
    let local_app = open_app(&fx.guard, fx.clock.clone(), fx.hosting.clone(), None);
    assert_eq!(local_app.hosting_storage_adapter_decision(), Ok(()));
    let imported = local_app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: "adapter-local-import".into(),
            caller: fx.app.caller(CallerKind::Desktop, fx.operator).unwrap(),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source,
            retention_ms: 500_000,
        })
        .unwrap();

    // Reopening with the ineligible external store must reject reads before
    // touching the external store; revocation/cleanup APIs remain available.
    let rejected_read_app = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        Some(Arc::new(fx.store.clone())),
    );
    let read_error = rejected_read_app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: rejected_read_app
                .caller(CallerKind::Desktop, fx.operator)
                .unwrap(),
            object_id: imported.object_id,
        })
        .unwrap_err();
    assert_eq!(read_error.code, "HOSTING_STORAGE_REVOCATION_UNPROVEN");
    assert_eq!(fx.store.reads(), 0);
    assert_eq!(fx.store.writes(), 0);

    // Cleanup remains available but must not touch the ineligible external
    // store and must keep reporting that controlled erasure was not executed.
    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    let revoked = rejected_read_app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "adapter-revoke".into(),
            caller: rejected_read_app
                .caller(CallerKind::Desktop, fx.operator)
                .unwrap(),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    assert_eq!(revoked.state, asend_kernel::HostingAssignmentState::Revoked);
    let cleanup = rejected_read_app
        .cleanup_hosting_assignment(&HostingCleanupRequest {
            operation_id: "adapter-cleanup".into(),
            caller: rejected_read_app
                .caller(CallerKind::Desktop, fx.operator)
                .unwrap(),
            assignment_id: fx.assignment_id,
        })
        .unwrap();
    assert_eq!(cleanup.controlled_replicas_erased, 0);
    assert!(cleanup
        .remaining_obligations
        .iter()
        .any(|item| item == "CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED"));
    assert!(!cleanup.user_local_copies_removed);
    assert_eq!(fx.store.erases(), 0);
    let replica = fx
        .hosting
        .list_replicas(HostingTenantScope::SelfHosted, Some(imported.object_id))
        .unwrap()
        .remove(0);
    let hosted_path = fx
        .dir
        .join(asend_kernel::config::HOSTING_CONTENT_DIR)
        .join(replica.storage_ref);
    assert!(hosted_path.exists());
}
