use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

use super::{
    deterministic_id, hex, operation_request_hash, valid_operation_id, valid_subject, AppError,
    AppResult, AppService, CallerContext, Classified, OperationStart, TargetSelector, TrustPolicy,
};
use crate::business::{BusinessConfig, ProviderPolicy};
use crate::group::{dispatch_fixed_group, FixedGroup, GroupEndpointKeys, GroupMember};
use crate::runtime::RuntimeContext;
use asend_kernel::config::{CAPABILITY_GROUP, DEFAULT_MESSAGE_TTL_SECONDS, DEFAULT_PAIRING_WINDOW};
use asend_kernel::OperationRecord;
use asend_kernel::{DeliveryQuery, Subject};
use asend_protocol::Envelope;

#[derive(Debug, Clone)]
pub struct GroupMemberRequest {
    pub domain: [u8; 16],
    pub peer: [u8; 16],
    pub endpoint: [u8; 32],
    pub addr: SocketAddr,
    pub key: [u8; 16],
}

#[derive(Debug, Clone)]
pub struct GroupSendRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub conversation_id: [u8; 16],
    pub members: Vec<GroupMemberRequest>,
    pub text: String,
    pub trust_policy: TrustPolicy,
    pub timeout: Option<Duration>,
    pub quota: usize,
    pub save_bindings: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSendOutcome {
    pub operation_id: String,
    pub message_id: [u8; 16],
    pub conversation_id: [u8; 16],
    pub delivered: u64,
    pub offline: u64,
    pub failed: u64,
}

impl AppService {
    pub async fn send_group(
        &self,
        request: &GroupSendRequest,
        context: &RuntimeContext,
    ) -> AppResult<Classified<GroupSendOutcome>> {
        validate_group_request(request)?;
        let request_hash = operation_request_hash(&serde_json::json!([
            hex(&request.caller.subject.domain_id),
            hex(&request.caller.subject.peer_id),
            hex(&request.conversation_id),
            request
                .members
                .iter()
                .map(|member| serde_json::json!([
                    hex(&member.domain),
                    hex(&member.peer),
                    hex(&member.endpoint),
                    hex(&member.key),
                ]))
                .collect::<Vec<_>>(),
            request.text.len(),
            request.text,
        ]));
        let existing =
            self.existing_operation("group_send", &request.operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == asend_kernel::OperationState::Saved {
                return Ok(Classified::replayed(parse_group_result(record)?));
            }
            if record.state == asend_kernel::OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {} is already running", request.operation_id),
                ));
            }
        }
        let now = self.now();
        for member in &request.members {
            let subject = Subject::new(member.domain, member.peer);
            if subject == request.caller.subject {
                return Err(AppError::invalid(
                    "INVALID_GROUP",
                    "member cannot duplicate local sender",
                ));
            }
            let validated = self
                .resolve_target(
                    &request.caller,
                    TargetSelector::Explicit {
                        domain: member.domain,
                        peer: member.peer,
                        endpoint: member.endpoint,
                    },
                    request.trust_policy,
                    now,
                )
                .map_err(|error| {
                    if error.code == "INVALID_TARGET" {
                        AppError::invalid("INVALID_GROUP", error.message)
                    } else {
                        error
                    }
                })?;
            if validated.subject != subject || validated.endpoint_id != member.endpoint {
                return Err(AppError::invalid(
                    "INVALID_GROUP",
                    "group member target mismatch",
                ));
            }
        }
        let mut bindings = self.binding_snapshot()?;
        if request.trust_policy == TrustPolicy::RegisterPending {
            for member in &request.members {
                bindings
                    .store
                    .register_pending(
                        member.domain,
                        member.peer,
                        member.endpoint,
                        now,
                        now + DEFAULT_PAIRING_WINDOW,
                    )
                    .map_err(|error| match error {
                        asend_kernel::PairingError::Revoked => {
                            AppError::forbidden("REVOKED", error.to_string())
                        }
                        _ => AppError::forbidden("NOT_TRUSTED", error.to_string()),
                    })?;
            }
        }
        let identity = self.identity()?;
        self.validate_caller_identity(&request.caller, &identity)?;
        let sender = request.caller.subject;
        let mut group_members = vec![GroupMember::new(sender, identity.endpoint_id())];
        let mut addresses = HashMap::new();
        let mut keys = GroupEndpointKeys::default();
        for input in &request.members {
            let subject = Subject::new(input.domain, input.peer);
            group_members.push(GroupMember::new(subject, input.endpoint));
            addresses.insert(subject, input.addr);
            keys.insert(subject, input.key)
                .map_err(|error| AppError::invalid("INVALID_GROUP", error.to_string()))?;
        }
        let group = FixedGroup::new(request.conversation_id, group_members)
            .map_err(|error| AppError::invalid("INVALID_GROUP", error.to_string()))?;
        let target_description = serde_json::json!({
            "local_domain": hex(&sender.domain_id),
            "local_peer": hex(&sender.peer_id),
            "conversation_id": hex(&request.conversation_id),
            "members": request.members.iter().map(|member| serde_json::json!({
                "domain": hex(&member.domain),
                "peer": hex(&member.peer),
                "endpoint": hex(&member.endpoint),
                "key": hex(&member.key),
            })).collect::<Vec<_>>(),
        });
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => {
                let message_id =
                    deterministic_id(format!("group:{}", request.operation_id).as_bytes(), 5);
                match self.begin_claim_operation(
                    "group_send",
                    &request.operation_id,
                    &request_hash,
                    target_description,
                    &hex(&message_id),
                )? {
                    OperationStart::Claimed(record) => record,
                    OperationStart::Replay(record) => {
                        return Ok(Classified::replayed(parse_group_result(&record)?))
                    }
                }
            }
        };
        let message_id = decode_hex_16(&record.stable_id)
            .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "stable_id invalid"))?;
        let store = self.message_store()?;
        let created_ms = request.members.iter().find_map(|input| {
            store
                .delivery_created_ms(
                    sender,
                    Subject::new(input.domain, input.peer),
                    input.endpoint,
                    &message_id,
                )
                .ok()
                .flatten()
        });
        let created_ms = created_ms.unwrap_or_else(|| self.now_ms());
        let template = Envelope {
            message_id: message_id.to_vec(),
            conversation_id: request.conversation_id.to_vec(),
            target: sender.target_bytes().to_vec(),
            kind: 1,
            content_type: "text/plain".into(),
            content: request.text.clone().into_bytes(),
            created_ms,
            ttl_seconds: DEFAULT_MESSAGE_TTL_SECONDS,
            delivery: 3,
            correlation_id: None,
            group_epoch: Some(1),
            required: vec![
                "durable_receipt".into(),
                "envelope".into(),
                "group_v1".into(),
            ],
            hops_left: None,
            operation: None,
            reply_mode: None,
        };
        let config =
            BusinessConfig::from_profile(sender.domain_id, sender.peer_id, CAPABILITY_GROUP)
                .map_err(|error| AppError::invalid("INVALID_GROUP", error.to_string()))?;
        let policy = ProviderPolicy::default();
        let dispatch = dispatch_fixed_group(
            &policy,
            &identity,
            &config,
            &group,
            sender,
            &template,
            &addresses,
            &mut bindings.store,
            &store,
            request.quota,
            now,
            context,
            &keys,
        );
        let result = match request.timeout {
            Some(timeout) => match tokio::time::timeout(timeout, dispatch).await {
                Ok(result) => result,
                Err(_) => {
                    self.finish_state(
                        &record,
                        asend_kernel::OperationState::Unknown,
                        "GROUP_TIMEOUT",
                        None,
                    )?;
                    return Err(AppError::unknown("GROUP_FAILED", "GROUP_TIMEOUT"));
                }
            },
            None => dispatch.await,
        };
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                self.finish_state(
                    &record,
                    asend_kernel::OperationState::Unknown,
                    error.to_string(),
                    None,
                )?;
                return Err(AppError::unknown("GROUP_FAILED", error.to_string()));
            }
        };
        let message_id_hex = record.stable_id.clone();
        let conversation_id_hex = hex(&request.conversation_id);
        let delivered = result.delivered.len() as u64;
        let offline = result.offline.len() as u64;
        let failed = result.failed.len() as u64;
        let response = serde_json::json!({
            "api_version": 1,
            "operation_id": request.operation_id,
            "status": "applied",
            "message_id": message_id_hex,
            "conversation_id": conversation_id_hex,
            "delivered": delivered,
            "offline": offline,
            "failed": failed,
        });
        let evidence = serde_json::json!({
            "saved": true,
            "message_id": message_id_hex,
            "delivered": delivered,
            "offline": offline,
            "failed": failed,
        });
        self.finish_saved(&record, response, evidence)?;
        if request.save_bindings {
            self.save_bindings(&mut bindings).map_err(|error| {
                AppError::failed(
                    "GROUP_FAILED",
                    format!("bindings save failed: {}", error.message),
                )
            })?;
        }
        Ok(Classified::applied(GroupSendOutcome {
            operation_id: request.operation_id.clone(),
            message_id,
            conversation_id: request.conversation_id,
            delivered,
            offline,
            failed,
        }))
    }
}

