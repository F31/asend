use std::collections::BTreeSet;
use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex as AsyncMutex;
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

use crate::identity::{pairing_client_config, pairing_server_config, spki_sha256};
use asend_kernel::config::{
    CapabilityProfile, BUSINESS_READ_CHUNK, DEFAULT_BUSINESS_READ_TIMEOUT,
    DEFAULT_HANDSHAKE_STEP_TIMEOUT, MAX_CONTROL_FRAME_BYTES, MIN_CONTROL_FRAME_BYTES,
};
use asend_kernel::{BindingStore, PairingError};
use asend_kernel::{ConnectionPermit, Lifecycle, LoadControl, LoadError};
use asend_kernel::{EndpointIdentity, IdentityError, BUSINESS_ALPN};
use asend_protocol::{self, channel_for_frame, Agree, DecodeError, Hello, LogicalChannel, Message};

pub const MIN_MAX_CONTROL: u32 = MIN_CONTROL_FRAME_BYTES;
pub const MAX_MAX_CONTROL: u32 = MAX_CONTROL_FRAME_BYTES;
pub const PROTOCOL_MAJOR: u32 = 1;
pub const PROTOCOL_MINOR: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusinessError {
    ProviderDisabled(TransportProvider),
    InvalidMaxControl,
    InvalidCapabilityList,
    SealedCapability(String),
    RequiredNotOffered(String),
    MissingRequiredCapability(String),
    BaseCapabilitiesMissing,
    VersionMismatch,
    InvalidField(&'static str),
    FingerprintMismatch,
    UnapprovedPeer,
    SubjectConflict,
    Revoked,
    AgreeMismatch,
    UnexpectedFrame(u32),
    WrongChannel(u32),
    FrameTooLarge(u32),
    Decode(String),
    Encode(String),
    Tls(String),
    Io(String),
    HandshakeTimeout,
    Load(LoadError),
}

impl fmt::Display for BusinessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProviderDisabled(p) => write!(f, "transport provider {p:?} disabled"),
            Self::InvalidMaxControl => f.write_str("max_control out of range"),
            Self::InvalidCapabilityList => f.write_str("invalid capability list"),
            Self::SealedCapability(c) => write!(f, "sealed capability {c}"),
            Self::RequiredNotOffered(c) => write!(f, "required capability {c} not offered"),
            Self::MissingRequiredCapability(c) => write!(f, "required capability {c} missing"),
            Self::BaseCapabilitiesMissing => f.write_str("base capabilities missing"),
            Self::VersionMismatch => f.write_str("protocol version mismatch"),
            Self::InvalidField(e) => write!(f, "invalid field: {e}"),
            Self::FingerprintMismatch => f.write_str("peer fingerprint mismatch"),
            Self::UnapprovedPeer => f.write_str("peer has no valid binding"),
            Self::SubjectConflict => f.write_str("binding subject/endpoint conflict"),
            Self::Revoked => f.write_str("peer revoked"),
            Self::AgreeMismatch => f.write_str("AGREE does not match computed values"),
            Self::UnexpectedFrame(t) => write!(f, "unexpected frame type {t}"),
            Self::WrongChannel(t) => write!(f, "frame type {t} not allowed on business T"),
            Self::FrameTooLarge(n) => write!(f, "frame length {n} exceeds negotiated max"),
            Self::Decode(e) => write!(f, "decode error: {e}"),
            Self::Encode(e) => write!(f, "encode error: {e}"),
            Self::Tls(e) => write!(f, "tls error: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::HandshakeTimeout => f.write_str("handshake step timed out"),
            Self::Load(e) => write!(f, "load control: {e}"),
        }
    }
}

impl std::error::Error for BusinessError {}

