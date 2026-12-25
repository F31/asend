use std::net::SocketAddr;

use serde_json::Value;

use super::{
    decode_hex_exact, deterministic_id, enum_field, has_exact_keys, hex, hex_field,
    operation_request_hash, optional_bounded_string, optional_positive_u64, string_field,
    u64_field, valid_operation_id, valid_subject, AppError, AppResult, AppService, CallerContext,
    Classified, OperationStart, TargetSelector, TrustPolicy,
};
use crate::business::{BusinessConfig, ProviderPolicy};
use crate::node::{send_envelope, NodeSendError, SendContext};
use crate::persist::PersistentJson;
use crate::runtime::RuntimeContext;
use asend_kernel::config::{
    CAPABILITY_MESSAGING, DEFAULT_MESSAGE_TTL_SECONDS, DEFAULT_RELAY_CONFIRM_WINDOW_MS,
    DEFAULT_RELAY_RETRY_DELAY, DEFAULT_RELAY_TIMEOUT,
};
use asend_kernel::OperationState;
use asend_kernel::{DeliveryState, Subject};
use asend_protocol::Envelope;

pub const RELAY_FILE: &str = "desktop-relay.json";
pub const RELAY_FORMAT_VERSION: u32 = 2;
pub const RELAY_CONTENT_PREFIX: &str = "application/x-asend-relay+";
pub const RELAY_SETTINGS_FILE: &str = "desktop-relay-settings.json";
pub const RELAY_SETTINGS_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub struct RelaySendRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub addr: SocketAddr,
    pub target: Subject,
    pub target_endpoint: [u8; 32],
    pub delivery: u32,
    pub relay_kind: String,
    pub text: String,
}

