//! Dedicated mTLS read-only platform operations channel for hosting.
//!
//! The channel is explicit opt-in at the caller/config layer, uses its own ALPN
//! and bounded canonical frames, and never exposes content bytes or secrets.

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use asend_kernel::config::{
    DEFAULT_FILE_BLOCK_BYTES, DEFAULT_HANDSHAKE_STEP_TIMEOUT, DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT,
    HOSTING_REMOTE_MAX_CONNECTIONS,
};
use asend_kernel::{
    blake3_32, compute_final_digest, decode_hosting_content_frame, decode_hosting_remote_request,
    decode_hosting_remote_response, encode_hosting_content_chunk, encode_hosting_content_end,
    encode_hosting_remote_request, encode_hosting_remote_response, validate_hosting_remote_request,
    validate_hosting_remote_response, EndpointIdentity, HostingContentChunk, HostingContentEnd,
    HostingContentFrame, HostingEvent, HostingRemoteMemberBinding, HostingRemoteRequest,
    HostingRemoteRequestRecord, HostingRemoteResponse, HostingRemoteResultClass,
    HostingRemoteValidationContext, HostingRemoteValidationError, HostingWireError, Subject,
    HOSTING_MAX_EVENT_PAGE, HOSTING_OPS_ALPN, HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
    MAX_HOSTING_CONTENT_FRAME, MAX_HOSTING_WIRE_FRAME,
};

