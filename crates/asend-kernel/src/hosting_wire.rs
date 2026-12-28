//! Pure wire codec for the Phase 1 logical hosting contract.
//!
//! This module only encodes and decodes bounded canonical frames for the
//! transport-neutral logical model. It performs no I/O, authentication, state
//! access or transport binding.

use std::fmt;

use crate::domain::Subject;
use crate::hosting_remote::{
    HostingRemoteAction, HostingRemoteChannel, HostingRemoteRequest, HostingRemoteResponse,
    HostingRemoteResultClass, HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
};

pub const MAX_HOSTING_WIRE_FRAME: usize = 16_384;
pub const MAX_HOSTING_WIRE_STRING_LEN: usize = 1024;
pub const MAX_HOSTING_WIRE_PAYLOAD_LEN: usize = 12_000;

const WT_U8: u8 = 1;
const WT_U16: u8 = 2;
const WT_U64: u8 = 3;
const WT_BOOL: u8 = 4;
const WT_BYTES16: u8 = 5;
const WT_BYTES32: u8 = 6;
const WT_STRING: u8 = 7;
const WT_PAYLOAD: u8 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingWireError {
    MissingLengthPrefix,
    ZeroLength,
    FrameTooLarge { length: usize },
    Truncated { needed: usize, available: usize },
    TrailingBytes(usize),
    UnsupportedVersion(u16),
    UnknownField(u8),
    OutOfOrderField(u8),
    WrongWireType { field: u8, expected: u8, actual: u8 },
    MissingField(u8),
    InvalidFieldValue { field: u8 },
    InvalidUtf8 { field: u8 },
    FieldTooLarge { field: u8 },
}

impl fmt::Display for HostingWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLengthPrefix => f.write_str("missing 4-byte hosting frame length prefix"),
            Self::ZeroLength => f.write_str("zero-length hosting frame"),
            Self::FrameTooLarge { length } => write!(
                f,
                "hosting frame length {length} exceeds {}",
                MAX_HOSTING_WIRE_FRAME
            ),
            Self::Truncated { needed, available } => write!(
                f,
                "truncated hosting frame: needed {needed}, available {available}"
            ),
            Self::TrailingBytes(count) => write!(f, "trailing bytes after hosting frame: {count}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported hosting wire version {version}")
            }
            Self::UnknownField(field) => write!(f, "unknown hosting field {field}"),
            Self::OutOfOrderField(field) => {
                write!(f, "hosting field {field} is duplicate or out of order")
            }
            Self::WrongWireType {
                field,
                expected,
                actual,
            } => write!(
                f,
                "hosting field {field} wire type {actual}, expected {expected}"
            ),
            Self::MissingField(field) => write!(f, "missing hosting field {field}"),
            Self::InvalidFieldValue { field } => write!(f, "invalid hosting field {field} value"),
            Self::InvalidUtf8 { field } => write!(f, "hosting field {field} is not valid UTF-8"),
            Self::FieldTooLarge { field } => write!(f, "hosting field {field} is too large"),
        }
    }
}

impl std::error::Error for HostingWireError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WireKind {
    Request,
    Response,
}

impl WireKind {
    fn max_field(self) -> u8 {
        match self {
            Self::Request => 26,
            Self::Response => 9,
        }
    }