impl AppService {
    fn relay_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, RELAY_FILE, RELAY_FORMAT_VERSION)
    }

    fn relay_settings_file(&self) -> PersistentJson {
        PersistentJson::new(
            &self.data_dir,
            RELAY_SETTINGS_FILE,
            RELAY_SETTINGS_FORMAT_VERSION,
        )
    }

    fn load_relay_db(&self) -> AppResult<Value> {
        let file = self.relay_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_RELAY", "relay")? else {
            return Ok(default_relay_db());
        };
        validate_relay_db(&db).map_err(|error| AppError::internal("CORRUPT_RELAY", error))?;
        Ok(db)
    }

    fn write_relay_db(&self, db: &Value) -> AppResult<()> {
        validate_relay_db(db).map_err(|error| AppError::internal("CORRUPT_RELAY", error))?;
        super::save_doc(&self.relay_file(), db, "CORRUPT_RELAY", "relay")
    }

    fn relay_record_view(&self, message_id: &str, record: &Value) -> Value {
        let mut value = record.clone();
        value["message_id"] = serde_json::json!(message_id);
        let expired = record["expires_at_ms"]
            .as_u64()
            .is_some_and(|expires| expires <= self.now_ms());
        if expired && record["state"] == "pending_confirmation" {
            value["state"] = serde_json::json!("expired");
        }
        value["expired"] = serde_json::json!(expired);
        value["requires_explicit_action"] = serde_json::json!(
            record["direction"] == "incoming"
                && record["state"] == "pending_confirmation"
                && !expired
        );
        value
    }

    pub async fn relay_list_json(&self) -> AppResult<Value> {
        let _guard = self.relay_lock.lock().await;
        let db = self.load_relay_db()?;
        let mut records: Vec<(&String, &Value)> = db["records"]
            .as_object()
            .map(|map| map.iter().collect())
            .unwrap_or_default();
        records.sort_by(|a, b| {
            b.1["created_ms"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a.1["created_ms"].as_u64().unwrap_or(0))
                .then_with(|| a.0.cmp(b.0))
        });
        let items: Vec<Value> = records
            .iter()
            .map(|(id, record)| self.relay_record_view(id, record))
            .collect();
        Ok(serde_json::json!({
            "api_version": 1,
            "records": items,
            "counts": {
                "incoming_pending": items.iter().filter(|record| record["requires_explicit_action"] == true).count(),
                "total": items.len(),
            },
            "rules": {
                "auto_copy": false,
                "auto_execute": false,
                "auto_open_link": false,
            },
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_incoming_relay(
        &self,
        kind: &str,
        text: &str,
        message_id: [u8; 16],
        conversation_id: [u8; 16],
        origin: Subject,
        timestamp: u64,
    ) -> AppResult<()> {
        if text.len() > 4096 || text.trim().is_empty() {
            return Ok(());
        }
        let _guard = self.relay_lock.lock().await;
        let mut db = self.load_relay_db()?;
        let id = hex(&message_id);
        if db["records"].get(&id).is_some() {
            return Ok(());
        }
        db["records"][&id] = serde_json::json!({
            "direction": "incoming",
            "relay_kind": kind,
            "text": text,
            "state": "pending_confirmation",
            "confirmation": "none",
            "peer_domain": hex(&origin.domain_id),
            "peer_peer": hex(&origin.peer_id),
            "endpoint_id": "00".repeat(32),
            "conversation_id": hex(&conversation_id),
            "created_ms": timestamp,
            "updated_ms": timestamp,
            "executable": false,
            "expires_at_ms": timestamp.saturating_add(DEFAULT_RELAY_CONFIRM_WINDOW_MS),
            "failed_reason": null,
        });
        self.write_relay_db(&db)
    }

    pub async fn relay_send(
        &self,
        request: &RelaySendRequest,
        context: &RuntimeContext,
    ) -> AppResult<Classified<Value>> {
        if !valid_operation_id(&request.operation_id) {
            return Err(AppError::invalid("INVALID_RELAY", "invalid operation_id"));
        }
        if !valid_subject(request.caller.subject)
            || request.caller.endpoint_id.iter().all(|byte| *byte == 0)
        {
            return Err(AppError::invalid(
                "INVALID_CALLER",
                "caller context is incomplete",
            ));
        }
        if !valid_subject(request.target) || request.target_endpoint.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_RELAY",
                "zero subject or endpoint id",
            ));
        }
        if !(1..=3).contains(&request.delivery) {
            return Err(AppError::invalid("INVALID_RELAY", "delivery must be 1..=3"));
        }
        if !matches!(request.relay_kind.as_str(), "text" | "link" | "command") {
            return Err(AppError::invalid("INVALID_RELAY", "relay_kind invalid"));
        }
        if request.text.trim().is_empty() || request.text.len() > 4096 {
            return Err(AppError::invalid(
                "INVALID_RELAY",
                "text must be 1..=4096 bytes",
            ));
        }
        let request_hash = operation_request_hash(&serde_json::json!([
            hex(&request.caller.subject.domain_id),
            hex(&request.caller.subject.peer_id),
            hex(&request.target.domain_id),
            hex(&request.target.peer_id),
            hex(&request.target_endpoint),
            request.delivery,
            request.relay_kind,
            request.text.len(),
            request.text,
        ]));
        let existing =
            self.existing_operation("relay_send", &request.operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == OperationState::Saved {
                let message_id = record.stable_id.clone();
                let db = {
                    let _guard = self.relay_lock.lock().await;
                    self.load_relay_db()?
                };
                let current = db["records"]
                    .get(&message_id)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                return Ok(Classified::replayed(serde_json::json!({
                    "api_version": 1,
                    "operation_id": request.operation_id,
                    "status": "applied",
                    "record": self.relay_record_view(&message_id, &current),
                })));
            }
            if record.state == OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {} is already running", request.operation_id),
                ));
            }
        }
        let now = self.now();
        self.resolve_target(
            &request.caller,
            TargetSelector::Explicit {
                domain: request.target.domain_id,
                peer: request.target.peer_id,
                endpoint: request.target_endpoint,
            },
            TrustPolicy::RequireActive,
            now,
        )?;
        let identity = self.identity()?;
        self.validate_caller_identity(&request.caller, &identity)?;
        let mut bindings = self.binding_snapshot()?;
        let target_description = serde_json::json!({
            "local_domain": hex(&request.caller.subject.domain_id),
            "local_peer": hex(&request.caller.subject.peer_id),
            "target_domain": hex(&request.target.domain_id),
            "target_peer": hex(&request.target.peer_id),
            "target_endpoint": hex(&request.target_endpoint),
            "relay_kind": request.relay_kind,
        });
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => {
                let message_id =
                    deterministic_id(format!("relay:{}", request.operation_id).as_bytes(), 3);
                match self.begin_claim_operation(
                    "relay_send",
                    &request.operation_id,
                    &request_hash,
                    target_description,
                    &hex(&message_id),
                )? {
                    OperationStart::Claimed(record) => record,
                    OperationStart::Replay(record) => {
                        return Ok(Classified::replayed(record.result));
                    }
                }
            }
        };
        let message_id_bytes = decode_hex_exact(&record.stable_id, 16)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| {
                AppError::internal("CORRUPT_OPERATIONS", "relay operation stable_id invalid")
            })?;
        let message_id: [u8; 16] = message_id_bytes;
        let message_id_hex = record.stable_id.clone();
        let created = {
            let _guard = self.relay_lock.lock().await;
            let db = self.load_relay_db()?;
            db["records"]
                .get(&message_id_hex)
                .and_then(|record| record["created_ms"].as_u64())
                .unwrap_or_else(|| self.now_ms())
        };
        let conversation_id =
            deterministic_id(format!("relay-conv:{}", request.operation_id).as_bytes(), 4);
        let sender = request.caller.subject;
        let target = request.target;
        let envelope = Envelope {
            message_id: message_id.to_vec(),
            conversation_id: conversation_id.to_vec(),
            target: target.target_bytes().to_vec(),
            kind: 1,
            content_type: format!("{RELAY_CONTENT_PREFIX}{}", request.relay_kind),
            content: request.text.clone().into_bytes(),
            created_ms: created,
            ttl_seconds: DEFAULT_MESSAGE_TTL_SECONDS,
            delivery: request.delivery,
            correlation_id: None,
            group_epoch: None,
            required: Vec::new(),
            hops_left: None,
            operation: None,
            reply_mode: None,
        };
        let store = self.message_store()?;
        if let Err(error) =
            store.prepare_outbound(sender, target, request.target_endpoint, &envelope, created)
        {
            self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
            return Err(AppError::invalid("INVALID_RELAY", error.to_string()));
        }
        let config =
            BusinessConfig::from_profile(sender.domain_id, sender.peer_id, CAPABILITY_MESSAGING)
                .map_err(|error| AppError::invalid("INVALID_RELAY", error.to_string()))?;
        let revoked = bindings.store.revoked().to_vec();
        let policy = ProviderPolicy::default();
        let mut outcome = tokio::time::timeout(
            DEFAULT_RELAY_TIMEOUT,
            send_envelope(
                SendContext {
                    addr: request.addr,
                    policy: &policy,
                    identity: &identity,
                    config: &config,
                    peer_pin: request.target_endpoint,
                    revoked: &revoked,
                    bindings: &mut bindings.store,
                    store: &store,
                    sender,
                    target,
                    target_endpoint: request.target_endpoint,
                    now,
                    context,
                },
                &envelope,
            ),
        )
        .await;
        if matches!(outcome, Ok(Err(NodeSendError::Connect(_)))) {
            tokio::time::sleep(DEFAULT_RELAY_RETRY_DELAY).await;
            outcome = tokio::time::timeout(
                DEFAULT_RELAY_TIMEOUT,
                send_envelope(
                    SendContext {
                        addr: request.addr,
                        policy: &policy,
                        identity: &identity,
                        config: &config,
                        peer_pin: request.target_endpoint,
                        revoked: &revoked,
                        bindings: &mut bindings.store,
                        store: &store,
                        sender,
                        target,
                        target_endpoint: request.target_endpoint,
                        now,
                        context,
                    },
                    &envelope,
                ),
            )
            .await;
        }
        let (state_text, failed_reason) = match outcome {
            Ok(Ok(outcome)) => (
                match outcome.state {
                    DeliveryState::LocalWrite => "sent",
                    DeliveryState::Accepted => "accepted",
                    DeliveryState::Delivered => "delivered",
                    _ => "sent",
                },
                None,
            ),
            Ok(Err(error)) => {
                let reason = match error {
                    NodeSendError::Connect(_) => "CONNECT_FAILED",
                    NodeSendError::Send(_) => "SEND_FAILED",
                    NodeSendError::Receipt(_) => "RECEIPT_FAILED",
                    NodeSendError::Store(_) => "STORE_FAILED",
                };
                ("failed", Some(reason))
            }
            Err(_) => ("failed", Some("TIMEOUT")),
        };
        let outgoing_record = serde_json::json!({
            "direction": "outgoing",
            "relay_kind": request.relay_kind,
            "text": request.text,
            "state": state_text,
            "confirmation": "none",
            "peer_domain": hex(&target.domain_id),
            "peer_peer": hex(&target.peer_id),
            "endpoint_id": hex(&request.target_endpoint),
            "conversation_id": hex(&conversation_id),
            "created_ms": created,
            "updated_ms": self.now_ms(),
            "executable": false,
            "expires_at_ms": null,
            "failed_reason": failed_reason,
        });
        {
            let _guard = self.relay_lock.lock().await;
            let mut db = self.load_relay_db()?;
            db["records"][&message_id_hex] = outgoing_record.clone();
            self.write_relay_db(&db)?;
        }
        if let Some(reason) = failed_reason {
            let next = if reason == "TIMEOUT" || reason == "RECEIPT_FAILED" {
                OperationState::Unknown
            } else {
                OperationState::Failed
            };
            self.finish_state(
                &record,
                next,
                reason.to_string(),
                Some(serde_json::json!({"saved": false, "reason": reason})),
            )?;
            return Err(AppError::new(
                if next == OperationState::Unknown {
                    super::AppErrorKind::UnknownResult
                } else {
                    super::AppErrorKind::Failed
                },
                "RELAY_FAILED",
                "relay delivery failed; record marked failed",
            ));
        }
        let response = serde_json::json!({
            "api_version": 1,
            "operation_id": request.operation_id,
            "status": "applied",
            "record": self.relay_record_view(&message_id_hex, &outgoing_record),
        });
        let evidence = serde_json::json!({
            "saved": true,
            "message_id": message_id_hex,
            "state": state_text,
        });
        self.finish_saved(&record, response.clone(), evidence)?;
        Ok(Classified::applied(response))
    }

    fn load_relay_settings(&self) -> AppResult<Value> {
        let file = self.relay_settings_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_RELAY_SETTINGS", "relay settings")? else {
            return Ok(default_relay_settings());
        };
        validate_relay_settings(&db)
            .map_err(|error| AppError::internal("CORRUPT_RELAY_SETTINGS", error))?;
        Ok(db)
    }

    fn write_relay_settings(&self, db: &Value) -> AppResult<()> {
        validate_relay_settings(db)
            .map_err(|error| AppError::internal("CORRUPT_RELAY_SETTINGS", error))?;
        super::save_doc(
            &self.relay_settings_file(),
            db,
            "CORRUPT_RELAY_SETTINGS",
            "relay settings",
        )
    }

    fn relay_settings_view(&self, db: &Value) -> Value {
        let mode = db["settings"]["mode"].as_str().unwrap_or("manual");
        let expired = db["settings"]["expires_at_ms"]
            .as_u64()
            .is_some_and(|expires| expires <= self.now_ms());
        serde_json::json!({
            "api_version": 1,
            "revision": db["revision"],
            "settings": db["settings"],
            "effective_mode": if mode == "auto" && expired { "manual" } else { mode },
            "expired": expired,
            "auto_clipboard_listen": false,
            "automatic_only_authorized": mode == "auto",
        })
    }

    pub async fn relay_settings_get(&self) -> AppResult<Value> {
        let _guard = self.relay_lock.lock().await;
        let db = self.load_relay_settings()?;
        Ok(self.relay_settings_view(&db))
    }

    pub async fn relay_settings_update(
        &self,
        base_revision: u64,
        mode: &str,
        mut endpoints: Vec<String>,
        expires_at_ms: Option<u64>,
    ) -> AppResult<Value> {
        if !matches!(mode, "manual" | "quick" | "auto") {
            return Err(AppError::invalid("INVALID_RELAY_SETTINGS", "mode invalid"));
        }
        if endpoints.len() > 100 {
            return Err(AppError::invalid(
                "INVALID_RELAY_SETTINGS",
                "too many endpoints",
            ));
        }
        for endpoint in &endpoints {
            if !super::hex_string_len(endpoint, 32) {
                return Err(AppError::invalid(
                    "INVALID_RELAY_SETTINGS",
                    "endpoint invalid",
                ));
            }
        }
        endpoints.sort();
        endpoints.dedup();
        if mode == "auto" && endpoints.is_empty() {
            return Err(AppError::invalid(
                "INVALID_RELAY_SETTINGS",
                "auto mode requires authorized endpoints",
            ));
        }
        let _guard = self.relay_lock.lock().await;
        let mut db = self.load_relay_settings()?;
        let current = db["revision"].as_u64().unwrap_or(0);
        let next_settings = serde_json::json!({
            "mode": mode,
            "authorized_endpoints": endpoints,
            "expires_at_ms": expires_at_ms,
        });
        let same = db["settings"] == next_settings;
        if base_revision > current || (base_revision < current && !same) {
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "relay settings changed; reload first",
            ));
        }
        if same {
            return Ok(self.relay_settings_view(&db));
        }
        db["revision"] = serde_json::json!(current + 1);
        db["settings"] = next_settings;
        self.write_relay_settings(&db)?;
        Ok(self.relay_settings_view(&db))
    }

    pub async fn relay_clear(&self) -> AppResult<Value> {
        let _guard = self.relay_lock.lock().await;
        let mut db = self.load_relay_db()?;
        let cleared = db["records"].as_object().map(|r| r.len()).unwrap_or(0);
        db["records"] = serde_json::json!({});
        self.write_relay_db(&db)?;
        Ok(serde_json::json!({
            "api_version": 1,
            "cleared": cleared,
            "peer_content_preserved": true,
        }))
    }

    pub async fn relay_action(&self, message_id: &str, action: &str) -> AppResult<Value> {
        if decode_hex_exact(message_id, 16).is_none() {
            return Err(AppError::invalid("INVALID_RELAY", "invalid message_id"));
        }
        let _guard = self.relay_lock.lock().await;
        let mut db = self.load_relay_db()?;
        let Some(record) = db["records"].get(message_id).cloned() else {
            return Err(AppError::not_found(
                "RELAY_NOT_FOUND",
                "relay record not found",
            ));
        };
        if record["direction"] != "incoming" {
            return Err(AppError::conflict(
                "INVALID_RELAY_STATE",
                "only incoming relay can be copied or ignored",
            ));
        }
        if record["state"] == "copied" || record["state"] == "ignored" {
            if (action == "copy" && record["state"] == "copied")
                || (action == "ignore" && record["state"] == "ignored")
            {
                return Ok(serde_json::json!({
                    "api_version": 1,
                    "message_id": message_id,
                    "state": record["state"],
                    "record": self.relay_record_view(message_id, &record),
                }));
            }
            return Err(AppError::conflict(
                "INVALID_RELAY_STATE",
                "relay already confirmed",
            ));
        }
        if record["state"] == "expired"
            || (record["state"] == "pending_confirmation"
                && record["expires_at_ms"]
                    .as_u64()
                    .is_some_and(|expires| expires <= self.now_ms()))
        {
            if record["state"] == "pending_confirmation" {
                db["records"][message_id]["state"] = serde_json::json!("expired");
                db["records"][message_id]["updated_ms"] = serde_json::json!(self.now_ms());
                self.write_relay_db(&db)?;
            }
            return Err(AppError::conflict(
                "RELAY_EXPIRED",
                "relay confirmation window expired",
            ));
        }
        if record["state"] != "pending_confirmation" {
            return Err(AppError::conflict(
                "INVALID_RELAY_STATE",
                "relay is not pending confirmation",
            ));
        }
        let new_state = if action == "copy" {
            "copied"
        } else {
            "ignored"
        };
        db["records"][message_id]["state"] = serde_json::json!(new_state);
        db["records"][message_id]["confirmation"] = serde_json::json!(new_state);
        db["records"][message_id]["updated_ms"] = serde_json::json!(self.now_ms());
        self.write_relay_db(&db)?;
        Ok(serde_json::json!({
            "api_version": 1,
            "message_id": message_id,
            "state": new_state,
            "record": self.relay_record_view(message_id, &db["records"][message_id]),
        }))
    }
}

