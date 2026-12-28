#![cfg(feature = "network")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::app::{
    AppService, CallerKind, HostingAssignmentCreateRequest, HostingDeviceGrantRequest,
    HostingFileImportRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, OPERATIONS_FILE,
};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::hosting_remote_ops::{
    process_hosting_remote_ops_request, send_hosting_remote_ops_request, serve_hosting_remote_ops,
    HostingRemoteOpsClientConfig, HostingRemoteOpsError, HostingRemoteOpsServerConfig,
};
use asend_core::identity::{generate_identity_at, pairing_server_config, save_identity_to_dir};
use asend_core::operations::OperationRepository;
use asend_kernel::config::{HostingPlatformConfig, HOSTING_REMOTE_MAX_CONNECTIONS};
use asend_kernel::{
    validate_hosting_remote_response, EndpointIdentity, HostNode, HostedObject, HostedReplica,
    HostingAssignment, HostingContribution, HostingError, HostingEvent, HostingGrant, HostingLease,
    HostingProviderKind, HostingRemoteAction, HostingRemoteChannel, HostingRemoteRequest,
    HostingRemoteRequestRecord, HostingRemoteResultClass, HostingRepository, HostingResourceLedger,
    HostingTenantScope, Subject, SystemClock, HOSTING_OPS_ALPN,
    HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
};
use asend_store_sqlite::{HostingManager, SqliteMessageStoreFactory, SqliteTransferFactory};
use tokio::net::TcpListener;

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

struct FaultInjectingHosting {
    inner: Arc<HostingManager>,
    fail_next_list_events: AtomicBool,
    fail_after_remote_save: AtomicBool,
    remote_save_seen: AtomicBool,
}

impl FaultInjectingHosting {
    fn new(inner: Arc<HostingManager>) -> Self {
        Self {
            inner,
            fail_next_list_events: AtomicBool::new(false),
            fail_after_remote_save: AtomicBool::new(false),
            remote_save_seen: AtomicBool::new(false),
        }
    }

    fn fail_next_events_read(&self) {
        self.fail_next_list_events.store(true, Ordering::SeqCst);
    }

    fn fail_events_read_after_remote_save(&self) {
        self.fail_after_remote_save.store(true, Ordering::SeqCst);
    }
}