    fn expected_type(self, field: u8) -> Option<u8> {
        match (self, field) {
            (_, 1) => Some(WT_U16),
            (Self::Request, 2) => Some(WT_U8),
            (Self::Request, 3) => Some(WT_BYTES16),
            (Self::Request, 4) => Some(WT_STRING),
            (Self::Request, 5) => Some(WT_BYTES32),
            (Self::Request, 6) => Some(WT_BYTES16),
            (Self::Request, 7) => Some(WT_BYTES32),
            (Self::Request, 8) => Some(WT_U64),
            (Self::Request, 9) => Some(WT_BYTES32),
            (Self::Request, 10) => Some(WT_BYTES32),
            (Self::Request, 11) => Some(WT_BYTES16),
            (Self::Request, 12) => Some(WT_U64),
            (Self::Request, 13) => Some(WT_U8),
            (Self::Request, 14) => Some(WT_BYTES16),
            (Self::Request, 15) => Some(WT_BYTES16),
            (Self::Request, 16) => Some(WT_BYTES16),
            (Self::Request, 17) => Some(WT_BYTES16),
            (Self::Request, 18) => Some(WT_U64),
            (Self::Request, 19) => Some(WT_U64),
            (Self::Request, 20) => Some(WT_U64),
            (Self::Request, 21) => Some(WT_U64),
            (Self::Request, 22) => Some(WT_BYTES16),
            (Self::Request, 23) => Some(WT_BOOL),
            (Self::Request, 24) => Some(WT_BOOL),
            (Self::Request, 25) => Some(WT_U64),
            (Self::Request, 26) => Some(WT_U64),
            (Self::Response, 2) => Some(WT_BYTES16),
            (Self::Response, 3) => Some(WT_STRING),
            (Self::Response, 4) => Some(WT_U8),
            (Self::Response, 5) => Some(WT_STRING),
            (Self::Response, 6) => Some(WT_U64),
            (Self::Response, 7) => Some(WT_STRING),
            (Self::Response, 8) => Some(WT_BOOL),
            (Self::Response, 9) => Some(WT_PAYLOAD),
            _ => None,
        }
    }
}

fn channel_code(channel: HostingRemoteChannel) -> u8 {
    match channel {
        HostingRemoteChannel::PlatformOps => 1,
        HostingRemoteChannel::MemberContent => 2,
    }
}

fn channel_from_code(code: u8) -> Option<HostingRemoteChannel> {
    match code {
        1 => Some(HostingRemoteChannel::PlatformOps),
        2 => Some(HostingRemoteChannel::MemberContent),
        _ => None,
    }
}

fn action_code(action: HostingRemoteAction) -> u8 {
    match action {
        HostingRemoteAction::PlatformStatusRead => 1,
        HostingRemoteAction::PlatformEventsRead => 2,
        HostingRemoteAction::PlatformExportRead => 3,
        HostingRemoteAction::PlatformLeaseRecovery => 4,
        HostingRemoteAction::PlatformForceTakeover => 5,
        HostingRemoteAction::PlatformRemoteWrite => 6,
        HostingRemoteAction::MemberObjectStatus => 7,
        HostingRemoteAction::MemberRetrieve => 8,
        HostingRemoteAction::ContributionEnable => 9,
        HostingRemoteAction::ContributionUpload => 10,
        HostingRemoteAction::ContributionStop => 11,
    }
}

fn action_from_code(code: u8) -> Option<HostingRemoteAction> {
    match code {
        1 => Some(HostingRemoteAction::PlatformStatusRead),
        2 => Some(HostingRemoteAction::PlatformEventsRead),
        3 => Some(HostingRemoteAction::PlatformExportRead),
        4 => Some(HostingRemoteAction::PlatformLeaseRecovery),
        5 => Some(HostingRemoteAction::PlatformForceTakeover),
        6 => Some(HostingRemoteAction::PlatformRemoteWrite),
        7 => Some(HostingRemoteAction::MemberObjectStatus),
        8 => Some(HostingRemoteAction::MemberRetrieve),
        9 => Some(HostingRemoteAction::ContributionEnable),
        10 => Some(HostingRemoteAction::ContributionUpload),
        11 => Some(HostingRemoteAction::ContributionStop),
        _ => None,
    }
}

fn result_code(result: HostingRemoteResultClass) -> u8 {
    match result {
        HostingRemoteResultClass::Success => 1,
        HostingRemoteResultClass::Rejected => 2,
        HostingRemoteResultClass::Conflict => 3,
        HostingRemoteResultClass::Unknown => 4,
        HostingRemoteResultClass::Unavailable => 5,
    }
}

fn result_from_code(code: u8) -> Option<HostingRemoteResultClass> {
    match code {
        1 => Some(HostingRemoteResultClass::Success),
        2 => Some(HostingRemoteResultClass::Rejected),
        3 => Some(HostingRemoteResultClass::Conflict),
        4 => Some(HostingRemoteResultClass::Unknown),
        5 => Some(HostingRemoteResultClass::Unavailable),
        _ => None,
    }
}

