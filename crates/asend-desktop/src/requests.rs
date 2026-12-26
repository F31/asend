use std::collections::HashMap;
use std::net::SocketAddr;

use serde::de::{self, DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};

use crate::prelude::*;
use crate::*;

pub(crate) type ApiFailure = (u16, &'static str, String);

pub(crate) fn parse_request<T: DeserializeOwned>(
    body: &str,
    code: &'static str,
) -> Result<T, ApiFailure> {
    serde_json::from_str(body).map_err(|error| {
        let message = match error.classify() {
            serde_json::error::Category::Data => "body fields invalid",
            _ => "body must be JSON",
        };
        (400, code, message.to_string())
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyBody {}

pub(crate) fn parse_empty_object(body: &str, code: &'static str) -> Result<(), ApiFailure> {
    parse_request::<EmptyBody>(body, code).map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hex16(pub(crate) [u8; 16]);

impl Hex16 {
    pub(crate) fn bytes(self) -> [u8; 16] {
        self.0
    }

    pub(crate) fn is_zero(self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }

    pub(crate) fn string(self) -> String {
        hex(&self.0)
    }
}

impl<'de> Deserialize<'de> for Hex16 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        let bytes = decode_hex_exact(&text, 16)
            .ok_or_else(|| de::Error::custom("invalid hex"))?
            .try_into()
            .map_err(|_| de::Error::custom("invalid hex"))?;
        Ok(Self(bytes))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hex32(pub(crate) [u8; 32]);

impl Hex32 {
    pub(crate) fn bytes(self) -> [u8; 32] {
        self.0
    }
}

impl<'de> Deserialize<'de> for Hex32 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        let bytes = decode_hex_exact(&text, 32)
            .ok_or_else(|| de::Error::custom("invalid hex"))?
            .try_into()
            .map_err(|_| de::Error::custom("invalid hex"))?;
        Ok(Self(bytes))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JsonAddr(pub(crate) SocketAddr);

impl<'de> Deserialize<'de> for JsonAddr {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        text.parse::<SocketAddr>()
            .map(Self)
            .map_err(|_| de::Error::custom("invalid address"))
    }
}

pub(crate) struct NullableString(pub(crate) Option<String>);

impl<'de> Deserialize<'de> for NullableString {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<String>::deserialize(deserializer).map(Self)
    }
}

pub(crate) struct NullableU64(pub(crate) Option<u64>);

impl<'de> Deserialize<'de> for NullableU64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<u64>::deserialize(deserializer).map(Self)
    }
}

impl Hex32 {
    pub(crate) fn is_zero(self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }
}

pub(crate) struct NullableHex16(pub(crate) Option<Hex16>);

impl<'de> Deserialize<'de> for NullableHex16 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<Hex16>::deserialize(deserializer).map(Self)
    }
}

fn require_operation_id(value: &str, code: &'static str) -> Result<String, ApiFailure> {
    if valid_operation_id(value) {
        Ok(value.to_string())
    } else {
        Err((400, code, "invalid operation_id".to_string()))
    }
}

