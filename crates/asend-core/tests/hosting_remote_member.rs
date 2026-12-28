#![cfg(feature = "network")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingDeviceGrantRequest, HostingFileImportRequest, HostingGroupGrantRequest,
    HostingLeaseAcquireRequest, HostingNodeRegisterRequest, HostingPermitRequest,
    HostingRemoteLocalSaveRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::hosting_remote_ops::{
    process_hosting_remote_member_request, retrieve_hosting_member_object,
    send_hosting_remote_member_request, serve_hosting_remote_member, HostingMemberServerConfig,
    HostingRemoteOpsClientConfig, HostingRemoteOpsError,
};
use asend_core::identity::{generate_identity_at, save_identity_to_dir};
use asend_core::operations::OperationRepository;
use asend_kernel::config::HostingPlatformConfig;
use asend_kernel::{
    blake3_32, compute_final_digest, hosting_resource_ledger_id, EndpointIdentity,
    HostingEventKind, HostingProviderKind, HostingRemoteAction, HostingRemoteChannel,
    HostingRemoteRequest, HostingRemoteResultClass, HostingRepository, HostingResourceScope,
    HostingTargetKind, Subject, SystemClock, HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
};
use asend_store_sqlite::{HostingManager, SqliteMessageStoreFactory, SqliteTransferFactory};
use tokio::net::TcpListener;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Provider {
    dir: PathBuf,
    _guard: DataDir,
    app: Arc<AppService>,
    hosting: Arc<HostingManager>,
    node_identity: EndpointIdentity,
    service: Subject,
    tenant: [u8; 16],
    group_id: [u8; 16],
    group_grant_id: [u8; 16],
    assignment_id: [u8; 16],
    object_id: [u8; 16],
    secret: Vec<u8>,
    source_path: PathBuf,
}

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn setup_provider(member_subject: Subject, member_endpoint: [u8; 32]) -> Provider {
    setup_provider_with_bandwidth(member_subject, member_endpoint, 10_000_000)
}

fn setup_provider_with_bandwidth(
    member_subject: Subject,
    member_endpoint: [u8; 32],
    bandwidth_limit_bps: u64,
) -> Provider {
    let dir = temp_dir("hosting-member-provider");
    let now = SystemTime::now();
    let node_identity = generate_identity_at(now, 6101).unwrap();
    save_identity_to_dir(&node_identity, &dir).unwrap();
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let service = Subject::new([0x51; 16], [0x52; 16]);
    let tenant = [0xa1; 16];
    let group_id = [0xc1; 16];
    let config = HostingPlatformConfig::explicit(tenant, service, "member-provider").unwrap();
    let app = Arc::new(
        AppService::open(
            &guard,
            Arc::new(JsonBindingRepository::from_data_dir(&guard)),
            Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
            Arc::new(SystemClock),
            Arc::new(SqliteMessageStoreFactory::new(guard.root())),
            Arc::new(SqliteTransferFactory::new(guard.root())),
            hosting.clone(),
        )
        .with_hosting_platform_config(config),
    );
    let source_path = dir.join("provider-secret-source.bin");
    let secret =
        b"ND45 hosted bytes survive publisher shutdown and never leak in metadata".to_vec();
    std::fs::write(&source_path, &secret).unwrap();
    let now_ms = app.now_ms();
    app.save_group(
        group_id,
        7,
        &[(operator, [0x91; 32]), (member_subject, member_endpoint)],
    )
    .unwrap();
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "member-node-1".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: service,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(tenant),
            instance_generation: 1,
            capabilities: vec!["storage".into(), "retrieve".into(), "contribute".into()],
        })
        .unwrap();
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: "member-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into(), "retrieve".into(), "contribute".into()],
            storage_limit_bytes: 1_000_000,
            bandwidth_limit_bps,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "member-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into(), "retrieve".into(), "contribute".into()],
            storage_limit_bytes: 1_000_000,
            bandwidth_limit_bps,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "member-permit-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            device_grant_id: device.grant_id,
            group_grant_id: group.grant_id,
            expected_device_revision: 1,
            expected_group_revision: 1,
            expected_device_generation: 2,
            expected_instance_generation: 1,
            expires_at_ms: now_ms + 5_000_000,
        })
        .unwrap();
    let assignment = app
        .create_hosting_assignment(&HostingAssignmentCreateRequest {
            operation_id: "member-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "member-lease-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 2_000_000,
        })
        .unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: "member-import-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: lease.assignment.writer_generation,
            source_path: source_path.clone(),
            retention_ms: 500_000,
        })
        .unwrap();
    Provider {
        dir,
        _guard: guard,
        app,
        hosting,
        node_identity,
        service,
        tenant,
        group_id,
        group_grant_id: group.grant_id,
        assignment_id: assignment.assignment_id,
        object_id: object.object_id,
        secret,
        source_path,
    }
}

