use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::OPERATIONS_FILE;
use asend_core::app::{
    AppErrorKind, AppService, CallerContext, CallerKind, MessageSendRequest, OperationStart,
    ResultClass, TargetSelector, TrustPolicy, UnavailableHostingRepository,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::identity::load_or_generate_in_dir;
use asend_core::operations::OperationRepository;
use asend_core::runtime::RuntimeContext;
use asend_kernel::BindingSnapshot;
use asend_kernel::BindingStore;
use asend_kernel::LoadControl;
use asend_kernel::PersistError;
use asend_kernel::Subject;
use asend_kernel::SystemClock;
use asend_kernel::{
    BeginOutcome, NewOperation, OperationError, OperationRecord, OperationState, OperationStore,
};
use asend_kernel::{BindingRepository, Clock, OperationMutation, OperationPort};
use asend_kernel::{FileManifest, ManifestEntry, TransferKey};
use asend_store_sqlite::{
    FileManager, HostingManager, SqliteMessageStoreFactory, SqliteTransferFactory,
};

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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

struct FakeClock {
    now: Mutex<SystemTime>,
}

impl FakeClock {
    fn new(now: SystemTime) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }
}

#[derive(Default)]
struct FakeBindings {
    inner: Mutex<FakeBindingState>,
}

#[derive(Default)]
struct FakeBindingState {
    store: BindingStore,
    revision: u64,
}

impl BindingRepository for FakeBindings {
    fn load(&self) -> Result<BindingSnapshot, PersistError> {
        let inner = self.inner.lock().unwrap();
        Ok(BindingSnapshot {
            store: inner.store.clone(),
            revision: inner.revision,
        })
    }

    fn save(&self, expected_revision: u64, store: &BindingStore) -> Result<u64, PersistError> {
        let mut inner = self.inner.lock().unwrap();
        if inner.revision != expected_revision {
            return Err(PersistError::RevisionConflict {
                path: PathBuf::from("memory-bindings"),
                expected: expected_revision,
                actual: inner.revision,
            });
        }
        inner.store = store.clone();
        inner.revision += 1;
        Ok(inner.revision)
    }

    fn revoke(&self, endpoint: [u8; 32]) -> Result<BindingSnapshot, PersistError> {
        let mut inner = self.inner.lock().unwrap();
        inner.store.revoke(endpoint);
        inner.revision += 1;
        Ok(BindingSnapshot {
            store: inner.store.clone(),
            revision: inner.revision,
        })
    }
}

struct FakeOperations {
    inner: Mutex<OperationStore>,
}

impl FakeOperations {
    fn new() -> Self {
        Self {
            inner: Mutex::new(OperationStore::default()),
        }
    }
}

impl OperationPort for FakeOperations {
    fn load(&self) -> Result<OperationStore, OperationError> {
        Ok(self.inner.lock().unwrap().clone())
    }

    fn get(&self, operation_id: &str) -> Result<Option<OperationRecord>, OperationError> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .operations
            .get(operation_id)
            .cloned())
    }

    fn begin(&self, new: NewOperation) -> Result<BeginOutcome, OperationError> {
        let mut store = self.inner.lock().unwrap();
        if let Some(existing) = store.operations.get(&new.operation_id) {
            if existing.kind != new.kind || existing.request_hash != new.request_hash {
                return Err(OperationError::Conflict {
                    operation_id: new.operation_id,
                });
            }
            return Ok(BeginOutcome::Existing(existing.clone()));
        }
        let record = OperationRecord {
            operation_id: new.operation_id.clone(),
            kind: new.kind,
            request_hash: new.request_hash,
            target: new.target,
            stable_id: new.stable_id,
            state: OperationState::Prepared,
            version: 1,
            remote_evidence: serde_json::Value::Null,
            result: serde_json::Value::Null,
            error: None,
            updated_ms: new.updated_ms,
        };
        store.operations.insert(new.operation_id, record.clone());
        Ok(BeginOutcome::Created(record))
    }

    fn update(
        &self,
        operation_id: &str,
        expected_version: u64,
        mutation: OperationMutation,
    ) -> Result<OperationRecord, OperationError> {
        let mut store = self.inner.lock().unwrap();
        let record =
            store
                .operations
                .get_mut(operation_id)
                .ok_or_else(|| OperationError::NotFound {
                    operation_id: operation_id.to_string(),
                })?;
        if record.version != expected_version {
            return Err(OperationError::VersionConflict {
                operation_id: operation_id.to_string(),
                expected: expected_version,
                actual: record.version,
            });
        }
        mutation.apply(record);
        record.version += 1;
        Ok(record.clone())
    }
}