fn push_frame(body: Vec<u8>) -> Result<Vec<u8>, HostingWireError> {
    if body.len() > MAX_HOSTING_WIRE_FRAME {
        return Err(HostingWireError::FrameTooLarge { length: body.len() });
    }
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn push_u8(body: &mut Vec<u8>, field: u8, value: u8) {
    body.extend_from_slice(&[field, WT_U8, value]);
}

fn push_u16(body: &mut Vec<u8>, field: u8, value: u16) {
    body.extend_from_slice(&[field, WT_U16]);
    body.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(body: &mut Vec<u8>, field: u8, value: u64) {
    body.extend_from_slice(&[field, WT_U64]);
    body.extend_from_slice(&value.to_be_bytes());
}

fn push_bool(body: &mut Vec<u8>, field: u8, value: bool) {
    body.extend_from_slice(&[field, WT_BOOL, u8::from(value)]);
}

fn push_bytes16(body: &mut Vec<u8>, field: u8, value: &[u8; 16]) {
    body.extend_from_slice(&[field, WT_BYTES16]);
    body.extend_from_slice(value);
}

fn push_bytes32(body: &mut Vec<u8>, field: u8, value: &[u8; 32]) {
    body.extend_from_slice(&[field, WT_BYTES32]);
    body.extend_from_slice(value);
}

fn push_subject(body: &mut Vec<u8>, field: u8, subject: &Subject) {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(&subject.domain_id);
    bytes[16..].copy_from_slice(&subject.peer_id);
    push_bytes32(body, field, &bytes);
}

fn push_string(body: &mut Vec<u8>, field: u8, value: &str) -> Result<(), HostingWireError> {
    if value.len() > MAX_HOSTING_WIRE_STRING_LEN || value.len() > u16::MAX as usize {
        return Err(HostingWireError::FieldTooLarge { field });
    }
    body.extend_from_slice(&[field, WT_STRING]);
    body.extend_from_slice(&(value.len() as u16).to_be_bytes());
    body.extend_from_slice(value.as_bytes());
    Ok(())
}

fn push_payload(body: &mut Vec<u8>, field: u8, value: &str) -> Result<(), HostingWireError> {
    if value.len() > MAX_HOSTING_WIRE_PAYLOAD_LEN || value.len() > u16::MAX as usize {
        return Err(HostingWireError::FieldTooLarge { field });
    }
    body.extend_from_slice(&[field, WT_PAYLOAD]);
    body.extend_from_slice(&(value.len() as u16).to_be_bytes());
    body.extend_from_slice(value.as_bytes());
    Ok(())
}

fn check_version(version: u16) -> Result<(), HostingWireError> {
    if version != HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION {
        return Err(HostingWireError::UnsupportedVersion(version));
    }
    Ok(())
}

pub fn encode_hosting_remote_request(
    request: &HostingRemoteRequest,
) -> Result<Vec<u8>, HostingWireError> {
    check_version(request.protocol_version)?;
    let mut body = Vec::new();
    push_u16(&mut body, 1, request.protocol_version);
    push_u8(&mut body, 2, channel_code(request.channel));
    push_bytes16(&mut body, 3, &request.request_id);
    push_string(&mut body, 4, &request.operation_id)?;
    push_bytes32(&mut body, 5, &request.request_digest);
    push_bytes16(&mut body, 6, &request.tenant_id);
    if let Some(subject) = &request.service_subject {
        push_subject(&mut body, 7, subject);
    }
    push_u64(&mut body, 8, request.instance_generation);
    push_subject(&mut body, 9, &request.caller_subject);
    push_bytes32(&mut body, 10, &request.caller_endpoint_id);
    if let Some(group_id) = &request.caller_group_id {
        push_bytes16(&mut body, 11, group_id);
    }
    if let Some(epoch) = request.caller_group_epoch {
        push_u64(&mut body, 12, epoch);
    }
    push_u8(&mut body, 13, action_code(request.action));
    if let Some(object_id) = &request.target_object_id {
        push_bytes16(&mut body, 14, object_id);
    }
    if let Some(assignment_id) = &request.target_assignment_id {
        push_bytes16(&mut body, 15, assignment_id);
    }
    if let Some(lease_id) = &request.target_lease_id {
        push_bytes16(&mut body, 16, lease_id);
    }
    if let Some(contribution_id) = &request.target_contribution_id {
        push_bytes16(&mut body, 17, contribution_id);
    }
    if let Some(revision) = request.expected_revision {
        push_u64(&mut body, 18, revision);
    }
    if let Some(generation) = request.writer_generation {
        push_u64(&mut body, 19, generation);
    }
    push_u64(&mut body, 20, request.deadline_ms);
    push_u64(&mut body, 21, request.expires_at_ms);
    push_bytes16(&mut body, 22, &request.replay_nonce);
    if let Some(isolated) = request.old_writer_isolated {
        push_bool(&mut body, 23, isolated);
    }
    if let Some(consent) = request.device_owner_consent {
        push_bool(&mut body, 24, consent);
    }
    if let Some(byte_count) = request.byte_count {
        push_u64(&mut body, 25, byte_count);
    }
    if let Some(max_bandwidth_bps) = request.max_bandwidth_bps {
        push_u64(&mut body, 26, max_bandwidth_bps);
    }
    push_frame(body)
}

pub fn encode_hosting_remote_response(
    response: &HostingRemoteResponse,
) -> Result<Vec<u8>, HostingWireError> {
    check_version(response.protocol_version)?;
    let mut body = Vec::new();
    push_u16(&mut body, 1, response.protocol_version);
    push_bytes16(&mut body, 2, &response.request_id);
    push_string(&mut body, 3, &response.operation_id)?;
    push_u8(&mut body, 4, result_code(response.result));
    push_string(&mut body, 5, &response.result_code)?;
    if let Some(revision) = response.revision {
        push_u64(&mut body, 6, revision);
    }
    if let Some(state) = &response.state {
        push_string(&mut body, 7, state)?;
    }
    push_bool(&mut body, 8, response.authoritative_query_required);
    if let Some(payload) = &response.public_payload {
        push_payload(&mut body, 9, payload)?;
    }
    push_frame(body)
}

struct FieldReader<'a> {
    kind: WireKind,
    body: &'a [u8],
    pos: usize,
    last_field: u8,
}

impl<'a> FieldReader<'a> {
    fn new(kind: WireKind, body: &'a [u8]) -> Self {
        Self {
            kind,
            body,
            pos: 0,
            last_field: 0,
        }
    }

    fn next(&mut self) -> Result<Option<(u8, Vec<u8>)>, HostingWireError> {
        if self.pos == self.body.len() {
            return Ok(None);
        }
        if self.body.len() - self.pos < 2 {
            return Err(HostingWireError::Truncated {
                needed: 4 + self.pos + 2,
                available: 4 + self.body.len(),
            });
        }
        let field = self.body[self.pos];
        let wire_type = self.body[self.pos + 1];
        self.pos += 2;
        if field == 0 || field > self.kind.max_field() {
            return Err(HostingWireError::UnknownField(field));
        }
        if field <= self.last_field {
            return Err(HostingWireError::OutOfOrderField(field));
        }
        let expected = self
            .kind
            .expected_type(field)
            .ok_or(HostingWireError::UnknownField(field))?;
        if wire_type != expected {
            return Err(HostingWireError::WrongWireType {
                field,
                expected,
                actual: wire_type,
            });
        }
        self.last_field = field;
        let value = match expected {
            WT_U8 | WT_BOOL => {
                let Some(value) = self.body.get(self.pos).copied() else {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 1,
                        available: 4 + self.body.len(),
                    });
                };
                self.pos += 1;
                if expected == WT_BOOL && value > 1 {
                    return Err(HostingWireError::InvalidFieldValue { field });
                }
                vec![value]
            }
            WT_U16 => {
                if self.body.len() - self.pos < 2 {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 2,
                        available: 4 + self.body.len(),
                    });
                }
                let value = self.body[self.pos..self.pos + 2].to_vec();
                self.pos += 2;
                value
            }
            WT_U64 => {
                if self.body.len() - self.pos < 8 {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 8,
                        available: 4 + self.body.len(),
                    });
                }
                let value = self.body[self.pos..self.pos + 8].to_vec();
                self.pos += 8;
                value
            }
            WT_BYTES16 => {
                if self.body.len() - self.pos < 16 {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 16,
                        available: 4 + self.body.len(),
                    });
                }
                let value = self.body[self.pos..self.pos + 16].to_vec();
                self.pos += 16;
                value
            }
            WT_BYTES32 => {
                if self.body.len() - self.pos < 32 {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 32,
                        available: 4 + self.body.len(),
                    });
                }
                let value = self.body[self.pos..self.pos + 32].to_vec();
                self.pos += 32;
                value
            }
            WT_STRING | WT_PAYLOAD => {
                if self.body.len() - self.pos < 2 {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + 2,
                        available: 4 + self.body.len(),
                    });
                }
                let length =
                    u16::from_be_bytes(self.body[self.pos..self.pos + 2].try_into().unwrap())
                        as usize;
                self.pos += 2;
                let max_len = if expected == WT_PAYLOAD {
                    MAX_HOSTING_WIRE_PAYLOAD_LEN
                } else {
                    MAX_HOSTING_WIRE_STRING_LEN
                };
                if length > max_len {
                    return Err(HostingWireError::FieldTooLarge { field });
                }
                if self.body.len() - self.pos < length {
                    return Err(HostingWireError::Truncated {
                        needed: 4 + self.pos + length,
                        available: 4 + self.body.len(),
                    });
                }
                let raw = self.body[self.pos..self.pos + length].to_vec();
                self.pos += length;
                raw
            }
            _ => return Err(HostingWireError::UnknownField(field)),
        };
        Ok(Some((field, value)))
    }
}