fn require_text(text: &str, code: &'static str) -> Result<String, ApiFailure> {
    if text.trim().is_empty() || text.len() > 4096 {
        Err((400, code, "text must be 1..=4096 bytes".to_string()))
    } else {
        Ok(text.to_string())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairingStartBody {
    mode: String,
    domain: Hex16,
    peer: Hex16,
    #[serde(default)]
    listen: Option<JsonAddr>,
    #[serde(default)]
    addr: Option<JsonAddr>,
}

pub(crate) type PairingStart = (
    String,
    Option<SocketAddr>,
    Option<SocketAddr>,
    [u8; 16],
    [u8; 16],
);

pub(crate) fn parse_pairing_start(body: &str) -> Result<PairingStart, ApiFailure> {
    let request = parse_request::<PairingStartBody>(body, "INVALID_PAIRING")?;
    if request.domain.is_zero() || request.peer.is_zero() {
        return Err((400, "INVALID_PAIRING", "invalid domain/peer".to_string()));
    }
    let listen = request.listen.map(|addr| addr.0);
    let addr = request.addr.map(|addr| addr.0);
    match request.mode.as_str() {
        "listen" if listen.is_some() && addr.is_none() => Ok((
            "listen".to_string(),
            listen,
            None,
            request.domain.bytes(),
            request.peer.bytes(),
        )),
        "connect" if addr.is_some() && listen.is_none() => Ok((
            "connect".to_string(),
            None,
            addr,
            request.domain.bytes(),
            request.peer.bytes(),
        )),
        _ => Err((
            400,
            "INVALID_PAIRING",
            "listen mode needs listen; connect mode needs addr".to_string(),
        )),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairingConfirmBody {
    remote_code: String,
}

pub(crate) fn parse_pairing_confirm_body(body: &str) -> Result<String, ApiFailure> {
    let request = parse_request::<PairingConfirmBody>(body, "INVALID_PAIRING")?;
    if request.remote_code.is_empty() || request.remote_code.len() > 200 {
        return Err((400, "INVALID_PAIRING", "remote_code invalid".to_string()));
    }
    Ok(request.remote_code)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfilePairBody {
    code: String,
}

pub(crate) fn parse_connect_preview_body(body: &str) -> Result<String, ApiFailure> {
    parse_request::<ProfilePairBody>(body, "INVALID_PAIR_CODE").map(|request| request.code)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InviteBody {
    domain: Hex16,
    peer: Hex16,
}

pub(crate) fn parse_connect_invite_body(body: &str) -> Result<([u8; 16], [u8; 16]), ApiFailure> {
    let request = parse_request::<InviteBody>(body, "INVALID_PAIRING_INVITE")?;
    if request.domain.is_zero() || request.peer.is_zero() {
        return Err((
            400,
            "INVALID_PAIRING_INVITE",
            "domain/peer must be non-zero".to_string(),
        ));
    }
    Ok((request.domain.bytes(), request.peer.bytes()))
}

pub(crate) struct RuntimeStartRequest {
    pub(crate) listen: SocketAddr,
    pub(crate) data_listen: Option<SocketAddr>,
    pub(crate) discover_listen: Option<SocketAddr>,
    pub(crate) domain: [u8; 16],
    pub(crate) peer: [u8; 16],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeStartBody {
    listen: JsonAddr,
    #[serde(default)]
    data_listen: Option<JsonAddr>,
    #[serde(default)]
    discover_listen: Option<JsonAddr>,
    domain: Hex16,
    peer: Hex16,
}

pub(crate) fn parse_runtime_start(body: &str) -> Result<RuntimeStartRequest, ApiFailure> {
    let request = parse_request::<RuntimeStartBody>(body, "INVALID_RUNTIME")?;
    if request.domain.is_zero() || request.peer.is_zero() {
        return Err((
            400,
            "INVALID_RUNTIME",
            "domain/peer must be non-zero".to_string(),
        ));
    }
    Ok(RuntimeStartRequest {
        listen: request.listen.0,
        data_listen: request.data_listen.map(|addr| addr.0),
        discover_listen: request.discover_listen.map(|addr| addr.0),
        domain: request.domain.bytes(),
        peer: request.peer.bytes(),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeTrustBody {
    domain: Hex16,
    peer: Hex16,
    endpoint: Hex32,
}

pub(crate) type RuntimeTrust = ([u8; 16], [u8; 16], [u8; 32]);

pub(crate) fn parse_runtime_trust(body: &str) -> Result<RuntimeTrust, ApiFailure> {
    let request = parse_request::<RuntimeTrustBody>(body, "INVALID_RUNTIME")?;
    Ok((
        request.domain.bytes(),
        request.peer.bytes(),
        request.endpoint.bytes(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeRevokeBody {
    endpoint: Hex32,
}

pub(crate) fn parse_runtime_revoke_body(body: &str) -> Result<[u8; 32], ApiFailure> {
    parse_request::<RuntimeRevokeBody>(body, "INVALID_RUNTIME")
        .map(|request| request.endpoint.bytes())
}

pub(crate) type SendRequest = (
    String,
    [u8; 16],
    [u8; 16],
    [u8; 16],
    SocketAddr,
    [u8; 16],
    [u8; 16],
    [u8; 32],
    u32,
    String,
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    conversation_id: Hex16,
    addr: JsonAddr,
    target_domain: Hex16,
    target_peer: Hex16,
    target_endpoint: Hex32,
    delivery: u64,
    text: String,
}

pub(crate) fn parse_send_body(body: &str) -> Result<SendRequest, ApiFailure> {
    let request = parse_request::<SendBody>(body, "INVALID_SEND")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_SEND")?;
    if request.conversation_id.is_zero() {
        return Err((400, "INVALID_SEND", "zero conversation_id".to_string()));
    }
    if [
        request.local_domain,
        request.local_peer,
        request.target_domain,
        request.target_peer,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((400, "INVALID_SEND", "zero subject id".to_string()));
    }
    if !(1..=3).contains(&request.delivery) {
        return Err((400, "INVALID_SEND", "delivery must be 1..=3".to_string()));
    }
    let text = require_text(&request.text, "INVALID_SEND")?;
    Ok((
        operation_id,
        request.local_domain.bytes(),
        request.local_peer.bytes(),
        request.conversation_id.bytes(),
        request.addr.0,
        request.target_domain.bytes(),
        request.target_peer.bytes(),
        request.target_endpoint.bytes(),
        request.delivery as u32,
        text,
    ))
}

#[derive(Clone)]
pub(crate) struct GroupMemberInput {
    pub(crate) domain: [u8; 16],
    pub(crate) peer: [u8; 16],
    pub(crate) endpoint: [u8; 32],
    pub(crate) addr: SocketAddr,
    pub(crate) key: [u8; 16],
}

pub(crate) type ParsedGroupSendRequest = (
    String,
    [u8; 16],
    [u8; 16],
    [u8; 16],
    Vec<GroupMemberInput>,
    String,
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupMemberWire {
    domain: Hex16,
    peer: Hex16,
    endpoint: Hex32,
    addr: JsonAddr,
    key: Hex16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupSendBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    conversation_id: Hex16,
    members: Vec<GroupMemberWire>,
    text: String,
}

pub(crate) fn parse_group_send_body(body: &str) -> Result<ParsedGroupSendRequest, ApiFailure> {
    let request = parse_request::<GroupSendBody>(body, "INVALID_GROUP")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_GROUP")?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.conversation_id.is_zero()
    {
        return Err((
            400,
            "INVALID_GROUP",
            "zero local subject or conversation".to_string(),
        ));
    }
    let text = require_text(&request.text, "INVALID_GROUP")?;
    if !(1..=32).contains(&request.members.len()) {
        return Err((
            400,
            "INVALID_GROUP",
            "members must contain 1..=32 entries".to_string(),
        ));
    }
    let mut members = Vec::with_capacity(request.members.len());
    for member in request.members {
        if member.domain.is_zero() || member.peer.is_zero() || member.key.is_zero() {
            return Err((
                400,
                "INVALID_GROUP",
                "zero member subject or key".to_string(),
            ));
        }
        members.push(GroupMemberInput {
            domain: member.domain.bytes(),
            peer: member.peer.bytes(),
            endpoint: member.endpoint.bytes(),
            addr: member.addr.0,
            key: member.key.bytes(),
        });
    }
    Ok((
        operation_id,
        request.local_domain.bytes(),
        request.local_peer.bytes(),
        request.conversation_id.bytes(),
        members,
        text,
    ))
}

pub(crate) type CreateConversationRequest =
    (String, [u8; 16], [u8; 16], [u8; 16], [u8; 16], [u8; 32]);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateConversationBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    target_domain: Hex16,
    target_peer: Hex16,
    target_endpoint: Hex32,
}

pub(crate) fn parse_create_conversation_body(
    body: &str,
) -> Result<CreateConversationRequest, ApiFailure> {
    let request = parse_request::<CreateConversationBody>(body, "INVALID_CONVERSATION")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_CONVERSATION")?;
    if [
        request.local_domain,
        request.local_peer,
        request.target_domain,
        request.target_peer,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((
            400,
            "INVALID_CONVERSATION",
            "zero subject or endpoint id".to_string(),
        ));
    }
    if request.local_domain == request.target_domain && request.local_peer == request.target_peer {
        return Err((
            400,
            "INVALID_CONVERSATION",
            "local and target subject must differ".to_string(),
        ));
    }
    Ok((
        operation_id,
        request.local_domain.bytes(),
        request.local_peer.bytes(),
        request.target_domain.bytes(),
        request.target_peer.bytes(),
        request.target_endpoint.bytes(),
    ))
}

pub(crate) struct RelaySendBody {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) addr: SocketAddr,
    pub(crate) target_domain: [u8; 16],
    pub(crate) target_peer: [u8; 16],
    pub(crate) target_endpoint: [u8; 32],
    pub(crate) delivery: u32,
    pub(crate) relay_kind: String,
    pub(crate) text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RelaySendWire {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    addr: JsonAddr,
    target_domain: Hex16,
    target_peer: Hex16,
    target_endpoint: Hex32,
    delivery: u64,
    relay_kind: String,
    text: String,
}

pub(crate) fn parse_relay_send_body(body: &str) -> Result<RelaySendBody, ApiFailure> {
    let request = parse_request::<RelaySendWire>(body, "INVALID_RELAY")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_RELAY")?;
    if [
        request.local_domain,
        request.local_peer,
        request.target_domain,
        request.target_peer,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((400, "INVALID_RELAY", "zero subject id".to_string()));
    }
    if !(1..=3).contains(&request.delivery) {
        return Err((400, "INVALID_RELAY", "delivery must be 1..=3".to_string()));
    }
    if !matches!(request.relay_kind.as_str(), "text" | "link" | "command") {
        return Err((400, "INVALID_RELAY", "relay_kind invalid".to_string()));
    }
    let text = require_text(&request.text, "INVALID_RELAY")?;
    Ok(RelaySendBody {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        addr: request.addr.0,
        target_domain: request.target_domain.bytes(),
        target_peer: request.target_peer.bytes(),
        target_endpoint: request.target_endpoint.bytes(),
        delivery: request.delivery as u32,
        relay_kind: request.relay_kind,
        text,
    })
}

pub(crate) struct RelaySettingsBody {
    pub(crate) base_revision: u64,
    pub(crate) mode: String,
    pub(crate) authorized_endpoints: Vec<String>,
    pub(crate) expires_at_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RelaySettingsWire {
    base_revision: u64,
    mode: String,
    authorized_endpoints: Vec<String>,
    expires_at_ms: NullableU64,
}

pub(crate) fn parse_relay_settings_body(body: &str) -> Result<RelaySettingsBody, ApiFailure> {
    let request = parse_request::<RelaySettingsWire>(body, "INVALID_RELAY_SETTINGS")?;
    if !matches!(request.mode.as_str(), "manual" | "quick" | "auto") {
        return Err((400, "INVALID_RELAY_SETTINGS", "mode invalid".to_string()));
    }
    if request.authorized_endpoints.len() > 100 {
        return Err((
            400,
            "INVALID_RELAY_SETTINGS",
            "too many endpoints".to_string(),
        ));
    }
    let mut endpoints = Vec::new();
    for endpoint in request.authorized_endpoints {
        if decode_hex_exact(&endpoint, 32).is_none() {
            return Err((
                400,
                "INVALID_RELAY_SETTINGS",
                "endpoint invalid".to_string(),
            ));
        }
        if endpoints.contains(&endpoint) {
            return Err((
                400,
                "INVALID_RELAY_SETTINGS",
                "duplicate endpoint".to_string(),
            ));
        }
        endpoints.push(endpoint);
    }
    endpoints.sort();
    if request.mode == "auto" && endpoints.is_empty() {
        return Err((
            400,
            "INVALID_RELAY_SETTINGS",
            "auto mode requires authorized endpoints".to_string(),
        ));
    }
    if request.expires_at_ms.0 == Some(0) {
        return Err((
            400,
            "INVALID_RELAY_SETTINGS",
            "expires_at_ms invalid".to_string(),
        ));
    }
    Ok(RelaySettingsBody {
        base_revision: request.base_revision,
        mode: request.mode,
        authorized_endpoints: endpoints,
        expires_at_ms: request.expires_at_ms.0,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishBody {
    operation_id: String,
    notice_id: String,
    base_version: u64,
    body: String,
    #[serde(default)]
    conversation_id: Option<Hex16>,
}

pub(crate) type PublishRequest = (String, String, u64, String, Option<[u8; 16]>);

pub(crate) fn parse_publish_body(body: &str) -> Result<PublishRequest, ApiFailure> {
    let request = parse_request::<PublishBody>(body, "INVALID_NOTICE")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_NOTICE")?;
    if !valid_notice_id(&request.notice_id) {
        return Err((400, "INVALID_NOTICE", "invalid notice_id".to_string()));
    }
    validate_notice_body(&request.body).map_err(|error| (400, "INVALID_NOTICE", error))?;
    let conversation_id = match request.conversation_id {
        Some(id) if id.is_zero() => {
            return Err((400, "INVALID_NOTICE", "zero conversation_id".to_string()))
        }
        Some(id) => Some(id.bytes()),
        None => None,
    };
    Ok((
        operation_id,
        request.notice_id,
        request.base_version,
        request.body,
        conversation_id,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AckBody {
    operation_id: String,
    version: u64,
}

pub(crate) fn parse_ack_body(body: &str) -> Result<(String, u64), ApiFailure> {
    let request = parse_request::<AckBody>(body, "INVALID_ACK")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_ACK")?;
    if request.version == 0 {
        return Err((400, "INVALID_ACK", "version must be >= 1".to_string()));
    }
    Ok((operation_id, request.version))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberUpdateBody {
    operation_id: String,
    conversation_id: Hex16,
    member_domain: Hex16,
    member_peer: Hex16,
    base_version: u64,
    permission: String,
    scope: String,
    expires_at_ms: NullableU64,
}

pub(crate) type MemberUpdate = (
    String,
    String,
    String,
    String,
    u64,
    String,
    String,
    Option<u64>,
);

pub(crate) fn parse_member_update_body(body: &str) -> Result<MemberUpdate, ApiFailure> {
    let request = parse_request::<MemberUpdateBody>(body, "INVALID_MEMBER")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_MEMBER")?;
    if !matches!(request.permission.as_str(), "allow" | "deny" | "inherit") {
        return Err((400, "INVALID_MEMBER", "permission invalid".to_string()));
    }
    if !matches!(request.scope.as_str(), "all" | "messages" | "files") {
        return Err((400, "INVALID_MEMBER", "scope invalid".to_string()));
    }
    if request.expires_at_ms.0 == Some(0) {
        return Err((
            400,
            "INVALID_MEMBER",
            "expires_at_ms must be >= 1".to_string(),
        ));
    }
    Ok((
        operation_id,
        request.conversation_id.string(),
        request.member_domain.string(),
        request.member_peer.string(),
        request.base_version,
        request.permission,
        request.scope,
        request.expires_at_ms.0,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileActionBody {
    operation_id: String,
    transfer_id: Hex16,
}

pub(crate) fn parse_file_action_body(body: &str) -> Result<(String, String), ApiFailure> {
    let request = parse_request::<FileActionBody>(body, "INVALID_FILE_ACTION")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_FILE_ACTION")?;
    if request.transfer_id.is_zero() {
        return Err((
            400,
            "INVALID_FILE_ACTION",
            "invalid transfer_id".to_string(),
        ));
    }
    Ok((operation_id, request.transfer_id.string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContactUpdateBody {
    display_name: NullableString,
}

pub(crate) fn parse_contact_update_body(body: &str) -> Result<Option<String>, ApiFailure> {
    parse_request::<ContactUpdateBody>(body, "INVALID_CONTACT")
        .map(|request| request.display_name.0)
}

pub(crate) struct ParsedFileSendRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) conversation_id: [u8; 16],
    pub(crate) addr: SocketAddr,
    pub(crate) data_addr: SocketAddr,
    pub(crate) target_domain: [u8; 16],
    pub(crate) target_peer: [u8; 16],
    pub(crate) target_endpoint: [u8; 32],
    pub(crate) path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSendBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    conversation_id: Hex16,
    addr: JsonAddr,
    data_addr: JsonAddr,
    target_domain: Hex16,
    target_peer: Hex16,
    target_endpoint: Hex32,
    path: String,
}

pub(crate) struct ParsedFileResumeRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) conversation_id: [u8; 16],
    pub(crate) addr: SocketAddr,
    pub(crate) data_addr: SocketAddr,
    pub(crate) target_domain: [u8; 16],
    pub(crate) target_peer: [u8; 16],
    pub(crate) target_endpoint: [u8; 32],
    pub(crate) path: String,
    pub(crate) transfer_id: [u8; 16],
    pub(crate) last_epoch: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileResumeBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    conversation_id: Hex16,
    addr: JsonAddr,
    data_addr: JsonAddr,
    target_domain: Hex16,
    target_peer: Hex16,
    target_endpoint: Hex32,
    path: String,
    transfer_id: Hex16,
    last_epoch: u64,
}

pub(crate) fn parse_file_resume_body(body: &str) -> Result<ParsedFileResumeRequest, ApiFailure> {
    let request = parse_request::<FileResumeBody>(body, "INVALID_FILE_SEND")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_FILE_SEND")?;
    if request.path.is_empty() || request.path.len() > 4096 || request.path.contains('\0') {
        return Err((400, "INVALID_FILE_SEND", "invalid path".to_string()));
    }
    if [
        request.local_domain,
        request.local_peer,
        request.target_domain,
        request.target_peer,
        request.transfer_id,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((
            400,
            "INVALID_FILE_SEND",
            "subject ids and transfer_id must be non-zero".to_string(),
        ));
    }
    if request.last_epoch == 0 {
        return Err((
            400,
            "INVALID_FILE_SEND",
            "last_epoch must be >= 1".to_string(),
        ));
    }
    Ok(ParsedFileResumeRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        conversation_id: request.conversation_id.bytes(),
        addr: request.addr.0,
        data_addr: request.data_addr.0,
        target_domain: request.target_domain.bytes(),
        target_peer: request.target_peer.bytes(),
        target_endpoint: request.target_endpoint.bytes(),
        path: request.path,
        transfer_id: request.transfer_id.bytes(),
        last_epoch: request.last_epoch,
    })
}

pub(crate) fn parse_file_send_body(body: &str) -> Result<ParsedFileSendRequest, ApiFailure> {
    let request = parse_request::<FileSendBody>(body, "INVALID_FILE_SEND")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_FILE_SEND")?;
    if request.path.is_empty() || request.path.len() > 4096 || request.path.contains('\0') {
        return Err((400, "INVALID_FILE_SEND", "invalid path".to_string()));
    }
    if [
        request.local_domain,
        request.local_peer,
        request.target_domain,
        request.target_peer,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((
            400,
            "INVALID_FILE_SEND",
            "subject ids must be non-zero".to_string(),
        ));
    }
    Ok(ParsedFileSendRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        conversation_id: request.conversation_id.bytes(),
        addr: request.addr.0,
        data_addr: request.data_addr.0,
        target_domain: request.target_domain.bytes(),
        target_peer: request.target_peer.bytes(),
        target_endpoint: request.target_endpoint.bytes(),
        path: request.path,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BindFileConversationBody {
    transfer_id: Hex16,
    conversation_id: NullableHex16,
}

pub(crate) fn parse_bind_file_conversation_body(
    body: &str,
) -> Result<([u8; 16], Option<[u8; 16]>), ApiFailure> {
    let request = parse_request::<BindFileConversationBody>(body, "INVALID_FILE_CONVERSATION")?;
    if request.transfer_id.is_zero() {
        return Err((
            400,
            "INVALID_FILE_CONVERSATION",
            "zero transfer_id".to_string(),
        ));
    }
    let conversation_id = match request.conversation_id.0 {
        Some(id) if id.is_zero() => {
            return Err((
                400,
                "INVALID_FILE_CONVERSATION",
                "zero conversation_id".to_string(),
            ))
        }
        Some(id) => Some(id.bytes()),
        None => None,
    };
    Ok((request.transfer_id.bytes(), conversation_id))
}

pub(crate) struct ParsedHostingNodeRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) endpoint_id: [u8; 32],
    pub(crate) service_domain: [u8; 16],
    pub(crate) service_peer: [u8; 16],
    pub(crate) provider_kind: asend_kernel::HostingProviderKind,
    pub(crate) tenant_id: Option<[u8; 16]>,
    pub(crate) instance_generation: u64,
    pub(crate) capabilities: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingNodeBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    endpoint_id: Hex32,
    service_domain: Hex16,
    service_peer: Hex16,
    provider_kind: String,
    tenant_id: NullableHex16,
    instance_generation: u64,
    capabilities: Vec<String>,
}

pub(crate) fn parse_hosting_node_body(body: &str) -> Result<ParsedHostingNodeRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingNodeBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.endpoint_id.is_zero()
        || request.service_domain.is_zero()
        || request.service_peer.is_zero()
    {
        return Err((400, CODE, "zero hosting identity field".to_string()));
    }
    let provider_kind = asend_kernel::HostingProviderKind::parse(&request.provider_kind)
        .ok_or_else(|| (400, CODE, "invalid provider_kind".to_string()))?;
    let tenant_id = match request.tenant_id.0 {
        Some(id) if id.is_zero() => return Err((400, CODE, "zero tenant_id".to_string())),
        Some(id) => Some(id.bytes()),
        None => None,
    };
    if request.capabilities.is_empty() || request.capabilities.len() > 32 {
        return Err((
            400,
            CODE,
            "capabilities must contain 1..=32 items".to_string(),
        ));
    }
    Ok(ParsedHostingNodeRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        endpoint_id: request.endpoint_id.bytes(),
        service_domain: request.service_domain.bytes(),
        service_peer: request.service_peer.bytes(),
        provider_kind,
        tenant_id,
        instance_generation: request.instance_generation,
        capabilities: request.capabilities,
    })
}

pub(crate) struct ParsedHostingGrantRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) group_id: Option<[u8; 16]>,
    pub(crate) node_id: [u8; 16],
    pub(crate) actions: Vec<String>,
    pub(crate) storage_limit_bytes: u64,
    pub(crate) bandwidth_limit_bps: u64,
    pub(crate) retention_ms: u64,
    pub(crate) expires_at_ms: u64,
    pub(crate) device_generation: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingGrantBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    #[serde(default)]
    group_id: Option<Hex16>,
    node_id: Hex16,
    actions: Vec<String>,
    storage_limit_bytes: u64,
    bandwidth_limit_bps: u64,
    retention_ms: u64,
    expires_at_ms: u64,
    device_generation: u64,
}

fn parse_hosting_grant_body(
    body: &str,
    require_group: bool,
) -> Result<ParsedHostingGrantRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingGrantBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero() || request.local_peer.is_zero() || request.node_id.is_zero() {
        return Err((400, CODE, "zero hosting subject or node id".to_string()));
    }
    let group_id = match request.group_id {
        Some(id) if id.is_zero() => return Err((400, CODE, "zero group_id".to_string())),
        Some(id) => Some(id.bytes()),
        None => None,
    };
    if require_group && group_id.is_none() {
        return Err((400, CODE, "group_id is required".to_string()));
    }
    if !require_group && group_id.is_some() {
        return Err((400, CODE, "device grant cannot target a group".to_string()));
    }
    if request.actions.is_empty() || request.actions.len() > 64 {
        return Err((400, CODE, "actions must contain 1..=64 items".to_string()));
    }
    if request.expires_at_ms == 0 || request.device_generation == 0 {
        return Err((
            400,
            CODE,
            "expiry and generation must be non-zero".to_string(),
        ));
    }
    Ok(ParsedHostingGrantRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        group_id,
        node_id: request.node_id.bytes(),
        actions: request.actions,
        storage_limit_bytes: request.storage_limit_bytes,
        bandwidth_limit_bps: request.bandwidth_limit_bps,
        retention_ms: request.retention_ms,
        expires_at_ms: request.expires_at_ms,
        device_generation: request.device_generation,
    })
}

pub(crate) fn parse_hosting_device_grant_body(
    body: &str,
) -> Result<ParsedHostingGrantRequest, ApiFailure> {
    parse_hosting_grant_body(body, false)
}

pub(crate) fn parse_hosting_group_grant_body(
    body: &str,
) -> Result<ParsedHostingGrantRequest, ApiFailure> {
    parse_hosting_grant_body(body, true)
}

pub(crate) struct ParsedHostingPermitRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) node_id: [u8; 16],
    pub(crate) group_id: [u8; 16],
    pub(crate) device_grant_id: [u8; 16],
    pub(crate) group_grant_id: [u8; 16],
    pub(crate) expected_device_revision: u64,
    pub(crate) expected_group_revision: u64,
    pub(crate) expected_device_generation: u64,
    pub(crate) expected_instance_generation: u64,
    pub(crate) expires_at_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingPermitBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    node_id: Hex16,
    group_id: Hex16,
    device_grant_id: Hex16,
    group_grant_id: Hex16,
    expected_device_revision: u64,
    expected_group_revision: u64,
    expected_device_generation: u64,
    expected_instance_generation: u64,
    expires_at_ms: u64,
}

pub(crate) fn parse_hosting_permit_body(
    body: &str,
) -> Result<ParsedHostingPermitRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingPermitBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if [
        request.local_domain,
        request.local_peer,
        request.node_id,
        request.group_id,
        request.device_grant_id,
        request.group_grant_id,
    ]
    .iter()
    .any(|id| id.is_zero())
    {
        return Err((400, CODE, "zero hosting id".to_string()));
    }
    if request.expected_device_revision == 0
        || request.expected_group_revision == 0
        || request.expected_device_generation == 0
        || request.expected_instance_generation == 0
        || request.expires_at_ms == 0
    {
        return Err((400, CODE, "zero revision, generation or expiry".to_string()));
    }
    Ok(ParsedHostingPermitRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        node_id: request.node_id.bytes(),
        group_id: request.group_id.bytes(),
        device_grant_id: request.device_grant_id.bytes(),
        group_grant_id: request.group_grant_id.bytes(),
        expected_device_revision: request.expected_device_revision,
        expected_group_revision: request.expected_group_revision,
        expected_device_generation: request.expected_device_generation,
        expected_instance_generation: request.expected_instance_generation,
        expires_at_ms: request.expires_at_ms,
    })
}

pub(crate) struct ParsedHostingAuthorizeRequest {
    pub(crate) permit_id: [u8; 16],
    pub(crate) action: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingAuthorizeBody {
    permit_id: Hex16,
    action: String,
}

pub(crate) fn parse_hosting_authorize_body(
    body: &str,
) -> Result<ParsedHostingAuthorizeRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingAuthorizeBody>(body, CODE)?;
    if request.permit_id.is_zero() {
        return Err((400, CODE, "zero permit_id".to_string()));
    }
    if request.action.is_empty() || request.action.len() > 64 {
        return Err((400, CODE, "action must be 1..=64 bytes".to_string()));
    }
    Ok(ParsedHostingAuthorizeRequest {
        permit_id: request.permit_id.bytes(),
        action: request.action,
    })
}

pub(crate) struct ParsedHostingAssignmentRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) permit_id: [u8; 16],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingAssignmentBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    permit_id: Hex16,
}

pub(crate) fn parse_hosting_assignment_body(
    body: &str,
) -> Result<ParsedHostingAssignmentRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingAssignmentBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero() || request.local_peer.is_zero() || request.permit_id.is_zero()
    {
        return Err((400, CODE, "zero hosting id".to_string()));
    }
    Ok(ParsedHostingAssignmentRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        permit_id: request.permit_id.bytes(),
    })
}

pub(crate) struct ParsedHostingLeaseRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) assignment_id: [u8; 16],
    pub(crate) lease_until_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingLeaseBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    assignment_id: Hex16,
    lease_until_ms: u64,
}

pub(crate) fn parse_hosting_lease_body(
    body: &str,
) -> Result<ParsedHostingLeaseRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingLeaseBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.assignment_id.is_zero()
        || request.lease_until_ms == 0
    {
        return Err((400, CODE, "invalid hosting lease request".to_string()));
    }
    Ok(ParsedHostingLeaseRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        assignment_id: request.assignment_id.bytes(),
        lease_until_ms: request.lease_until_ms,
    })
}

pub(crate) struct ParsedHostingObjectImportRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) assignment_id: [u8; 16],
    pub(crate) lease_id: [u8; 16],
    pub(crate) writer_generation: u64,
    pub(crate) source_path: String,
    pub(crate) retention_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingObjectImportBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    assignment_id: Hex16,
    lease_id: Hex16,
    writer_generation: u64,
    source_path: String,
    retention_ms: u64,
}

pub(crate) fn parse_hosting_object_import_body(
    body: &str,
) -> Result<ParsedHostingObjectImportRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingObjectImportBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.assignment_id.is_zero()
        || request.lease_id.is_zero()
        || request.writer_generation == 0
        || request.retention_ms == 0
    {
        return Err((400, CODE, "invalid hosting import request".to_string()));
    }
    if request.source_path.trim().is_empty()
        || request.source_path.len() > 4096
        || request.source_path.chars().any(char::is_control)
    {
        return Err((400, CODE, "invalid source_path".to_string()));
    }
    Ok(ParsedHostingObjectImportRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        assignment_id: request.assignment_id.bytes(),
        lease_id: request.lease_id.bytes(),
        writer_generation: request.writer_generation,
        source_path: request.source_path,
        retention_ms: request.retention_ms,
    })
}

pub(crate) struct ParsedHostingObjectSaveRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) object_id: [u8; 16],
    pub(crate) file_name: String,
    pub(crate) conversation_id: Option<[u8; 16]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingObjectSaveBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    object_id: Hex16,
    file_name: String,
    #[serde(default)]
    conversation_id: Option<Hex16>,
}