struct Member {
    dir: PathBuf,
    _guard: DataDir,
    app: AppService,
    identity: EndpointIdentity,
    subject: Subject,
}

impl Drop for Member {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn setup_member() -> Member {
    let dir = temp_dir("hosting-member-client");
    let now = SystemTime::now();
    let identity = generate_identity_at(now, 6102).unwrap();
    save_identity_to_dir(&identity, &dir).unwrap();
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let app = AppService::open(
        &guard,
        Arc::new(JsonBindingRepository::from_data_dir(&guard)),
        Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(guard.root())),
        Arc::new(SqliteTransferFactory::new(guard.root())),
        hosting,
    );
    Member {
        dir,
        _guard: guard,
        app,
        identity,
        subject: Subject::new([0x71; 16], [0x72; 16]),
    }
}

fn member_request(
    provider: &Provider,
    member: &Member,
    operation_id: &str,
    digest_byte: u8,
    nonce_byte: u8,
) -> HostingRemoteRequest {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::MemberContent,
        request_id: [0x31; 16],
        operation_id: operation_id.into(),
        request_digest: [digest_byte; 32],
        tenant_id: provider.tenant,
        service_subject: None,
        instance_generation: 1,
        caller_subject: member.subject,
        caller_endpoint_id: member.identity.endpoint_id(),
        caller_group_id: Some(provider.group_id),
        caller_group_epoch: Some(7),
        action: HostingRemoteAction::MemberRetrieve,
        target_object_id: Some(provider.object_id),
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        deadline_ms: now_ms + 5_000,
        expires_at_ms: now_ms + 60_000,
        replay_nonce: [nonce_byte; 16],
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    }
}

