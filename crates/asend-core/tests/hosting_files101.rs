use std::path::PathBuf;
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
use asend_kernel::config::{RuntimeConfig, DEFAULT_FILE_BLOCK_BYTES};
use asend_kernel::{
    blake3_32, compute_final_digest, Clock, FileManifest, HostingContributionState,
    HostingObjectState, HostingProviderKind, HostingRepository, ManifestEntry, Subject,
    TransferState,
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
    hosting: Arc<HostingManager>,
    clock: Arc<TestClock>,
    app: AppService,
    operator: Subject,
    member: Subject,
    assignment_id: [u8; 16],
    lease_id: [u8; 16],
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn open_app(&self) -> AppService {
        AppService::open(
            &self.guard,
            Arc::new(JsonBindingRepository::from_data_dir(&self.guard)),
            Arc::new(OperationRepository::from_data_dir(
                &self.guard,
                OPERATIONS_FILE,
            )),
            self.clock.clone(),
            Arc::new(SqliteMessageStoreFactory::new(self.guard.root())),
            Arc::new(SqliteTransferFactory::new(self.guard.root())),
            self.hosting.clone(),
        )
    }

    fn caller(&self, subject: Subject) -> asend_core::app::CallerContext {
        self.app.caller(CallerKind::Desktop, subject).unwrap()
    }

    fn import(&self, operation_id: &str, source: &std::path::Path) -> asend_kernel::HostedObject {
        self.app
            .import_hosting_file(&HostingFileImportRequest {
                operation_id: operation_id.into(),
                caller: self.caller(self.operator),
                assignment_id: self.assignment_id,
                lease_id: self.lease_id,
                writer_generation: 1,
                source_path: source.to_path_buf(),
                retention_ms: 500_000,
            })
            .unwrap()
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = temp_dir(name);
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
            operation_id: format!("{name}-node-1"),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: Subject::new([0xa1; 16], [0xa2; 16]),
            provider_kind: HostingProviderKind::SelfHosted,
            tenant_id: None,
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
            operation_id: format!("{name}-device-1"),
            caller,
            node_id: node.node_id,
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: format!("{name}-group-1"),
            caller,
            node_id: node.node_id,
            group_id,
            actions: actions.clone(),
            storage_limit_bytes: 4_000,
            bandwidth_limit_bps: 1_000_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 1_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: format!("{name}-permit-1"),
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
            operation_id: format!("{name}-assignment-1"),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: format!("{name}-lease-1"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 500_000,
        })
        .unwrap();
    Fixture {
        dir,
        guard,
        hosting,
        clock,
        app,
        operator,
        member,
        assignment_id: assignment.assignment_id,
        lease_id: lease.lease.lease_id,
    }
}

fn expected_local_save(
    transfer_id: [u8; 16],
    name: &str,
    bytes: &[u8],
) -> (FileManifest, [u8; 32]) {
    let manifest = FileManifest::build(
        transfer_id,
        DEFAULT_FILE_BLOCK_BYTES,
        vec![ManifestEntry::new(1, name, bytes.len() as u64, 1).unwrap()],
    )
    .unwrap();
    let final_digest = compute_final_digest(&manifest.manifest_id, &[blake3_32(bytes)]);
    (manifest, final_digest)
}