pub(crate) fn parse_hosting_object_save_body(
    body: &str,
) -> Result<ParsedHostingObjectSaveRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingObjectSaveBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero() || request.local_peer.is_zero() || request.object_id.is_zero()
    {
        return Err((400, CODE, "zero hosting identity or object id".to_string()));
    }
    if request.file_name.is_empty()
        || request.file_name.len() > 255
        || request.file_name == "."
        || request.file_name == ".."
        || request.file_name.contains('/')
        || request.file_name.contains('\\')
        || request.file_name.chars().any(char::is_control)
    {
        return Err((400, CODE, "invalid local save file_name".to_string()));
    }
    let conversation_id = match request.conversation_id {
        Some(id) if id.is_zero() => return Err((400, CODE, "zero conversation_id".to_string())),
        Some(id) => Some(id.bytes()),
        None => None,
    };
    Ok(ParsedHostingObjectSaveRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        object_id: request.object_id.bytes(),
        file_name: request.file_name,
        conversation_id,
    })
}

pub(crate) struct ParsedHostingContributionEnableRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) object_id: [u8; 16],
    pub(crate) device_owner_consent: bool,
    pub(crate) max_bandwidth_bps: u64,
    pub(crate) expires_at_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingContributionEnableBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    object_id: Hex16,
    device_owner_consent: bool,
    max_bandwidth_bps: u64,
    expires_at_ms: u64,
}

