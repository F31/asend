use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingDeviceGrantRequest, HostingFileImportRequest, HostingGroupGrantRequest,
    HostingLeaseAcquireRequest, HostingNodeRegisterRequest, HostingObjectCopyRequest,
    HostingObjectPrepareRequest, HostingObjectPublishRequest, HostingObjectRetrieveRequest,
    HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::{HOSTING_CONTENT_DIR, HOSTING_MAX_OBJECT_BYTES};
use asend_kernel::{
    blake3_32, compute_final_digest, Clock, HostingAssignmentState, HostingHealthState,
    HostingObjectState, HostingProviderKind, HostingReplicaState, HostingRepository,
    HostingTenantScope, Subject,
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
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-content");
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
            operation_id: "content-node-1".into(),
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
            operation_id: "content-device-1".into(),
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
            operation_id: "content-group-1".into(),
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
            operation_id: "content-permit-1".into(),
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
            operation_id: "content-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "content-acquire-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: 1_060_000,
        })
        .unwrap();
    assert_eq!(lease.assignment.state, HostingAssignmentState::Active);
    Fixture {
        dir,
        _guard: guard,
        app,
        hosting,
        clock,
        operator,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

fn caller(fx: &Fixture, subject: Subject) -> asend_core::app::CallerContext {
    fx.app.caller(CallerKind::Desktop, subject).unwrap()
}

fn digest_for(manifest_id: [u8; 32], bytes: &[u8]) -> [u8; 32] {
    compute_final_digest(&manifest_id, &[blake3_32(bytes)])
}

fn prepare(
    fx: &Fixture,
    operation_id: &str,
    bytes: &[u8],
    retention_ms: u64,
) -> asend_kernel::HostedObject {
    let manifest_id = [0x52; 32];
    let final_digest = digest_for(manifest_id, bytes);
    fx.app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: operation_id.into(),
            caller: caller(fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id,
            final_digest,
            size_bytes: bytes.len() as u64,
            retention_ms,
        })
        .unwrap()
}

fn copy(
    fx: &Fixture,
    operation_id: &str,
    object_id: [u8; 16],
    source_path: &std::path::Path,
) -> asend_core::app::HostingObjectCopyOutcome {
    fx.app
        .copy_hosting_object_replica(&HostingObjectCopyRequest {
            operation_id: operation_id.into(),
            caller: caller(fx, fx.operator),
            object_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source_path.to_path_buf(),
        })
        .unwrap()
}

fn publish(fx: &Fixture, operation_id: &str, object_id: [u8; 16]) -> asend_kernel::HostedObject {
    fx.app
        .publish_hosting_object(&HostingObjectPublishRequest {
            operation_id: operation_id.into(),
            caller: caller(fx, fx.operator),
            object_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
        })
        .unwrap()
}