fn client_config(provider: &Provider) -> HostingRemoteOpsClientConfig {
    HostingRemoteOpsClientConfig {
        expected_node_endpoint_id: provider.node_identity.endpoint_id(),
        timeout: Duration::from_secs(2),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn member_retrieves_hosted_object_after_publisher_source_removed_and_commits_barrier() {
    let member = setup_member();
    let provider = setup_provider(member.subject, member.identity.endpoint_id());
    // Publisher source is gone; only hosted content remains on the provider.
    std::fs::remove_file(&provider.source_path).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_member(
        listener,
        provider.app.clone(),
        Arc::new(provider.node_identity.clone()),
        HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        vec![],
        stop_rx,
    ));
    let request = member_request(&provider, &member, "member-retrieve-1", 0x41, 0x51);
    let retrieved =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap();
    assert_eq!(retrieved.object_id, provider.object_id);
    assert_eq!(retrieved.size_bytes, provider.secret.len() as u64);
    assert_eq!(retrieved.bytes, provider.secret);
    assert_eq!(
        compute_final_digest(&retrieved.manifest_id, &[blake3_32(&retrieved.bytes)]),
        retrieved.final_digest
    );
    let payload = retrieved
        .response
        .public_payload
        .as_deref()
        .expect("member metadata payload");
    assert!(
        payload.contains("\"kind\":\"member-retrieve\""),
        "{payload}"
    );
    assert!(payload.contains("\"member_saved\":false"), "{payload}");
    assert!(
        payload.contains("FILE_COMMIT_BARRIER_REQUIRED"),
        "{payload}"
    );
    assert!(!payload.contains("provider-secret-source.bin"), "{payload}");
    assert!(!payload.contains("storage_ref"), "{payload}");
    assert!(!payload.contains("NNNNNNNN"), "{payload}");
    assert!(
        !payload.contains(&provider.source_path.to_string_lossy().to_string()),
        "{payload}"
    );

    let caller = member.app.caller(CallerKind::Cli, member.subject).unwrap();
    let save_request = HostingRemoteLocalSaveRequest {
        operation_id: "member-save-1".into(),
        caller,
        object_id: retrieved.object_id,
        manifest_id: retrieved.manifest_id,
        hosted_final_digest: retrieved.final_digest,
        size_bytes: retrieved.size_bytes,
        file_name: "saved-nd45.bin".into(),
        origin_subject: provider.service,
        origin_endpoint_id: provider.node_identity.endpoint_id(),
        conversation_id: None,
        bytes: retrieved.bytes.clone(),
    };
    let saved = member
        .app
        .save_hosting_object_remote_local(&save_request)
        .unwrap();
    assert_eq!(saved.state, "SAVED");
    assert!(saved.member_saved);
    assert!(saved.saved_evidence);
    assert_eq!(saved.saved_barrier, "FILE_COMMIT_BARRIER_COMPLETED");
    assert_eq!(saved.delivered_bytes, provider.secret.len() as u64);
    assert_eq!(saved.hosted_final_digest, retrieved.final_digest);
    let output = member
        .dir
        .join("files")
        .join("output")
        .join("saved-nd45.bin");
    assert_eq!(std::fs::read(&output).unwrap(), provider.secret);

    // Same operation replays the SAVED evidence without overwriting or changing ids.
    let replay = member
        .app
        .save_hosting_object_remote_local(&save_request)
        .unwrap();
    assert_eq!(replay.transfer_id, saved.transfer_id);
    assert!(replay.member_saved && replay.saved_evidence);
    assert_eq!(std::fs::read(&output).unwrap(), provider.secret);

    let _ = stop_tx.send(true);
    let _ = server.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn member_retrieval_rejects_unauthorized_and_revoked_and_local_failure_is_not_saved() {
    let member = setup_member();
    let provider = setup_provider(member.subject, member.identity.endpoint_id());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_member(
        listener,
        provider.app.clone(),
        Arc::new(provider.node_identity.clone()),
        HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        vec![],
        stop_rx,
    ));

    // Wrong group epoch is rejected as member not authorized.
    let mut wrong_epoch = member_request(&provider, &member, "member-bad-epoch", 0x42, 0x52);
    wrong_epoch.caller_group_epoch = Some(6);
    let error = retrieve_hosting_member_object(
        &member.identity,
        addr,
        &client_config(&provider),
        &wrong_epoch,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, HostingRemoteOpsError::Rejected(code) if code == "HOSTING_NOT_AUTHORIZED")
    );

    // A different identity cannot retrieve even if it claims the member subject.
    let intruder_identity = generate_identity_at(SystemTime::now(), 6103).unwrap();
    let mut intruder = member_request(&provider, &member, "member-intruder", 0x43, 0x53);
    intruder.caller_endpoint_id = intruder_identity.endpoint_id();
    let error = retrieve_hosting_member_object(
        &intruder_identity,
        addr,
        &client_config(&provider),
        &intruder,
    )
    .await
    .unwrap_err();
    assert!(matches!(
        error,
        HostingRemoteOpsError::Rejected(_)
            | HostingRemoteOpsError::Tls(_)
            | HostingRemoteOpsError::Io(_)
    ));

    // Revoke the assignment on the provider; a new retrieve ticket is refused.
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let operator_caller = provider.app.caller(CallerKind::Desktop, operator).unwrap();
    assert_eq!(
        provider
            .app
            .hosting_platform_ops_snapshot(
                &provider
                    .app
                    .caller(CallerKind::Cli, provider.service)
                    .unwrap(),
                provider.tenant,
                50,
            )
            .unwrap()
            .leases
            .first()
            .unwrap()
            .assignment_id,
        provider.assignment_id
    );
    provider
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "member-revoke-assignment".into(),
            caller: operator_caller,
            assignment_id: provider.assignment_id,
            expected_revision: 2,
        })
        .unwrap();
    let request = member_request(&provider, &member, "member-after-revoke", 0x44, 0x54);
    let error =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap_err();
    assert!(
        matches!(
            &error,
            HostingRemoteOpsError::Rejected(code) if code == "HOSTING_ASSIGNMENT_REVOKED"
        ),
        "unexpected error: {error:?}"
    );

    // Even with valid bytes, a local filesystem failure must not report SAVED.
    let caller = member.app.caller(CallerKind::Cli, member.subject).unwrap();
    let manifest = asend_kernel::FileManifest::build(
        [0x71; 16],
        asend_kernel::config::DEFAULT_FILE_BLOCK_BYTES,
        vec![asend_kernel::ManifestEntry::new(1, "blocked.bin", 3, 1).unwrap()],
    )
    .unwrap();
    let bytes = b"abc".to_vec();
    let final_digest = compute_final_digest(&manifest.manifest_id, &[blake3_32(&bytes)]);
    let output = member.dir.join("files").join("output").join("blocked.bin");
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    std::fs::write(&output, b"pre-existing member file").unwrap();
    let error = member
        .app
        .save_hosting_object_remote_local(&HostingRemoteLocalSaveRequest {
            operation_id: "member-save-blocked".into(),
            caller,
            object_id: provider.object_id,
            manifest_id: manifest.manifest_id,
            hosted_final_digest: final_digest,
            size_bytes: bytes.len() as u64,
            file_name: "blocked.bin".into(),
            origin_subject: provider.service,
            origin_endpoint_id: provider.node_identity.endpoint_id(),
            conversation_id: None,
            bytes,
        })
        .unwrap_err();
    assert_eq!(error.code, "HOSTING_LOCAL_SAVE_FAILED");
    assert_eq!(std::fs::read(&output).unwrap(), b"pre-existing member file");
    let transfers =
        asend_store_sqlite::FileManager::sanitized_transfers(&member.dir.join("files.sqlite"))
            .unwrap();
    assert!(transfers.iter().all(|transfer| !transfer.saved_evidence));

    let _ = stop_tx.send(true);
    let _ = server.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn member_retrieval_content_missing_degrades_and_stops_new_tickets() {
    let member = setup_member();
    let provider = setup_provider(member.subject, member.identity.endpoint_id());
    let objects_dir = provider.dir.join("hosting-objects").join("objects");
    let hosted_file = std::fs::read_dir(&objects_dir)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("bin"))
        .map(|entry| entry.path())
        .expect("hosted object file");
    std::fs::remove_file(&hosted_file).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_member(
        listener,
        provider.app.clone(),
        Arc::new(provider.node_identity.clone()),
        HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        vec![],
        stop_rx,
    ));
    let request = member_request(&provider, &member, "member-degrade-1", 0x45, 0x55);
    let error =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap_err();
    assert!(
        matches!(&error, HostingRemoteOpsError::Rejected(code) if code == "HOSTING_CONTENT_MISSING"),
        "unexpected error: {error:?}"
    );
    let request = member_request(&provider, &member, "member-degrade-2", 0x46, 0x56);
    let error =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap_err();
    assert!(
        matches!(&error, HostingRemoteOpsError::Rejected(code) if code == "HOSTING_OBJECT_DEGRADED"),
        "unexpected error: {error:?}"
    );
    let _ = stop_tx.send(true);
    let _ = server.await;
}

