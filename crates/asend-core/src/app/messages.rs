use std::net::SocketAddr;
use std::time::Duration;

use serde_json::Value;

use super::{
    deterministic_id, hex, operation_request_hash, valid_operation_id, valid_subject, AppError,
    AppResult, AppService, CallerContext, Classified, TargetSelector, TrustPolicy,
};
use crate::business::{BusinessConfig, ProviderPolicy};
use crate::node::{send_envelope, NodeSendError, SendContext};
use crate::runtime::RuntimeContext;
use asend_kernel::config::{CAPABILITY_MESSAGING, DEFAULT_MESSAGE_TTL_SECONDS};
use asend_kernel::OperationRecord;
use asend_kernel::{DeliveryCommit, DeliveryQuery, DeliveryState, StorageError, Subject};
use asend_protocol::Envelope;

#[derive(Debug, Clone)]
pub struct MessageSendRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub conversation_id: [u8; 16],
    pub addr: SocketAddr,
    pub target: Subject,
    pub trust_subject: Subject,
    pub target_endpoint: [u8; 32],
    pub text: String,
    pub delivery: u32,
    pub message_id: Option<[u8; 16]>,
    pub trust_policy: TrustPolicy,
    pub validate_conversation: bool,
    pub attempts: usize,
    pub retry_delay: Duration,
    pub retry_connect_only: bool,
    pub timeout: Option<Duration>,
    pub save_binding_on_success: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSendOutcome {
    pub operation_id: String,
    pub message_id: [u8; 16],
    pub conversation_id: [u8; 16],
    pub state: DeliveryState,
    pub result: Option<u32>,
    pub endpoint_id: [u8; 32],
}