#[test]
fn nd45_source_offline_member_download_commits_real_local_saved_evidence() {
    let fx = fixture("hosting-files101-nd45");
    let bytes = b"meeting handoff offline source bytes";
    let source = fx.dir.join("meeting-source.bin");
    std::fs::write(&source, bytes).unwrap();
    let object = fx.import("nd45-import", &source);
    assert_eq!(object.state, HostingObjectState::Published);
    std::fs::remove_file(&source).unwrap();

    // Reopen the host repository after the source is gone; the member still
    // downloads from hosted bytes and commits them through the real file
    // staging/rename/SAVED barrier (not by forging a SAVED response).
    let reopened = fx.open_app();
    let member_caller = reopened.caller(CallerKind::Desktop, fx.member).unwrap();
    let request = HostingLocalSaveRequest {
        operation_id: "nd45-local-save-1".into(),
        caller: member_caller,
        object_id: object.object_id,
        file_name: "handoff.bin".into(),
        conversation_id: None,
    };
    let saved = reopened.save_hosting_object_local(&request).unwrap();
    assert_eq!(saved.state, "SAVED");
    assert!(saved.member_saved);
    assert_eq!(saved.saved_barrier, "FILE_COMMIT_BARRIER_COMPLETED");
    assert_eq!(saved.delivered_bytes, bytes.len() as u64);
    assert_eq!(saved.hosted_final_digest, object.final_digest);
    let (manifest, final_digest) = expected_local_save(saved.transfer_id, "handoff.bin", bytes);
    assert_eq!(saved.manifest_id, manifest.manifest_id);
    assert_eq!(saved.final_digest, final_digest);

    let local = reopened
        .data_dir()
        .join("files")
        .join("output")
        .join("handoff.bin");
    assert_eq!(std::fs::read(&local).unwrap(), bytes);
    let store = reopened.transfer_store().unwrap();
    let transfers = store.sanitized_transfers().unwrap();
    let transfer = transfers
        .iter()
        .find(|item| item.transfer_id == saved.transfer_id)
        .unwrap();
    assert_eq!(transfer.state, TransferState::Saved);
    assert!(transfer.saved_evidence);
    assert_eq!(transfer.final_digest, Some(final_digest));
    assert_eq!(transfer.direction, "incoming");
    let events = store.list_file_events(20).unwrap();
    assert!(events
        .iter()
        .any(|event| event.transfer_id == saved.transfer_id && event.state == "SAVED"));

    // Replaying the same member save is idempotent and does not create a
    // second transfer or overwrite the committed local file.
    let replay = reopened.save_hosting_object_local(&request).unwrap();
    assert_eq!(replay.transfer_id, saved.transfer_id);
    assert_eq!(replay.final_digest, saved.final_digest);
    assert_eq!(store.sanitized_transfers().unwrap().len(), 1);
    assert_eq!(std::fs::read(&local).unwrap(), bytes);
    let replay_events = store.list_file_events(20).unwrap();
    assert_eq!(
        replay_events
            .iter()
            .filter(|event| event.state == "SAVED")
            .count(),
        1
    );

    // The raw hosted retrieval still does not claim member_saved by itself.
    let retrieved = reopened
        .retrieve_hosting_object(&asend_core::app::HostingObjectRetrieveRequest {
            caller: member_caller,
            object_id: object.object_id,
        })
        .unwrap();
    assert!(!retrieved.member_saved);
    assert_eq!(retrieved.saved_barrier, "FILE_COMMIT_BARRIER_REQUIRED");
}

#[test]
fn nd46_download_does_not_enable_member_sharing_or_create_upload_logs() {
    let fx = fixture("hosting-files101-nd46");
    assert!(!RuntimeConfig::default().contribute_uploads);
    let bytes = b"downloaded but sharing not consented";
    let source = fx.dir.join("no-share-source.bin");
    std::fs::write(&source, bytes).unwrap();
    let object = fx.import("nd46-import", &source);
    let member_caller = fx.caller(fx.member);
    fx.app
        .save_hosting_object_local(&HostingLocalSaveRequest {
            operation_id: "nd46-local-save".into(),
            caller: member_caller,
            object_id: object.object_id,
            file_name: "no-share.bin".into(),
            conversation_id: None,
        })
        .unwrap();

    let denied = fx
        .app
        .enable_hosting_contribution(&HostingContributionEnableRequest {
            operation_id: "nd46-enable-without-consent".into(),
            caller: member_caller,
            object_id: object.object_id,
            device_owner_consent: false,
            max_bandwidth_bps: 100_000,
            expires_at_ms: 1_400_000,
        })
        .unwrap_err();
    assert_eq!(denied.code, "HOSTING_CONTRIBUTION_CONSENT_REQUIRED");
    assert!(fx
        .hosting
        .list_contributions(asend_kernel::HostingTenantScope::SelfHosted, None)
        .unwrap()
        .is_empty());

    let unknown_upload = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "nd46-implicit-upload".into(),
            caller: member_caller,
            contribution_id: [0xee; 16],
            bytes: 16,
        })
        .unwrap_err();
    assert_eq!(unknown_upload.code, "HOSTING_CONTRIBUTION_NOT_FOUND");

    let store = fx.app.transfer_store().unwrap();
    let transfers = store.sanitized_transfers().unwrap();
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0].direction, "incoming");
    let events = fx.app.hosting_events(200).unwrap();
    assert!(!events
        .iter()
        .any(|event| event.result_code.starts_with("CONTRIBUTION_")));
    let file_events = store.list_file_events(20).unwrap();
    assert!(file_events
        .iter()
        .all(|event| event.direction == "incoming"));
}