fn decode_frame(kind: WireKind, bytes: &[u8]) -> Result<&[u8], HostingWireError> {
    if bytes.len() < 4 {
        return Err(HostingWireError::MissingLengthPrefix);
    }
    let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    if length == 0 {
        return Err(HostingWireError::ZeroLength);
    }
    if length > MAX_HOSTING_WIRE_FRAME {
        return Err(HostingWireError::FrameTooLarge { length });
    }
    let needed = 4 + length;
    if bytes.len() < needed {
        return Err(HostingWireError::Truncated {
            needed,
            available: bytes.len(),
        });
    }
    if bytes.len() > needed {
        return Err(HostingWireError::TrailingBytes(bytes.len() - needed));
    }
    let _ = kind;
    Ok(&bytes[4..needed])
}

fn u16_value(field: u8, bytes: &[u8]) -> u16 {
    let _ = field;
    u16::from_be_bytes(bytes.try_into().unwrap())
}

fn u64_value(bytes: &[u8]) -> u64 {
    u64::from_be_bytes(bytes.try_into().unwrap())
}

fn array16(field: u8, bytes: &[u8]) -> Result<[u8; 16], HostingWireError> {
    bytes
        .try_into()
        .map_err(|_| HostingWireError::InvalidFieldValue { field })
}