impl AppService {
    pub fn create_conversation(
        &self,
        caller: &CallerContext,
        operation_id: &str,
        target: Subject,
        target_endpoint: [u8; 32],
    ) -> AppResult<asend_kernel::ConversationSummary> {
        if !valid_operation_id(operation_id) {
            return Err(AppError::invalid(
                "INVALID_CONVERSATION",
                "invalid operation_id",
            ));
        }
        if !valid_subject(caller.subject) || caller.endpoint_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_CALLER",
                "caller context is incomplete",
            ));
        }
        if caller.subject == target {
            return Err(AppError::invalid(
                "INVALID_CONVERSATION",
                "local and target subject must differ",
            ));
        }
        let now = self.now();
        self.resolve_target(
            caller,
            TargetSelector::Explicit {
                domain: target.domain_id,
                peer: target.peer_id,
                endpoint: target_endpoint,
            },
            TrustPolicy::RequireActive,
            now,
        )?;
        let store = self.message_store()?;
        store
            .create_direct_conversation(caller.subject, target, operation_id, self.now_ms())
            .map_err(|error| match error {
                StorageError::ConversationConflict => {
                    AppError::conflict("OPERATION_CONFLICT", error.to_string())
                }
                other => AppError::invalid("INVALID_CONVERSATION", other.to_string()),
            })
    }

    pub async fn send_message(
        &self,
        request: &MessageSendRequest,
        context: &RuntimeContext,
    ) -> AppResult<Classified<MessageSendOutcome>> {
        validate_message_request(request)?;
        let request_hash = operation_request_hash(&serde_json::json!([
            hex(&request.caller.subject.domain_id),
            hex(&request.caller.subject.peer_id),
            hex(&request.conversation_id),
            hex(&request.trust_subject.domain_id),
            hex(&request.trust_subject.peer_id),
            hex(&request.target.domain_id),
            hex(&request.target.peer_id),
            hex(&request.target_endpoint),
            request.delivery,
            request.text.len(),
            request.text,
        ]));
        let existing =
            self.existing_operation("message_send", &request.operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == asend_kernel::OperationState::Saved {
                return Ok(Classified::replayed(parse_message_result(record)?));
            }
            if record.state == asend_kernel::OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {} is already running", request.operation_id),
                ));
            }
        }
        let now = self.now();
        let (mut bindings, _trusted) = self.prepare_target_binding(
            &request.caller,
            TargetSelector::Explicit {
                domain: request.trust_subject.domain_id,
                peer: request.trust_subject.peer_id,
                endpoint: request.target_endpoint,
            },
            request.trust_policy,
            now,
        )?;
        let identity = self.identity()?;
        self.validate_caller_identity(&request.caller, &identity)?;
        let store = self.message_store()?;
        if request.validate_conversation {
            store
                .validate_direct_conversation(
                    request.conversation_id,
                    request.caller.subject,
                    request.target,
                )
                .map_err(|error| match error {
                    StorageError::ConversationNotFound => {
                        AppError::not_found("CONVERSATION_NOT_FOUND", error.to_string())
                    }
                    StorageError::ConversationConflict => {
                        AppError::conflict("CONVERSATION_CONFLICT", error.to_string())
                    }
                    other => AppError::invalid("INVALID_SEND", other.to_string()),
                })?;
        }
        let stable_bytes = request
            .message_id
            .unwrap_or_else(|| deterministic_id(request.operation_id.as_bytes(), 1));
        let stable_id = hex(&stable_bytes);
        let target_description = serde_json::json!({
            "local_domain": hex(&request.caller.subject.domain_id),
            "local_peer": hex(&request.caller.subject.peer_id),
            "conversation_id": hex(&request.conversation_id),
            "target_domain": hex(&request.target.domain_id),
            "target_peer": hex(&request.target.peer_id),
            "target_endpoint": hex(&request.target_endpoint),
        });
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => match self.begin_claim_operation(
                "message_send",
                &request.operation_id,
                &request_hash,
                target_description,
                &stable_id,
            )? {
                super::OperationStart::Claimed(record) => record,
                super::OperationStart::Replay(record) => {
                    return Ok(Classified::replayed(parse_message_result(&record)?))
                }
            },
        };
        let message_id = parse_stable_id(&record, 1)?;
        let created_ms = store
            .delivery_created_ms(
                request.caller.subject,
                request.target,
                request.target_endpoint,
                &message_id,
            )
            .map_err(AppError::from_storage)?
            .unwrap_or_else(|| self.now_ms());
        let envelope = Envelope {
            message_id: message_id.to_vec(),
            conversation_id: request.conversation_id.to_vec(),
            target: request.target.target_bytes().to_vec(),
            kind: 1,
            content_type: "text/plain".into(),
            content: request.text.clone().into_bytes(),
            created_ms,
            ttl_seconds: DEFAULT_MESSAGE_TTL_SECONDS,
            delivery: request.delivery,
            correlation_id: None,
            group_epoch: None,
            required: Vec::new(),
            hops_left: None,
            operation: None,
            reply_mode: None,
        };
        if let Err(failure) = self.finish_guard(store.prepare_outbound(
            request.caller.subject,
            request.target,
            request.target_endpoint,
            &envelope,
            created_ms,
        )) {
            self.finish_state(
                &record,
                asend_kernel::OperationState::Failed,
                failure.to_string(),
                None,
            )?;
            return Err(failure);
        }
        let config = BusinessConfig::from_profile(
            request.caller.subject.domain_id,
            request.caller.subject.peer_id,
            CAPABILITY_MESSAGING,
        )
        .map_err(|error| AppError::invalid("INVALID_SEND", error.to_string()))?;
        let attempts = request.attempts.max(1);
        let policy = ProviderPolicy::default();
        let revoked = bindings.store.revoked().to_vec();
        let mut success = None;
        let mut last_failure: Option<(NodeSendError, Vec<String>)> = None;
        for attempt in 1..=attempts {
            let future = send_envelope(
                SendContext {
                    addr: request.addr,
                    policy: &policy,
                    identity: &identity,
                    config: &config,
                    peer_pin: request.target_endpoint,
                    revoked: &revoked,
                    bindings: &mut bindings.store,
                    store: &store,
                    sender: request.caller.subject,
                    target: request.target,
                    target_endpoint: request.target_endpoint,
                    now,
                    context,
                },
                &envelope,
            );
            let outcome = match request.timeout {
                Some(timeout) => match tokio::time::timeout(timeout, future).await {
                    Ok(result) => result,
                    Err(_) => {
                        self.finish_state(
                            &record,
                            asend_kernel::OperationState::Unknown,
                            "SEND_TIMEOUT",
                            None,
                        )?;
                        return Err(AppError::unknown("SEND_FAILED", "SEND_TIMEOUT"));
                    }
                },
                None => future.await,
            };
            match outcome {
                Ok(outcome) => {
                    success = Some(outcome);
                    break;
                }
                Err(error) => {
                    let retry = if request.retry_connect_only {
                        matches!(error, NodeSendError::Connect(_))
                    } else {
                        true
                    };
                    let log = format!("attempt={attempt}/{attempts}");
                    let logs = match last_failure.as_ref() {
                        Some((_, logs)) => {
                            let mut logs = logs.clone();
                            logs.push(log);
                            logs
                        }
                        None => vec![log],
                    };
                    let stop = !retry || attempt == attempts;
                    last_failure = Some((error, logs));
                    if stop {
                        break;
                    }
                    if !request.retry_delay.is_zero() {
                        tokio::time::sleep(request.retry_delay).await;
                    }
                }
            }
        }
        let outcome = match success {
            Some(outcome) => outcome,
            None => {
                let (error, logs) = last_failure.expect("at least one attempt");
                let next = match &error {
                    NodeSendError::Connect(_) | NodeSendError::Send(_) => {
                        asend_kernel::OperationState::Failed
                    }
                    _ => asend_kernel::OperationState::Unknown,
                };
                let (prefix, detail) = send_error_text(&error);
                let suffix = if attempts > 1 && !logs.is_empty() {
                    format!(" {}", logs.join(" "))
                } else {
                    String::new()
                };
                let message = format!("{prefix}: {detail}{suffix}");
                self.finish_state(&record, next, message.clone(), None)?;
                let app_error = match next {
                    asend_kernel::OperationState::Failed => {
                        AppError::failed("SEND_FAILED", message)
                    }
                    _ => AppError::unknown("SEND_FAILED", message),
                };
                return Err(app_error);
            }
        };
        if request.save_binding_on_success {
            self.save_bindings(&mut bindings).map_err(|error| {
                AppError::failed(
                    "SEND_FAILED",
                    format!("bindings save failed: {}", error.message),
                )
            })?;
        }
        let message_id_hex = record.stable_id.clone();
        let conversation_id_hex = hex(&request.conversation_id);
        let state_text = format!("{:?}", outcome.state);
        let endpoint_id_hex = hex(&outcome.endpoint_id);
        let response = serde_json::json!({
            "api_version": 1,
            "operation_id": request.operation_id,
            "status": "applied",
            "message_id": message_id_hex,
            "conversation_id": conversation_id_hex,
            "state": state_text,
            "result": outcome.result,
            "endpoint_id": endpoint_id_hex,
        });
        let evidence = serde_json::json!({
            "saved": true,
            "message_id": message_id_hex,
            "state": state_text,
            "result": outcome.result,
            "endpoint_id": endpoint_id_hex,
        });
        self.finish_saved(&record, response, evidence)?;
        Ok(Classified::applied(MessageSendOutcome {
            operation_id: request.operation_id.clone(),
            message_id,
            conversation_id: request.conversation_id,
            state: outcome.state,
            result: outcome.result,
            endpoint_id: outcome.endpoint_id,
        }))
    }

    fn finish_guard<T>(&self, result: Result<T, StorageError>) -> AppResult<()> {
        match result {
            Ok(_) => Ok(()),
            Err(StorageError::ConversationNotFound) => Err(AppError::not_found(
                "CONVERSATION_NOT_FOUND",
                StorageError::ConversationNotFound.to_string(),
            )),
            Err(other) => Err(AppError::invalid("INVALID_SEND", other.to_string())),
        }
    }
}