pub(crate) fn parse_hosting_contribution_enable_body(
    body: &str,
) -> Result<ParsedHostingContributionEnableRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingContributionEnableBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero() || request.local_peer.is_zero() || request.object_id.is_zero()
    {
        return Err((400, CODE, "zero hosting identity or object id".to_string()));
    }
    if request.max_bandwidth_bps == 0 || request.expires_at_ms == 0 {
        return Err((
            400,
            CODE,
            "contribution bandwidth and expiry must be non-zero".to_string(),
        ));
    }
    Ok(ParsedHostingContributionEnableRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        object_id: request.object_id.bytes(),
        device_owner_consent: request.device_owner_consent,
        max_bandwidth_bps: request.max_bandwidth_bps,
        expires_at_ms: request.expires_at_ms,
    })
}

pub(crate) struct ParsedHostingContributionUploadRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) contribution_id: [u8; 16],
    pub(crate) bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingContributionUploadBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    contribution_id: Hex16,
    bytes: u64,
}

pub(crate) fn parse_hosting_contribution_upload_body(
    body: &str,
) -> Result<ParsedHostingContributionUploadRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingContributionUploadBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.contribution_id.is_zero()
        || request.bytes == 0
    {
        return Err((400, CODE, "invalid contribution upload request".to_string()));
    }
    Ok(ParsedHostingContributionUploadRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        contribution_id: request.contribution_id.bytes(),
        bytes: request.bytes,
    })
}

pub(crate) struct ParsedHostingContributionStopRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) contribution_id: [u8; 16],
    pub(crate) expected_revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingContributionStopBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    contribution_id: Hex16,
    expected_revision: u64,
}

pub(crate) fn parse_hosting_contribution_stop_body(
    body: &str,
) -> Result<ParsedHostingContributionStopRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingContributionStopBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.contribution_id.is_zero()
        || request.expected_revision == 0
    {
        return Err((400, CODE, "invalid contribution stop request".to_string()));
    }
    Ok(ParsedHostingContributionStopRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        contribution_id: request.contribution_id.bytes(),
        expected_revision: request.expected_revision,
    })
}

pub(crate) struct ParsedHostingGrantRevokeRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) grant_id: [u8; 16],
    pub(crate) expected_revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingGrantRevokeBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    grant_id: Hex16,
    expected_revision: u64,
}

pub(crate) fn parse_hosting_grant_revoke_body(
    body: &str,
) -> Result<ParsedHostingGrantRevokeRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingGrantRevokeBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.grant_id.is_zero()
        || request.expected_revision == 0
    {
        return Err((
            400,
            CODE,
            "invalid hosting grant revoke request".to_string(),
        ));
    }
    Ok(ParsedHostingGrantRevokeRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        grant_id: request.grant_id.bytes(),
        expected_revision: request.expected_revision,
    })
}