fn default_relay_db() -> Value {
    serde_json::json!({ "records": {} })
}

fn validate_relay_db(db: &Value) -> Result<(), String> {
    let root = db.as_object().ok_or("relay store must be an object")?;
    if !has_exact_keys(root, &["records"]) {
        return Err("relay store fields mismatch".to_string());
    }
    let records = root["records"]
        .as_object()
        .ok_or("relay records must be an object")?;
    for (message_id, record) in records {
        if decode_hex_exact(message_id, 16).is_none() {
            return Err("relay message id invalid".to_string());
        }
        let object = record.as_object().ok_or("relay record must be an object")?;
        const KEYS: [&str; 14] = [
            "direction",
            "relay_kind",
            "text",
            "state",
            "confirmation",
            "peer_domain",
            "peer_peer",
            "endpoint_id",
            "conversation_id",
            "created_ms",
            "updated_ms",
            "executable",
            "expires_at_ms",
            "failed_reason",
        ];
        if !has_exact_keys(object, &KEYS) {
            return Err("relay record fields mismatch".to_string());
        }
        const DIRECTIONS: [&str; 2] = ["incoming", "outgoing"];
        const KINDS: [&str; 3] = ["text", "link", "command"];
        const STATES: [&str; 8] = [
            "sent",
            "accepted",
            "delivered",
            "pending_confirmation",
            "copied",
            "ignored",
            "failed",
            "expired",
        ];
        const CONFIRMATIONS: [&str; 3] = ["none", "copied", "ignored"];
        let expires_ok = optional_positive_u64(object, "expires_at_ms");
        let reason_ok = optional_bounded_string(object, "failed_reason", 128);
        if !expires_ok {
            return Err("relay record expires_at_ms invalid".to_string());
        }
        if !reason_ok {
            return Err("relay record failed_reason invalid".to_string());
        }
        let valid = enum_field(object, "direction", &DIRECTIONS)
            && enum_field(object, "relay_kind", &KINDS)
            && string_field(object, "text")
            && enum_field(object, "state", &STATES)
            && enum_field(object, "confirmation", &CONFIRMATIONS)
            && hex_field(object, "peer_domain", 16)
            && hex_field(object, "peer_peer", 16)
            && hex_field(object, "endpoint_id", 32)
            && hex_field(object, "conversation_id", 16)
            && u64_field(object, "created_ms")
            && u64_field(object, "updated_ms")
            && object
                .get("executable")
                .is_some_and(|value| value.is_boolean());
        if !valid {
            return Err("relay record fields invalid".to_string());
        }
    }
    Ok(())
}