impl From<LoadError> for BusinessError {
    fn from(value: LoadError) -> Self {
        Self::Load(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportProvider {
    T,
}

#[derive(Debug, Clone, Copy)]
pub struct ProviderPolicy {
    t_enabled: bool,
}

impl Default for ProviderPolicy {
    fn default() -> Self {
        Self { t_enabled: true }
    }
}

impl ProviderPolicy {
    pub fn disabled_all() -> Self {
        Self { t_enabled: false }
    }

    pub fn is_enabled(&self, provider: TransportProvider) -> bool {
        match provider {
            TransportProvider::T => self.t_enabled,
        }
    }

    pub fn require(&self, provider: TransportProvider) -> Result<(), BusinessError> {
        if self.is_enabled(provider) {
            Ok(())
        } else {
            Err(BusinessError::ProviderDisabled(provider))
        }
    }
}

fn valid_capability_name(name: &str) -> bool {
    let len = name.len();
    (1..=48).contains(&len)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn capability_registered(name: &str) -> bool {
    matches!(
        name,
        "envelope"
            | "durable_receipt"
            | "group_v1"
            | "route_epoch"
            | "file_v1"
            | "entity_v1"
            | "request_v1"
            | "event_v1"
            | "resource_ref_v1"
            | "stream_v1"
            | "identity_binding"
            | "group_admin_v1"
            | "mailbox_v1"
    )
}

fn capability_sealed(name: &str) -> bool {
    matches!(name, "identity_binding" | "group_admin_v1" | "mailbox_v1")
}

fn capability_deps(name: &str) -> &'static [&'static str] {
    match name {
        "envelope" => &[],
        "durable_receipt" => &["envelope"],
        "group_v1" => &["durable_receipt"],
        "route_epoch" => &["envelope"],
        "file_v1" => &["route_epoch", "durable_receipt"],
        "entity_v1" => &["envelope"],
        "request_v1" => &["durable_receipt"],
        "event_v1" => &["envelope"],
        "resource_ref_v1" => &["file_v1"],
        "stream_v1" => &["request_v1"],
        "identity_binding" => &["envelope"],
        "group_admin_v1" => &["group_v1"],
        "mailbox_v1" => &["durable_receipt"],
        _ => &[],
    }
}

fn validate_capability_list(items: &[String]) -> Result<(), BusinessError> {
    if items.len() > 32 {
        return Err(BusinessError::InvalidCapabilityList);
    }
    for (i, item) in items.iter().enumerate() {
        if !valid_capability_name(item) {
            return Err(BusinessError::InvalidCapabilityList);
        }
        if capability_sealed(item) {
            return Err(BusinessError::SealedCapability(item.clone()));
        }
        if i > 0 && items[i - 1].as_bytes() >= item.as_bytes() {
            return Err(BusinessError::InvalidCapabilityList);
        }
    }
    Ok(())
}

fn validate_max_control(v: u32) -> Result<(), BusinessError> {
    if (MIN_MAX_CONTROL..=MAX_MAX_CONTROL).contains(&v) {
        Ok(())
    } else {
        Err(BusinessError::InvalidMaxControl)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Negotiated {
    pub selected: Vec<String>,
    pub max_control: u32,
    pub initiator_nonce: [u8; 16],
    pub responder_nonce: [u8; 16],
}

pub fn negotiate_capabilities(
    local_enabled: &[String],
    local_required: &[String],
    remote_offered: &[String],
    remote_required: &[String],
    local_max_control: u32,
    remote_max_control: u32,
) -> Result<Negotiated, BusinessError> {
    validate_capability_list(local_enabled)?;
    validate_capability_list(local_required)?;
    validate_capability_list(remote_offered)?;
    validate_capability_list(remote_required)?;
    validate_max_control(local_max_control)?;
    validate_max_control(remote_max_control)?;

    for req in local_required {
        if !local_enabled.contains(req) {
            return Err(BusinessError::RequiredNotOffered(req.clone()));
        }
    }
    for req in remote_required {
        if !remote_offered.contains(req) {
            return Err(BusinessError::RequiredNotOffered(req.clone()));
        }
    }

    let mut selected: BTreeSet<String> = local_enabled
        .iter()
        .filter(|c| {
            remote_offered.contains(*c) && capability_registered(c) && !capability_sealed(c)
        })
        .cloned()
        .collect();
    loop {
        let before = selected.len();
        let keep: Vec<String> = selected
            .iter()
            .filter(|c| capability_deps(c).iter().all(|d| selected.contains(*d)))
            .cloned()
            .collect();
        selected = keep.into_iter().collect();
        if selected.len() == before {
            break;
        }
    }
    if !selected.contains("envelope") || !selected.contains("durable_receipt") {
        return Err(BusinessError::BaseCapabilitiesMissing);
    }
    for req in local_required.iter().chain(remote_required.iter()) {
        if !selected.contains(req) {
            return Err(BusinessError::MissingRequiredCapability(req.clone()));
        }
    }
    Ok(Negotiated {
        selected: selected.into_iter().collect(),
        max_control: local_max_control.min(remote_max_control),
        initiator_nonce: [0; 16],
        responder_nonce: [0; 16],
    })
}

#[derive(Debug, Clone)]
pub struct BusinessConfig {
    pub domain_id: [u8; 16],
    pub peer_id: [u8; 16],
    enabled: BTreeSet<String>,
    required: BTreeSet<String>,
    pub max_control: u32,
}

impl BusinessConfig {
    pub fn from_profile(
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        profile: CapabilityProfile,
    ) -> Result<Self, BusinessError> {
        Self::new(
            domain_id,
            peer_id,
            profile.enabled,
            profile.required,
            profile.max_control,
        )
    }

    pub fn new(
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        enabled: &[&str],
        required: &[&str],
        max_control: u32,
    ) -> Result<Self, BusinessError> {
        if domain_id.iter().all(|b| *b == 0) || peer_id.iter().all(|b| *b == 0) {
            return Err(BusinessError::InvalidField("zero subject id"));
        }
        validate_max_control(max_control)?;
        let mut enabled_set = BTreeSet::new();
        for name in enabled {
            if !valid_capability_name(name) || !capability_registered(name) {
                return Err(BusinessError::InvalidCapabilityList);
            }
            if capability_sealed(name) {
                return Err(BusinessError::SealedCapability((*name).to_string()));
            }
            enabled_set.insert((*name).to_string());
        }
        let mut required_set = BTreeSet::new();
        for name in required {
            if !valid_capability_name(name) || !capability_registered(name) {
                return Err(BusinessError::InvalidCapabilityList);
            }
            if capability_sealed(name) {
                return Err(BusinessError::SealedCapability((*name).to_string()));
            }
            if !enabled_set.contains(*name) {
                return Err(BusinessError::RequiredNotOffered((*name).to_string()));
            }
            required_set.insert((*name).to_string());
        }
        Ok(Self {
            domain_id,
            peer_id,
            enabled: enabled_set,
            required: required_set,
            max_control,
        })
    }

    fn enabled_vec(&self) -> Vec<String> {
        self.enabled.iter().cloned().collect()
    }

    fn required_vec(&self) -> Vec<String> {
        self.required.iter().cloned().collect()
    }
}

fn random16() -> Result<[u8; 16], BusinessError> {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).map_err(|e| BusinessError::Io(e.to_string()))?;
    if buf.iter().all(|b| *b == 0) {
        buf[0] = 1;
    }
    Ok(buf)
}

fn to16(bytes: &[u8], field: &'static str) -> Result<[u8; 16], BusinessError> {
    bytes
        .try_into()
        .map_err(|_| BusinessError::InvalidField(field))
}

fn build_hello(
    config: &BusinessConfig,
    identity: &EndpointIdentity,
    session_nonce: [u8; 16],
    instance_id: [u8; 16],
) -> Hello {
    Hello {
        major: PROTOCOL_MAJOR,
        minor: PROTOCOL_MINOR,
        domain_id: config.domain_id.to_vec(),
        peer_id: config.peer_id.to_vec(),
        endpoint_id: identity.endpoint_id().to_vec(),
        instance_id: instance_id.to_vec(),
        offered: config.enabled_vec(),
        required: config.required_vec(),
        max_control: config.max_control,
        session_nonce: session_nonce.to_vec(),
    }
}

fn map_binding_error(err: PairingError) -> BusinessError {
    match err {
        PairingError::SubjectConflict => BusinessError::SubjectConflict,
        PairingError::Revoked => BusinessError::Revoked,
        PairingError::FingerprintMismatch => BusinessError::FingerprintMismatch,
        _ => BusinessError::UnapprovedPeer,
    }
}

fn validate_hello(
    hello: &Hello,
    actual_pin: [u8; 32],
    bindings: &BindingStore,
    now: SystemTime,
) -> Result<(), BusinessError> {
    if hello.major != PROTOCOL_MAJOR || hello.minor != PROTOCOL_MINOR {
        return Err(BusinessError::VersionMismatch);
    }
    let domain = to16(&hello.domain_id, "domain_id")?;
    let peer = to16(&hello.peer_id, "peer_id")?;
    if domain.iter().all(|b| *b == 0) || peer.iter().all(|b| *b == 0) {
        return Err(BusinessError::InvalidField("zero subject id"));
    }
    if hello.endpoint_id.len() != 32 {
        return Err(BusinessError::InvalidField("endpoint_id"));
    }
    if hello.endpoint_id.as_slice() != actual_pin.as_slice() {
        return Err(BusinessError::FingerprintMismatch);
    }
    let instance = to16(&hello.instance_id, "instance_id")?;
    if instance.iter().all(|b| *b == 0) {
        return Err(BusinessError::InvalidField("instance_id"));
    }
    let nonce = to16(&hello.session_nonce, "session_nonce")?;
    if nonce.iter().all(|b| *b == 0) {
        return Err(BusinessError::InvalidField("session_nonce"));
    }
    validate_capability_list(&hello.offered)?;
    validate_capability_list(&hello.required)?;
    for req in &hello.required {
        if !hello.offered.contains(req) {
            return Err(BusinessError::RequiredNotOffered(req.clone()));
        }
    }
    validate_max_control(hello.max_control)?;
    bindings
        .validate_business_identity(domain, peer, actual_pin, now)
        .map_err(map_binding_error)?;
    Ok(())
}

fn expected_agree(negotiated: &Negotiated) -> Agree {
    Agree {
        major: PROTOCOL_MAJOR,
        minor: PROTOCOL_MINOR,
        selected: negotiated.selected.clone(),
        max_control: negotiated.max_control,
        initiator_nonce: negotiated.initiator_nonce.to_vec(),
        responder_nonce: negotiated.responder_nonce.to_vec(),
    }
}

fn validate_agree(received: &Agree, expected: &Agree) -> Result<(), BusinessError> {
    if received.major != PROTOCOL_MAJOR || received.minor != PROTOCOL_MINOR {
        return Err(BusinessError::VersionMismatch);
    }
    validate_capability_list(&received.selected)?;
    if received.selected != expected.selected
        || received.max_control != expected.max_control
        || received.initiator_nonce != expected.initiator_nonce
        || received.responder_nonce != expected.responder_nonce
    {
        return Err(BusinessError::AgreeMismatch);
    }
    Ok(())
}

async fn read_frame<R: AsyncRead + Unpin>(
    stream: &mut R,
    max_len: u32,
) -> Result<Vec<u8>, BusinessError> {
    let mut prefix = [0u8; 4];
    tokio::time::timeout(
        DEFAULT_HANDSHAKE_STEP_TIMEOUT,
        stream.read_exact(&mut prefix),
    )
    .await
    .map_err(|_| BusinessError::HandshakeTimeout)?
    .map_err(|e| BusinessError::Io(e.to_string()))?;
    let len = u32::from_be_bytes(prefix);
    if len == 0 {
        return Err(BusinessError::Decode("zero length frame".into()));
    }
    if len > max_len {
        return Err(BusinessError::FrameTooLarge(len));
    }
    let mut body = vec![0u8; len as usize];
    tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, stream.read_exact(&mut body))
        .await
        .map_err(|_| BusinessError::HandshakeTimeout)?
        .map_err(|e| BusinessError::Io(e.to_string()))?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&prefix);
    frame.extend_from_slice(&body);
    Ok(frame)
}

async fn write_frame<W: AsyncWrite + Unpin>(
    stream: &mut W,
    frame: &[u8],
) -> Result<(), BusinessError> {
    tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, async {
        stream
            .write_all(frame)
            .await
            .map_err(|e| BusinessError::Io(e.to_string()))?;
        stream
            .flush()
            .await
            .map_err(|e| BusinessError::Io(e.to_string()))
    })
    .await
    .map_err(|_| BusinessError::HandshakeTimeout)?
}

fn map_decode(e: DecodeError) -> BusinessError {
    BusinessError::Decode(e.to_string())
}

fn peer_pin_from_tls(stream: &TlsStream<TcpStream>) -> Result<[u8; 32], BusinessError> {
    let alpn = stream.get_ref().1.alpn_protocol();
    if alpn != Some(BUSINESS_ALPN) {
        return Err(BusinessError::Tls("business ALPN not negotiated".into()));
    }
    let certs = stream
        .get_ref()
        .1
        .peer_certificates()
        .ok_or_else(|| BusinessError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or_else(|| BusinessError::Tls("peer certificate missing".into()))?;
    spki_sha256(cert.as_ref()).map_err(|e| BusinessError::Tls(e.to_string()))
}

fn map_tls_identity(e: IdentityError) -> BusinessError {
    match e {
        IdentityError::FingerprintMismatch => BusinessError::FingerprintMismatch,
        IdentityError::Revoked => BusinessError::Revoked,
        other => BusinessError::Tls(other.to_string()),
    }
}

fn active_cm_frame(frame_type: u32) -> Result<(), BusinessError> {
    match channel_for_frame(frame_type) {
        LogicalChannel::C | LogicalChannel::M if frame_type != 1 && frame_type != 2 => Ok(()),
        _ => Err(BusinessError::WrongChannel(frame_type)),
    }
}

type BusinessWriterHalf = Arc<AsyncMutex<WriteHalf<TlsStream<TcpStream>>>>;

fn peer_subject_from_hello(hello: &Hello) -> Option<asend_kernel::Subject> {
    let domain: [u8; 16] = hello.domain_id.as_slice().try_into().ok()?;
    let peer: [u8; 16] = hello.peer_id.as_slice().try_into().ok()?;
    Some(asend_kernel::Subject::new(domain, peer))
}

async fn send_on_writer(
    writer: &BusinessWriterHalf,
    negotiated: &Negotiated,
    load: Option<&Arc<LoadControl>>,
    peer_subject: Option<asend_kernel::Subject>,
    peer_endpoint_id: [u8; 32],
    message: &Message,
) -> Result<(), BusinessError> {
    let frame_type = message.frame_type();
    active_cm_frame(frame_type)?;
    let frame = asend_protocol::encode_message(message).map_err(map_decode)?;
    let len = (frame.len() - 4) as u32;
    if len > negotiated.max_control {
        return Err(BusinessError::FrameTooLarge(len));
    }
    let mut writer = writer.lock().await;
    if let Some(load) = load {
        let is_app = matches!(message, Message::Envelope(_));
        let lifecycle = load.lifecycle();
        if lifecycle == Lifecycle::Stopped || (is_app && lifecycle != Lifecycle::Running) {
            return Err(BusinessError::Load(LoadError::Busy));
        }
        if let Some(target) = peer_subject {
            load.check_write(&target)?;
        }
        if is_app {
            let endpoint: [u8; 16] = peer_endpoint_id[..16].try_into().unwrap_or([0u8; 16]);
            let guard = load.budget.reserve_application(endpoint, frame.len())?;
            let result = write_frame(&mut *writer, &frame).await;
            drop(guard);
            return result;
        }
        let guard = load.budget.reserve_control(frame.len())?;
        let result = write_frame(&mut *writer, &frame).await;
        drop(guard);
        return result;
    }
    write_frame(&mut *writer, &frame).await
}

pub struct BusinessWriteHalf {
    writer: BusinessWriterHalf,
    negotiated: Negotiated,
    peer_hello: Hello,
    peer_endpoint_id: [u8; 32],
    load: Option<Arc<LoadControl>>,
}

impl BusinessWriteHalf {
    pub fn peer_hello(&self) -> &Hello {
        &self.peer_hello
    }

    pub fn peer_endpoint_id(&self) -> [u8; 32] {
        self.peer_endpoint_id
    }

    pub fn attach_load(&mut self, load: Arc<LoadControl>) {
        self.load = Some(load);
    }

    fn peer_subject(&self) -> Option<asend_kernel::Subject> {
        peer_subject_from_hello(&self.peer_hello)
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), BusinessError> {
        send_on_writer(
            &self.writer,
            &self.negotiated,
            self.load.as_ref(),
            self.peer_subject(),
            self.peer_endpoint_id,
            message,
        )
        .await
    }

    pub async fn shutdown(&self) -> Result<(), BusinessError> {
        let mut writer = self.writer.lock().await;
        writer
            .shutdown()
            .await
            .map_err(|e| BusinessError::Io(e.to_string()))
    }
}

pub struct BusinessReadHalf {
    reader: ReadHalf<TlsStream<TcpStream>>,
    writer: BusinessWriterHalf,
    negotiated: Negotiated,
    buffer: Vec<u8>,
    timeout: Duration,
}

impl BusinessReadHalf {
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub async fn receive(&mut self) -> Result<Message, BusinessError> {
        loop {
            if self.buffer.len() >= 4 {
                let len = u32::from_be_bytes(self.buffer[..4].try_into().expect("prefix"));
                if len == 0 {
                    self.buffer.clear();
                    return Err(BusinessError::Decode("zero length frame".into()));
                }
                if len > self.negotiated.max_control {
                    self.buffer.clear();
                    return Err(BusinessError::FrameTooLarge(len));
                }
                let total = 4 + len as usize;
                if self.buffer.len() >= total {
                    let frame: Vec<u8> = self.buffer.drain(..total).collect();
                    let decoded = asend_protocol::decode_frame(&frame).map_err(map_decode)?;
                    active_cm_frame(decoded.frame_type)?;
                    let message = asend_protocol::decode_message(&decoded).map_err(map_decode)?;
                    if decoded.frame_type == 5 {
                        if let Message::Ping(ping) = &message {
                            let pong = asend_protocol::encode_message(&Message::Pong(ping.clone()))
                                .map_err(map_decode)?;
                            let mut writer = self.writer.lock().await;
                            write_frame(&mut *writer, &pong).await?;
                        }
                    }
                    return Ok(message);
                }
            }
            let mut chunk = [0u8; BUSINESS_READ_CHUNK];
            let n = tokio::time::timeout(self.timeout, self.reader.read(&mut chunk))
                .await
                .map_err(|_| BusinessError::Io("read timeout".into()))?
                .map_err(|e| BusinessError::Io(e.to_string()))?;
            if n == 0 {
                return Err(BusinessError::Io("connection closed".into()));
            }
            self.buffer.extend_from_slice(&chunk[..n]);
        }
    }
}

pub struct BusinessConnection {
    read: BusinessReadHalf,
    write: BusinessWriteHalf,
    _connection_permit: Option<ConnectionPermit>,
}

impl BusinessConnection {
    fn from_stream(
        stream: TlsStream<TcpStream>,
        negotiated: Negotiated,
        peer_hello: Hello,
        peer_endpoint_id: [u8; 32],
    ) -> Self {
        let (reader, writer) = tokio::io::split(stream);
        let writer = Arc::new(AsyncMutex::new(writer));
        let read_negotiated = negotiated.clone();
        Self {
            read: BusinessReadHalf {
                reader,
                writer: Arc::clone(&writer),
                negotiated: read_negotiated,
                buffer: Vec::new(),
                timeout: DEFAULT_BUSINESS_READ_TIMEOUT,
            },
            write: BusinessWriteHalf {
                writer,
                negotiated,
                peer_hello,
                peer_endpoint_id,
                load: None,
            },
            _connection_permit: None,
        }
    }

    pub fn into_split(self) -> (BusinessReadHalf, BusinessWriteHalf) {
        (self.read, self.write)
    }

    pub fn set_read_timeout(&mut self, timeout: Duration) {
        self.read.set_timeout(timeout);
    }

    pub fn negotiated(&self) -> &Negotiated {
        &self.write.negotiated
    }

    pub fn connection_id(&self) -> [u8; 32] {
        let mut id = [0u8; 32];
        id[..16].copy_from_slice(&self.write.negotiated.initiator_nonce);
        id[16..].copy_from_slice(&self.write.negotiated.responder_nonce);
        id
    }

    pub fn peer_hello(&self) -> &Hello {
        self.write.peer_hello()
    }

    pub fn peer_endpoint_id(&self) -> [u8; 32] {
        self.write.peer_endpoint_id()
    }

    pub fn attach_load(&mut self, load: Arc<LoadControl>) {
        self.write.attach_load(load);
    }

    pub fn attach_connection_permit(&mut self, permit: ConnectionPermit) {
        self._connection_permit = Some(permit);
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), BusinessError> {
        self.write.send(message).await
    }

    pub async fn receive(&mut self) -> Result<Message, BusinessError> {
        self.read.receive().await
    }

    pub async fn shutdown(&mut self) -> Result<(), BusinessError> {
        self.write.shutdown().await
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn connect_business(
    addr: SocketAddr,
    policy: &ProviderPolicy,
    identity: &EndpointIdentity,
    config: &BusinessConfig,
    expected_remote_pin: [u8; 32],
    revoked: &[[u8; 32]],
    bindings: &mut BindingStore,
    now: SystemTime,
) -> Result<BusinessConnection, BusinessError> {
    policy.require(TransportProvider::T)?;
    if expected_remote_pin.iter().all(|b| *b == 0) {
        return Err(BusinessError::InvalidField("expected endpoint pin"));
    }
    let client_cfg =
        pairing_client_config(identity, Some(expected_remote_pin), revoked, BUSINESS_ALPN)
            .map_err(map_tls_identity)?;
    let tcp = tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, TcpStream::connect(addr))
        .await
        .map_err(|_| BusinessError::HandshakeTimeout)?
        .map_err(|e| BusinessError::Io(e.to_string()))?;
    let connector = TlsConnector::from(client_cfg);
    let server_name =
        ServerName::try_from("asend").map_err(|e| BusinessError::Tls(e.to_string()))?;
    let tls = tokio::time::timeout(
        DEFAULT_HANDSHAKE_STEP_TIMEOUT,
        connector.connect(server_name, tcp),
    )
    .await
    .map_err(|_| BusinessError::HandshakeTimeout)?
    .map_err(|e| BusinessError::Tls(e.to_string()))?;
    let mut stream = TlsStream::Client(tls);
    let actual_pin = peer_pin_from_tls(&stream)?;
    if actual_pin != expected_remote_pin {
        return Err(BusinessError::FingerprintMismatch);
    }

    let local_nonce = random16()?;
    let instance_id = random16()?;
    let local_hello = build_hello(config, identity, local_nonce, instance_id);
    let hello_frame =
        asend_protocol::encode_message(&Message::Hello(local_hello)).map_err(map_decode)?;
    write_frame(&mut stream, &hello_frame).await?;

    let raw = read_frame(&mut stream, MAX_MAX_CONTROL).await?;
    let decoded = asend_protocol::decode_frame(&raw).map_err(map_decode)?;
    if decoded.frame_type != 1 {
        return Err(BusinessError::UnexpectedFrame(decoded.frame_type));
    }
    let remote_hello = match asend_protocol::decode_message(&decoded).map_err(map_decode)? {
        Message::Hello(h) => h,
        other => return Err(BusinessError::UnexpectedFrame(other.frame_type())),
    };
    validate_hello(&remote_hello, actual_pin, bindings, now)?;

    let mut negotiated = negotiate_capabilities(
        &config.enabled_vec(),
        &config.required_vec(),
        &remote_hello.offered,
        &remote_hello.required,
        config.max_control,
        remote_hello.max_control,
    )?;
    negotiated.initiator_nonce = local_nonce;
    negotiated.responder_nonce = to16(&remote_hello.session_nonce, "session_nonce")?;
    let expected = expected_agree(&negotiated);
    let agree_frame =
        asend_protocol::encode_message(&Message::Agree(expected.clone())).map_err(map_decode)?;
    write_frame(&mut stream, &agree_frame).await?;

    let raw = read_frame(&mut stream, MAX_MAX_CONTROL).await?;
    let decoded = asend_protocol::decode_frame(&raw).map_err(map_decode)?;
    if decoded.frame_type != 2 {
        return Err(BusinessError::UnexpectedFrame(decoded.frame_type));
    }
    let received = match asend_protocol::decode_message(&decoded).map_err(map_decode)? {
        Message::Agree(a) => a,
        other => return Err(BusinessError::UnexpectedFrame(other.frame_type())),
    };
    validate_agree(&received, &expected)?;

    bindings
        .activate_after_agree(actual_pin, now, true)
        .map_err(map_binding_error)?;
    Ok(BusinessConnection::from_stream(
        stream,
        negotiated,
        remote_hello,
        actual_pin,
    ))
}

#[allow(clippy::too_many_arguments)]
pub async fn accept_business(
    listener: &TcpListener,
    policy: &ProviderPolicy,
    identity: &EndpointIdentity,
    config: &BusinessConfig,
    expected_remote_pin: Option<[u8; 32]>,
    revoked: &[[u8; 32]],
    bindings: &mut BindingStore,
    now: SystemTime,
) -> Result<BusinessConnection, BusinessError> {
    policy.require(TransportProvider::T)?;
    let server_cfg = pairing_server_config(identity, expected_remote_pin, revoked, BUSINESS_ALPN)
        .map_err(map_tls_identity)?;
    let (tcp, _) = tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, listener.accept())
        .await
        .map_err(|_| BusinessError::HandshakeTimeout)?
        .map_err(|e| BusinessError::Io(e.to_string()))?;
    let acceptor = TlsAcceptor::from(server_cfg);
    let tls = tokio::time::timeout(DEFAULT_HANDSHAKE_STEP_TIMEOUT, acceptor.accept(tcp))
        .await
        .map_err(|_| BusinessError::HandshakeTimeout)?
        .map_err(|e| BusinessError::Tls(e.to_string()))?;
    let mut stream = TlsStream::Server(tls);
    let actual_pin = peer_pin_from_tls(&stream)?;
    if let Some(expected) = expected_remote_pin {
        if actual_pin != expected {
            return Err(BusinessError::FingerprintMismatch);
        }
    }

    let raw = read_frame(&mut stream, MAX_MAX_CONTROL).await?;
    let decoded = asend_protocol::decode_frame(&raw).map_err(map_decode)?;
    if decoded.frame_type != 1 {
        return Err(BusinessError::UnexpectedFrame(decoded.frame_type));
    }
    let remote_hello = match asend_protocol::decode_message(&decoded).map_err(map_decode)? {
        Message::Hello(h) => h,
        other => return Err(BusinessError::UnexpectedFrame(other.frame_type())),
    };
    validate_hello(&remote_hello, actual_pin, bindings, now)?;

    let local_nonce = random16()?;
    let instance_id = random16()?;
    let local_hello = build_hello(config, identity, local_nonce, instance_id);
    let hello_frame =
        asend_protocol::encode_message(&Message::Hello(local_hello)).map_err(map_decode)?;
    write_frame(&mut stream, &hello_frame).await?;

    let mut negotiated = negotiate_capabilities(
        &config.enabled_vec(),
        &config.required_vec(),
        &remote_hello.offered,
        &remote_hello.required,
        config.max_control,
        remote_hello.max_control,
    )?;
    negotiated.initiator_nonce = to16(&remote_hello.session_nonce, "session_nonce")?;
    negotiated.responder_nonce = local_nonce;
    let expected = expected_agree(&negotiated);

    let raw = read_frame(&mut stream, MAX_MAX_CONTROL).await?;
    let decoded = asend_protocol::decode_frame(&raw).map_err(map_decode)?;
    if decoded.frame_type != 2 {
        return Err(BusinessError::UnexpectedFrame(decoded.frame_type));
    }
    let received = match asend_protocol::decode_message(&decoded).map_err(map_decode)? {
        Message::Agree(a) => a,
        other => return Err(BusinessError::UnexpectedFrame(other.frame_type())),
    };
    validate_agree(&received, &expected)?;
    let agree_frame =
        asend_protocol::encode_message(&Message::Agree(expected)).map_err(map_decode)?;
    write_frame(&mut stream, &agree_frame).await?;

    bindings
        .activate_after_agree(actual_pin, now, true)
        .map_err(map_binding_error)?;
    Ok(BusinessConnection::from_stream(
        stream,
        negotiated,
        remote_hello,
        actual_pin,
    ))
}

#[allow(clippy::too_many_arguments)]
pub async fn bind_business_listener(
    addr: SocketAddr,
    policy: &ProviderPolicy,
) -> Result<TcpListener, BusinessError> {
    policy.require(TransportProvider::T)?;
    TcpListener::bind(addr)
        .await
        .map_err(|e| BusinessError::Io(e.to_string()))
}