impl AppService {
    #[allow(clippy::too_many_arguments)]
    pub async fn handle_session_message<S: DeliveryCommit + Clone + 'static>(
        &self,
        connection: &mut crate::business::BusinessConnection,
        message: asend_protocol::Message,
        store: &S,
        local: Subject,
        local_endpoint: [u8; 32],
        origin: Subject,
        now_ms: u64,
    ) -> Result<crate::node::NodeSessionEvent, crate::node::NodeSessionError> {
        crate::node::handle_message(
            connection,
            message,
            store,
            local,
            local_endpoint,
            origin,
            now_ms,
        )
        .await
    }
}

fn validate_message_request(request: &MessageSendRequest) -> AppResult<()> {
    if !valid_operation_id(&request.operation_id) {
        return Err(AppError::invalid("INVALID_SEND", "invalid operation_id"));
    }
    if !valid_subject(request.caller.subject)
        || request.caller.endpoint_id.iter().all(|byte| *byte == 0)
    {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    if !valid_subject(request.target)
        || !valid_subject(request.trust_subject)
        || request.target_endpoint.iter().all(|byte| *byte == 0)
    {
        return Err(AppError::invalid(
            "INVALID_SEND",
            "target subject or endpoint is invalid",
        ));
    }
    if request.conversation_id.iter().all(|byte| *byte == 0) {
        return Err(AppError::invalid("INVALID_SEND", "zero conversation_id"));
    }
    if !(1..=3).contains(&request.delivery) {
        return Err(AppError::invalid("INVALID_SEND", "delivery must be 1..=3"));
    }
    if request.text.trim().is_empty() || request.text.len() > 4096 {
        return Err(AppError::invalid(
            "INVALID_SEND",
            "text must be 1..=4096 bytes",
        ));
    }
    Ok(())
}

fn parse_stable_id(record: &OperationRecord, fallback: u8) -> AppResult<[u8; 16]> {
    let bytes = decode_hex_16(&record.stable_id)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "operation stable_id invalid"))?;
    if bytes.iter().all(|byte| *byte == 0) {
        let mut fallback_id = [0u8; 16];
        fallback_id[15] = fallback;
        return Ok(fallback_id);
    }
    Ok(bytes)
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