fn validate_group_request(request: &GroupSendRequest) -> AppResult<()> {
    if !valid_operation_id(&request.operation_id) {
        return Err(AppError::invalid("INVALID_GROUP", "invalid operation_id"));
    }
    if !valid_subject(request.caller.subject)
        || request.caller.endpoint_id.iter().all(|byte| *byte == 0)
    {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    if request.conversation_id.iter().all(|byte| *byte == 0) {
        return Err(AppError::invalid("INVALID_GROUP", "zero conversation_id"));
    }
    if request.text.trim().is_empty() || request.text.len() > 4096 {
        return Err(AppError::invalid(
            "INVALID_GROUP",
            "text must be 1..=4096 bytes",
        ));
    }
    if !(1..=32).contains(&request.members.len()) {
        return Err(AppError::invalid(
            "INVALID_GROUP",
            "members must contain 1..=32 entries",
        ));
    }
    for member in &request.members {
        if !valid_subject(Subject::new(member.domain, member.peer))
            || member.endpoint.iter().all(|byte| *byte == 0)
            || member.key.iter().all(|byte| *byte == 0)
        {
            return Err(AppError::invalid(
                "INVALID_GROUP",
                "zero member subject, endpoint, or key",
            ));
        }
    }
    Ok(())
}

fn decode_hex_16(value: &str) -> Option<[u8; 16]> {
    if value.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn parse_group_result(record: &OperationRecord) -> AppResult<GroupSendOutcome> {
    let result = &record.result;
    let message_id = result["message_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "group result invalid"))?;
    let conversation_id = result["conversation_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "group result invalid"))?;
    let count = |key: &str| -> AppResult<u64> {
        result[key]
            .as_u64()
            .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "group result invalid"))
    };
    Ok(GroupSendOutcome {
        operation_id: record.operation_id.clone(),
        message_id,
        conversation_id,
        delivered: count("delivered")?,
        offline: count("offline")?,
        failed: count("failed")?,
    })
}