pub(crate) struct ParsedHostingAssignmentRevokeRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) assignment_id: [u8; 16],
    pub(crate) expected_revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingAssignmentRevokeBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    assignment_id: Hex16,
    expected_revision: u64,
}

pub(crate) fn parse_hosting_assignment_revoke_body(
    body: &str,
) -> Result<ParsedHostingAssignmentRevokeRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingAssignmentRevokeBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.assignment_id.is_zero()
        || request.expected_revision == 0
    {
        return Err((
            400,
            CODE,
            "invalid hosting assignment revoke request".to_string(),
        ));
    }
    Ok(ParsedHostingAssignmentRevokeRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        assignment_id: request.assignment_id.bytes(),
        expected_revision: request.expected_revision,
    })
}

pub(crate) struct ParsedHostingCleanupRequest {
    pub(crate) operation_id: String,
    pub(crate) local_domain: [u8; 16],
    pub(crate) local_peer: [u8; 16],
    pub(crate) assignment_id: [u8; 16],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostingCleanupBody {
    operation_id: String,
    local_domain: Hex16,
    local_peer: Hex16,
    assignment_id: Hex16,
}

pub(crate) fn parse_hosting_cleanup_body(
    body: &str,
) -> Result<ParsedHostingCleanupRequest, ApiFailure> {
    const CODE: &str = "INVALID_HOSTING_REQUEST";
    let request = parse_request::<HostingCleanupBody>(body, CODE)?;
    let operation_id = require_operation_id(&request.operation_id, CODE)?;
    if request.local_domain.is_zero()
        || request.local_peer.is_zero()
        || request.assignment_id.is_zero()
    {
        return Err((400, CODE, "invalid hosting cleanup request".to_string()));
    }
    Ok(ParsedHostingCleanupRequest {
        operation_id,
        local_domain: request.local_domain.bytes(),
        local_peer: request.local_peer.bytes(),
        assignment_id: request.assignment_id.bytes(),
    })
}

pub(crate) fn parse_nearby_scan(body: &str) -> Result<SocketAddr, ApiFailure> {
    const CODE: &str = "INVALID_NEARBY";
    let default_target: SocketAddr = "255.255.255.255:49214".parse().expect("broadcast address");
    if body.trim().is_empty() {
        return Ok(default_target);
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NearbyBody {
        #[serde(default)]
        target: Option<JsonAddr>,
    }
    let request = parse_request::<NearbyBody>(body, CODE)?;
    let Some(target) = request.target.map(|addr| addr.0) else {
        return Ok(default_target);
    };
    if target.port() == 0 {
        return Err((400, CODE, "target port must be non-zero".to_string()));
    }
    Ok(target)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreferencesBody {
    base_revision: u64,
    preferences: serde_json::Value,
}

pub(crate) fn parse_preferences_body(body: &str) -> Result<(u64, serde_json::Value), ApiFailure> {
    parse_request::<PreferencesBody>(body, "INVALID_PREFERENCES")
        .map(|request| (request.base_revision, request.preferences))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftBody {
    text: String,
}

pub(crate) fn parse_draft_body(body: &str) -> Result<String, ApiFailure> {
    let request = parse_request::<DraftBody>(body, "INVALID_DRAFT")?;
    if request.text.len() > 4096 {
        return Err((
            400,
            "INVALID_DRAFT",
            "draft text must be <=4096 bytes".to_string(),
        ));
    }
    Ok(request.text)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupTitleBody {
    operation_id: String,
    title: String,
}

pub(crate) fn parse_group_title_body(body: &str) -> Result<(String, String), ApiFailure> {
    let request = parse_request::<GroupTitleBody>(body, "INVALID_GROUP_TITLE")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_GROUP_TITLE")?;
    let title = request.title.trim();
    let count = title.chars().count();
    if count == 0 || count > 64 || title.chars().any(char::is_control) {
        return Err((
            400,
            "INVALID_GROUP_TITLE",
            "title must be 1..=64 characters without control characters".to_string(),
        ));
    }
    Ok((operation_id, title.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InboxReadBody {
    operation_id: String,
    conversation_id: Hex16,
    message_ids: Vec<String>,
}

pub(crate) fn parse_inbox_read_body(
    body: &str,
) -> Result<(String, String, Vec<String>), ApiFailure> {
    let request = parse_request::<InboxReadBody>(body, "INVALID_INBOX")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_INBOX")?;
    if !(1..=200).contains(&request.message_ids.len()) {
        return Err((
            400,
            "INVALID_INBOX",
            "message_ids must contain 1..=200 ids".to_string(),
        ));
    }
    let mut message_ids = Vec::new();
    for raw in request.message_ids {
        if decode_hex_exact(&raw, 16).is_none() {
            return Err((400, "INVALID_INBOX", "invalid message_id".to_string()));
        }
        if message_ids.contains(&raw) {
            return Err((400, "INVALID_INBOX", "duplicate message_id".to_string()));
        }
        message_ids.push(raw);
    }
    message_ids.sort();
    Ok((operation_id, request.conversation_id.string(), message_ids))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssistantGenerateBody {
    operation_id: String,
    draft_id: String,
    kind: String,
    audience: String,
    source_notice_ids: Vec<String>,
}

pub(crate) fn parse_assistant_generate_body(
    body: &str,
) -> Result<(String, String, String, String, Vec<String>), ApiFailure> {
    let request = parse_request::<AssistantGenerateBody>(body, "INVALID_ASSISTANT")?;
    if !valid_operation_id(&request.operation_id) || !valid_operation_id(&request.draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid id".to_string()));
    }
    if !matches!(request.kind.as_str(), "summary" | "announcement") {
        return Err((400, "INVALID_ASSISTANT", "kind invalid".to_string()));
    }
    if request.audience.trim().is_empty() || request.audience.len() > 256 {
        return Err((400, "INVALID_ASSISTANT", "audience invalid".to_string()));
    }
    if !(1..=20).contains(&request.source_notice_ids.len()) {
        return Err((
            400,
            "INVALID_ASSISTANT",
            "source_notice_ids count invalid".to_string(),
        ));
    }
    let mut source_ids = Vec::new();
    for id in request.source_notice_ids {
        if !valid_notice_id(&id) {
            return Err((
                400,
                "INVALID_ASSISTANT",
                "invalid source notice id".to_string(),
            ));
        }
        if source_ids.contains(&id) {
            return Err((
                400,
                "INVALID_ASSISTANT",
                "duplicate source notice id".to_string(),
            ));
        }
        source_ids.push(id);
    }
    Ok((
        request.operation_id,
        request.draft_id,
        request.kind,
        request.audience,
        source_ids,
    ))
}

pub(crate) fn parse_assistant_action_body(
    body: &str,
    expected: &str,
) -> Result<String, ApiFailure> {
    if expected == "confirm" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ConfirmBody {
            operation_id: String,
            confirmed: bool,
        }
        let request = serde_json::from_str::<ConfirmBody>(body).map_err(|_| {
            (
                400,
                "CONFIRMATION_REQUIRED",
                "explicit confirmed=true is required".to_string(),
            )
        })?;
        if !request.confirmed {
            return Err((
                400,
                "CONFIRMATION_REQUIRED",
                "explicit confirmed=true is required".to_string(),
            ));
        }
        require_operation_id(&request.operation_id, "INVALID_ASSISTANT")
    } else {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct DiscardBody {
            operation_id: String,
        }
        let request = parse_request::<DiscardBody>(body, "INVALID_ASSISTANT")?;
        require_operation_id(&request.operation_id, "INVALID_ASSISTANT")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssistantPublishBody {
    operation_id: String,
    notice_id: String,
    base_version: u64,
}

pub(crate) fn parse_assistant_publish_body(
    body: &str,
) -> Result<(String, String, u64), ApiFailure> {
    let request = parse_request::<AssistantPublishBody>(body, "INVALID_ASSISTANT")?;
    let operation_id = require_operation_id(&request.operation_id, "INVALID_ASSISTANT")?;
    if !valid_notice_id(&request.notice_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid notice_id".to_string()));
    }
    Ok((operation_id, request.notice_id, request.base_version))
}

#[derive(Default)]
pub(crate) struct QueryParams {
    values: HashMap<String, String>,
}

impl QueryParams {
    pub(crate) fn parse(query: &str) -> Self {
        let mut values = HashMap::new();
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            values.insert(key.to_string(), value.to_string());
        }
        Self { values }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }
}

#[derive(Serialize)]
pub(crate) struct ErrorBody<'a> {
    pub(crate) code: &'a str,
    pub(crate) message: &'a str,
}

#[derive(Serialize)]
pub(crate) struct ErrorEnvelope<'a> {
    pub(crate) error: ErrorBody<'a>,
}

#[derive(Serialize)]
pub(crate) struct MessageSendResponse {
    pub(crate) api_version: u32,
    pub(crate) operation_id: String,
    pub(crate) status: &'static str,
    pub(crate) message_id: String,
    pub(crate) conversation_id: String,
    pub(crate) state: String,
    pub(crate) result: Option<u32>,
    pub(crate) endpoint_id: String,
}

#[derive(Serialize)]
pub(crate) struct FileSendResponse {
    pub(crate) api_version: u32,
    pub(crate) operation_id: String,
    pub(crate) status: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) transfer_id: String,
    pub(crate) conversation_id: String,
    pub(crate) state: &'static str,
    pub(crate) final_digest: String,
    pub(crate) epoch: u64,
}

#[derive(Serialize)]
pub(crate) struct FileActionResponse {
    pub(crate) api_version: u32,
    pub(crate) operation_id: String,
    pub(crate) status: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) transfer_id: String,
    pub(crate) state: String,
    pub(crate) epoch: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ranges: Option<Vec<(u32, u64, u64)>>,
}

#[derive(Serialize)]
pub(crate) struct GroupSendResponse {
    pub(crate) api_version: u32,
    pub(crate) operation_id: String,
    pub(crate) status: &'static str,
    pub(crate) message_id: String,
    pub(crate) conversation_id: String,
    pub(crate) delivered: u64,
    pub(crate) offline: u64,
    pub(crate) failed: u64,
}

#[derive(Serialize)]
pub(crate) struct BindingsResponse {
    pub(crate) api_version: u32,
    pub(crate) trusted: usize,
    pub(crate) revoked: usize,
}
