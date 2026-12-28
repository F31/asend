use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingObjectRetrieveRequest, HostingPermitRequest,
    OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::{
    Clock, HostingContentStore, HostingContentStoreError, HostingExternalStorageReview,
    HostingProviderKind, HostingRepository, HostingStorageAccessControl,
    HostingStorageCapabilities, HostingStorageDecisionDenial, HostingStoragePlaintextVisibility,
    HostingStorageRevocationPropagation, HostingTenantScope, Subject,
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
struct StrictExternalStore {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    writes: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
    erases: Arc<AtomicUsize>,
}

impl StrictExternalStore {
    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn erases(&self) -> usize {
        self.erases.load(Ordering::SeqCst)
    }

    fn object_count(&self) -> usize {
        self.objects.lock().unwrap().len()
    }
}

fn hex16(bytes: [u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

impl HostingContentStore for StrictExternalStore {
    fn capabilities(&self) -> HostingStorageCapabilities {
        HostingStorageCapabilities {
            external_object_storage: true,
            access_control: HostingStorageAccessControl::PerRequestAuthorization,
            revocation_propagation: HostingStorageRevocationPropagation::Immediate,
            max_cache_ttl_ms: 0,
            region: "external-region-a".into(),
            plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
        }
    }

    fn write_object(
        &self,
        _data_dir: &Path,
        object_id: [u8; 16],
        bytes: &[u8],
    ) -> Result<String, HostingContentStoreError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        let storage_ref = format!("objects/{}.bin", hex16(object_id));
        self.objects
            .lock()
            .unwrap()
            .insert(storage_ref.clone(), bytes.to_vec());
        Ok(storage_ref)
    }

    fn read_object(
        &self,
        _data_dir: &Path,
        storage_ref: &str,
    ) -> Result<Vec<u8>, HostingContentStoreError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.objects
            .lock()
            .unwrap()
            .get(storage_ref)
            .cloned()
            .ok_or(HostingContentStoreError::NotFound)
    }

    fn erase_object(
        &self,
        _data_dir: &Path,
        storage_ref: &str,
    ) -> Result<bool, HostingContentStoreError> {
        self.erases.fetch_add(1, Ordering::SeqCst);
        Ok(self.objects.lock().unwrap().remove(storage_ref).is_some())
    }
}

struct Fixture {
    dir: PathBuf,
    guard: DataDir,
    clock: Arc<TestClock>,
    hosting: Arc<HostingManager>,
    store: StrictExternalStore,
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
    store: &StrictExternalStore,
    external_enabled: bool,
    review: Option<HostingExternalStorageReview>,
) -> AppService {
    let mut app = AppService::open(
        guard,
        Arc::new(JsonBindingRepository::from_data_dir(guard)),
        Arc::new(OperationRepository::from_data_dir(guard, OPERATIONS_FILE)),
        clock,
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting,
    )
    .with_hosting_content_store(Arc::new(store.clone()));
    if external_enabled {
        app = app.with_hosting_external_storage_enabled(true);
    }
    if let Some(review) = review {
        app = app.with_hosting_external_storage_review(review);
    }
    app
}

fn valid_review() -> HostingExternalStorageReview {
    HostingExternalStorageReview {
        adapter_label: "external-object-store-review".into(),
        dependency: "none-yet".into(),
        license: "NO_ASSET_SELECTED".into(),
        platforms: vec!["linux".into(), "windows".into()],
        binary_size_impact_bytes: 1,
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-external-storage-gate");
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let clock = Arc::new(TestClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000),
    ));
    let store = StrictExternalStore::default();
    let app = open_app(&guard, clock.clone(), hosting.clone(), &store, false, None);
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x21; 16], [0x22; 16]);
    let group_id = [0xc1; 16];
    app.save_group(group_id, 1, &[(operator, [0x91; 32]), (member, [0x92; 32])])
        .unwrap();
    let now_ms = 1_000_000;
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "gate-node-1".into(),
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
            operation_id: "gate-device-1".into(),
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
            operation_id: "gate-group-1".into(),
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
            operation_id: "gate-permit-1".into(),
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
            operation_id: "gate-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "gate-lease-1".into(),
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
        store,
        operator,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