#[test]
fn hosted_object_lifecycle_copies_offline_source_publishes_and_retrieves_without_claiming_saved() {
    let fx = fixture();
    let bytes = b"hosted meeting notes bytes";
    let source_path = fx.dir.join("source-notes.bin");
    std::fs::write(&source_path, bytes).unwrap();

    let prepared = prepare(&fx, "content-prepare-1", bytes, 500_000);
    assert_eq!(prepared.state, HostingObjectState::Preparing);
    assert_eq!(prepared.replica_count, 0);
    assert_eq!(prepared.verified_at_ms, None);
    assert_eq!(prepared.source_publisher, fx.operator);
    let prepared_replay = prepare(&fx, "content-prepare-1", bytes, 500_000);
    assert_eq!(prepared_replay.object_id, prepared.object_id);
    let prepared_conflict = fx
        .app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "content-prepare-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id: [0x52; 32],
            final_digest: digest_for([0x52; 32], b"different"),
            size_bytes: 9,
            retention_ms: 500_000,
        })
        .unwrap_err();
    assert_eq!(prepared_conflict.code, "OPERATION_CONFLICT");

    let early_publish = fx
        .app
        .publish_hosting_object(&HostingObjectPublishRequest {
            operation_id: "content-publish-early".into(),
            caller: caller(&fx, fx.operator),
            object_id: prepared.object_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
        })
        .unwrap_err();
    assert_eq!(early_publish.code, "HOSTING_OBJECT_NOT_HOSTED");

    let copied = copy(&fx, "content-copy-1", prepared.object_id, &source_path);
    assert_eq!(copied.object.state, HostingObjectState::Hosted);
    assert_eq!(copied.object.replica_count, 1);
    assert!(copied.object.verified_at_ms.is_some());
    assert_eq!(copied.replica.state, HostingReplicaState::Verified);
    assert_eq!(copied.replica.bytes_verified, bytes.len() as u64);
    assert!(copied.replica.verified_at_ms.is_some());
    assert!(copied.replica.storage_ref.starts_with("objects/"));
    let copied_replay = copy(&fx, "content-copy-1", prepared.object_id, &source_path);
    assert_eq!(copied_replay.replica.replica_id, copied.replica.replica_id);
    assert_eq!(copied_replay.object.revision, copied.object.revision);

    // Source is now gone; publishing and retrieval must use only hosted bytes.
    std::fs::remove_file(&source_path).unwrap();
    assert!(!source_path.exists());
    let published = publish(&fx, "content-publish-1", prepared.object_id);
    assert_eq!(published.state, HostingObjectState::Published);
    assert_eq!(published.replica_count, 1);
    assert!(published.verified_at_ms.is_some());

    let retrieved = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: prepared.object_id,
        })
        .unwrap();
    assert_eq!(retrieved.bytes, bytes);
    assert_eq!(retrieved.object.object_id, prepared.object_id);
    assert!(retrieved.content_verified);
    assert_eq!(retrieved.delivered_bytes, bytes.len() as u64);
    assert!(!retrieved.member_saved);
    assert_eq!(retrieved.saved_barrier, "FILE_COMMIT_BARRIER_REQUIRED");

    let events = fx.app.hosting_events(200).unwrap();
    assert!(events.iter().any(|event| event.result_code == "PREPARING"));
    assert!(events.iter().any(|event| event.result_code == "HOSTED"));
    assert!(events.iter().any(|event| event.result_code == "PUBLISHED"));
    assert!(!events.iter().any(|event| event.result_code == "SAVED"));

    let health = fx.app.hosting_health().unwrap();
    let item = health.items.first().unwrap();
    assert_eq!(
        item.checks["replica_verification"].state,
        HostingHealthState::Healthy
    );
    assert_eq!(
        item.checks["replica_verification"].reason_code,
        "HOSTING_REPLICAS_VERIFIED"
    );
}

#[test]
fn digest_mismatch_on_source_and_hosted_bytes_is_rejected_and_marks_replica_degraded() {
    let fx = fixture();
    let bytes = b"verified content original";
    let manifest_id = [0x52; 32];
    let final_digest = digest_for(manifest_id, bytes);
    let source_path = fx.dir.join("source-digest.bin");
    std::fs::write(&source_path, b"source changed before copy").unwrap();
    let object = fx
        .app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "content-digest-object-1".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id,
            final_digest,
            size_bytes: bytes.len() as u64,
            retention_ms: 500_000,
        })
        .unwrap();
    let mismatch = fx
        .app
        .copy_hosting_object_replica(&HostingObjectCopyRequest {
            operation_id: "content-digest-copy-bad".into(),
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: source_path.to_path_buf(),
        })
        .unwrap_err();
    assert_eq!(mismatch.code, "HOSTING_DIGEST_MISMATCH");
    let still_preparing = fx.hosting.load_object(object.object_id).unwrap().unwrap();
    assert_eq!(still_preparing.state, HostingObjectState::Preparing);
    assert!(fx
        .hosting
        .list_replicas(
            asend_kernel::HostingTenantScope::SelfHosted,
            Some(object.object_id)
        )
        .unwrap()
        .is_empty());

    std::fs::write(&source_path, bytes).unwrap();
    let copied = copy(
        &fx,
        "content-digest-copy-good",
        object.object_id,
        &source_path,
    );
    assert_eq!(copied.replica.state, HostingReplicaState::Verified);
    std::fs::remove_file(&source_path).unwrap();
    let published = publish(&fx, "content-digest-publish", object.object_id);
    assert_eq!(published.state, HostingObjectState::Published);

    // Corrupt the hosted bytes after publication.
    let hosted_path = fx
        .dir
        .join(HOSTING_CONTENT_DIR)
        .join(&copied.replica.storage_ref);
    assert!(hosted_path.exists());
    std::fs::write(&hosted_path, b"corrupted hosted bytes").unwrap();
    let corrupt = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(corrupt.code, "HOSTING_CONTENT_DIGEST_MISMATCH");
    let object = fx.hosting.load_object(object.object_id).unwrap().unwrap();
    assert_eq!(object.state, HostingObjectState::Degraded);
    let replica = fx
        .hosting
        .load_replica(copied.replica.replica_id)
        .unwrap()
        .unwrap();
    assert_eq!(replica.state, HostingReplicaState::Degraded);
    let health = fx.app.hosting_health().unwrap();
    assert!(!health.available);
    let item = health.items.first().unwrap();
    assert_ne!(item.health, HostingHealthState::Healthy);
    assert_eq!(
        item.checks["replica_verification"].reason_code,
        "HOSTING_REPLICA_UNVERIFIED"
    );

    let again = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(again.code, "HOSTING_OBJECT_DEGRADED");
}