fn array32(field: u8, bytes: &[u8]) -> Result<[u8; 32], HostingWireError> {
    bytes
        .try_into()
        .map_err(|_| HostingWireError::InvalidFieldValue { field })
}

fn subject_from_bytes(field: u8, bytes: &[u8]) -> Result<Subject, HostingWireError> {
    let raw = array32(field, bytes)?;
    let mut domain = [0u8; 16];
    let mut peer = [0u8; 16];
    domain.copy_from_slice(&raw[..16]);
    peer.copy_from_slice(&raw[16..]);
    Ok(Subject::new(domain, peer))
}

fn string_value(field: u8, bytes: Vec<u8>) -> Result<String, HostingWireError> {
    String::from_utf8(bytes).map_err(|_| HostingWireError::InvalidUtf8 { field })
}

fn bool_value(field: u8, bytes: &[u8]) -> Result<bool, HostingWireError> {
    match bytes.first() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(HostingWireError::InvalidFieldValue { field }),
    }
}

pub fn decode_hosting_remote_request(
    bytes: &[u8],
) -> Result<HostingRemoteRequest, HostingWireError> {
    let body = decode_frame(WireKind::Request, bytes)?;
    let mut reader = FieldReader::new(WireKind::Request, body);
    let mut protocol_version = None;
    let mut channel = None;
    let mut request_id = None;
    let mut operation_id = None;
    let mut request_digest = None;
    let mut tenant_id = None;
    let mut service_subject = None;
    let mut instance_generation = None;
    let mut caller_subject = None;
    let mut caller_endpoint_id = None;
    let mut caller_group_id = None;
    let mut caller_group_epoch = None;
    let mut action = None;
    let mut target_object_id = None;
    let mut target_assignment_id = None;
    let mut target_lease_id = None;
    let mut target_contribution_id = None;
    let mut expected_revision = None;
    let mut writer_generation = None;
    let mut deadline_ms = None;
    let mut expires_at_ms = None;
    let mut replay_nonce = None;
    let mut old_writer_isolated = None;
    let mut device_owner_consent = None;
    let mut byte_count = None;
    let mut max_bandwidth_bps = None;

    while let Some((field, value)) = reader.next()? {
        match field {
            1 => {
                let version = u16_value(1, &value);
                check_version(version)?;
                protocol_version = Some(version);
            }
            2 => {
                channel = Some(
                    channel_from_code(value[0])
                        .ok_or(HostingWireError::InvalidFieldValue { field: 2 })?,
                );
            }
            3 => request_id = Some(array16(3, &value)?),
            4 => operation_id = Some(string_value(4, value)?),
            5 => request_digest = Some(array32(5, &value)?),
            6 => tenant_id = Some(array16(6, &value)?),
            7 => service_subject = Some(subject_from_bytes(7, &value)?),
            8 => instance_generation = Some(u64_value(&value)),
            9 => caller_subject = Some(subject_from_bytes(9, &value)?),
            10 => caller_endpoint_id = Some(array32(10, &value)?),
            11 => caller_group_id = Some(array16(11, &value)?),
            12 => caller_group_epoch = Some(u64_value(&value)),
            13 => {
                action = Some(
                    action_from_code(value[0])
                        .ok_or(HostingWireError::InvalidFieldValue { field: 13 })?,
                );
            }
            14 => target_object_id = Some(array16(14, &value)?),
            15 => target_assignment_id = Some(array16(15, &value)?),
            16 => target_lease_id = Some(array16(16, &value)?),
            17 => target_contribution_id = Some(array16(17, &value)?),
            18 => expected_revision = Some(u64_value(&value)),
            19 => writer_generation = Some(u64_value(&value)),
            20 => deadline_ms = Some(u64_value(&value)),
            21 => expires_at_ms = Some(u64_value(&value)),
            22 => replay_nonce = Some(array16(22, &value)?),
            23 => old_writer_isolated = Some(bool_value(23, &value)?),
            24 => device_owner_consent = Some(bool_value(24, &value)?),
            25 => byte_count = Some(u64_value(&value)),
            26 => max_bandwidth_bps = Some(u64_value(&value)),
            _ => return Err(HostingWireError::UnknownField(field)),
        }
    }

    Ok(HostingRemoteRequest {
        protocol_version: protocol_version.ok_or(HostingWireError::MissingField(1))?,
        channel: channel.ok_or(HostingWireError::MissingField(2))?,
        request_id: request_id.ok_or(HostingWireError::MissingField(3))?,
        operation_id: operation_id.ok_or(HostingWireError::MissingField(4))?,
        request_digest: request_digest.ok_or(HostingWireError::MissingField(5))?,
        tenant_id: tenant_id.ok_or(HostingWireError::MissingField(6))?,
        service_subject,
        instance_generation: instance_generation.ok_or(HostingWireError::MissingField(8))?,
        caller_subject: caller_subject.ok_or(HostingWireError::MissingField(9))?,
        caller_endpoint_id: caller_endpoint_id.ok_or(HostingWireError::MissingField(10))?,
        caller_group_id,
        caller_group_epoch,
        action: action.ok_or(HostingWireError::MissingField(13))?,
        target_object_id,
        target_assignment_id,
        target_lease_id,
        target_contribution_id,
        expected_revision,
        writer_generation,
        deadline_ms: deadline_ms.ok_or(HostingWireError::MissingField(20))?,
        expires_at_ms: expires_at_ms.ok_or(HostingWireError::MissingField(21))?,
        replay_nonce: replay_nonce.ok_or(HostingWireError::MissingField(22))?,
        old_writer_isolated,
        device_owner_consent,
        byte_count,
        max_bandwidth_bps,
    })
}