#[test]
fn nd39_external_storage_is_disabled_by_default_until_explicit_review_opt_in() {
    let fx = fixture();
    let source = fx.dir.join("external-gate-source.bin");
    let source_bytes = b"strict external storage gate bytes";
    std::fs::write(&source, source_bytes).unwrap();

    let import = |app: &AppService, operation_id: &str| {
        app.import_hosting_file(&HostingFileImportRequest {
            operation_id: operation_id.into(),
            caller: app.caller(CallerKind::Desktop, fx.operator).unwrap(),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source.clone(),
            retention_ms: 500_000,
        })
    };

    // Default off: external capability declaration alone is not enough.
    let default_app = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        &fx.store,
        false,
        Some(valid_review()),
    );
    assert_eq!(
        default_app.hosting_storage_adapter_decision(),
        Err(HostingStorageDecisionDenial::ExternalStorageDisabled)
    );
    let disabled = import(&default_app, "gate-import-default-off").unwrap_err();
    assert_eq!(disabled.code, "HOSTING_EXTERNAL_STORAGE_DISABLED");
    assert_eq!(fx.store.writes(), 0);
    assert_eq!(fx.store.reads(), 0);
    assert_eq!(fx.store.object_count(), 0);

    // Explicit opt-in without a review is still rejected, as is an incomplete
    // dependency/license/platform/size review.
    let no_review = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        &fx.store,
        true,
        None,
    );
    assert_eq!(
        no_review.hosting_storage_adapter_decision(),
        Err(HostingStorageDecisionDenial::ExternalReviewUnproven)
    );
    let unproven = import(&no_review, "gate-import-no-review").unwrap_err();
    assert_eq!(unproven.code, "HOSTING_STORAGE_REVIEW_UNPROVEN");
    let invalid_review = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        &fx.store,
        true,
        Some(HostingExternalStorageReview {
            dependency: "".into(),
            ..valid_review()
        }),
    );
    assert_eq!(
        invalid_review.hosting_storage_adapter_decision(),
        Err(HostingStorageDecisionDenial::ExternalReviewUnproven)
    );
    let invalid = import(&invalid_review, "gate-import-invalid-review").unwrap_err();
    assert_eq!(invalid.code, "HOSTING_STORAGE_REVIEW_UNPROVEN");
    assert_eq!(fx.store.writes(), 0);
    assert_eq!(fx.store.object_count(), 0);

    // Explicit opt-in plus complete review admits the strict-compliant
    // external adapter through the local admission gate.
    let enabled = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        &fx.store,
        true,
        Some(valid_review()),
    );
    assert_eq!(enabled.hosting_storage_adapter_decision(), Ok(()));
    let imported = import(&enabled, "gate-import-approved").unwrap();
    assert_eq!(fx.store.writes(), 1);
    assert_eq!(fx.store.object_count(), 1);
    let reads_after_import = fx.store.reads();
    let retrieved = enabled
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: enabled.caller(CallerKind::Desktop, fx.operator).unwrap(),
            object_id: imported.object_id,
        })
        .unwrap();
    assert_eq!(retrieved.bytes, source_bytes);
    assert!(!retrieved.member_saved);
    assert_eq!(fx.store.reads(), reads_after_import + 1);

    // Reopening with the default policy (off) rejects reads before touching
    // the external adapter, even for an already-persisted hosted object.
    let disabled_again = open_app(
        &fx.guard,
        fx.clock.clone(),
        fx.hosting.clone(),
        &fx.store,
        false,
        None,
    );
    let rejected_read = disabled_again
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: disabled_again
                .caller(CallerKind::Desktop, fx.operator)
                .unwrap(),
            object_id: imported.object_id,
        })
        .unwrap_err();
    assert_eq!(rejected_read.code, "HOSTING_EXTERNAL_STORAGE_DISABLED");
    assert_eq!(fx.store.reads(), reads_after_import + 1);
    assert_eq!(fx.store.writes(), 1);
    assert_eq!(fx.store.object_count(), 1);
    assert_eq!(fx.store.erases(), 0);
    assert!(!fx
        .hosting
        .list_objects(HostingTenantScope::SelfHosted, None, None)
        .unwrap()
        .is_empty());
}