#[test]
fn expired_and_revoked_objects_reject_retrieval() {
    let fx = fixture();
    let bytes = b"retention limited content";
    let source_path = fx.dir.join("source-expiry.bin");
    std::fs::write(&source_path, bytes).unwrap();
    let object = prepare(&fx, "content-expiry-prepare", bytes, 10_000);
    let copied = copy(&fx, "content-expiry-copy", object.object_id, &source_path);
    assert_eq!(copied.object.state, HostingObjectState::Hosted);
    let published = publish(&fx, "content-expiry-publish", object.object_id);
    assert_eq!(published.state, HostingObjectState::Published);
    fx.clock.advance(Duration::from_millis(20_000));
    let expired = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(expired.code, "HOSTING_OBJECT_EXPIRED");

    let fx = fixture();
    let bytes = b"revoked content";
    let source_path = fx.dir.join("source-revoke.bin");
    std::fs::write(&source_path, bytes).unwrap();
    let object = prepare(&fx, "content-revoke-prepare", bytes, 500_000);
    copy(&fx, "content-revoke-copy", object.object_id, &source_path);
    publish(&fx, "content-revoke-publish", object.object_id);
    let assignment = fx
        .hosting
        .load_assignment(fx.assignment_id)
        .unwrap()
        .unwrap();
    fx.app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "content-revoke-assignment".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            expected_revision: assignment.revision,
        })
        .unwrap();
    let revoked = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(revoked.code, "HOSTING_ASSIGNMENT_REVOKED");
}

#[test]
fn source_unreachable_and_oversize_retention_limits_are_explicit() {
    let fx = fixture();
    let bytes = b"small content";
    let object = prepare(&fx, "content-missing-prepare", bytes, 500_000);
    let missing_path = fx.dir.join("missing-source.bin");
    let missing = fx
        .app
        .copy_hosting_object_replica(&HostingObjectCopyRequest {
            operation_id: "content-missing-copy".into(),
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            source_path: missing_path,
        })
        .unwrap_err();
    assert_eq!(missing.code, "HOSTING_SOURCE_UNAVAILABLE");

    let too_much_retention = fx
        .app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "content-retention-too-long".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id: [0x53; 32],
            final_digest: digest_for([0x53; 32], bytes),
            size_bytes: bytes.len() as u64,
            retention_ms: 5_000_000,
        })
        .unwrap_err();
    assert_eq!(too_much_retention.code, "HOSTING_RETENTION_EXCEEDED");

    let zero_manifest = fx
        .app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "content-zero-manifest".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id: [0; 32],
            final_digest: digest_for([0x54; 32], bytes),
            size_bytes: bytes.len() as u64,
            retention_ms: 500_000,
        })
        .unwrap_err();
    assert_eq!(zero_manifest.code, "INVALID_HOSTING_REQUEST");

    let oversize = fx
        .app
        .prepare_hosting_object(&HostingObjectPrepareRequest {
            operation_id: "content-oversize".into(),
            caller: caller(&fx, fx.operator),
            assignment_id: fx.assignment_id,
            lease_id: fx.lease_id,
            writer_generation: 1,
            manifest_id: [0x55; 32],
            final_digest: digest_for([0x55; 32], bytes),
            size_bytes: HOSTING_MAX_OBJECT_BYTES + 1,
            retention_ms: 500_000,
        })
        .unwrap_err();
    assert_eq!(oversize.code, "HOSTING_OBJECT_TOO_LARGE");
}