fn fake_app(bindings: FakeBindings, operations: FakeOperations, now: SystemTime) -> AppService {
    let data_dir = PathBuf::from("memory-only");
    AppService::with_ports(
        data_dir.clone(),
        Arc::new(bindings),
        Arc::new(operations),
        Arc::new(FakeClock::new(now)),
        Arc::new(SqliteMessageStoreFactory::new(&data_dir)),
        Arc::new(SqliteTransferFactory::new(&data_dir)),
        Arc::new(UnavailableHostingRepository),
    )
}

fn open_app(guard: &DataDir) -> AppService {
    AppService::open(
        guard,
        Arc::new(JsonBindingRepository::from_data_dir(guard)),
        Arc::new(OperationRepository::from_data_dir(guard, OPERATIONS_FILE)),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        Arc::new(HostingManager::open(&guard.root().join("hosting.sqlite")).unwrap()),
    )
}

fn seeded_bindings(now: SystemTime) -> FakeBindings {
    let fake = FakeBindings::default();
    {
        let mut inner = fake.inner.lock().unwrap();
        inner
            .store
            .register_pending(
                [0x11; 16],
                [0x22; 16],
                [0x33; 32],
                now,
                now + Duration::from_secs(300),
            )
            .unwrap();
        inner
            .store
            .activate_after_agree([0x33; 32], now, true)
            .unwrap();
        inner.store.revoke([0x44; 32]);
        inner.revision = 1;
    }
    fake
}