fn contribution_request(
    provider: &Provider,
    member: &Member,
    action: HostingRemoteAction,
    operation_id: &str,
    digest_byte: u8,
    nonce_byte: u8,
) -> HostingRemoteRequest {
    let mut request = member_request(provider, member, operation_id, digest_byte, nonce_byte);
    request.action = action;
    if action == HostingRemoteAction::ContributionEnable {
        request.target_contribution_id = None;
        request.target_object_id = Some(provider.object_id);
        request.max_bandwidth_bps = Some(8000);
        request.device_owner_consent = Some(true);
        request.expected_revision = None;
        request.byte_count = None;
    }
    request
}

fn contribution_field(payload: &str, name: &str) -> String {
    let marker = format!("\"{name}\":");
    let start = payload.find(&marker).unwrap() + marker.len();
    let rest = &payload[start..];
    if let Some(stripped) = rest.strip_prefix('"') {
        stripped.split('"').next().unwrap().to_string()
    } else {
        rest.split([',', '}']).next().unwrap().to_string()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn member_contribution_network_consent_bandwidth_stop_and_original_preserved() {
    let member = setup_member();
    let provider =
        setup_provider_with_bandwidth(member.subject, member.identity.endpoint_id(), 8000);
    let original_path = member.dir.join("member-personal-original.bin");
    let original = b"member local personal original must survive contribution stop";
    std::fs::write(&original_path, original).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_member(
        listener,
        provider.app.clone(),
        Arc::new(provider.node_identity.clone()),
        HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        vec![],
        stop_rx,
    ));
    let client = client_config(&provider);
    let service_caller = provider
        .app
        .caller(CallerKind::Cli, provider.service)
        .unwrap();

    // ND46: download/retrieve does not enable contribution; explicit consent is required.
    let mut no_consent = contribution_request(
        &provider,
        &member,
        HostingRemoteAction::ContributionEnable,
        "member-contrib-no-consent",
        0x51,
        0x61,
    );
    no_consent.device_owner_consent = Some(false);
    let response = send_hosting_remote_member_request(&member.identity, addr, &client, &no_consent)
        .await
        .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Rejected);
    assert_eq!(
        response.result_code,
        "HOSTING_CONTRIBUTION_CONSENT_REQUIRED"
    );
    assert!(response.public_payload.is_none());
    assert!(provider
        .app
        .hosting_platform_ops_snapshot(&service_caller, provider.tenant, 50)
        .unwrap()
        .contributions
        .is_empty());

    // Explicit consent enables contribution with bounded bandwidth.
    let enable = contribution_request(
        &provider,
        &member,
        HostingRemoteAction::ContributionEnable,
        "member-contrib-enable-1",
        0x52,
        0x62,
    );
    let response = send_hosting_remote_member_request(&member.identity, addr, &client, &enable)
        .await
        .unwrap();
    assert_eq!(
        response.result,
        HostingRemoteResultClass::Success,
        "{response:?}"
    );
    let enable_payload = response.public_payload.as_deref().unwrap();
    assert!(
        enable_payload.contains("\"kind\":\"contribution\""),
        "{enable_payload}"
    );
    assert_eq!(contribution_field(enable_payload, "state"), "ACTIVE");
    assert_eq!(contribution_field(enable_payload, "uploaded_bytes"), "0");
    assert_eq!(contribution_field(enable_payload, "revision"), "1");
    assert!(
        !enable_payload.contains("member-personal-original.bin"),
        "{enable_payload}"
    );
    let contribution_id = contribution_field(enable_payload, "contribution_id");
    let contribution_bytes: [u8; 16] = hex_to_array(&contribution_id);

    let upload_request = |op: &str, digest: u8, nonce: u8, bytes: u64| {
        let mut request = contribution_request(
            &provider,
            &member,
            HostingRemoteAction::ContributionUpload,
            op,
            digest,
            nonce,
        );
        request.target_contribution_id = Some(contribution_bytes);
        request.byte_count = Some(bytes);
        request
    };

    // ND42: first 600-byte upload fits the 8000 bps grant/contribution window
    // (1000 bytes per 1-second window); a second upload in the same window
    // must be refused without exceeding the limit.
    let upload1 = upload_request("member-contrib-upload-1", 0x53, 0x63, 600);
    let response = send_hosting_remote_member_request(&member.identity, addr, &client, &upload1)
        .await
        .unwrap();
    assert_eq!(
        response.result,
        HostingRemoteResultClass::Success,
        "{response:?}"
    );
    let upload1_payload = response.public_payload.as_deref().unwrap();
    assert_eq!(contribution_field(upload1_payload, "uploaded_bytes"), "600");
    assert_eq!(contribution_field(upload1_payload, "revision"), "2");

    let upload2 = upload_request("member-contrib-upload-2", 0x54, 0x64, 5000);
    let response = send_hosting_remote_member_request(&member.identity, addr, &client, &upload2)
        .await
        .unwrap();
    assert_ne!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(response.result_code, "HOSTING_BANDWIDTH_LIMIT_EXCEEDED");
    assert!(response.public_payload.is_none());
    let snapshot = provider
        .app
        .hosting_platform_ops_snapshot(&service_caller, provider.tenant, 50)
        .unwrap();
    let record = snapshot
        .contributions
        .iter()
        .find(|item| item.contribution_id == contribution_bytes)
        .unwrap();
    assert_eq!(record.uploaded_bytes, 600);
    assert_eq!(record.revision, 2);

    // After the bandwidth window advances, another 600-byte upload succeeds.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let upload3 = upload_request("member-contrib-upload-3", 0x55, 0x65, 600);
    let response = send_hosting_remote_member_request(&member.identity, addr, &client, &upload3)
        .await
        .unwrap();
    assert_eq!(
        response.result,
        HostingRemoteResultClass::Success,
        "{response:?}"
    );
    let upload3_payload = response.public_payload.as_deref().unwrap();
    assert_eq!(
        contribution_field(upload3_payload, "uploaded_bytes"),
        "1200"
    );
    assert_eq!(contribution_field(upload3_payload, "revision"), "3");

    // ND47: stop invalidates the contribution; new uploads fail while the
    // member's local original remains untouched.
    let mut stop_request = contribution_request(
        &provider,
        &member,
        HostingRemoteAction::ContributionStop,
        "member-contrib-stop-1",
        0x56,
        0x66,
    );
    stop_request.target_contribution_id = Some(contribution_bytes);
    stop_request.expected_revision = Some(3);
    stop_request.byte_count = None;
    let response =
        send_hosting_remote_member_request(&member.identity, addr, &client, &stop_request)
            .await
            .unwrap();
    assert_eq!(
        response.result,
        HostingRemoteResultClass::Success,
        "{response:?}"
    );
    let stop_payload = response.public_payload.as_deref().unwrap();
    assert_eq!(contribution_field(stop_payload, "state"), "STOPPED");
    assert_eq!(contribution_field(stop_payload, "uploaded_bytes"), "1200");
    assert_eq!(contribution_field(stop_payload, "revision"), "4");

    let upload_after_stop = upload_request("member-contrib-upload-after-stop", 0x57, 0x67, 50);
    let response =
        send_hosting_remote_member_request(&member.identity, addr, &client, &upload_after_stop)
            .await
            .unwrap();
    assert_ne!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(response.result_code, "HOSTING_CONTRIBUTION_STOPPED");
    assert_eq!(std::fs::read(&original_path).unwrap(), original);
    assert_eq!(
        provider
            .app
            .hosting_platform_ops_snapshot(&service_caller, provider.tenant, 50)
            .unwrap()
            .contributions[0]
            .state
            .as_str(),
        "STOPPED"
    );

    let _ = stop_tx.send(true);
    let _ = server.await;
}