fn validate_relay_settings(db: &Value) -> Result<(), String> {
    let root = db
        .as_object()
        .ok_or("relay settings store must be an object")?;
    if !has_exact_keys(root, &["revision", "settings"]) || !u64_field(root, "revision") {
        return Err("relay settings store fields mismatch".to_string());
    }
    let settings = root["settings"]
        .as_object()
        .ok_or("relay settings must be an object")?;
    if !has_exact_keys(settings, &["mode", "authorized_endpoints", "expires_at_ms"]) {
        return Err("relay settings fields mismatch".to_string());
    }
    if !enum_field(settings, "mode", &["manual", "quick", "auto"]) {
        return Err("relay settings mode invalid".to_string());
    }
    let endpoints = settings["authorized_endpoints"]
        .as_array()
        .ok_or("relay authorized_endpoints must be an array")?;
    if endpoints.len() > 100
        || endpoints.iter().any(|endpoint| {
            endpoint
                .as_str()
                .is_none_or(|value| decode_hex_exact(value, 32).is_none())
        })
    {
        return Err("relay authorized_endpoints invalid".to_string());
    }
    if !optional_positive_u64(settings, "expires_at_ms") {
        return Err("relay settings expires_at_ms invalid".to_string());
    }
    Ok(())
}

fn default_relay_settings() -> Value {
    serde_json::json!({
        "revision": 0,
        "settings": { "mode": "manual", "authorized_endpoints": [], "expires_at_ms": null },
    })
}