#[test]
fn caller_context_target_trust_and_operations_match_across_adapters() {
    let now = SystemTime::now();
    let app = fake_app(seeded_bindings(now), FakeOperations::new(), now);

    let desktop = CallerContext::new(
        CallerKind::Desktop,
        Subject::new([0x51; 16], [0x52; 16]),
        [0x53; 32],
    )
    .unwrap();
    let cli = CallerContext::new(
        CallerKind::Cli,
        Subject::new([0x51; 16], [0x52; 16]),
        [0x53; 32],
    )
    .unwrap();

    assert_eq!(
        CallerContext::new(CallerKind::Desktop, Subject::new([0; 16], [1; 16]), [2; 32])
            .unwrap_err()
            .kind,
        AppErrorKind::InvalidRequest
    );
    assert_eq!(
        CallerContext::new(CallerKind::Cli, Subject::new([1; 16], [1; 16]), [0; 32])
            .unwrap_err()
            .kind,
        AppErrorKind::InvalidRequest
    );

    let active = TargetSelector::Explicit {
        domain: [0x11; 16],
        peer: [0x22; 16],
        endpoint: [0x33; 32],
    };
    let active_desktop = app
        .resolve_target(&desktop, active, TrustPolicy::RequireActive, now)
        .unwrap();
    let active_cli = app
        .resolve_target(&cli, active, TrustPolicy::RequireActive, now)
        .unwrap();
    assert_eq!(active_desktop, active_cli);
    assert_eq!(active_desktop.subject, Subject::new([0x11; 16], [0x22; 16]));

    let unknown = TargetSelector::Explicit {
        domain: [0x71; 16],
        peer: [0x72; 16],
        endpoint: [0x73; 32],
    };
    let desktop_error = app
        .resolve_target(&desktop, unknown, TrustPolicy::RequireActive, now)
        .unwrap_err();
    let cli_error = app
        .resolve_target(&cli, unknown, TrustPolicy::RequireActive, now)
        .unwrap_err();
    assert_eq!(desktop_error, cli_error);
    assert_eq!(desktop_error.kind, AppErrorKind::Forbidden);
    assert_eq!(desktop_error.code, "NOT_TRUSTED");

    let revoked = TargetSelector::Explicit {
        domain: [0x81; 16],
        peer: [0x82; 16],
        endpoint: [0x44; 32],
    };
    let desktop_error = app
        .resolve_target(&desktop, revoked, TrustPolicy::RegisterPending, now)
        .unwrap_err();
    let cli_error = app
        .resolve_target(&cli, revoked, TrustPolicy::RegisterPending, now)
        .unwrap_err();
    assert_eq!(desktop_error, cli_error);
    assert_eq!(desktop_error.kind, AppErrorKind::Forbidden);
    assert_eq!(desktop_error.code, "REVOKED");

    // Explicit registration policy is explicit: unknown endpoints are not
    // silently trusted as active; they only validate the pending registration.
    let pending = app
        .resolve_target(&cli, unknown, TrustPolicy::RegisterPending, now)
        .unwrap();
    assert!(app
        .resolve_target(&cli, unknown, TrustPolicy::RequireActive, now)
        .is_err());

    let self_target = TargetSelector::Explicit {
        domain: [0x51; 16],
        peer: [0x52; 16],
        endpoint: [0x33; 32],
    };
    for caller in [&desktop, &cli] {
        let error = app
            .resolve_target(caller, self_target, TrustPolicy::RequireActive, now)
            .unwrap_err();
        assert_eq!(error.kind, AppErrorKind::InvalidRequest);
        assert_eq!(error.code, "INVALID_TARGET");
    }

    let saved_unique = app
        .resolve_target(
            &desktop,
            TargetSelector::UniqueSaved,
            TrustPolicy::RequireActive,
            now,
        )
        .unwrap();
    assert_eq!(saved_unique.endpoint_id, [0x33; 32]);
    assert_eq!(pending.subject, Subject::new([0x71; 16], [0x72; 16]));

    // Operations are keyed by explicit operation IDs and classify the same way
    // regardless of which adapter supplied the caller context.
    let target_json = serde_json::json!({"endpoint": "33".repeat(32)});
    let entry = app
        .begin_claim_operation(
            "message_send",
            "op-parity",
            &"aa".repeat(32),
            target_json.clone(),
            &"01".repeat(16),
        )
        .unwrap();
    let OperationStart::Claimed(record) = entry else {
        panic!("expected claimed");
    };
    let saved = app
        .finish_saved(
            &record,
            serde_json::json!({"message_id": "01".repeat(16)}),
            serde_json::json!({"saved": true}),
        )
        .unwrap();
    assert_eq!(saved.state, OperationState::Saved);
    assert_eq!(
        asend_core::app::classify_state(saved.state),
        ResultClass::Applied
    );

    let replay = app
        .begin_claim_operation(
            "message_send",
            "op-parity",
            &"aa".repeat(32),
            target_json.clone(),
            &"01".repeat(16),
        )
        .unwrap();
    assert!(matches!(replay, OperationStart::Replay(ref r) if r.state == OperationState::Saved));
    let conflict = app
        .begin_claim_operation(
            "message_send",
            "op-parity",
            &"bb".repeat(32),
            target_json.clone(),
            &"01".repeat(16),
        )
        .unwrap_err();
    assert_eq!(conflict.kind, AppErrorKind::Conflict);
    assert_eq!(conflict.code, "OPERATION_CONFLICT");

    let running = app
        .begin_claim_operation(
            "message_send",
            "op-running",
            &"cc".repeat(32),
            target_json,
            &"02".repeat(16),
        )
        .unwrap();
    assert!(matches!(running, OperationStart::Claimed(_)));
    let running_error = app
        .begin_claim_operation(
            "message_send",
            "op-running",
            &"cc".repeat(32),
            serde_json::json!({}),
            &"02".repeat(16),
        )
        .unwrap_err();
    assert_eq!(running_error.kind, AppErrorKind::InProgress);
    assert_eq!(running_error.code, "OPERATION_IN_PROGRESS");

    // Adapter parity for HTTP/CLI error classification uses the same kind.
    assert_eq!(desktop_error.http_status(), 403);
    assert_eq!(cli_error.cli_exit_code(), 1);
    for kind in [
        AppErrorKind::InvalidRequest,
        AppErrorKind::Unauthorized,
        AppErrorKind::Forbidden,
        AppErrorKind::NotFound,
        AppErrorKind::Conflict,
        AppErrorKind::InProgress,
        AppErrorKind::Failed,
        AppErrorKind::UnknownResult,
        AppErrorKind::Unavailable,
        AppErrorKind::Internal,
    ] {
        let error = asend_core::app::AppError::new(kind, "TEST", "message");
        assert!(error.http_status() >= 400);
        assert_eq!(error.cli_exit_code(), 1);
    }
}