#[test]
fn nd47_stopping_member_contribution_invalidates_new_uploads_and_keeps_local_original() {
    let fx = fixture("hosting-files101-nd47");
    let original_bytes = b"member local original must remain";
    let source = fx.dir.join("member-original.bin");
    std::fs::write(&source, original_bytes).unwrap();
    let object = fx.import("nd47-import", &source);
    let member_caller = fx.caller(fx.member);
    let enable = HostingContributionEnableRequest {
        operation_id: "nd47-enable".into(),
        caller: member_caller,
        object_id: object.object_id,
        device_owner_consent: true,
        max_bandwidth_bps: 100_000,
        expires_at_ms: 1_400_000,
    };
    let contribution = fx.app.enable_hosting_contribution(&enable).unwrap();
    assert_eq!(contribution.state, HostingContributionState::Active);
    assert_eq!(contribution.uploaded_bytes, 0);
    assert_eq!(contribution.revision, 1);
    assert_eq!(contribution.member, fx.member);
    let enable_replay = fx.app.enable_hosting_contribution(&enable).unwrap();
    assert_eq!(enable_replay.contribution_id, contribution.contribution_id);

    let upload_request = HostingContributionUploadRequest {
        operation_id: "nd47-upload-1".into(),
        caller: member_caller,
        contribution_id: contribution.contribution_id,
        bytes: 100,
    };
    let uploaded = fx
        .app
        .record_hosting_contribution_upload(&upload_request)
        .unwrap();
    assert_eq!(uploaded.uploaded_bytes, 100);
    assert_eq!(uploaded.revision, 2);
    let upload_replay = fx
        .app
        .record_hosting_contribution_upload(&upload_request)
        .unwrap();
    assert_eq!(upload_replay.uploaded_bytes, 100);
    assert_eq!(upload_replay.revision, 2);

    // A non-owner member cannot upload under another member's contribution.
    let owner_only = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "nd47-upload-other".into(),
            caller: fx.caller(fx.operator),
            contribution_id: contribution.contribution_id,
            bytes: 50,
        })
        .unwrap_err();
    assert_eq!(owner_only.code, "HOSTING_CONTRIBUTION_NOT_OWNER");

    let stop_request = HostingContributionStopRequest {
        operation_id: "nd47-stop".into(),
        caller: member_caller,
        contribution_id: contribution.contribution_id,
        expected_revision: 2,
    };
    let stopped = fx.app.stop_hosting_contribution(&stop_request).unwrap();
    assert_eq!(stopped.state, HostingContributionState::Stopped);
    assert_eq!(stopped.revision, 3);
    assert_eq!(stopped.uploaded_bytes, 100);
    let stop_replay = fx.app.stop_hosting_contribution(&stop_request).unwrap();
    assert_eq!(stop_replay.revision, 3);

    let after_stop = fx
        .app
        .record_hosting_contribution_upload(&HostingContributionUploadRequest {
            operation_id: "nd47-upload-after-stop".into(),
            caller: member_caller,
            contribution_id: contribution.contribution_id,
            bytes: 50,
        })
        .unwrap_err();
    assert_eq!(after_stop.code, "HOSTING_CONTRIBUTION_STOPPED");
    let current = fx
        .hosting
        .load_contribution(contribution.contribution_id)
        .unwrap()
        .unwrap();
    assert_eq!(current.state, HostingContributionState::Stopped);
    assert_eq!(current.uploaded_bytes, 100);
    assert_eq!(current.revision, 3);

    // Stopping serving never deletes the member's original file or a previously
    // committed local copy.
    assert_eq!(std::fs::read(&source).unwrap(), original_bytes);
    let events = fx.app.hosting_events(200).unwrap();
    for code in [
        "CONTRIBUTION_ENABLED",
        "CONTRIBUTION_UPLOADED",
        "CONTRIBUTION_STOPPED",
    ] {
        assert!(
            events.iter().any(|event| event.result_code == code),
            "missing {code} in {events:?}"
        );
    }
    let _ = fx.assignment_id;
}