impl HostingRepository for FaultInjectingHosting {
    fn save_node(&self, node: &HostNode) -> Result<(), HostingError> {
        self.inner.save_node(node)
    }
    fn load_node(&self, node_id: [u8; 16]) -> Result<Option<HostNode>, HostingError> {
        self.inner.load_node(node_id)
    }
    fn list_nodes(&self, tenant: HostingTenantScope) -> Result<Vec<HostNode>, HostingError> {
        self.inner.list_nodes(tenant)
    }
    fn save_grant(&self, grant: &HostingGrant) -> Result<(), HostingError> {
        self.inner.save_grant(grant)
    }
    fn load_grant(&self, grant_id: [u8; 16]) -> Result<Option<HostingGrant>, HostingError> {
        self.inner.load_grant(grant_id)
    }
    fn list_grants(
        &self,
        tenant: HostingTenantScope,
        node_id: Option<[u8; 16]>,
        group_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingGrant>, HostingError> {
        self.inner.list_grants(tenant, node_id, group_id)
    }
    fn save_assignment(&self, assignment: &HostingAssignment) -> Result<(), HostingError> {
        self.inner.save_assignment(assignment)
    }
    fn load_assignment(
        &self,
        assignment_id: [u8; 16],
    ) -> Result<Option<HostingAssignment>, HostingError> {
        self.inner.load_assignment(assignment_id)
    }
    fn list_assignments(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        node_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingAssignment>, HostingError> {
        self.inner.list_assignments(tenant, group_id, node_id)
    }
    fn save_lease(&self, lease: &HostingLease) -> Result<(), HostingError> {
        self.inner.save_lease(lease)
    }
    fn load_lease(&self, lease_id: [u8; 16]) -> Result<Option<HostingLease>, HostingError> {
        self.inner.load_lease(lease_id)
    }
    fn list_leases(
        &self,
        tenant: HostingTenantScope,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingLease>, HostingError> {
        self.inner.list_leases(tenant, assignment_id)
    }
    fn save_object(&self, object: &HostedObject) -> Result<(), HostingError> {
        self.inner.save_object(object)
    }
    fn load_object(&self, object_id: [u8; 16]) -> Result<Option<HostedObject>, HostingError> {
        self.inner.load_object(object_id)
    }
    fn list_objects(
        &self,
        tenant: HostingTenantScope,
        group_id: Option<[u8; 16]>,
        assignment_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedObject>, HostingError> {
        self.inner.list_objects(tenant, group_id, assignment_id)
    }
    fn save_replica(&self, replica: &HostedReplica) -> Result<(), HostingError> {
        self.inner.save_replica(replica)
    }
    fn load_replica(&self, replica_id: [u8; 16]) -> Result<Option<HostedReplica>, HostingError> {
        self.inner.load_replica(replica_id)
    }
    fn list_replicas(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostedReplica>, HostingError> {
        self.inner.list_replicas(tenant, object_id)
    }
    fn append_event(&self, event: &HostingEvent) -> Result<u64, HostingError> {
        self.inner.append_event(event)
    }
    fn list_events(
        &self,
        tenant: HostingTenantScope,
        limit: usize,
    ) -> Result<Vec<HostingEvent>, HostingError> {
        if self.fail_next_list_events.load(Ordering::SeqCst)
            && self.fail_next_list_events.swap(false, Ordering::SeqCst)
        {
            return Err(HostingError::Storage("injected event list failure".into()));
        }
        if self.fail_after_remote_save.load(Ordering::SeqCst)
            && self.remote_save_seen.load(Ordering::SeqCst)
            && self.fail_after_remote_save.swap(false, Ordering::SeqCst)
        {
            return Err(HostingError::Storage(
                "injected event list failure after save".into(),
            ));
        }
        self.inner.list_events(tenant, limit)
    }
    fn save_contribution(&self, contribution: &HostingContribution) -> Result<(), HostingError> {
        self.inner.save_contribution(contribution)
    }
    fn load_contribution(
        &self,
        contribution_id: [u8; 16],
    ) -> Result<Option<HostingContribution>, HostingError> {
        self.inner.load_contribution(contribution_id)
    }
    fn list_contributions(
        &self,
        tenant: HostingTenantScope,
        object_id: Option<[u8; 16]>,
    ) -> Result<Vec<HostingContribution>, HostingError> {
        self.inner.list_contributions(tenant, object_id)
    }
    fn load_resource_ledger(
        &self,
        ledger_id: [u8; 16],
    ) -> Result<Option<HostingResourceLedger>, HostingError> {
        self.inner.load_resource_ledger(ledger_id)
    }
    fn save_resource_ledger(&self, ledger: &HostingResourceLedger) -> Result<(), HostingError> {
        self.inner.save_resource_ledger(ledger)
    }
    fn save_remote_request(&self, record: &HostingRemoteRequestRecord) -> Result<(), HostingError> {
        self.inner.save_remote_request(record)
    }
    fn save_remote_request_with_event(
        &self,
        record: &HostingRemoteRequestRecord,
        event: &HostingEvent,
    ) -> Result<Option<u64>, HostingError> {
        let result = self.inner.save_remote_request_with_event(record, event);
        if result.is_ok() {
            self.remote_save_seen.store(true, Ordering::SeqCst);
        }
        result
    }
    fn load_remote_request(
        &self,
        tenant_id: [u8; 16],
        operation_id: &str,
    ) -> Result<Option<HostingRemoteRequestRecord>, HostingError> {
        self.inner.load_remote_request(tenant_id, operation_id)
    }
}

struct Fixture {
    dir: PathBuf,
    _guard: DataDir,
    app: Arc<AppService>,
    node_identity: EndpointIdentity,
    service_identity: EndpointIdentity,
    hosting: Arc<HostingManager>,
    faults: Arc<FaultInjectingHosting>,
    service: Subject,
    tenant: [u8; 16],
    object_id: [u8; 16],
    secret: String,
    source_path: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = temp_dir("hosting-remote-ops");
    let now = SystemTime::now();
    let node_identity = generate_identity_at(now, 4101).unwrap();
    save_identity_to_dir(&node_identity, &dir).unwrap();
    let service_identity = generate_identity_at(now, 4102).unwrap();
    let guard = DataDir::open_writable(&dir).unwrap();
    let hosting = Arc::new(HostingManager::open(&dir.join("hosting.sqlite")).unwrap());
    let faults = Arc::new(FaultInjectingHosting::new(hosting.clone()));
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let service = Subject::new([0x51; 16], [0x52; 16]);
    let tenant = [0xa1; 16];
    let group_id = [0xc1; 16];
    let config = HostingPlatformConfig::explicit(tenant, service, "remote-local").unwrap();
    let app = Arc::new(
        AppService::open(
            &guard,
            Arc::new(JsonBindingRepository::from_data_dir(&guard)),
            Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
            Arc::new(SystemClock),
            Arc::new(SqliteMessageStoreFactory::new(guard.root())),
            Arc::new(SqliteTransferFactory::new(guard.root())),
            faults.clone(),
        )
        .with_hosting_platform_config(config),
    );
    let source_path = dir.join("remote-secret-source.bin");
    let secret = "remote-platform-readonly-secret-bytes-must-not-leak".to_string();
    std::fs::write(&source_path, &secret).unwrap();
    let now_ms = app.now_ms();
    app.save_group(group_id, 1, &[(operator, [0x91; 32])])
        .unwrap();
    let caller = app.caller(CallerKind::Desktop, operator).unwrap();
    let node = app
        .register_hosting_node(&HostingNodeRegisterRequest {
            operation_id: "remote-ops-node-1".into(),
            caller,
            endpoint_id: [0x91; 32],
            service_subject: service,
            provider_kind: HostingProviderKind::Platform,
            tenant_id: Some(tenant),
            instance_generation: 1,
            capabilities: vec!["storage".into(), "retrieve".into()],
        })
        .unwrap();
    let device = app
        .create_hosting_device_grant(&HostingDeviceGrantRequest {
            operation_id: "remote-ops-device-1".into(),
            caller,
            node_id: node.node_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let group = app
        .create_hosting_group_grant(&HostingGroupGrantRequest {
            operation_id: "remote-ops-group-1".into(),
            caller,
            node_id: node.node_id,
            group_id,
            actions: vec!["storage".into(), "retrieve".into()],
            storage_limit_bytes: 8_000,
            bandwidth_limit_bps: 1_000,
            retention_ms: 1_000_000,
            expires_at_ms: now_ms + 5_000_000,
            device_generation: 2,
        })
        .unwrap();
    let permit = app
        .issue_hosting_permit(&HostingPermitRequest {
            operation_id: "remote-ops-permit-1".into(),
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
            operation_id: "remote-ops-assignment-1".into(),
            caller,
            permit_id: permit.grant_id,
        })
        .unwrap();
    let lease = app
        .acquire_hosting_lease(&HostingLeaseAcquireRequest {
            operation_id: "remote-ops-lease-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_until_ms: now_ms + 2_000_000,
        })
        .unwrap();
    let object = app
        .import_hosting_file(&HostingFileImportRequest {
            operation_id: "remote-ops-import-1".into(),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: lease.assignment.writer_generation,
            source_path: source_path.clone(),
            retention_ms: 500_000,
        })
        .unwrap();
    Fixture {
        dir,
        _guard: guard,
        app,
        node_identity,
        service_identity,
        hosting,
        faults,
        service,
        tenant,
        object_id: object.object_id,
        secret,
        source_path,
    }
}

fn server_config(fx: &Fixture) -> HostingRemoteOpsServerConfig {
    HostingRemoteOpsServerConfig {
        tenant_id: fx.tenant,
        service_subject: fx.service,
        service_endpoint_id: fx.service_identity.endpoint_id(),
        node_instance_generation: 1,
        event_limit: 50,
    }
}

fn client_config(fx: &Fixture, timeout_ms: u64) -> HostingRemoteOpsClientConfig {
    HostingRemoteOpsClientConfig {
        expected_node_endpoint_id: fx.node_identity.endpoint_id(),
        timeout: Duration::from_millis(timeout_ms),
    }
}

fn request(
    fx: &Fixture,
    action: HostingRemoteAction,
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
        channel: HostingRemoteChannel::PlatformOps,
        request_id: [0x11; 16],
        operation_id: operation_id.into(),
        request_digest: [digest_byte; 32],
        tenant_id: fx.tenant,
        service_subject: Some(fx.service),
        instance_generation: 1,
        caller_subject: fx.service,
        caller_endpoint_id: fx.service_identity.endpoint_id(),
        caller_group_id: None,
        caller_group_epoch: None,
        action,
        target_object_id: None,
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_status_and_events_are_public_audited_and_idempotent() {
    let fx = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_ops(
        listener,
        fx.app.clone(),
        Arc::new(fx.node_identity.clone()),
        server_config(&fx),
        vec![],
        stop_rx,
    ));
    let client = client_config(&fx, 2_000);

    let status_request = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-status-1",
        0x21,
        0x31,
    );
    let first =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &status_request)
            .await
            .unwrap();
    assert_eq!(first.result, HostingRemoteResultClass::Success);
    assert_eq!(first.result_code, "HOSTING_REMOTE_OK");
    assert!(first.is_success());
    assert!(validate_hosting_remote_response(&first).is_ok());
    let payload = first.public_payload.as_deref().expect("status payload");
    let object_hex = fx
        .object_id
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert!(payload.contains("\"kind\":\"status\""), "{payload}");
    assert!(payload.contains(&object_hex), "{payload}");
    assert!(!payload.contains(&fx.secret), "{payload}");
    assert!(!payload.contains("storage_ref"), "{payload}");
    assert!(
        !payload.contains(&fx.source_path.to_string_lossy().to_string()),
        "{payload}"
    );
    assert!(!payload.contains("remote-secret-source.bin"), "{payload}");

    let service_caller = fx.app.caller(CallerKind::Cli, fx.service).unwrap();
    let events_after_first = fx
        .app
        .hosting_platform_events(&service_caller, fx.tenant, 50)
        .unwrap();
    let status_events = events_after_first
        .iter()
        .filter(|event| event.result_code == "PLATFORM_STATUS_READ")
        .count();
    assert_eq!(status_events, 1);

    // Exact replay returns the original summary without duplicating the audit
    // event or returning a fresh payload snapshot.
    let replay =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &status_request)
            .await
            .unwrap();
    assert_eq!(replay.result, HostingRemoteResultClass::Success);
    assert_eq!(replay.result_code, first.result_code);
    assert_eq!(replay.revision, first.revision);
    assert_eq!(replay.state, first.state);
    assert!(replay.public_payload.is_none());
    let events_after_replay = fx
        .app
        .hosting_platform_events(&service_caller, fx.tenant, 50)
        .unwrap();
    assert_eq!(
        events_after_replay
            .iter()
            .filter(|event| event.result_code == "PLATFORM_STATUS_READ")
            .count(),
        1
    );

    // Same operation id with a different digest is an explicit conflict.
    let mut conflict_request = status_request.clone();
    conflict_request.request_digest = [0x22; 32];
    let conflict =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &conflict_request)
            .await
            .unwrap();
    assert_eq!(conflict.result, HostingRemoteResultClass::Conflict);
    assert_eq!(conflict.result_code, "OPERATION_CONFLICT");
    assert!(!conflict.is_success());

    // Events query returns only public event metadata and is audited separately.
    let events_request = request(
        &fx,
        HostingRemoteAction::PlatformEventsRead,
        "remote-events-1",
        0x23,
        0x32,
    );
    let events_response =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &events_request)
            .await
            .unwrap();
    assert_eq!(events_response.result, HostingRemoteResultClass::Success);
    let events_payload = events_response
        .public_payload
        .as_deref()
        .expect("events payload");
    assert!(
        events_payload.contains("\"kind\":\"events\""),
        "{events_payload}"
    );
    assert!(
        events_payload.contains("PLATFORM_STATUS_READ"),
        "{events_payload}"
    );
    assert!(
        events_payload.contains("PLATFORM_EVENTS_READ"),
        "{events_payload}"
    );
    assert!(!events_payload.contains(&fx.secret), "{events_payload}");
    assert!(!events_payload.contains("storage_ref"), "{events_payload}");
    let final_events = fx
        .app
        .hosting_platform_events(&service_caller, fx.tenant, 50)
        .unwrap();
    assert_eq!(
        final_events
            .iter()
            .filter(|event| event.result_code == "PLATFORM_EVENTS_READ")
            .count(),
        1
    );
    let _ = stop_tx.send(true);
    let _ = server.await;
    // Local read-only snapshot remains available after the remote listener stops.
    let local = fx
        .app
        .hosting_platform_ops_snapshot(&service_caller, fx.tenant, 50)
        .unwrap();
    assert_eq!(local.tenant_id, fx.tenant);
    assert_eq!(local.objects.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_ops_rejects_wrong_tenant_subject_endpoint_control_and_plaintext() {
    let fx = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_ops(
        listener,
        fx.app.clone(),
        Arc::new(fx.node_identity.clone()),
        server_config(&fx),
        vec![],
        stop_rx,
    ));
    let client = client_config(&fx, 2_000);

    let mut wrong_tenant = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-wrong-tenant",
        0x41,
        0x51,
    );
    wrong_tenant.tenant_id = [0xb2; 16];
    let response =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &wrong_tenant)
            .await
            .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Rejected);
    assert_eq!(response.result_code, "HOSTING_TENANT_MISMATCH");
    assert!(response.public_payload.is_none());