#[tokio::test]
async fn message_send_authorization_is_identical_for_desktop_and_cli_callers() {
    let now = SystemTime::now();
    let app = fake_app(seeded_bindings(now), FakeOperations::new(), now);
    let subject = Subject::new([0x51; 16], [0x52; 16]);
    let target = Subject::new([0x71; 16], [0x72; 16]);
    let target_endpoint = [0x73; 32];
    let context = RuntimeContext::new(Arc::new(LoadControl::new(8)));
    let mut errors = Vec::new();
    for kind in [CallerKind::Desktop, CallerKind::Cli] {
        let caller = CallerContext::new(kind, subject, [0x53; 32]).unwrap();
        let request = MessageSendRequest {
            operation_id: "op-auth-parity".to_string(),
            caller,
            conversation_id: [0x61; 16],
            addr: "127.0.0.1:1".parse().unwrap(),
            target,
            trust_subject: target,
            target_endpoint,
            text: "hello".to_string(),
            delivery: 3,
            message_id: None,
            trust_policy: TrustPolicy::RequireActive,
            validate_conversation: true,
            attempts: 1,
            retry_delay: Duration::from_millis(1),
            retry_connect_only: true,
            timeout: Some(Duration::from_millis(10)),
            save_binding_on_success: false,
        };
        let error = app
            .send_message(&request, &context)
            .await
            .expect_err("untrusted target must be rejected");
        errors.push(error);
    }
    assert_eq!(errors[0], errors[1]);
    assert_eq!(errors[0].kind, AppErrorKind::Forbidden);
    assert_eq!(errors[0].code, "NOT_TRUSTED");
    assert!(app.operation_get("op-auth-parity").unwrap().is_none());
}