#[test]
fn member_local_save_failure_is_not_saved_and_retries_same_operation_after_obstruction_removed() {
    let fx = fixture("hosting-files101-save-retry");
    let bytes = b"local save failure recovery hosted bytes";
    let source = fx.dir.join("save-retry-source.bin");
    std::fs::write(&source, bytes).unwrap();
    let object = fx.import("save-retry-import", &source);
    assert_eq!(object.state, HostingObjectState::Published);
    // The hosted bytes remain the only source after the original is removed.
    std::fs::remove_file(&source).unwrap();

    let output_dir = fx.dir.join("files").join("output");
    std::fs::create_dir_all(&output_dir).unwrap();
    let blocked = output_dir.join("retry-copy.bin");
    let blocking_bytes = b"existing local file must not be overwritten";
    std::fs::write(&blocked, blocking_bytes).unwrap();

    let request = HostingLocalSaveRequest {
        operation_id: "save-retry-operation".into(),
        caller: fx.caller(fx.member),
        object_id: object.object_id,
        file_name: "retry-copy.bin".into(),
        conversation_id: None,
    };
    let failed = fx.app.save_hosting_object_local(&request).unwrap_err();
    assert_eq!(failed.code, "HOSTING_LOCAL_SAVE_FAILED");
    assert_eq!(std::fs::read(&blocked).unwrap(), blocking_bytes);
    let store = fx.app.transfer_store().unwrap();
    let failed_transfers = store.sanitized_transfers().unwrap();
    assert_eq!(failed_transfers.len(), 1);
    assert_eq!(failed_transfers[0].state, TransferState::Failed);
    assert!(!failed_transfers[0].saved_evidence);
    assert!(!store
        .list_file_events(20)
        .unwrap()
        .iter()
        .any(|event| event.state == "SAVED"));
    assert!(!fx
        .app
        .hosting_events(200)
        .unwrap()
        .iter()
        .any(|event| event.result_code == "SAVED"));

    // The same operation id cannot be silently rebound to another file name.
    let mut mismatched_request = request.clone();
    mismatched_request.file_name = "different-name.bin".into();
    let mismatched = fx
        .app
        .save_hosting_object_local(&mismatched_request)
        .unwrap_err();
    assert_eq!(mismatched.code, "HOSTING_LOCAL_SAVE_CONFLICT");
    assert!(!output_dir.join("different-name.bin").exists());

    std::fs::remove_file(&blocked).unwrap();
    let saved = fx.app.save_hosting_object_local(&request).unwrap();
    assert_eq!(saved.state, "SAVED");
    assert!(saved.member_saved);
    assert!(saved.saved_evidence);
    assert_eq!(saved.saved_barrier, "FILE_COMMIT_BARRIER_COMPLETED");
    assert_eq!(saved.delivered_bytes, bytes.len() as u64);
    let (manifest, final_digest) = expected_local_save(saved.transfer_id, "retry-copy.bin", bytes);
    assert_eq!(saved.manifest_id, manifest.manifest_id);
    assert_eq!(saved.final_digest, final_digest);
    assert_eq!(std::fs::read(&blocked).unwrap(), bytes);
    let transfers = store.sanitized_transfers().unwrap();
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0].state, TransferState::Saved);
    assert!(transfers[0].saved_evidence);
    assert_eq!(transfers[0].final_digest, Some(final_digest));

    let replay = fx.app.save_hosting_object_local(&request).unwrap();
    assert_eq!(replay.transfer_id, saved.transfer_id);
    assert_eq!(replay.final_digest, saved.final_digest);
    assert_eq!(std::fs::read(&blocked).unwrap(), bytes);
    assert_eq!(
        store
            .list_file_events(20)
            .unwrap()
            .iter()
            .filter(|event| event.state == "SAVED")
            .count(),
        1
    );
}