use crate::app::{
    AppError, AppErrorKind, AppService, CallerContext, CallerKind,
    HostingContributionEnableRequest, HostingContributionStopRequest,
    HostingContributionUploadRequest, HostingObjectRetrieveRequest, HostingPlatformAccessAction,
    HostingPlatformOpsSnapshot,
};
use crate::identity::{pairing_client_config, pairing_server_config, spki_sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteOpsServerConfig {
    pub tenant_id: [u8; 16],
    pub service_subject: Subject,
    pub service_endpoint_id: [u8; 32],
    pub node_instance_generation: u64,
    pub event_limit: usize,
}

impl HostingRemoteOpsServerConfig {
    pub fn validate(&self) -> Result<(), HostingRemoteOpsError> {
        if self.tenant_id.iter().all(|byte| *byte == 0) {
            return Err(HostingRemoteOpsError::InvalidConfig("zero tenant_id"));
        }
        if !self.service_subject.valid() {
            return Err(HostingRemoteOpsError::InvalidConfig(
                "invalid service_subject",
            ));
        }
        if self.service_endpoint_id.iter().all(|byte| *byte == 0) {
            return Err(HostingRemoteOpsError::InvalidConfig(
                "zero service_endpoint_id",
            ));
        }
        if self.node_instance_generation == 0 {
            return Err(HostingRemoteOpsError::InvalidConfig(
                "zero node_instance_generation",
            ));
        }
        if self.event_limit == 0 || self.event_limit > HOSTING_MAX_EVENT_PAGE {
            return Err(HostingRemoteOpsError::InvalidConfig("invalid event_limit"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingRemoteOpsClientConfig {
    pub expected_node_endpoint_id: [u8; 32],
    pub timeout: Duration,
}

impl HostingRemoteOpsClientConfig {
    pub fn validate(&self) -> Result<(), HostingRemoteOpsError> {
        if self.expected_node_endpoint_id.iter().all(|byte| *byte == 0) {
            return Err(HostingRemoteOpsError::InvalidConfig(
                "zero expected_node_endpoint_id",
            ));
        }
        if self.timeout.is_zero() {
            return Err(HostingRemoteOpsError::InvalidConfig("zero timeout"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingRemoteOpsError {
    InvalidConfig(&'static str),
    Codec(HostingWireError),
    Response(HostingRemoteValidationError),
    Rejected(String),
    Integrity(&'static str),
    Io(String),
    Tls(String),
    Timeout,
}

impl fmt::Display for HostingRemoteOpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid remote ops config: {message}"),
            Self::Codec(error) => write!(f, "remote ops wire codec error: {error}"),
            Self::Response(error) => write!(f, "remote ops response error: {error}"),
            Self::Rejected(code) => write!(f, "remote ops request rejected: {code}"),
            Self::Integrity(message) => write!(f, "remote ops content integrity error: {message}"),
            Self::Io(error) => write!(f, "remote ops io error: {error}"),
            Self::Tls(error) => write!(f, "remote ops tls error: {error}"),
            Self::Timeout => f.write_str("remote ops operation timed out"),
        }
    }
}

impl std::error::Error for HostingRemoteOpsError {}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn subject_text(subject: Subject) -> String {
    format!("{}:{}", hex(&subject.domain_id), hex(&subject.peer_id))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn public_response(
    request: &HostingRemoteRequest,
    result: HostingRemoteResultClass,
    result_code: &str,
    revision: Option<u64>,
    state: Option<&str>,
    public_payload: Option<String>,
) -> HostingRemoteResponse {
    HostingRemoteResponse {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        request_id: request.request_id,
        operation_id: request.operation_id.clone(),
        result,
        result_code: result_code.to_string(),
        revision,
        state: state.map(str::to_string),
        authoritative_query_required: matches!(result, HostingRemoteResultClass::Unknown),
        public_payload,
    }
}

fn unavailable_from_app_error(
    request: &HostingRemoteRequest,
    error: AppError,
) -> HostingRemoteResponse {
    public_response(
        request,
        HostingRemoteResultClass::Unavailable,
        error.code,
        None,
        None,
        None,
    )
}

fn status_payload(snapshot: &HostingPlatformOpsSnapshot) -> String {
    let objects = snapshot
        .objects
        .iter()
        .map(|object| {
            serde_json::json!({
                "object_id": hex(&object.object_id),
                "manifest_id": hex(&object.manifest_id),
                "assignment_id": hex(&object.assignment_id),
                "group_id": hex(&object.group_id),
                "state": object.state.as_str(),
                "size_bytes": object.size_bytes,
                "retention_until_ms": object.retention_until_ms,
                "replica_count": object.replica_count,
                "verified_at_ms": object.verified_at_ms,
                "revision": object.revision,
            })
        })
        .collect::<Vec<_>>();
    let contributions = snapshot
        .contributions
        .iter()
        .map(|contribution| {
            serde_json::json!({
                "contribution_id": hex(&contribution.contribution_id),
                "object_id": hex(&contribution.object_id),
                "assignment_id": hex(&contribution.assignment_id),
                "group_id": hex(&contribution.group_id),
                "node_id": hex(&contribution.node_id),
                "member": subject_text(contribution.member),
                "max_bandwidth_bps": contribution.max_bandwidth_bps,
                "expires_at_ms": contribution.expires_at_ms,
                "uploaded_bytes": contribution.uploaded_bytes,
                "state": contribution.state.as_str(),
                "revision": contribution.revision,
            })
        })
        .collect::<Vec<_>>();
    let leases = snapshot
        .leases
        .iter()
        .map(|lease| {
            serde_json::json!({
                "lease_id": hex(&lease.lease_id),
                "assignment_id": hex(&lease.assignment_id),
                "owner_node_id": hex(&lease.owner_node_id),
                "writer_generation": lease.writer_generation,
                "state": lease.state.as_str(),
                "expires_ms": lease.expires_ms,
                "revision": lease.revision,
                "expired": lease.expired,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "kind": "status",
        "tenant_id": hex(&snapshot.tenant_id),
        "service_subject": subject_text(snapshot.service_subject),
        "data_location": snapshot.data_location,
        "checked_at_ms": snapshot.checked_at_ms,
        "state": snapshot.health.state.as_str(),
        "available": snapshot.health.available,
        "reason_code": snapshot.health.reason_code,
        "missing": snapshot.health.missing,
        "items": snapshot.health.items.len(),
        "grants": snapshot.health.grants.len(),
        "objects": objects,
        "contributions": contributions,
        "leases": leases,
        "audit_events": snapshot.audit.events_included,
        "result_codes": snapshot.audit.result_codes,
        "remote_control": snapshot.remote_control_contract,
        "remote_control_enabled": false,
        "content_bytes_accessible": false,
        "bypasses_user_grants": false,
        "force_takeover_enabled": false,
    })
    .to_string()
}

fn events_payload(
    tenant_id: [u8; 16],
    service_subject: Subject,
    events: &[HostingEvent],
) -> String {
    let events = events
        .iter()
        .map(|event| {
            serde_json::json!({
                "event_id": event.event_id,
                "kind": event.kind.as_str(),
                "actor": subject_text(event.actor),
                "service_subject": event.service_subject.map(subject_text),
                "target_kind": event.target_kind.as_str(),
                "target_id": hex(&event.target_id),
                "result_code": event.result_code,
                "revision": event.revision,
                "tenant_id": event.tenant_id.map(|id| hex(&id)),
                "at_ms": event.at_ms,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "kind": "events",
        "tenant_id": hex(&tenant_id),
        "service_subject": subject_text(service_subject),
        "remote_control": asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
        "events": events,
    })
    .to_string()
}

/// Processes one logically validated read-only platform request. This is the
/// transport-neutral core of the remote ops channel: authentication is via the
/// TLS layer and replay persistence via the hosting repository.
pub fn process_hosting_remote_ops_request(
    app: &AppService,
    request: &HostingRemoteRequest,
    config: &HostingRemoteOpsServerConfig,
    now_ms: u64,
) -> HostingRemoteResponse {
    let context = HostingRemoteValidationContext {
        now_ms,
        expected_tenant_id: Some(config.tenant_id),
        expected_service_subject: Some(config.service_subject),
        current_instance_generation: config.node_instance_generation,
        member_binding: None,
        target_revision: None,
        target_writer_generation: None,
    };
    if let Err(error) = validate_hosting_remote_request(request, &context) {
        return HostingRemoteResponse::for_validation_error(request, error);
    }
    if !matches!(
        request.action,
        asend_kernel::HostingRemoteAction::PlatformStatusRead
            | asend_kernel::HostingRemoteAction::PlatformEventsRead
    ) {
        return public_response(
            request,
            HostingRemoteResultClass::Rejected,
            "HOSTING_REMOTE_ACTION_UNSUPPORTED",
            None,
            None,
            None,
        );
    }
    let _operation_guard = app.lock_hosting_remote_operation();
    let existing = match app.load_hosting_remote_request(request.tenant_id, &request.operation_id) {
        Ok(value) => value,
        Err(error) => return unavailable_from_app_error(request, error),
    };
    if let Some(existing) = existing {
        if now_ms < existing.created_ms {
            return public_response(
                request,
                HostingRemoteResultClass::Conflict,
                "CLOCK_UNTRUSTED",
                None,
                None,
                None,
            );
        }
        let mut incoming = existing.clone();
        incoming.request_id = request.request_id;
        incoming.request_digest = request.request_digest;
        incoming.replay_nonce = request.replay_nonce;
        if existing.verify_replay(&incoming).is_err() {
            return public_response(
                request,
                HostingRemoteResultClass::Conflict,
                "OPERATION_CONFLICT",
                None,
                None,
                None,
            );
        }
        return HostingRemoteResponse {
            protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
            request_id: request.request_id,
            operation_id: request.operation_id.clone(),
            result: existing.result,
            result_code: existing.result_code,
            revision: existing.revision,
            state: existing.state,
            authoritative_query_required: false,
            public_payload: None,
        };
    }
    let caller = match CallerContext::new(
        CallerKind::HeadlessNode,
        config.service_subject,
        config.service_endpoint_id,
    ) {
        Ok(caller) => caller,
        Err(error) => return unavailable_from_app_error(request, error),
    };
    let mut prior_events = None;
    let (action, state, status_payload_value) = match request.action {
        asend_kernel::HostingRemoteAction::PlatformStatusRead => {
            let snapshot = match app.hosting_platform_ops_snapshot(
                &caller,
                config.tenant_id,
                config.event_limit,
            ) {
                Ok(snapshot) => snapshot,
                Err(error) => return unavailable_from_app_error(request, error),
            };
            let state = snapshot.health.state.as_str().to_string();
            (
                HostingPlatformAccessAction::StatusRead,
                state,
                Some(status_payload(&snapshot)),
            )
        }
        asend_kernel::HostingRemoteAction::PlatformEventsRead => {
            let events =
                match app.hosting_platform_events(&caller, config.tenant_id, config.event_limit) {
                    Ok(events) => events,
                    Err(error) => return unavailable_from_app_error(request, error),
                };
            prior_events = Some(events);
            (
                HostingPlatformAccessAction::EventsRead,
                "EVENTS_READ".to_string(),
                None,
            )
        }
        _ => {
            return public_response(
                request,
                HostingRemoteResultClass::Rejected,
                "HOSTING_REMOTE_ACTION_UNSUPPORTED",
                None,
                None,
                None,
            )
        }
    };
    let record = HostingRemoteRequestRecord {
        tenant_id: request.tenant_id,
        operation_id: request.operation_id.clone(),
        request_id: request.request_id,
        request_digest: request.request_digest,
        replay_nonce: request.replay_nonce,
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(1),
        state: Some(state.clone()),
        created_ms: now_ms,
        expires_at_ms: request.expires_at_ms,
    };
    let saved_event = match app.save_hosting_platform_access_and_request(
        &caller,
        config.tenant_id,
        action,
        &record,
    ) {
        Ok(Some(event)) => event,
        Ok(None) => {
            return unavailable_from_app_error(
                request,
                AppError::internal(
                    "HOSTING_REMOTE_EVENT_NOT_PERSISTED",
                    "new remote audit event was not persisted",
                ),
            )
        }
        Err(error) => return unavailable_from_app_error(request, error),
    };
    let payload = if let Some(payload) = status_payload_value {
        payload
    } else {
        let mut events = prior_events.unwrap_or_default();
        if events.len() < config.event_limit {
            events.push(saved_event);
        }
        events_payload(config.tenant_id, config.service_subject, &events)
    };
    public_response(
        request,
        HostingRemoteResultClass::Success,
        "HOSTING_REMOTE_OK",
        Some(1),
        Some(&state),
        Some(payload),
    )
}

async fn read_hosting_frame<R: tokio::io::AsyncRead + Unpin>(
    stream: &mut R,
    timeout: Duration,
    max_frame: usize,
) -> Result<Vec<u8>, HostingRemoteOpsError> {
    let mut prefix = [0u8; 4];
    tokio::time::timeout(timeout, stream.read_exact(&mut prefix))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 {
        return Err(HostingRemoteOpsError::Codec(HostingWireError::ZeroLength));
    }
    if length > max_frame {
        return Err(HostingRemoteOpsError::Codec(
            HostingWireError::FrameTooLarge { length },
        ));
    }
    let mut body = vec![0u8; length];
    tokio::time::timeout(timeout, stream.read_exact(&mut body))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
    let mut frame = Vec::with_capacity(4 + length);
    frame.extend_from_slice(&prefix);
    frame.extend_from_slice(&body);
    Ok(frame)
}

async fn write_hosting_frame<W: tokio::io::AsyncWrite + Unpin>(
    stream: &mut W,
    frame: &[u8],
    timeout: Duration,
) -> Result<(), HostingRemoteOpsError> {
    tokio::time::timeout(timeout, async {
        stream
            .write_all(frame)
            .await
            .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
        stream
            .flush()
            .await
            .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))
    })
    .await
    .map_err(|_| HostingRemoteOpsError::Timeout)?
}

async fn handle_connection(
    tcp: TcpStream,
    app: &AppService,
    identity: &EndpointIdentity,
    config: &HostingRemoteOpsServerConfig,
    revoked: &[[u8; 32]],
) -> Result<(), HostingRemoteOpsError> {
    let server_cfg = pairing_server_config(
        identity,
        Some(config.service_endpoint_id),
        revoked,
        HOSTING_OPS_ALPN,
    )
    .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let acceptor = TlsAcceptor::from(server_cfg);
    let mut tls = tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, acceptor.accept(tcp))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if tls.get_ref().1.alpn_protocol() != Some(HOSTING_OPS_ALPN) {
        return Err(HostingRemoteOpsError::Tls(
            "hosting ops ALPN not negotiated".into(),
        ));
    }
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate missing".into()))?;
    let peer_pin = spki_sha256(cert.as_ref())
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if peer_pin != config.service_endpoint_id {
        return Err(HostingRemoteOpsError::Tls(
            "unexpected service endpoint".into(),
        ));
    }
    let frame = read_hosting_frame(
        &mut tls,
        DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT,
        MAX_HOSTING_WIRE_FRAME,
    )
    .await?;
    let request = decode_hosting_remote_request(&frame).map_err(HostingRemoteOpsError::Codec)?;
    let response = process_hosting_remote_ops_request(app, &request, config, now_ms());
    validate_hosting_remote_response(&response).map_err(HostingRemoteOpsError::Response)?;
    let frame = encode_hosting_remote_response(&response).map_err(HostingRemoteOpsError::Codec)?;
    write_hosting_frame(&mut tls, &frame, DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT).await?;
    Ok(())
}

/// Serves the read-only platform ops channel until the stop channel is closed.
pub async fn serve_hosting_remote_ops(
    listener: TcpListener,
    app: Arc<AppService>,
    identity: Arc<EndpointIdentity>,
    config: HostingRemoteOpsServerConfig,
    revoked: Vec<[u8; 32]>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), HostingRemoteOpsError> {
    config.validate()?;
    let connection_slots = Arc::new(Semaphore::new(HOSTING_REMOTE_MAX_CONNECTIONS));
    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let (tcp, _) = accepted.map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
                let Ok(slot) = connection_slots.clone().try_acquire_owned() else {
                    drop(tcp);
                    continue;
                };
                let app = app.clone();
                let identity = identity.clone();
                let config = config.clone();
                let revoked = revoked.clone();
                tokio::spawn(async move {
                    let _slot = slot;
                    let _ = handle_connection(tcp, &app, &identity, &config, &revoked).await;
                });
            }
        }
    }
    Ok(())
}

/// Sends one read-only platform ops request over mTLS. Transport failures
/// before the request is flushed are errors; failures after the request was
/// sent (including timeout) become an explicit unknown result that requires an
/// authoritative query.
pub async fn send_hosting_remote_ops_request(
    identity: &EndpointIdentity,
    addr: SocketAddr,
    config: &HostingRemoteOpsClientConfig,
    request: &HostingRemoteRequest,
) -> Result<HostingRemoteResponse, HostingRemoteOpsError> {
    config.validate()?;
    let frame = encode_hosting_remote_request(request).map_err(HostingRemoteOpsError::Codec)?;
    let client_cfg = pairing_client_config(
        identity,
        Some(config.expected_node_endpoint_id),
        &[],
        HOSTING_OPS_ALPN,
    )
    .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let tcp = tokio::time::timeout(config.timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
    let connector = TlsConnector::from(client_cfg);
    let server_name = ServerName::try_from("asend")
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let mut tls = tokio::time::timeout(config.timeout, connector.connect(server_name, tcp))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if tls.get_ref().1.alpn_protocol() != Some(HOSTING_OPS_ALPN) {
        return Err(HostingRemoteOpsError::Tls(
            "hosting ops ALPN not negotiated".into(),
        ));
    }
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate missing".into()))?;
    let peer_pin = spki_sha256(cert.as_ref())
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if peer_pin != config.expected_node_endpoint_id {
        return Err(HostingRemoteOpsError::Tls(
            "unexpected node endpoint".into(),
        ));
    }
    write_hosting_frame(&mut tls, &frame, config.timeout).await?;
    let response_frame =
        match read_hosting_frame(&mut tls, config.timeout, MAX_HOSTING_WIRE_FRAME).await {
            Ok(frame) => frame,
            Err(HostingRemoteOpsError::Timeout) | Err(HostingRemoteOpsError::Io(_)) => {
                return Ok(HostingRemoteResponse::unknown(
                    request.request_id,
                    &request.operation_id,
                ))
            }
            Err(error) => return Err(error),
        };
    let response =
        decode_hosting_remote_response(&response_frame).map_err(HostingRemoteOpsError::Codec)?;
    validate_hosting_remote_response(&response).map_err(HostingRemoteOpsError::Response)?;
    Ok(response)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingMemberServerConfig {
    pub node_instance_generation: u64,
}

impl HostingMemberServerConfig {
    pub fn validate(&self) -> Result<(), HostingRemoteOpsError> {
        if self.node_instance_generation == 0 {
            return Err(HostingRemoteOpsError::InvalidConfig(
                "zero node_instance_generation",
            ));
        }
        Ok(())
    }
}

/// Verified hosted bytes retrieved by a remote member. The caller must still
/// commit them through the local file commit barrier to obtain SAVED evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingMemberRetrieved {
    pub response: HostingRemoteResponse,
    pub object_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub size_bytes: u64,
    pub bytes: Vec<u8>,
}

fn hex_value(ch: u8) -> Option<u8> {
    match ch {
        b'0'..=b'9' => Some(ch - b'0'),
        b'a'..=b'f' => Some(ch - b'a' + 10),
        b'A'..=b'F' => Some(ch - b'A' + 10),
        _ => None,
    }
}

fn decode_hex_fixed<const N: usize>(text: &str) -> Option<[u8; N]> {
    let bytes = text.as_bytes();
    if bytes.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (index, slot) in out.iter_mut().enumerate() {
        let hi = hex_value(bytes[index * 2])?;
        let lo = hex_value(bytes[index * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

fn member_error_response(request: &HostingRemoteRequest, error: AppError) -> HostingRemoteResponse {
    let class = match error.kind {
        AppErrorKind::Conflict => HostingRemoteResultClass::Conflict,
        AppErrorKind::Unavailable => HostingRemoteResultClass::Unavailable,
        _ => HostingRemoteResultClass::Rejected,
    };
    public_response(request, class, error.code, None, None, None)
}

fn member_binding_from_group(
    app: &AppService,
    request: &HostingRemoteRequest,
    peer_pin: [u8; 32],
) -> Option<HostingRemoteMemberBinding> {
    if request.caller_endpoint_id != peer_pin {
        return None;
    }
    let group_id = request.caller_group_id?;
    let group = app.load_group(group_id).ok().flatten()?;
    let member = group
        .members
        .iter()
        .find(|member| {
            !member.revoked
                && member.subject == request.caller_subject
                && member.endpoint_id == peer_pin
        })
        .cloned()?;
    Some(HostingRemoteMemberBinding {
        group_id,
        group_epoch: group.epoch,
        subject: member.subject,
        endpoint_id: member.endpoint_id,
        active: true,
    })
}

pub fn process_hosting_remote_member_request(
    app: &AppService,
    request: &HostingRemoteRequest,
    config: &HostingMemberServerConfig,
    peer_pin: [u8; 32],
    now_ms: u64,
) -> Result<HostingMemberRetrieved, Box<HostingRemoteResponse>> {
    let context = HostingRemoteValidationContext {
        now_ms,
        expected_tenant_id: None,
        expected_service_subject: None,
        current_instance_generation: config.node_instance_generation,
        member_binding: member_binding_from_group(app, request, peer_pin),
        target_revision: None,
        target_writer_generation: None,
    };
    if let Err(error) = validate_hosting_remote_request(request, &context) {
        return Err(Box::new(HostingRemoteResponse::for_validation_error(
            request, error,
        )));
    }
    if request.action != asend_kernel::HostingRemoteAction::MemberRetrieve {
        return Err(Box::new(public_response(
            request,
            HostingRemoteResultClass::Rejected,
            "HOSTING_REMOTE_ACTION_UNSUPPORTED",
            None,
            None,
            None,
        )));
    }
    let caller = match CallerContext::new(CallerKind::Cli, request.caller_subject, peer_pin) {
        Ok(caller) => caller,
        Err(error) => return Err(Box::new(member_error_response(request, error))),
    };
    let object_id = request.target_object_id.expect("validated target object");
    let _operation_guard = app.lock_hosting_remote_operation();
    let existing = match app.load_hosting_remote_request(request.tenant_id, &request.operation_id) {
        Ok(value) => value,
        Err(error) => return Err(Box::new(member_error_response(request, error))),
    };
    let replayed = existing.is_some();
    let outcome = if let Some(existing) = existing {
        if now_ms < existing.created_ms {
            return Err(Box::new(public_response(
                request,
                HostingRemoteResultClass::Conflict,
                "CLOCK_UNTRUSTED",
                None,
                None,
                None,
            )));
        }
        let mut incoming = existing.clone();
        incoming.request_id = request.request_id;
        incoming.request_digest = request.request_digest;
        incoming.replay_nonce = request.replay_nonce;
        if existing.verify_replay(&incoming).is_err()
            || existing.result != HostingRemoteResultClass::Success
        {
            return Err(Box::new(public_response(
                request,
                HostingRemoteResultClass::Conflict,
                "OPERATION_CONFLICT",
                None,
                None,
                None,
            )));
        }
        match app
            .retrieve_hosting_object_for_replay(&HostingObjectRetrieveRequest { caller, object_id })
        {
            Ok(outcome) => outcome,
            Err(error) => return Err(Box::new(member_error_response(request, error))),
        }
    } else {
        match app.retrieve_hosting_object(&HostingObjectRetrieveRequest { caller, object_id }) {
            Ok(outcome) => outcome,
            Err(error) => return Err(Box::new(member_error_response(request, error))),
        }
    };
    if replayed {
        if let Err(error) = app.record_hosting_member_access(
            request.caller_subject,
            request.tenant_id,
            outcome.object.object_id,
            outcome.object.revision,
            true,
            now_ms,
        ) {
            return Err(Box::new(member_error_response(request, error)));
        }
    } else {
        let record = HostingRemoteRequestRecord {
            tenant_id: request.tenant_id,
            operation_id: request.operation_id.clone(),
            request_id: request.request_id,
            request_digest: request.request_digest,
            replay_nonce: request.replay_nonce,
            result: HostingRemoteResultClass::Success,
            result_code: "HOSTING_REMOTE_OK".into(),
            revision: Some(outcome.object.revision),
            state: Some("PUBLISHED".into()),
            created_ms: now_ms,
            expires_at_ms: request.expires_at_ms,
        };
        if let Err(error) = app.save_hosting_member_retrieval(
            &record,
            request.caller_subject,
            request.tenant_id,
            outcome.object.object_id,
            outcome.object.revision,
            now_ms,
        ) {
            return Err(Box::new(member_error_response(request, error)));
        }
    }
    let payload = serde_json::json!({
        "kind": "member-retrieve",
        "object_id": hex(&outcome.object.object_id),
        "manifest_id": hex(&outcome.object.manifest_id),
        "final_digest": hex(&outcome.final_digest),
        "size_bytes": outcome.object.size_bytes,
        "state": "PUBLISHED",
        "replica_count": outcome.object.replica_count,
        "retention_until_ms": outcome.object.retention_until_ms,
        "member_saved": false,
        "saved_barrier": outcome.saved_barrier,
        "remote_control": asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
    })
    .to_string();
    let response = public_response(
        request,
        HostingRemoteResultClass::Success,
        "HOSTING_REMOTE_OK",
        Some(outcome.object.revision),
        Some("PUBLISHED"),
        Some(payload),
    );
    Ok(HostingMemberRetrieved {
        response,
        object_id: outcome.object.object_id,
        manifest_id: outcome.object.manifest_id,
        final_digest: outcome.final_digest,
        size_bytes: outcome.object.size_bytes,
        bytes: outcome.bytes,
    })
}

pub fn process_hosting_remote_contribution_request(
    app: &AppService,
    request: &HostingRemoteRequest,
    config: &HostingMemberServerConfig,
    peer_pin: [u8; 32],
    now_ms: u64,
) -> Result<HostingRemoteResponse, Box<HostingRemoteResponse>> {
    let context = HostingRemoteValidationContext {
        now_ms,
        expected_tenant_id: None,
        expected_service_subject: None,
        current_instance_generation: config.node_instance_generation,
        member_binding: member_binding_from_group(app, request, peer_pin),
        target_revision: None,
        target_writer_generation: None,
    };
    if let Err(error) = validate_hosting_remote_request(request, &context) {
        return Err(Box::new(HostingRemoteResponse::for_validation_error(
            request, error,
        )));
    }
    if !matches!(
        request.action,
        asend_kernel::HostingRemoteAction::ContributionEnable
            | asend_kernel::HostingRemoteAction::ContributionUpload
            | asend_kernel::HostingRemoteAction::ContributionStop
    ) {
        return Err(Box::new(public_response(
            request,
            HostingRemoteResultClass::Rejected,
            "HOSTING_REMOTE_ACTION_UNSUPPORTED",
            None,
            None,
            None,
        )));
    }
    let caller = match CallerContext::new(CallerKind::Cli, request.caller_subject, peer_pin) {
        Ok(caller) => caller,
        Err(error) => return Err(Box::new(member_error_response(request, error))),
    };
    let contribution = match request.action {
        asend_kernel::HostingRemoteAction::ContributionEnable => {
            if request.device_owner_consent != Some(true) {
                return Err(Box::new(public_response(
                    request,
                    HostingRemoteResultClass::Rejected,
                    "HOSTING_CONTRIBUTION_CONSENT_REQUIRED",
                    None,
                    None,
                    None,
                )));
            }
            let object_id = request.target_object_id.expect("validated target object");
            let max_bandwidth_bps = request
                .max_bandwidth_bps
                .expect("validated max_bandwidth_bps");
            match app.enable_hosting_contribution(&HostingContributionEnableRequest {
                operation_id: request.operation_id.clone(),
                caller,
                object_id,
                device_owner_consent: true,
                max_bandwidth_bps,
                expires_at_ms: request.expires_at_ms,
            }) {
                Ok(contribution) => contribution,
                Err(error) => return Err(Box::new(member_error_response(request, error))),
            }
        }
        asend_kernel::HostingRemoteAction::ContributionUpload => {
            let contribution_id = request
                .target_contribution_id
                .expect("validated target contribution");
            let bytes = request.byte_count.expect("validated byte_count");
            match app.record_hosting_contribution_upload(&HostingContributionUploadRequest {
                operation_id: request.operation_id.clone(),
                caller,
                contribution_id,
                bytes,
            }) {
                Ok(contribution) => contribution,
                Err(error) => return Err(Box::new(member_error_response(request, error))),
            }
        }
        asend_kernel::HostingRemoteAction::ContributionStop => {
            let contribution_id = request
                .target_contribution_id
                .expect("validated target contribution");
            let expected_revision = request
                .expected_revision
                .expect("validated expected_revision");
            match app.stop_hosting_contribution(&HostingContributionStopRequest {
                operation_id: request.operation_id.clone(),
                caller,
                contribution_id,
                expected_revision,
            }) {
                Ok(contribution) => contribution,
                Err(error) => return Err(Box::new(member_error_response(request, error))),
            }
        }
        _ => unreachable!(),
    };
    let payload = serde_json::json!({
        "kind": "contribution",
        "contribution_id": hex(&contribution.contribution_id),
        "object_id": hex(&contribution.object_id),
        "assignment_id": hex(&contribution.assignment_id),
        "group_id": hex(&contribution.group_id),
        "node_id": hex(&contribution.node_id),
        "member": subject_text(contribution.member),
        "state": contribution.state.as_str(),
        "uploaded_bytes": contribution.uploaded_bytes,
        "max_bandwidth_bps": contribution.max_bandwidth_bps,
        "expires_at_ms": contribution.expires_at_ms,
        "revision": contribution.revision,
        "remote_control": asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
    })
    .to_string();
    Ok(public_response(
        request,
        HostingRemoteResultClass::Success,
        "HOSTING_REMOTE_OK",
        Some(contribution.revision),
        Some(contribution.state.as_str()),
        Some(payload),
    ))
}

async fn write_member_response(
    tls: &mut tokio_rustls::server::TlsStream<TcpStream>,
    response: &HostingRemoteResponse,
) -> Result<(), HostingRemoteOpsError> {
    validate_hosting_remote_response(response).map_err(HostingRemoteOpsError::Response)?;
    let frame = encode_hosting_remote_response(response).map_err(HostingRemoteOpsError::Codec)?;
    write_hosting_frame(tls, &frame, DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT).await
}

async fn handle_member_connection(
    tcp: TcpStream,
    app: &AppService,
    identity: &EndpointIdentity,
    config: &HostingMemberServerConfig,
    revoked: &[[u8; 32]],
) -> Result<(), HostingRemoteOpsError> {
    let server_cfg = pairing_server_config(identity, None, revoked, HOSTING_OPS_ALPN)
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let acceptor = TlsAcceptor::from(server_cfg);
    let mut tls = tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, acceptor.accept(tcp))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if tls.get_ref().1.alpn_protocol() != Some(HOSTING_OPS_ALPN) {
        return Err(HostingRemoteOpsError::Tls(
            "hosting ops ALPN not negotiated".into(),
        ));
    }
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate missing".into()))?;
    let peer_pin = spki_sha256(cert.as_ref())
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let frame = read_hosting_frame(
        &mut tls,
        DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT,
        MAX_HOSTING_WIRE_FRAME,
    )
    .await?;
    let request = decode_hosting_remote_request(&frame).map_err(HostingRemoteOpsError::Codec)?;
    if matches!(
        request.action,
        asend_kernel::HostingRemoteAction::ContributionEnable
            | asend_kernel::HostingRemoteAction::ContributionUpload
            | asend_kernel::HostingRemoteAction::ContributionStop
    ) {
        match process_hosting_remote_contribution_request(app, &request, config, peer_pin, now_ms())
        {
            Ok(response) => write_member_response(&mut tls, &response).await?,
            Err(response) => write_member_response(&mut tls, &response).await?,
        }
        return Ok(());
    }
    match process_hosting_remote_member_request(app, &request, config, peer_pin, now_ms()) {
        Ok(retrieved) => {
            write_member_response(&mut tls, &retrieved.response).await?;
            let chunk_bytes = DEFAULT_FILE_BLOCK_BYTES as usize;
            let mut offset = 0u64;
            for chunk in retrieved.bytes.chunks(chunk_bytes) {
                let digest = blake3_32(chunk);
                let frame = encode_hosting_content_chunk(&HostingContentChunk {
                    object_id: retrieved.object_id,
                    offset,
                    digest,
                    data: chunk.to_vec(),
                })
                .map_err(HostingRemoteOpsError::Codec)?;
                write_hosting_frame(&mut tls, &frame, DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT).await?;
                offset += chunk.len() as u64;
            }
            let end = encode_hosting_content_end(&HostingContentEnd {
                object_id: retrieved.object_id,
                final_digest: retrieved.final_digest,
            })
            .map_err(HostingRemoteOpsError::Codec)?;
            write_hosting_frame(&mut tls, &end, DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT).await?;
        }
        Err(response) => write_member_response(&mut tls, &response).await?,
    }
    Ok(())
}

/// Serves member cross-machine retrieval until the stop channel is closed.
pub async fn serve_hosting_remote_member(
    listener: TcpListener,
    app: Arc<AppService>,
    identity: Arc<EndpointIdentity>,
    config: HostingMemberServerConfig,
    revoked: Vec<[u8; 32]>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), HostingRemoteOpsError> {
    config.validate()?;
    let connection_slots = Arc::new(Semaphore::new(HOSTING_REMOTE_MAX_CONNECTIONS));
    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let (tcp, _) = accepted
                    .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
                let Ok(slot) = connection_slots.clone().try_acquire_owned() else {
                    drop(tcp);
                    continue;
                };
                let app = app.clone();
                let identity = identity.clone();
                let config = config.clone();
                let revoked = revoked.clone();
                tokio::spawn(async move {
                    let _slot = slot;
                    let _ = handle_member_connection(tcp, &app, &identity, &config, &revoked).await;
                });
            }
        }
    }
    Ok(())
}

/// Retrieves hosted object bytes over mTLS and verifies every chunk and the
/// final digest. It only returns verified bytes; it does not commit SAVED.
pub async fn retrieve_hosting_member_object(
    identity: &EndpointIdentity,
    addr: SocketAddr,
    config: &HostingRemoteOpsClientConfig,
    request: &HostingRemoteRequest,
) -> Result<HostingMemberRetrieved, HostingRemoteOpsError> {
    config.validate()?;
    let frame = encode_hosting_remote_request(request).map_err(HostingRemoteOpsError::Codec)?;
    let client_cfg = pairing_client_config(
        identity,
        Some(config.expected_node_endpoint_id),
        &[],
        HOSTING_OPS_ALPN,
    )
    .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let tcp = tokio::time::timeout(config.timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
    let connector = TlsConnector::from(client_cfg);
    let server_name = ServerName::try_from("asend")
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let mut tls = tokio::time::timeout(config.timeout, connector.connect(server_name, tcp))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if tls.get_ref().1.alpn_protocol() != Some(HOSTING_OPS_ALPN) {
        return Err(HostingRemoteOpsError::Tls(
            "hosting member ALPN not negotiated".into(),
        ));
    }
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate missing".into()))?;
    let peer_pin = spki_sha256(cert.as_ref())
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if peer_pin != config.expected_node_endpoint_id {
        return Err(HostingRemoteOpsError::Tls(
            "unexpected node endpoint".into(),
        ));
    }
    write_hosting_frame(&mut tls, &frame, config.timeout).await?;
    let response_frame =
        read_hosting_frame(&mut tls, config.timeout, MAX_HOSTING_WIRE_FRAME).await?;
    let response =
        decode_hosting_remote_response(&response_frame).map_err(HostingRemoteOpsError::Codec)?;
    validate_hosting_remote_response(&response).map_err(HostingRemoteOpsError::Response)?;
    if response.result != HostingRemoteResultClass::Success {
        return Err(HostingRemoteOpsError::Rejected(response.result_code));
    }
    let payload_text =
        response
            .public_payload
            .as_deref()
            .ok_or(HostingRemoteOpsError::Integrity(
                "missing member retrieve metadata",
            ))?;
    let payload: serde_json::Value = serde_json::from_str(payload_text)
        .map_err(|_| HostingRemoteOpsError::Integrity("invalid member retrieve metadata"))?;
    if payload.get("kind").and_then(|value| value.as_str()) != Some("member-retrieve")
        || payload
            .get("member_saved")
            .and_then(|value| value.as_bool())
            != Some(false)
        || payload
            .get("saved_barrier")
            .and_then(|value| value.as_str())
            != Some("FILE_COMMIT_BARRIER_REQUIRED")
    {
        return Err(HostingRemoteOpsError::Integrity(
            "invalid member retrieve metadata markers",
        ));
    }
    let object_id = payload
        .get("object_id")
        .and_then(|value| value.as_str())
        .and_then(decode_hex_fixed::<16>)
        .ok_or(HostingRemoteOpsError::Integrity("invalid object_id"))?;
    let manifest_id = payload
        .get("manifest_id")
        .and_then(|value| value.as_str())
        .and_then(decode_hex_fixed::<32>)
        .ok_or(HostingRemoteOpsError::Integrity("invalid manifest_id"))?;
    let final_digest = payload
        .get("final_digest")
        .and_then(|value| value.as_str())
        .and_then(decode_hex_fixed::<32>)
        .ok_or(HostingRemoteOpsError::Integrity("invalid final_digest"))?;
    let size_bytes = payload
        .get("size_bytes")
        .and_then(|value| value.as_u64())
        .ok_or(HostingRemoteOpsError::Integrity("invalid size_bytes"))?;
    if request.target_object_id != Some(object_id) {
        return Err(HostingRemoteOpsError::Integrity(
            "metadata object does not match request",
        ));
    }
    let mut bytes = Vec::new();
    let mut expected_offset = 0u64;
    loop {
        let frame = read_hosting_frame(&mut tls, config.timeout, MAX_HOSTING_CONTENT_FRAME).await?;
        match decode_hosting_content_frame(&frame).map_err(HostingRemoteOpsError::Codec)? {
            HostingContentFrame::Chunk(chunk) => {
                if chunk.object_id != object_id
                    || chunk.offset != expected_offset
                    || blake3_32(&chunk.data) != chunk.digest
                    || expected_offset
                        .checked_add(chunk.data.len() as u64)
                        .is_none_or(|end| end > size_bytes)
                {
                    return Err(HostingRemoteOpsError::Integrity("invalid content chunk"));
                }
                expected_offset += chunk.data.len() as u64;
                bytes.extend_from_slice(&chunk.data);
            }
            HostingContentFrame::End(end) => {
                if end.object_id != object_id || end.final_digest != final_digest {
                    return Err(HostingRemoteOpsError::Integrity(
                        "invalid content end marker",
                    ));
                }
                break;
            }
        }
    }
    if bytes.len() as u64 != size_bytes
        || compute_final_digest(&manifest_id, &[blake3_32(&bytes)]) != final_digest
    {
        return Err(HostingRemoteOpsError::Integrity(
            "retrieved content digest mismatch",
        ));
    }
    Ok(HostingMemberRetrieved {
        response,
        object_id,
        manifest_id,
        final_digest,
        size_bytes,
        bytes,
    })
}

/// Sends a member control request (contribution enable/upload/stop) over mTLS
/// and returns the validated logical response. A timeout after the request was
/// sent becomes an explicit unknown result.
pub async fn send_hosting_remote_member_request(
    identity: &EndpointIdentity,
    addr: SocketAddr,
    config: &HostingRemoteOpsClientConfig,
    request: &HostingRemoteRequest,
) -> Result<HostingRemoteResponse, HostingRemoteOpsError> {
    config.validate()?;
    let frame = encode_hosting_remote_request(request).map_err(HostingRemoteOpsError::Codec)?;
    let client_cfg = pairing_client_config(
        identity,
        Some(config.expected_node_endpoint_id),
        &[],
        HOSTING_OPS_ALPN,
    )
    .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let tcp = tokio::time::timeout(config.timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Io(error.to_string()))?;
    let connector = TlsConnector::from(client_cfg);
    let server_name = ServerName::try_from("asend")
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    let mut tls = tokio::time::timeout(config.timeout, connector.connect(server_name, tcp))
        .await
        .map_err(|_| HostingRemoteOpsError::Timeout)?
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if tls.get_ref().1.alpn_protocol() != Some(HOSTING_OPS_ALPN) {
        return Err(HostingRemoteOpsError::Tls(
            "hosting member ALPN not negotiated".into(),
        ));
    }
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| HostingRemoteOpsError::Tls("peer certificate missing".into()))?;
    let peer_pin = spki_sha256(cert.as_ref())
        .map_err(|error| HostingRemoteOpsError::Tls(error.to_string()))?;
    if peer_pin != config.expected_node_endpoint_id {
        return Err(HostingRemoteOpsError::Tls(
            "unexpected node endpoint".into(),
        ));
    }
    write_hosting_frame(&mut tls, &frame, config.timeout).await?;
    let response_frame =
        match read_hosting_frame(&mut tls, config.timeout, MAX_HOSTING_WIRE_FRAME).await {
            Ok(frame) => frame,
            Err(HostingRemoteOpsError::Timeout) | Err(HostingRemoteOpsError::Io(_)) => {
                return Ok(HostingRemoteResponse::unknown(
                    request.request_id,
                    &request.operation_id,
                ))
            }
            Err(error) => return Err(error),
        };
    let response =
        decode_hosting_remote_response(&response_frame).map_err(HostingRemoteOpsError::Codec)?;
    validate_hosting_remote_response(&response).map_err(HostingRemoteOpsError::Response)?;
    Ok(response)
}