pub fn decode_hosting_remote_response(
    bytes: &[u8],
) -> Result<HostingRemoteResponse, HostingWireError> {
    let body = decode_frame(WireKind::Response, bytes)?;
    let mut reader = FieldReader::new(WireKind::Response, body);
    let mut protocol_version = None;
    let mut request_id = None;
    let mut operation_id = None;
    let mut result = None;
    let mut result_code = None;
    let mut revision = None;
    let mut state = None;
    let mut authoritative_query_required = None;
    let mut public_payload = None;

    while let Some((field, value)) = reader.next()? {
        match field {
            1 => {
                let version = u16_value(1, &value);
                check_version(version)?;
                protocol_version = Some(version);
            }
            2 => request_id = Some(array16(2, &value)?),
            3 => operation_id = Some(string_value(3, value)?),
            4 => {
                result = Some(
                    result_from_code(value[0])
                        .ok_or(HostingWireError::InvalidFieldValue { field: 4 })?,
                );
            }
            5 => result_code = Some(string_value(5, value)?),
            6 => revision = Some(u64_value(&value)),
            7 => state = Some(string_value(7, value)?),
            8 => authoritative_query_required = Some(bool_value(8, &value)?),
            9 => public_payload = Some(string_value(9, value)?),
            _ => return Err(HostingWireError::UnknownField(field)),
        }
    }

    Ok(HostingRemoteResponse {
        protocol_version: protocol_version.ok_or(HostingWireError::MissingField(1))?,
        request_id: request_id.ok_or(HostingWireError::MissingField(2))?,
        operation_id: operation_id.ok_or(HostingWireError::MissingField(3))?,
        result: result.ok_or(HostingWireError::MissingField(4))?,
        result_code: result_code.ok_or(HostingWireError::MissingField(5))?,
        revision,
        state,
        authoritative_query_required: authoritative_query_required
            .ok_or(HostingWireError::MissingField(8))?,
        public_payload,
    })
}