fn hex_to_array<const N: usize>(text: &str) -> [u8; N] {
    assert_eq!(text.len(), N * 2, "hex length for {text}");
    let mut out = [0u8; N];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap();
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn member_retrieval_replay_is_persisted_audited_no_double_bandwidth_and_still_checks_revocation(
) {
    let member = setup_member();
    let provider = setup_provider(member.subject, member.identity.endpoint_id());
    std::fs::remove_file(&provider.source_path).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_member(
        listener,
        provider.app.clone(),
        Arc::new(provider.node_identity.clone()),
        HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        vec![],
        stop_rx,
    ));
    let request = member_request(&provider, &member, "member-replay-1", 0x47, 0x57);
    let ledger = || {
        let ledger_id = hosting_resource_ledger_id(
            HostingResourceScope::GrantBandwidth,
            provider.group_grant_id,
        );
        provider
            .hosting
            .load_resource_ledger(ledger_id)
            .unwrap()
            .unwrap()
    };
    let events = || {
        provider
            .app
            .hosting_platform_events(
                &provider
                    .app
                    .caller(CallerKind::Cli, provider.service)
                    .unwrap(),
                provider.tenant,
                100,
            )
            .unwrap()
    };

    let first =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap();
    assert_eq!(first.response.result, HostingRemoteResultClass::Success);
    assert_eq!(first.bytes, provider.secret);
    let first_ledger = ledger();
    assert_eq!(first_ledger.used_bytes, provider.secret.len() as u64);
    let first_events = events();
    let delivered = first_events
        .iter()
        .rev()
        .find(|event| event.kind == HostingEventKind::MemberAccess)
        .expect("member delivery audit event");
    assert_eq!(delivered.result_code, "MEMBER_RETRIEVE_DELIVERED");
    assert_eq!(delivered.actor, member.subject);
    assert_eq!(delivered.service_subject, Some(provider.service));
    assert_eq!(delivered.tenant_id, Some(provider.tenant));
    assert_eq!(delivered.target_kind, HostingTargetKind::Object);
    assert_eq!(delivered.target_id, provider.object_id);
    let stored = provider
        .hosting
        .load_remote_request(provider.tenant, "member-replay-1")
        .unwrap()
        .expect("persistent retrieval replay record");
    assert_eq!(stored.result, HostingRemoteResultClass::Success);
    assert_eq!(stored.request_digest, request.request_digest);
    assert_eq!(stored.replay_nonce, request.replay_nonce);
    assert_eq!(stored.revision, first.response.revision);

    // Same operation repeated over the network replays the verified delivery
    // without charging bandwidth again and records the replay audit event.
    let replay =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap();
    assert_eq!(replay.bytes, provider.secret);
    let replay_ledger = ledger();
    assert_eq!(replay_ledger.used_bytes, first_ledger.used_bytes);
    assert_eq!(replay_ledger.revision, first_ledger.revision);
    assert_eq!(replay_ledger.updated_ms, first_ledger.updated_ms);
    let replay_events = events();
    assert_eq!(
        replay_events
            .iter()
            .filter(|event| event.kind == HostingEventKind::MemberAccess)
            .count(),
        2
    );
    assert_eq!(
        replay_events
            .iter()
            .rev()
            .find(|event| event.kind == HostingEventKind::MemberAccess)
            .unwrap()
            .result_code,
        "MEMBER_RETRIEVE_REPLAYED"
    );

    // Same operation with a different request digest is an operation conflict.
    let mut conflicting = request.clone();
    conflicting.request_digest = [0x48; 32];
    let conflict = retrieve_hosting_member_object(
        &member.identity,
        addr,
        &client_config(&provider),
        &conflicting,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&conflict, HostingRemoteOpsError::Rejected(code) if code == "OPERATION_CONFLICT"),
        "unexpected conflict error: {conflict:?}"
    );
    assert_eq!(ledger().revision, first_ledger.revision);

    // A clock rollback observed by the provider rejects the replay.
    let rollback = process_hosting_remote_member_request(
        &provider.app,
        &request,
        &HostingMemberServerConfig {
            node_instance_generation: 1,
        },
        member.identity.endpoint_id(),
        1,
    )
    .unwrap_err();
    assert_eq!(rollback.result, HostingRemoteResultClass::Conflict);
    assert_eq!(rollback.result_code, "CLOCK_UNTRUSTED");
    assert_eq!(ledger().revision, first_ledger.revision);

    // Replay never bypasses revocation: after revocation the same operation is
    // rejected and returns no cached bytes.
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let operator_caller = provider.app.caller(CallerKind::Desktop, operator).unwrap();
    provider
        .app
        .revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: "member-replay-revoke".into(),
            caller: operator_caller,
            assignment_id: provider.assignment_id,
            expected_revision: 2,
        })
        .unwrap();
    let revoked =
        retrieve_hosting_member_object(&member.identity, addr, &client_config(&provider), &request)
            .await
            .unwrap_err();
    assert!(
        matches!(&revoked, HostingRemoteOpsError::Rejected(code) if code == "HOSTING_ASSIGNMENT_REVOKED"),
        "unexpected revoked error: {revoked:?}"
    );
    assert_eq!(ledger().revision, first_ledger.revision);
    assert_eq!(
        events()
            .iter()
            .filter(|event| event.kind == HostingEventKind::MemberAccess)
            .count(),
        2
    );

    let _ = stop_tx.send(true);
    let _ = server.await;
}