#[test]
fn real_sqlite_contract_for_conversations_groups_and_file_operations() {
    let dir = temp_dir("app-contract");
    let guard = DataDir::open_writable(&dir).unwrap();
    let app = open_app(&guard);
    let identity = load_or_generate_in_dir(&dir).unwrap();
    let local = Subject::new([0x11; 16], [0x12; 16]);
    let target = Subject::new([0x21; 16], [0x22; 16]);
    let target_endpoint = [0x23; 32];
    let caller = CallerContext::new(CallerKind::Desktop, local, identity.endpoint_id()).unwrap();

    app.trust_device_active(
        target.domain_id,
        target.peer_id,
        target_endpoint,
        SystemTime::now(),
        Duration::from_secs(3600),
    )
    .unwrap();
    let summary = app
        .create_conversation(&caller, "conv-op", target, target_endpoint)
        .unwrap();
    let conversation_id = summary.conversation_id;
    let loaded = app.conversation(conversation_id).unwrap().unwrap();
    assert_eq!(loaded.participants.len(), 2);
    assert!(loaded.participants.contains(&local));
    assert!(loaded.participants.contains(&target));

    // Same operation ID with a different target is rejected by the SQLite
    // contract path and does not overwrite the existing conversation.
    let other_target = Subject::new([0x31; 16], [0x32; 16]);
    app.trust_device_active(
        other_target.domain_id,
        other_target.peer_id,
        [0x33; 32],
        SystemTime::now(),
        Duration::from_secs(3600),
    )
    .unwrap();
    let conflict = app
        .create_conversation(&caller, "conv-op", other_target, [0x33; 32])
        .unwrap_err();
    assert_eq!(conflict.kind, AppErrorKind::Conflict);
    assert_eq!(conflict.code, "OPERATION_CONFLICT");

    let draft = app
        .set_conversation_draft(conversation_id, "hello draft")
        .unwrap();
    assert_eq!(draft.as_ref().unwrap().text, "hello draft");
    let drafts = app.conversation_drafts().unwrap();
    assert_eq!(drafts.len(), 1);
    let page = app
        .conversation_page(asend_kernel::ConversationFilter::All, None, 20)
        .unwrap();
    assert_eq!(page.0.conversations.len(), 1);
    assert_eq!(page.1.conversations, 1);

    // Groups are persisted in the same real SQLite store through the app service.
    let group_conv = [0x41; 16];
    let members = vec![(local, identity.endpoint_id()), (target, target_endpoint)];
    app.save_group(group_conv, 2, &members).unwrap();
    let stored_group = app.load_group(group_conv).unwrap().unwrap();
    assert_eq!(stored_group.epoch, 2);
    assert_eq!(stored_group.members.len(), 2);
    let groups = app.list_groups().unwrap();
    assert_eq!(groups.len(), 1);
    let changed = app.revoke_group_member(group_conv, target).unwrap();
    assert!(changed);
    let revoked_group = app.load_group(group_conv).unwrap().unwrap();
    assert!(
        revoked_group
            .members
            .iter()
            .find(|member| member.subject == target)
            .unwrap()
            .revoked
    );

    // File pause/resume are operation-backed and replay from the persisted
    // operation record without mutating the transfer again.
    let transfer_id = [0x51; 16];
    let manifest = FileManifest::build(
        transfer_id,
        65_536,
        vec![ManifestEntry::new(1, "paused.bin", 4, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(local, target, target_endpoint, transfer_id);
    {
        let manager = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
        manager.create_offer(&key, &manifest, now_ms()).unwrap();
        manager.accept(&key, now_ms()).unwrap();
        manager.open_data(&key).unwrap();
    }
    let paused = app.pause_file("pause-op", transfer_id).unwrap();
    assert_eq!(paused.class, ResultClass::Applied);
    assert_eq!(paused.value.state, "PAUSED");
    let pause_record = app.operation_get("pause-op").unwrap().unwrap();
    assert_eq!(pause_record.state, OperationState::Saved);

    // A concurrent/replayed claim sees the saved result rather than the current
    // transfer state (which could have changed in the meantime).
    let resumed = app.resume_file("resume-op", transfer_id).unwrap();
    assert_eq!(resumed.value.state, "ARMED");
    let pause_replay = app.pause_file("pause-op", transfer_id).unwrap();
    assert_eq!(pause_replay.class, ResultClass::Replayed);
    assert_eq!(pause_replay.value.epoch, paused.value.epoch);
    let pause_conflict = app.pause_file("pause-op", [0x52; 16]).unwrap_err();
    assert_eq!(pause_conflict.kind, AppErrorKind::Conflict);
    assert_eq!(pause_conflict.code, "OPERATION_CONFLICT");
    let resume_replay = app.resume_file("resume-op", transfer_id).unwrap();
    assert_eq!(resume_replay.class, ResultClass::Replayed);
    assert_eq!(resume_replay.value.epoch, resumed.value.epoch);

    // Reconciliation uses files.sqlite as authoritative local evidence.
    let recover_id = [0x61; 16];
    let recover_manifest = FileManifest::build(
        recover_id,
        65_536,
        vec![ManifestEntry::new(1, "recovered.txt", 5, 1).unwrap()],
    )
    .unwrap();
    let recover_key = TransferKey::new(local, target, target_endpoint, recover_id);
    {
        let manager = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
        manager
            .record_outgoing_saved(
                &recover_key,
                &recover_manifest,
                [0x62; 32],
                now_ms(),
                Some(conversation_id),
            )
            .unwrap();
    }
    let start = app
        .begin_claim_operation(
            "file_send",
            "recover-op",
            &"63".repeat(32),
            serde_json::json!({
                "local_domain": "11".repeat(16),
                "local_peer": "12".repeat(16),
                "conversation_id": "41".repeat(16),
                "target_domain": "21".repeat(16),
                "target_peer": "22".repeat(16),
                "target_endpoint": "23".repeat(32),
                "file_name": "recovered.txt",
                "file_size": 5,
            }),
            &"61".repeat(16),
        )
        .unwrap();
    assert!(matches!(start, OperationStart::Claimed(_)));
    app.recover_operations().unwrap();
    let recovered = app.operation_get("recover-op").unwrap().unwrap();
    assert_eq!(recovered.state, OperationState::Saved);
    assert_eq!(recovered.remote_evidence["digest"], "62".repeat(32));
    assert_eq!(recovered.result["state"], "SAVED");

    drop(guard);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn binding_counts_exclude_expired_pending_entries() {
    let now = SystemTime::now();
    let fake = FakeBindings::default();
    {
        let mut inner = fake.inner.lock().unwrap();
        inner
            .store
            .register_pending(
                [0x11; 16],
                [0x22; 16],
                [0x33; 32],
                now,
                now + Duration::from_secs(300),
            )
            .unwrap();
        inner
            .store
            .activate_after_agree([0x33; 32], now, true)
            .unwrap();
        inner
            .store
            .register_pending(
                [0x11; 16],
                [0x24; 16],
                [0x55; 32],
                now,
                now + Duration::from_secs(300),
            )
            .unwrap();
        let past = now - Duration::from_secs(600);
        inner
            .store
            .register_pending(
                [0x11; 16],
                [0x26; 16],
                [0x66; 32],
                past,
                past + Duration::from_secs(300),
            )
            .unwrap();
        inner.revision = 1;
    }
    let app = fake_app(fake, FakeOperations::new(), now);
    let counts = app.binding_counts(now).unwrap();
    assert_eq!(counts.trusted, 2);
    assert_eq!(counts.revoked, 0);
    let (_snapshot, entries, view_counts) = app.binding_view(now).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(view_counts.trusted, 2);
    let expired = entries
        .iter()
        .find(|entry| entry.endpoint_id == [0x66; 32])
        .unwrap();
    assert!(expired.expired);
    assert_eq!(expired.state, asend_kernel::BindingState::Pending);
}