pub const MAX_HOSTING_CONTENT_CHUNK_BYTES: usize = 65_536;
pub const MAX_HOSTING_CONTENT_FRAME: usize = MAX_HOSTING_CONTENT_CHUNK_BYTES + 1 + 16 + 8 + 4 + 32;
const CONTENT_KIND_CHUNK: u8 = 1;
const CONTENT_KIND_END: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingContentChunk {
    pub object_id: [u8; 16],
    pub offset: u64,
    pub digest: [u8; 32],
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingContentEnd {
    pub object_id: [u8; 16],
    pub final_digest: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingContentFrame {
    Chunk(HostingContentChunk),
    End(HostingContentEnd),
}

fn decode_content_frame_bytes(bytes: &[u8]) -> Result<(u8, &[u8]), HostingWireError> {
    if bytes.len() < 4 {
        return Err(HostingWireError::MissingLengthPrefix);
    }
    let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    if length == 0 {
        return Err(HostingWireError::ZeroLength);
    }
    if length > MAX_HOSTING_CONTENT_FRAME {
        return Err(HostingWireError::FrameTooLarge { length });
    }
    let needed = 4 + length;
    if bytes.len() < needed {
        return Err(HostingWireError::Truncated {
            needed,
            available: bytes.len(),
        });
    }
    if bytes.len() > needed {
        return Err(HostingWireError::TrailingBytes(bytes.len() - needed));
    }
    let body = &bytes[4..needed];
    if body.is_empty() {
        return Err(HostingWireError::ZeroLength);
    }
    Ok((body[0], &body[1..]))
}

fn finish_content_frame(body: Vec<u8>) -> Result<Vec<u8>, HostingWireError> {
    if body.len() > MAX_HOSTING_CONTENT_FRAME {
        return Err(HostingWireError::FrameTooLarge { length: body.len() });
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

pub fn encode_hosting_content_chunk(
    chunk: &HostingContentChunk,
) -> Result<Vec<u8>, HostingWireError> {
    if chunk.data.is_empty() || chunk.data.len() > MAX_HOSTING_CONTENT_CHUNK_BYTES {
        return Err(HostingWireError::InvalidFieldValue { field: 1 });
    }
    let mut body = Vec::with_capacity(1 + 16 + 8 + 4 + 32 + chunk.data.len());
    body.push(CONTENT_KIND_CHUNK);
    body.extend_from_slice(&chunk.object_id);
    body.extend_from_slice(&chunk.offset.to_be_bytes());
    body.extend_from_slice(&(chunk.data.len() as u32).to_be_bytes());
    body.extend_from_slice(&chunk.digest);
    body.extend_from_slice(&chunk.data);
    finish_content_frame(body)
}

pub fn encode_hosting_content_end(end: &HostingContentEnd) -> Result<Vec<u8>, HostingWireError> {
    let mut body = Vec::with_capacity(1 + 16 + 32);
    body.push(CONTENT_KIND_END);
    body.extend_from_slice(&end.object_id);
    body.extend_from_slice(&end.final_digest);
    finish_content_frame(body)
}

pub fn decode_hosting_content_frame(bytes: &[u8]) -> Result<HostingContentFrame, HostingWireError> {
    let (kind, body) = decode_content_frame_bytes(bytes)?;
    match kind {
        CONTENT_KIND_CHUNK => {
            const HEADER: usize = 16 + 8 + 4 + 32;
            if body.len() < HEADER {
                return Err(HostingWireError::Truncated {
                    needed: 4 + 1 + HEADER,
                    available: 4 + 1 + body.len(),
                });
            }
            let object_id: [u8; 16] = body[..16]
                .try_into()
                .map_err(|_| HostingWireError::InvalidFieldValue { field: 1 })?;
            let offset = u64::from_be_bytes(
                body[16..24]
                    .try_into()
                    .map_err(|_| HostingWireError::InvalidFieldValue { field: 1 })?,
            );
            let data_len = u32::from_be_bytes(
                body[24..28]
                    .try_into()
                    .map_err(|_| HostingWireError::InvalidFieldValue { field: 1 })?,
            ) as usize;
            if data_len == 0
                || data_len > MAX_HOSTING_CONTENT_CHUNK_BYTES
                || body.len() != HEADER + data_len
            {
                return Err(HostingWireError::InvalidFieldValue { field: 1 });
            }
            let digest: [u8; 32] = body[28..60]
                .try_into()
                .map_err(|_| HostingWireError::InvalidFieldValue { field: 1 })?;
            let data = body[60..].to_vec();
            Ok(HostingContentFrame::Chunk(HostingContentChunk {
                object_id,
                offset,
                digest,
                data,
            }))
        }
        CONTENT_KIND_END => {
            if body.len() != 48 {
                return Err(HostingWireError::InvalidFieldValue { field: 2 });
            }
            let object_id: [u8; 16] = body[..16]
                .try_into()
                .map_err(|_| HostingWireError::InvalidFieldValue { field: 2 })?;
            let final_digest: [u8; 32] = body[16..48]
                .try_into()
                .map_err(|_| HostingWireError::InvalidFieldValue { field: 2 })?;
            Ok(HostingContentFrame::End(HostingContentEnd {
                object_id,
                final_digest,
            }))
        }
        _ => Err(HostingWireError::InvalidFieldValue { field: 0 }),
    }
}