    let mut wrong_service = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-wrong-service",
        0x42,
        0x52,
    );
    wrong_service.service_subject = Some(Subject::new([0x61; 16], [0x62; 16]));
    let response =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &wrong_service)
            .await
            .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Rejected);
    assert_eq!(
        response.result_code,
        "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH"
    );

    let mut wrong_caller = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-wrong-caller",
        0x43,
        0x53,
    );
    wrong_caller.caller_subject = Subject::new([0x61; 16], [0x62; 16]);
    let response =
        send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &wrong_caller)
            .await
            .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Rejected);
    assert_eq!(
        response.result_code,
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"
    );

    let mut control = request(
        &fx,
        HostingRemoteAction::PlatformRemoteWrite,
        "remote-control-1",
        0x44,
        0x54,
    );
    control.target_assignment_id = Some([0x91; 16]);
    control.expected_revision = Some(1);
    control.writer_generation = Some(1);
    control.old_writer_isolated = Some(true);
    let response = send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &control)
        .await
        .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Rejected);
    assert_eq!(response.result_code, "HOSTING_PLATFORM_CONTROL_NOT_FROZEN");
    assert!(response.public_payload.is_none());

    // An unknown client identity is rejected during mTLS before any request is
    // accepted.
    let intruder = generate_identity_at(SystemTime::now(), 4103).unwrap();
    let status_request = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-intruder-1",
        0x45,
        0x55,
    );
    match send_hosting_remote_ops_request(&intruder, addr, &client, &status_request).await {
        Err(error) => assert!(matches!(
            error,
            HostingRemoteOpsError::Tls(_)
                | HostingRemoteOpsError::Io(_)
                | HostingRemoteOpsError::Timeout
        )),
        Ok(response) => {
            assert_eq!(response.result, HostingRemoteResultClass::Unknown);
            assert!(!response.is_success());
            assert!(response.public_payload.is_none());
        }
    }

    // Plaintext/loopback-token-like HTTP must not be accepted as a request.
    let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    raw.write_all(b"POST /api/v1/runtime HTTP/1.1\r\nX-Asend-Token: loopback\r\n\r\n")
        .await
        .unwrap();
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(Duration::from_millis(200), raw.read(&mut buf)).await;
    assert!(read.is_ok());
    if let Ok(Ok(count)) = read {
        assert!(
            count == 0 || buf[0] == 0x15,
            "plaintext request must not get an application response: {:?}",
            &buf[..count]
        );
    }

    let service_caller = fx.app.caller(CallerKind::Cli, fx.service).unwrap();
    let events = fx
        .app
        .hosting_platform_events(&service_caller, fx.tenant, 50)
        .unwrap();
    assert!(!events
        .iter()
        .any(|event| event.result_code == "PLATFORM_STATUS_READ"));
    let _ = stop_tx.send(true);
    let _ = server.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_client_timeout_is_reported_as_unknown_requiring_authoritative_query() {
    let fx = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_cfg = pairing_server_config(
        &fx.node_identity,
        Some(fx.service_identity.endpoint_id()),
        &[],
        HOSTING_OPS_ALPN,
    )
    .unwrap();
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(server_cfg);
        let mut tls = acceptor.accept(tcp).await.unwrap();
        let mut prefix = [0u8; 4];
        use tokio::io::AsyncReadExt;
        tls.read_exact(&mut prefix).await.unwrap();
        let len = u32::from_be_bytes(prefix) as usize;
        let mut body = vec![0u8; len];
        tls.read_exact(&mut body).await.unwrap();
        // Deliberately delay the response beyond the client timeout.
        tokio::time::sleep(Duration::from_millis(400)).await;
    });
    let client = client_config(&fx, 60);
    let request = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-timeout-1",
        0x61,
        0x71,
    );
    let response = send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &request)
        .await
        .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Unknown);
    assert_eq!(response.result_code, "HOSTING_RESULT_UNKNOWN");
    assert!(response.authoritative_query_required);
    assert!(!response.is_success());
    assert!(response.requires_authoritative_query());
    assert!(validate_hosting_remote_response(&response).is_ok());
    let _ = server.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn remote_ops_default_disabled_and_invalid_config_fail_closed() {
    let fx = fixture();
    let disabled_config = HostingPlatformConfig::default();
    assert!(!disabled_config.is_enabled());
    let disabled_app = AppService::open_local(
        &fx._guard,
        Arc::new(JsonBindingRepository::from_data_dir(&fx._guard)),
        Arc::new(OperationRepository::from_data_dir(
            &fx._guard,
            OPERATIONS_FILE,
        )),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(fx._guard.root())),
        Arc::new(HostingManager::open(&fx.dir.join("hosting.sqlite")).unwrap()),
    )
    .with_hosting_platform_config(disabled_config);
    let disabled_request = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-disabled-1",
        0x81,
        0x91,
    );
    let response = process_hosting_remote_ops_request(
        &disabled_app,
        &disabled_request,
        &server_config(&fx),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64,
    );
    assert_ne!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(response.result_code, "HOSTING_PLATFORM_DISABLED");
    assert!(response.public_payload.is_none());

    let mut invalid = server_config(&fx);
    invalid.tenant_id = [0; 16];
    assert!(matches!(
        invalid.validate(),
        Err(HostingRemoteOpsError::InvalidConfig(_))
    ));
    let mut invalid = server_config(&fx);
    invalid.service_endpoint_id = [0; 32];
    assert!(matches!(
        invalid.validate(),
        Err(HostingRemoteOpsError::InvalidConfig(_))
    ));
    let mut invalid = server_config(&fx);
    invalid.event_limit = 0;
    assert!(matches!(
        invalid.validate(),
        Err(HostingRemoteOpsError::InvalidConfig(_))
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_ops_bounds_concurrent_connections_and_recovers() {
    use tokio::io::AsyncReadExt;

    let fx = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(serve_hosting_remote_ops(
        listener,
        fx.app.clone(),
        Arc::new(fx.node_identity.clone()),
        server_config(&fx),
        vec![],
        stop_rx,
    ));
    let mut held = Vec::new();
    for _ in 0..HOSTING_REMOTE_MAX_CONNECTIONS {
        held.push(tokio::net::TcpStream::connect(addr).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(250)).await;

    // One connection beyond the cap must be rejected promptly (closed), not
    // allowed to consume a TLS/request slot.
    let mut extra = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut byte = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(2), extra.read(&mut byte)).await;
    match read {
        Ok(Ok(0)) | Ok(Err(_)) => {}
        other => panic!("connection above cap was not rejected promptly: {other:?}"),
    }

    // Releasing one in-flight slot lets a real mTLS status request succeed again.
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let request = request(
        &fx,
        HostingRemoteAction::PlatformStatusRead,
        "remote-cap-recovery",
        0x71,
        0x81,
    );
    let client = client_config(&fx, 2_000);
    let response = send_hosting_remote_ops_request(&fx.service_identity, addr, &client, &request)
        .await
        .unwrap();
    assert_eq!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(response.result_code, "HOSTING_REMOTE_OK");

    drop(held);
    let _ = stop_tx.send(true);
    let _ = server.await;
}

#[test]
fn remote_events_read_fault_after_atomic_save_keeps_success_payload_and_single_audit() {
    let fx = fixture();
    fx.faults.fail_events_read_after_remote_save();
    let events_request = request(
        &fx,
        HostingRemoteAction::PlatformEventsRead,
        "events-fault-after-save",
        0x61,
        0x71,
    );
    let response = process_hosting_remote_ops_request(
        &fx.app,
        &events_request,
        &server_config(&fx),
        fx.app.now_ms(),
    );
    assert_eq!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(response.result_code, "HOSTING_REMOTE_OK");
    let payload = response
        .public_payload
        .as_deref()
        .expect("events payload must still be produced without a post-commit read");
    assert!(payload.contains("PLATFORM_EVENTS_READ"), "{payload}");
    assert!(!payload.contains(&fx.secret), "{payload}");
    assert!(!payload.contains("storage_ref"), "{payload}");
    let stored = fx
        .hosting
        .load_remote_request(fx.tenant, "events-fault-after-save")
        .unwrap()
        .expect("saved events replay record");
    assert_eq!(stored.result, HostingRemoteResultClass::Success);
    let events = fx
        .hosting
        .list_events(HostingTenantScope::Tenant(fx.tenant), 50)
        .unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.result_code == "PLATFORM_EVENTS_READ")
            .count(),
        1
    );
}

#[test]
fn remote_events_read_precheck_failure_persists_neither_replay_nor_audit() {
    let fx = fixture();
    fx.faults.fail_next_events_read();
    let events_request = request(
        &fx,
        HostingRemoteAction::PlatformEventsRead,
        "events-precheck-failure",
        0x62,
        0x72,
    );
    let response = process_hosting_remote_ops_request(
        &fx.app,
        &events_request,
        &server_config(&fx),
        fx.app.now_ms(),
    );
    assert_ne!(response.result, HostingRemoteResultClass::Success);
    assert_eq!(
        fx.hosting
            .load_remote_request(fx.tenant, "events-precheck-failure")
            .unwrap(),
        None
    );
    let events = fx
        .hosting
        .list_events(HostingTenantScope::Tenant(fx.tenant), 50)
        .unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.result_code == "PLATFORM_EVENTS_READ")
            .count(),
        0
    );
}