#[test]
fn file_import_flow_publishes_real_file_and_retry_after_missing_source_is_idempotent() {
    let fx = fixture();
    let bytes = b"imported hosting file bytes";
    let source_path = fx.dir.join("later-file.bin");
    let request = HostingFileImportRequest {
        operation_id: "content-import-1".into(),
        caller: caller(&fx, fx.operator),
        assignment_id: fx.assignment_id,
        lease_id: fx.lease_id,
        writer_generation: 1,
        source_path: source_path.clone(),
        retention_ms: 500_000,
    };
    let missing = fx.app.import_hosting_file(&request).unwrap_err();
    assert_eq!(missing.code, "HOSTING_SOURCE_UNAVAILABLE");
    assert!(fx
        .hosting
        .list_objects(asend_kernel::HostingTenantScope::SelfHosted, None, None)
        .unwrap()
        .is_empty());

    std::fs::write(&source_path, bytes).unwrap();
    let imported = fx.app.import_hosting_file(&request).unwrap();
    assert_eq!(imported.state, HostingObjectState::Published);
    assert_eq!(imported.size_bytes, bytes.len() as u64);
    assert_eq!(imported.replica_count, 1);
    assert!(imported.verified_at_ms.is_some());
    let imported_replay = fx.app.import_hosting_file(&request).unwrap();
    assert_eq!(imported_replay.object_id, imported.object_id);

    std::fs::remove_file(&source_path).unwrap();
    let retrieved = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: imported.object_id,
        })
        .unwrap();
    assert_eq!(retrieved.bytes, bytes);
    assert!(!retrieved.member_saved);
    let events = fx.app.hosting_events(200).unwrap();
    assert!(events.iter().any(|event| event.result_code == "PUBLISHED"));
    assert!(!events.iter().any(|event| event.result_code == "SAVED"));
}

#[test]
fn content_read_io_failure_degrades_health_and_recovers_through_verified_copy() {
    let fx = fixture();
    let bytes = b"hosted content becomes unreadable directory";
    let source_path = fx.dir.join("read-failure-source.bin");
    std::fs::write(&source_path, bytes).unwrap();
    let object = prepare(&fx, "content-read-failure-prepare", bytes, 500_000);
    copy(
        &fx,
        "content-read-failure-copy",
        object.object_id,
        &source_path,
    );
    let published = publish(&fx, "content-read-failure-publish", object.object_id);
    assert_eq!(published.state, HostingObjectState::Published);
    let replica = fx
        .hosting
        .list_replicas(HostingTenantScope::SelfHosted, Some(object.object_id))
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let hosted_path = fx.dir.join(HOSTING_CONTENT_DIR).join(&replica.storage_ref);
    let healthy = fx.app.hosting_health().unwrap();
    assert_eq!(
        healthy.items[0].checks["replica_verification"].state,
        HostingHealthState::Healthy
    );

    // Replace the verified hosted bytes with a directory: the real local read
    // fails with an IO error rather than NotFound. This must not leave the
    // projection claiming healthy/available while content cannot be read.
    std::fs::remove_file(&hosted_path).unwrap();
    std::fs::create_dir(&hosted_path).unwrap();
    let failed = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap_err();
    assert_eq!(failed.code, "HOSTING_CONTENT_READ_FAILED");
    let degraded_object = fx.hosting.load_object(object.object_id).unwrap().unwrap();
    assert_eq!(degraded_object.state, HostingObjectState::Degraded);
    let degraded_replica = fx
        .hosting
        .load_replica(replica.replica_id)
        .unwrap()
        .unwrap();
    assert_eq!(degraded_replica.state, HostingReplicaState::Degraded);
    assert_eq!(degraded_replica.verified_at_ms, None);
    let events = fx.app.hosting_events(200).unwrap();
    assert!(events
        .iter()
        .any(|event| event.target_id == replica.replica_id && event.result_code == "READ_FAILED"));
    assert!(events
        .iter()
        .any(|event| event.target_id == object.object_id && event.result_code == "DEGRADED"));
    let degraded_health = fx.app.hosting_health().unwrap();
    assert_eq!(
        degraded_health.items[0].checks["replica_verification"].state,
        HostingHealthState::Degraded
    );
    assert_eq!(
        degraded_health.items[0].checks["replica_verification"].reason_code,
        "HOSTING_REPLICA_UNVERIFIED"
    );

    // Restore the local filesystem and recover through a real verified copy and
    // re-publish instead of pretending the failed read never happened.
    std::fs::remove_dir(&hosted_path).unwrap();
    let copied = copy(
        &fx,
        "content-read-failure-recovery-copy",
        object.object_id,
        &source_path,
    );
    assert_eq!(copied.object.state, HostingObjectState::Hosted);
    let republished = publish(
        &fx,
        "content-read-failure-recovery-publish",
        object.object_id,
    );
    assert_eq!(republished.state, HostingObjectState::Published);
    let recovered = fx
        .app
        .retrieve_hosting_object(&HostingObjectRetrieveRequest {
            caller: caller(&fx, fx.operator),
            object_id: object.object_id,
        })
        .unwrap();
    assert_eq!(recovered.bytes, bytes);
    assert_eq!(recovered.object.state, HostingObjectState::Published);
    let recovered_health = fx.app.hosting_health().unwrap();
    assert_eq!(
        recovered_health.items[0].checks["replica_verification"].state,
        HostingHealthState::Healthy
    );
}