fn decode_hex_32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn parse_message_result(record: &OperationRecord) -> AppResult<MessageSendOutcome> {
    let result = &record.result;
    let message_id = result["message_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "message result invalid"))?;
    let conversation_id = result["conversation_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "message result invalid"))?;
    let state = result["state"]
        .as_str()
        .and_then(parse_delivery_state)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "message result invalid"))?;
    let endpoint_id = result["endpoint_id"]
        .as_str()
        .and_then(decode_hex_32)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "message result invalid"))?;
    let result_code = match &result["result"] {
        Value::Null => None,
        value => Some(
            value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| {
                    AppError::internal("CORRUPT_OPERATIONS", "message result invalid")
                })?,
        ),
    };
    Ok(MessageSendOutcome {
        operation_id: record.operation_id.clone(),
        message_id,
        conversation_id,
        state,
        result: result_code,
        endpoint_id,
    })
}

fn parse_delivery_state(value: &str) -> Option<DeliveryState> {
    Some(match value {
        "Queued" => DeliveryState::Queued,
        "Sending" => DeliveryState::Sending,
        "AckWait" => DeliveryState::AckWait,
        "Unknown" => DeliveryState::Unknown,
        "Delivered" => DeliveryState::Delivered,
        "Accepted" => DeliveryState::Accepted,
        "Rejected" => DeliveryState::Rejected,
        "Expired" => DeliveryState::Expired,
        "Failed" => DeliveryState::Failed,
        "Cancelled" => DeliveryState::Cancelled,
        "LocalWrite" => DeliveryState::LocalWrite,
        _ => return None,
    })
}

fn send_error_text(error: &NodeSendError) -> (&'static str, &str) {
    match error {
        NodeSendError::Connect(message) => ("connect failed", message.as_str()),
        NodeSendError::Send(message) => ("envelope failed", message.as_str()),
        NodeSendError::Receipt(message) => ("receipt failed", message.as_str()),
        NodeSendError::Store(message) => ("store failed", message.as_str()),
    }
}