#[test]
fn member_retrieval_concurrent_same_operation_is_idempotent_and_charged_once() {
    let member = setup_member();
    let provider = setup_provider(member.subject, member.identity.endpoint_id());
    std::fs::remove_file(&provider.source_path).unwrap();
    let request = member_request(&provider, &member, "member-concurrent-1", 0x49, 0x59);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let thread_count = 8;
    let barrier = Arc::new(std::sync::Barrier::new(thread_count));
    let mut handles = Vec::new();
    for _ in 0..thread_count {
        let app = provider.app.clone();
        let barrier = barrier.clone();
        let request = request.clone();
        let peer_pin = member.identity.endpoint_id();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            process_hosting_remote_member_request(
                &app,
                &request,
                &HostingMemberServerConfig {
                    node_instance_generation: 1,
                },
                peer_pin,
                now_ms,
            )
        }));
    }
    for handle in handles {
        match handle.join().unwrap() {
            Ok(retrieved) => assert_eq!(retrieved.bytes, provider.secret),
            Err(response) => panic!(
                "concurrent same-operation request was not idempotent: {} {:?}",
                response.result_code, response.result
            ),
        }
    }
    let ledger_id = hosting_resource_ledger_id(
        HostingResourceScope::GrantBandwidth,
        provider.group_grant_id,
    );
    let ledger = provider
        .hosting
        .load_resource_ledger(ledger_id)
        .unwrap()
        .unwrap();
    assert_eq!(ledger.used_bytes, provider.secret.len() as u64);
    assert_eq!(ledger.revision, 1);
    let events = provider
        .app
        .hosting_platform_events(
            &provider
                .app
                .caller(CallerKind::Cli, provider.service)
                .unwrap(),
            provider.tenant,
            100,
        )
        .unwrap();
    let member_events: Vec<_> = events
        .iter()
        .filter(|event| event.kind == HostingEventKind::MemberAccess)
        .collect();
    assert_eq!(
        member_events
            .iter()
            .filter(|event| event.result_code == "MEMBER_RETRIEVE_DELIVERED")
            .count(),
        1
    );
    assert_eq!(
        member_events
            .iter()
            .filter(|event| event.result_code == "MEMBER_RETRIEVE_REPLAYED")
            .count(),
        thread_count - 1
    );
}
