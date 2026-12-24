use std::collections::HashMap;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod contacts;

use asend_core::business::{connect_business, BusinessConfig, BusinessConnection, ProviderPolicy};
use asend_core::discovery::{browse_once, DiscoveryResponder};
use asend_core::files::{FileManager, FileManifest, ManifestEntry, TransferKey};
use asend_core::group::{
    dispatch_fixed_group_scheduled, FixedGroup, GroupEndpointKeys, GroupMember,
};
use asend_core::identity::{
    load_or_generate_in_dir, pairing_client_config, pairing_server_config, PAIR_ALPN,
};
use asend_core::load::LoadControl;
use asend_core::node::{
    handle_message, read_snapshot, send_envelope, NodeSessionEvent, SendContext,
};
use asend_core::pairing::{
    accept_pairing, connect_pairing, BindingState, BindingStore, PairCode, PairingChannel,
    PairingOutcome,
};
use asend_core::protocol::{Envelope, Message};
use asend_core::runtime::{NodeRuntime, RuntimeConfig};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::{ConversationDraft, DeliverySnapshot, MessageStore, Subject};
use asend_core::transfer::{receive_file_transfer_from_offer, send_file_transfer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Mutex as TokioMutex};
use tokio::task::JoinSet;

const INDEX_HTML: &str = include_str!("../assets/index.html");
const STYLE_CSS: &str = include_str!("../assets/style.css");
const APP_JS: &str = include_str!("../assets/app.js");
const PREFERENCES_FILE: &str = "desktop-preferences.json";
const NOTICES_FILE: &str = "desktop-notices.json";
const INBOX_FILE: &str = "desktop-inbox.json";
const ASSISTANT_FILE: &str = "desktop-assistant.json";
const MEMBERS_FILE: &str = "desktop-members.json";
const FILES_FILE: &str = "desktop-files.json";
const SEND_FILE: &str = "desktop-send.json";
const GROUP_FILE: &str = "desktop-group.json";
const RELAY_FILE: &str = "desktop-relay.json";
const RELAY_CONTENT_PREFIX: &str = "application/x-asend-relay+";
const RELAY_SETTINGS_FILE: &str = "desktop-relay-settings.json";
const MAX_BODY: usize = 16384;
const MAX_NOTICE_BODY: usize = 4096;
const MAX_HEADERS: usize = 8192;
const TONES: [&str; 7] = ["静音", "清泉", "轻叩", "双铃", "上扬", "星点", "回声"];
const TONE_EVENTS: [(&str, &str); 10] = [
    ("personal_message", "清泉"),
    ("group_message", "轻叩"),
    ("mention", "双铃"),
    ("announcement", "双铃"),
    ("file_request", "上扬"),
    ("device_relay", "星点"),
    ("file_saved", "静音"),
    ("task_complete", "回声"),
    ("task_error", "双铃"),
    ("pairing_request", "上扬"),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn delivery_json(delivery: &DeliverySnapshot) -> serde_json::Value {
    serde_json::json!({
        "message": hex(&delivery.message_id),
        "state": format!("{:?}", delivery.state),
        "result": delivery.receipt_result,
        "endpoint": hex(&delivery.endpoint_id),
        "target_domain": hex(&delivery.target.domain_id),
        "target_peer": hex(&delivery.target.peer_id),
    })
}

type ApiFailure = (u16, &'static str, String);

fn has_exact_keys(object: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> bool {
    object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))
}

fn enum_field(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    allowed: &[&str],
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|value| allowed.contains(&value))
}

fn string_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).and_then(|value| value.as_str()).is_some()
}

fn hex_string_len(value: &str, bytes: usize) -> bool {
    value.len() == bytes * 2 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn hex_field(object: &serde_json::Map<String, serde_json::Value>, key: &str, bytes: usize) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|value| hex_string_len(value, bytes))
}

fn u64_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).and_then(|value| value.as_u64()).is_some()
}

fn optional_positive_u64(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    match object.get(key) {
        Some(serde_json::Value::Null) => true,
        Some(value) => value.as_u64().is_some_and(|number| number >= 1),
        None => false,
    }
}

fn optional_bounded_string(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    max_len: usize,
) -> bool {
    match object.get(key) {
        Some(serde_json::Value::Null) => true,
        Some(value) => value
            .as_str()
            .is_some_and(|text| !text.is_empty() && text.len() <= max_len),
        None => false,
    }
}

fn bool_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object.get(key).is_some_and(|value| value.is_boolean())
}

fn positive_u64_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_u64())
        .is_some_and(|value| value >= 1)
}

fn str_field_len(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    min: usize,
    max: usize,
) -> bool {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .is_some_and(|text| text.len() >= min && text.len() <= max)
}

fn parse_json_body(body: &str, code: &'static str) -> Result<serde_json::Value, ApiFailure> {
    serde_json::from_str(body).map_err(|_| (400, code, "body must be JSON".to_string()))
}

fn object_body<'a>(
    document: &'a serde_json::Value,
    code: &'static str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, ApiFailure> {
    document
        .as_object()
        .ok_or_else(|| (400, code, "body must be an object".to_string()))
}

fn exact_body_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
    code: &'static str,
) -> Result<(), ApiFailure> {
    if has_exact_keys(object, keys) {
        Ok(())
    } else {
        Err((400, code, "body fields mismatch".to_string()))
    }
}

fn exact_body_keys_optional(
    object: &serde_json::Map<String, serde_json::Value>,
    required: &[&str],
    optional: &[&str],
    code: &'static str,
) -> Result<(), ApiFailure> {
    for key in required {
        if !object.contains_key(*key) {
            return Err((400, code, format!("missing field: {key}")));
        }
    }
    if let Some(key) = object
        .keys()
        .find(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str()))
    {
        return Err((400, code, format!("unknown field: {key}")));
    }
    Ok(())
}

fn req_str<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
    code: &'static str,
) -> Result<&'a str, ApiFailure> {
    object
        .get(key)
        .and_then(|value| value.as_str())
        .ok_or_else(|| (400, code, format!("{key} missing or invalid")))
}

fn req_enum<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
    allowed: &[&str],
    code: &'static str,
) -> Result<&'a str, ApiFailure> {
    let value = req_str(object, key, code)?;
    if allowed.contains(&value) {
        Ok(value)
    } else {
        Err((400, code, format!("{key} invalid")))
    }
}

fn req_u64(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    code: &'static str,
) -> Result<u64, ApiFailure> {
    object
        .get(key)
        .and_then(|value| value.as_u64())
        .ok_or_else(|| (400, code, format!("{key} must be an unsigned integer")))
}

fn req_hex<const N: usize>(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    code: &'static str,
) -> Result<[u8; N], ApiFailure> {
    let text = req_str(object, key, code)?;
    decode_hex_exact(text, N)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| (400, code, format!("{key} invalid hex")))
}

fn req_hex_vec(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    bytes: usize,
    code: &'static str,
) -> Result<String, ApiFailure> {
    let text = req_str(object, key, code)?;
    if hex_string_len(text, bytes) {
        Ok(text.to_string())
    } else {
        Err((400, code, format!("{key} invalid hex")))
    }
}

struct ServerState {
    data_dir: PathBuf,
    token: String,
    allowed_hosts: Vec<String>,
    allowed_origins: Vec<String>,
    preferences_lock: Mutex<()>,
    notices_lock: Mutex<()>,
    inbox_lock: Mutex<()>,
    assistant_lock: Mutex<()>,
    members_lock: Mutex<()>,
    contacts_lock: Mutex<()>,
    file_send_lock: Arc<TokioMutex<()>>,
    runtime: Arc<TokioMutex<RuntimeHost>>,
    runtime_status: Arc<TokioMutex<RuntimeStatus>>,
    pairing_sessions: Arc<TokioMutex<HashMap<String, PairingChannel>>>,
    send_lock: Arc<TokioMutex<()>>,
    relay_lock: Arc<TokioMutex<()>>,
}

#[derive(Debug, Clone, Default)]
struct RuntimeStatus {
    running: bool,
    listen_addr: Option<String>,
    data_listen_addr: Option<String>,
    endpoint_id: Option<String>,
    domain_id: Option<String>,
    peer_id: Option<String>,
    started_ms: Option<u64>,
    last_error: Option<String>,
}

#[derive(Default)]
struct RuntimeHost {
    stop: Option<watch::Sender<bool>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("session token failed: {error}"))?;
    Ok(hex(&bytes))
}

fn token_matches(expected: &str, supplied: &str) -> bool {
    if expected.len() != supplied.len() {
        return false;
    }
    expected
        .bytes()
        .zip(supplied.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

fn api_error(failure: &ApiFailure) -> String {
    let (status, code, message) = failure;
    let status_text = match *status {
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        409 => "409 Conflict",
        413 => "413 Payload Too Large",
        _ => "500 Internal Server Error",
    };
    respond(
        status_text,
        "application/json; charset=utf-8",
        &serde_json::json!({ "error": { "code": code, "message": message } }).to_string(),
    )
}

fn snapshot_json(
    data_dir: &Path,
    offset: usize,
    limit: usize,
) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store = MessageStore::open(&db).map_err(|e| (500, "DB_ERROR", e.to_string()))?;
    let snapshot = read_snapshot(&store).map_err(|e| (500, "DB_ERROR", e.to_string()))?;
    let mut deliveries = snapshot.deliveries;
    deliveries.sort_by(|a, b| {
        (
            a.target.domain_id,
            a.target.peer_id,
            a.endpoint_id,
            a.message_id,
        )
            .cmp(&(
                b.target.domain_id,
                b.target.peer_id,
                b.endpoint_id,
                b.message_id,
            ))
    });
    let total = deliveries.len();
    let start = offset.min(total);
    let end = start.saturating_add(limit).min(total);
    let next_cursor = if end < total {
        Some(format!("{end:x}"))
    } else {
        None
    };
    let page: Vec<serde_json::Value> = deliveries[start..end].iter().map(delivery_json).collect();
    let generated_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Ok(serde_json::json!({
        "api_version": 1,
        "read_only": true,
        "meta": {
            "account_generation": null,
            "policy_version": null,
            "service_state": "unknown",
            "generated_ms": generated_ms,
        },
        "counts": {
            "messages": snapshot.counts.messages,
            "deliveries": snapshot.counts.deliveries,
            "receipt_evidence": snapshot.counts.receipt_evidence,
        },
        "deliveries": page,
        "next_cursor": next_cursor,
    }))
}

fn parse_snapshot_query(query: &str) -> Result<(usize, usize), ApiFailure> {
    let mut limit = 50usize;
    let mut offset = 0usize;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "limit" => {
                limit = value
                    .parse::<usize>()
                    .ok()
                    .filter(|value| (1..=100).contains(value))
                    .ok_or_else(|| (400, "INVALID_LIMIT", "limit must be 1..=100".to_string()))?;
            }
            "cursor" => {
                offset = usize::from_str_radix(value, 16)
                    .map_err(|_| (400, "INVALID_CURSOR", "invalid opaque cursor".to_string()))?;
            }
            _ => {}
        }
    }
    Ok((offset, limit))
}

fn default_preferences() -> serde_json::Value {
    let tones: serde_json::Map<String, serde_json::Value> = TONE_EVENTS
        .iter()
        .map(|(key, tone)| (key.to_string(), serde_json::Value::String(tone.to_string())))
        .collect();
    serde_json::json!({
        "alerts": {
            "notifications_enabled": true,
            "sound_enabled": true,
            "show_preview": true,
            "suppress_multi_device": true,
            "do_not_disturb": false,
            "taskbar_flash": false,
            "badge_enabled": true,
        },
        "audio": {
            "volume": 32,
            "tones": tones,
        },
    })
}

fn validate_preferences(value: &serde_json::Value) -> Result<(), String> {
    let root = value.as_object().ok_or("preferences must be an object")?;
    if !has_exact_keys(root, &["alerts", "audio"]) {
        return Err("preferences must contain only alerts and audio".to_string());
    }
    let alerts = root["alerts"]
        .as_object()
        .ok_or("alerts must be an object")?;
    const ALERT_KEYS: [&str; 7] = [
        "notifications_enabled",
        "sound_enabled",
        "show_preview",
        "suppress_multi_device",
        "do_not_disturb",
        "taskbar_flash",
        "badge_enabled",
    ];
    if !has_exact_keys(alerts, &ALERT_KEYS) || !ALERT_KEYS.iter().all(|key| bool_field(alerts, key))
    {
        return Err("alerts must contain the 7 boolean settings".to_string());
    }
    let audio = root["audio"].as_object().ok_or("audio must be an object")?;
    if !has_exact_keys(audio, &["volume", "tones"]) {
        return Err("audio must contain only volume and tones".to_string());
    }
    if audio
        .get("volume")
        .and_then(|value| value.as_u64())
        .is_none_or(|volume| volume > 100)
    {
        return Err("audio.volume must be an integer 0..=100".to_string());
    }
    let tones = audio["tones"]
        .as_object()
        .ok_or("audio.tones must be an object")?;
    if !has_known_tones(tones) {
        return Err("audio.tones must map the 10 events to known tones".to_string());
    }
    Ok(())
}

fn has_known_tones(tones: &serde_json::Map<String, serde_json::Value>) -> bool {
    tones.len() == TONE_EVENTS.len()
        && TONE_EVENTS.iter().all(|(key, _)| {
            tones
                .get(*key)
                .and_then(|tone| tone.as_str())
                .is_some_and(|tone| TONES.contains(&tone))
        })
}
fn preferences_document(revision: u64, preferences: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "revision": revision,
        "preferences": preferences,
    })
}

fn load_preferences(data_dir: &Path) -> Result<(u64, serde_json::Value), ApiFailure> {
    let path = data_dir.join(PREFERENCES_FILE);
    if !path.exists() {
        return Ok((0, default_preferences()));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read preferences: {error}")))?;
    let document: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_PREFERENCES",
            "preferences file is not valid JSON".to_string(),
        )
    })?;
    let revision = document
        .get("revision")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| {
            (
                500,
                "CORRUPT_PREFERENCES",
                "preferences revision missing".to_string(),
            )
        })?;
    let preferences = document.get("preferences").cloned().ok_or_else(|| {
        (
            500,
            "CORRUPT_PREFERENCES",
            "preferences missing".to_string(),
        )
    })?;
    validate_preferences(&preferences).map_err(|error| (500, "CORRUPT_PREFERENCES", error))?;
    Ok((revision, preferences))
}

fn io_failure(action: &str, error: std::io::Error) -> ApiFailure {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        (
            403,
            "DENIED",
            format!("{action}: local data directory is not writable"),
        )
    } else {
        (500, "IO_ERROR", format!("{action}: {error}"))
    }
}

fn write_preferences(
    data_dir: &Path,
    revision: u64,
    preferences: &serde_json::Value,
) -> Result<(), ApiFailure> {
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(PREFERENCES_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check preferences", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "preferences file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-preferences.tmp");
    let bytes = serde_json::to_vec(&preferences_document(revision, preferences))
        .map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write preferences", error));
    }
    Ok(())
}

fn recheck_write_permission(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
) -> Result<(), ApiFailure> {
    if !token_matches(&state.token, token) {
        return Err((
            401,
            "UNAUTHORIZED",
            "missing or invalid session token".to_string(),
        ));
    }
    let Some(origin) = origin else {
        return Err((
            403,
            "INVALID_ORIGIN",
            "write requires same-origin".to_string(),
        ));
    };
    if !state
        .allowed_origins
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    {
        return Err((
            403,
            "INVALID_ORIGIN",
            "origin must match local server".to_string(),
        ));
    }
    let metadata = std::fs::metadata(&state.data_dir)
        .map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    Ok(())
}

fn get_preferences_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let (revision, preferences) = load_preferences(data_dir)?;
    Ok(preferences_document(revision, &preferences))
}

fn put_preferences(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_PREFERENCES";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["base_revision", "preferences"], CODE)?;
    let base_revision = req_u64(object, "base_revision", CODE)?;
    let preferences = object["preferences"].clone();
    validate_preferences(&preferences).map_err(|error| (400, "INVALID_PREFERENCES", error))?;
    recheck_write_permission(state, token, origin)?;
    let (current_revision, current_preferences) = load_preferences(&state.data_dir)?;
    if base_revision > current_revision {
        return Err((
            409,
            "VERSION_CONFLICT",
            "base_revision is newer than current revision".to_string(),
        ));
    }
    if base_revision < current_revision {
        if preferences == current_preferences {
            return Ok(preferences_document(current_revision, &current_preferences));
        }
        return Err((
            409,
            "VERSION_CONFLICT",
            "preferences changed; reload before saving".to_string(),
        ));
    }
    if preferences == current_preferences {
        return Ok(preferences_document(current_revision, &current_preferences));
    }
    let next_revision = current_revision + 1;
    write_preferences(&state.data_dir, next_revision, &preferences)?;
    Ok(preferences_document(next_revision, &preferences))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn valid_notice_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn valid_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn validate_notice_body(body: &str) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err("notice body must not be empty".to_string());
    }
    if body.len() > MAX_NOTICE_BODY {
        return Err("notice body exceeds 4096 bytes".to_string());
    }
    if body
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("notice body contains unsupported control characters".to_string());
    }
    Ok(())
}

fn default_notices_db() -> serde_json::Value {
    serde_json::json!({ "notices": {}, "operations": {} })
}

fn validate_notice_record(notice_id: &str, value: &serde_json::Value) -> Result<(), String> {
    if !valid_notice_id(notice_id) {
        return Err("invalid notice id in store".to_string());
    }
    let object = value.as_object().ok_or("notice must be an object")?;
    let allowed = if object.contains_key("conversation_id") {
        &[
            "version",
            "body",
            "updated_ms",
            "acknowledged_version",
            "conversation_id",
        ][..]
    } else {
        &["version", "body", "updated_ms", "acknowledged_version"][..]
    };
    if !has_exact_keys(object, allowed) {
        return Err("notice fields mismatch".to_string());
    }
    if let Some(conversation_id) = object.get("conversation_id") {
        if conversation_id
            .as_str()
            .is_none_or(|value| decode_hex_exact(value, 16).is_none())
        {
            return Err("notice conversation_id invalid".to_string());
        }
    }
    if !positive_u64_field(object, "version") {
        return Err("notice version must be >= 1".to_string());
    }
    let version = object["version"].as_u64().unwrap_or(0);
    let body = object["body"]
        .as_str()
        .ok_or("notice body must be a string")?;
    validate_notice_body(body)?;
    if !u64_field(object, "updated_ms") {
        return Err("notice updated_ms must be an integer".to_string());
    }
    match &object["acknowledged_version"] {
        serde_json::Value::Null => {}
        value
            if value
                .as_u64()
                .is_some_and(|acknowledged| (1..=version).contains(&acknowledged)) => {}
        _ => return Err("notice acknowledged_version out of range".to_string()),
    }
    Ok(())
}
fn validate_operation_record(value: &serde_json::Value) -> Result<(), String> {
    let object = value.as_object().ok_or("operation must be an object")?;
    let kind = object
        .get("kind")
        .and_then(|kind| kind.as_str())
        .ok_or("operation kind missing")?;
    let notice_id = object
        .get("notice_id")
        .and_then(|id| id.as_str())
        .ok_or("operation notice_id missing")?;
    if !valid_notice_id(notice_id) {
        return Err("operation notice_id invalid".to_string());
    }
    if !positive_u64_field(object, "version") || !u64_field(object, "result_ms") {
        return Err("operation version or result_ms invalid".to_string());
    }
    match kind {
        "publish" => {
            if !has_exact_keys(
                object,
                &[
                    "kind",
                    "notice_id",
                    "base_version",
                    "version",
                    "body",
                    "result_ms",
                ],
            ) || !u64_field(object, "base_version")
            {
                return Err("publish operation fields mismatch".to_string());
            }
            let body = object["body"].as_str().ok_or("publish body missing")?;
            validate_notice_body(body)?;
        }
        "ack" => {
            if !has_exact_keys(object, &["kind", "notice_id", "version", "result_ms"]) {
                return Err("ack operation fields mismatch".to_string());
            }
        }
        _ => return Err("unknown operation kind".to_string()),
    }
    Ok(())
}
fn validate_notices_db(db: &serde_json::Value) -> Result<(), String> {
    let root = db.as_object().ok_or("notices store must be an object")?;
    if !has_exact_keys(root, &["notices", "operations"]) {
        return Err("notices store fields mismatch".to_string());
    }
    let notices = root["notices"]
        .as_object()
        .ok_or("notices must be an object")?;
    for (notice_id, notice) in notices {
        validate_notice_record(notice_id, notice)?;
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("invalid operation id in store".to_string());
        }
        validate_operation_record(operation)?;
    }
    Ok(())
}
fn load_notices(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(NOTICES_FILE);
    if !path.exists() {
        return Ok(default_notices_db());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read notices: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_NOTICES",
            "notices file is not valid JSON".to_string(),
        )
    })?;
    validate_notices_db(&db).map_err(|error| (500, "CORRUPT_NOTICES", error))?;
    Ok(db)
}

fn write_notices(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(NOTICES_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check notices", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "notices file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-notices.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write notices", error));
    }
    Ok(())
}

fn notice_view(notice_id: &str, notice: &serde_json::Value) -> serde_json::Value {
    let version = notice["version"].as_u64().unwrap_or(0);
    let acknowledged = notice["acknowledged_version"].as_u64();
    serde_json::json!({
        "notice_id": notice_id,
        "version": version,
        "body": notice["body"],
        "updated_ms": notice["updated_ms"],
        "acknowledged_version": notice["acknowledged_version"],
        "conversation_id": notice.get("conversation_id").cloned().unwrap_or(serde_json::Value::Null),
        "needs_acknowledgement": acknowledged != Some(version),
    })
}

fn notice_list_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db = load_notices(data_dir)?;
    let mut entries: Vec<(&String, &serde_json::Value)> = db["notices"]
        .as_object()
        .map(|map| map.iter().collect())
        .unwrap_or_default();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let notices: Vec<serde_json::Value> = entries
        .iter()
        .map(|(notice_id, notice)| notice_view(notice_id, notice))
        .collect();
    let pending = notices
        .iter()
        .filter(|notice| notice["needs_acknowledgement"] == true)
        .count();
    Ok(serde_json::json!({
        "api_version": 1,
        "notices": notices,
        "pending_acknowledgement": pending,
    }))
}

type PublishRequest = (String, String, u64, String, Option<[u8; 16]>);

fn parse_publish_body(body: &str) -> Result<PublishRequest, ApiFailure> {
    const CODE: &str = "INVALID_NOTICE";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    let allowed = if object.contains_key("conversation_id") {
        &[
            "operation_id",
            "notice_id",
            "base_version",
            "body",
            "conversation_id",
        ][..]
    } else {
        &["operation_id", "notice_id", "base_version", "body"][..]
    };
    if !has_exact_keys(object, allowed) {
        return Err((400, CODE, "request fields mismatch".to_string()));
    }
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let notice_id = req_str(object, "notice_id", CODE)?;
    if !valid_notice_id(notice_id) {
        return Err((400, CODE, "invalid notice_id".to_string()));
    }
    let base_version = req_u64(object, "base_version", CODE)?;
    let notice_body = req_str(object, "body", CODE)?;
    validate_notice_body(notice_body).map_err(|error| (400, CODE, error))?;
    let conversation_id = match object.get("conversation_id") {
        None | Some(serde_json::Value::Null) => None,
        Some(_) => {
            let bytes = req_hex::<16>(object, "conversation_id", CODE)?;
            if bytes.iter().all(|byte| *byte == 0) {
                return Err((400, CODE, "zero conversation_id".to_string()));
            }
            Some(bytes)
        }
    };
    Ok((
        operation_id.to_string(),
        notice_id.to_string(),
        base_version,
        notice_body.to_string(),
        conversation_id,
    ))
}
fn operation_replay(operation_id: &str, operation: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": operation["kind"],
        "notice_id": operation["notice_id"],
        "version": operation["version"],
    })
}

fn publish_notice(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, notice_id, base_version, notice_body, conversation_id) =
        parse_publish_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_notices(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "publish"
            && existing["notice_id"] == notice_id
            && existing["base_version"] == base_version
            && existing["body"] == notice_body;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(operation_replay(&operation_id, existing));
    }
    let current_version = db["notices"]
        .get(&notice_id)
        .and_then(|notice| notice["version"].as_u64())
        .unwrap_or(0);
    if base_version != current_version {
        return Err((
            409,
            "VERSION_CONFLICT",
            "notice changed; reload before publishing".to_string(),
        ));
    }
    let next_version = current_version + 1;
    let timestamp = now_ms();
    let mut notice = serde_json::json!({
        "version": next_version,
        "body": notice_body,
        "updated_ms": timestamp,
        "acknowledged_version": null,
    });
    if let Some(conversation_id) = conversation_id {
        notice["conversation_id"] = serde_json::json!(hex(&conversation_id));
    }
    let operation = serde_json::json!({
        "kind": "publish",
        "notice_id": notice_id,
        "base_version": base_version,
        "version": next_version,
        "body": notice_body,
        "result_ms": timestamp,
    });
    db["notices"][&notice_id] = notice;
    db["operations"][&operation_id] = operation;
    write_notices(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "publish",
        "notice_id": notice_id,
        "version": next_version,
    }))
}

fn parse_ack_body(body: &str) -> Result<(String, u64), ApiFailure> {
    const CODE: &str = "INVALID_ACK";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["operation_id", "version"], CODE)?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let version = req_u64(object, "version", CODE)?;
    if version == 0 {
        return Err((400, CODE, "version must be >= 1".to_string()));
    }
    Ok((operation_id.to_string(), version))
}
fn acknowledge_notice(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    notice_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_notice_id(notice_id) {
        return Err((400, "INVALID_NOTICE", "invalid notice_id".to_string()));
    }
    let (operation_id, version) = parse_ack_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_notices(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "ack"
            && existing["notice_id"] == notice_id
            && existing["version"] == version;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(operation_replay(&operation_id, existing));
    }
    let Some(notice) = db["notices"].get(notice_id) else {
        return Err((404, "NOTICE_NOT_FOUND", "notice not found".to_string()));
    };
    let current_version = notice["version"].as_u64().unwrap_or(0);
    if version != current_version {
        return Err((
            409,
            "VERSION_CONFLICT",
            "notice was corrected; reload before acknowledging".to_string(),
        ));
    }
    let timestamp = now_ms();
    db["notices"][notice_id]["acknowledged_version"] = serde_json::json!(version);
    db["operations"][&operation_id] = serde_json::json!({
        "kind": "ack",
        "notice_id": notice_id,
        "version": version,
        "result_ms": timestamp,
    });
    write_notices(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "ack",
        "notice_id": notice_id,
        "version": version,
    }))
}

fn notice_operation_json(
    data_dir: &Path,
    operation_id: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(operation_id) {
        return Err((400, "INVALID_NOTICE", "invalid operation_id".to_string()));
    }
    let db = load_notices(data_dir)?;
    match db["operations"].get(operation_id) {
        Some(operation) => Ok(operation_replay(operation_id, operation)),
        None => Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "unknown",
        })),
    }
}

fn unavailable_projection(missing: &[&str], promised_auto_takeover: bool) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "available": false,
        "state": "unavailable",
        "reason_code": "NOT_IMPLEMENTED",
        "missing": missing,
        "promised_auto_takeover": promised_auto_takeover,
        "checked_at_ms": now_ms(),
        "items": [],
    })
}

fn default_assistant_db() -> serde_json::Value {
    serde_json::json!({ "drafts": [], "operations": {} })
}

fn validate_assistant_operation(value: &serde_json::Value) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or("assistant operation must be an object")?;
    let kind = object
        .get("kind")
        .and_then(|kind| kind.as_str())
        .ok_or("assistant operation kind missing")?;
    let draft_id = object
        .get("draft_id")
        .and_then(|id| id.as_str())
        .filter(|id| valid_operation_id(id))
        .ok_or("assistant operation draft_id invalid")?;
    let _ = draft_id;
    if !u64_field(object, "result_ms") {
        return Err("assistant operation result_ms missing".to_string());
    }
    match kind {
        "generate" => {
            let ok = has_exact_keys(
                object,
                &[
                    "kind",
                    "draft_id",
                    "request_kind",
                    "audience",
                    "source_notice_ids",
                    "result_ms",
                ],
            ) && enum_field(object, "request_kind", &["summary", "announcement"])
                && str_field_len(object, "audience", 1, 256)
                && object
                    .get("source_notice_ids")
                    .and_then(|value| value.as_array())
                    .is_some_and(|ids| {
                        (1..=20).contains(&ids.len())
                            && ids
                                .iter()
                                .all(|id| id.as_str().is_some_and(valid_notice_id))
                    });
            if !ok {
                return Err("generate operation fields mismatch".to_string());
            }
        }
        "confirm" | "cleanup" => {
            if !has_exact_keys(object, &["kind", "draft_id", "result_ms"]) {
                return Err("assistant operation fields mismatch".to_string());
            }
        }
        "publish_notice" => {
            let ok = has_exact_keys(
                object,
                &[
                    "kind",
                    "draft_id",
                    "notice_id",
                    "base_version",
                    "result_version",
                    "result_ms",
                ],
            ) && object
                .get("notice_id")
                .and_then(|id| id.as_str())
                .is_some_and(valid_notice_id)
                && u64_field(object, "base_version")
                && positive_u64_field(object, "result_version");
            if !ok {
                return Err("publish_notice operation fields mismatch".to_string());
            }
        }
        _ => return Err("unknown assistant operation kind".to_string()),
    }
    Ok(())
}
fn default_members_db() -> serde_json::Value {
    serde_json::json!({ "groups": {}, "operations": {} })
}

fn valid_member_key(value: &str) -> bool {
    let Some((domain, peer)) = value.split_once(':') else {
        return false;
    };
    decode_hex_exact(domain, 16).is_some() && decode_hex_exact(peer, 16).is_some()
}

fn validate_member_rule(rule: &serde_json::Value) -> Result<(), String> {
    let object = rule.as_object().ok_or("member rule must be an object")?;
    if !has_exact_keys(object, &["permission", "scope", "expires_at_ms"]) {
        return Err("member rule fields mismatch".to_string());
    }
    if !enum_field(object, "permission", &["allow", "deny"]) {
        return Err("member rule permission invalid".to_string());
    }
    if !enum_field(object, "scope", &["all", "messages", "files"]) {
        return Err("member rule scope invalid".to_string());
    }
    if !optional_positive_u64(object, "expires_at_ms") {
        return Err("member rule expires_at_ms invalid".to_string());
    }
    Ok(())
}
fn validate_members_operation(value: &serde_json::Value) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or("members operation must be an object")?;
    let ok = has_exact_keys(
        object,
        &[
            "kind",
            "conversation_id",
            "member",
            "permission",
            "scope",
            "expires_at_ms",
            "base_version",
            "result_version",
            "result_ms",
        ],
    ) && object.get("kind").and_then(|v| v.as_str()) == Some("permission")
        && hex_field(object, "conversation_id", 16)
        && object
            .get("member")
            .and_then(|v| v.as_str())
            .is_some_and(valid_member_key)
        && enum_field(object, "permission", &["allow", "deny", "inherit"])
        && enum_field(object, "scope", &["all", "messages", "files"])
        && optional_positive_u64(object, "expires_at_ms")
        && u64_field(object, "base_version")
        && positive_u64_field(object, "result_version")
        && u64_field(object, "result_ms");
    if ok {
        Ok(())
    } else {
        Err("members operation fields mismatch".to_string())
    }
}
fn validate_members_db(db: &serde_json::Value) -> Result<(), String> {
    let root = db.as_object().ok_or("members store must be an object")?;
    if !has_exact_keys(root, &["groups", "operations"]) {
        return Err("members store fields mismatch".to_string());
    }
    let groups = root["groups"]
        .as_object()
        .ok_or("members groups must be an object")?;
    for (conversation_id, group) in groups {
        if decode_hex_exact(conversation_id, 16).is_none() {
            return Err("members group id invalid".to_string());
        }
        let group = group
            .as_object()
            .ok_or("members group record must be an object")?;
        if !has_exact_keys(group, &["version", "members"]) || !positive_u64_field(group, "version")
        {
            return Err("members group record fields mismatch".to_string());
        }
        let members = group["members"]
            .as_object()
            .ok_or("members group members must be an object")?;
        for (key, rule) in members {
            if !valid_member_key(key) {
                return Err("members rule member key invalid".to_string());
            }
            validate_member_rule(rule)?;
        }
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("members operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("members operation id invalid".to_string());
        }
        validate_members_operation(operation)?;
    }
    Ok(())
}
fn load_members(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(MEMBERS_FILE);
    if !path.exists() {
        return Ok(default_members_db());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read members: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_MEMBERS",
            "members file is not valid JSON".to_string(),
        )
    })?;
    validate_members_db(&db).map_err(|error| (500, "CORRUPT_MEMBERS", error))?;
    Ok(db)
}

fn write_members(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_members_db(db).map_err(|error| (500, "CORRUPT_MEMBERS", error))?;
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(MEMBERS_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check members", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "members file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-members.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write members", error));
    }
    Ok(())
}

fn member_effective(
    rule: Option<&serde_json::Value>,
    revoked: bool,
    now: u64,
) -> serde_json::Value {
    if revoked {
        return serde_json::json!({
            "effective": "deny",
            "reason": "member_revoked",
            "expired": false,
        });
    }
    let Some(rule) = rule else {
        return serde_json::json!({
            "effective": "inherit",
            "reason": "no_rule",
            "expired": false,
        });
    };
    let expires = rule["expires_at_ms"].as_u64();
    if expires.is_some_and(|expires| expires <= now) {
        return serde_json::json!({
            "effective": "inherit",
            "reason": "expired",
            "expired": true,
        });
    }
    serde_json::json!({
        "effective": rule["permission"],
        "reason": "explicit",
        "expired": false,
    })
}

fn members_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db_path = data_dir.join("messages.db");
    if !db_path.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store =
        MessageStore::open(&db_path).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let groups = store
        .list_groups()
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let rules = load_members(data_dir)?;
    let now = now_ms();
    let mut projected = Vec::new();
    for group in groups {
        let conversation_hex = hex(&group.conversation_id);
        let group_rules = rules["groups"].get(&conversation_hex);
        let version = group_rules
            .and_then(|group| group["version"].as_u64())
            .unwrap_or(0);
        let member_rules = group_rules.and_then(|group| group["members"].as_object());
        let mut members = Vec::new();
        for member in group.members {
            let key = format!(
                "{}:{}",
                hex(&member.subject.domain_id),
                hex(&member.subject.peer_id)
            );
            let rule = member_rules.and_then(|rules| rules.get(&key));
            let effective = member_effective(rule, member.revoked, now);
            members.push(serde_json::json!({
                "domain_id": hex(&member.subject.domain_id),
                "peer_id": hex(&member.subject.peer_id),
                "endpoint_id": hex(&member.endpoint_id),
                "revoked": member.revoked,
                "rule": rule.cloned().unwrap_or_else(|| serde_json::json!({
                    "permission": "inherit",
                    "scope": "all",
                    "expires_at_ms": null,
                })),
                "effective": effective,
            }));
        }
        projected.push(serde_json::json!({
            "conversation_id": conversation_hex,
            "epoch": group.epoch,
            "version": version,
            "members": members,
        }));
    }
    Ok(serde_json::json!({
        "api_version": 1,
        "generated_ms": now,
        "groups": projected,
        "capabilities": { "set_permission": true },
    }))
}

type MemberUpdate = (
    String,
    String,
    String,
    String,
    u64,
    String,
    String,
    Option<u64>,
);

fn parse_member_update_body(body: &str) -> Result<MemberUpdate, ApiFailure> {
    const CODE: &str = "INVALID_MEMBER";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "conversation_id",
            "member_domain",
            "member_peer",
            "base_version",
            "permission",
            "scope",
            "expires_at_ms",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let conversation_id = req_hex_vec(object, "conversation_id", 16, CODE)?;
    let member_domain = req_hex_vec(object, "member_domain", 16, CODE)?;
    let member_peer = req_hex_vec(object, "member_peer", 16, CODE)?;
    let base_version = req_u64(object, "base_version", CODE)?;
    let permission = req_enum(object, "permission", &["allow", "deny", "inherit"], CODE)?;
    let scope = req_enum(object, "scope", &["all", "messages", "files"], CODE)?;
    let expires_at_ms = match &object["expires_at_ms"] {
        serde_json::Value::Null => None,
        _ => {
            let value = req_u64(object, "expires_at_ms", CODE)?;
            if value == 0 {
                return Err((400, CODE, "expires_at_ms must be >= 1".to_string()));
            }
            Some(value)
        }
    };
    Ok((
        operation_id.to_string(),
        conversation_id,
        member_domain,
        member_peer,
        base_version,
        permission.to_string(),
        scope.to_string(),
        expires_at_ms,
    ))
}
fn update_member_permission(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (
        operation_id,
        conversation_id,
        member_domain,
        member_peer,
        base_version,
        permission,
        scope,
        expires_at_ms,
    ) = parse_member_update_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_members(&state.data_dir)?;
    let member_key = format!("{member_domain}:{member_peer}");
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "permission"
            && existing["conversation_id"] == conversation_id
            && existing["member"] == member_key
            && existing["permission"] == permission
            && existing["scope"] == scope
            && existing["expires_at_ms"] == serde_json::json!(expires_at_ms)
            && existing["base_version"] == base_version;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "kind": "permission",
            "conversation_id": conversation_id,
            "member": member_key,
            "version": existing["result_version"],
        }));
    }
    let db_path = state.data_dir.join("messages.db");
    if !db_path.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store =
        MessageStore::open(&db_path).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let groups = store
        .list_groups()
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let group = groups
        .iter()
        .find(|group| hex(&group.conversation_id) == conversation_id)
        .ok_or_else(|| (404, "GROUP_NOT_FOUND", "group not found".to_string()))?;
    let member = group
        .members
        .iter()
        .find(|member| {
            hex(&member.subject.domain_id) == member_domain
                && hex(&member.subject.peer_id) == member_peer
        })
        .ok_or_else(|| (404, "MEMBER_NOT_FOUND", "member not found".to_string()))?;
    if member.revoked {
        return Err((
            409,
            "MEMBER_REVOKED",
            "revoked member cannot change permissions".to_string(),
        ));
    }
    let current_version = db["groups"]
        .get(&conversation_id)
        .and_then(|group| group["version"].as_u64())
        .unwrap_or(0);
    if base_version != current_version {
        return Err((
            409,
            "VERSION_CONFLICT",
            "member permissions changed; reload first".to_string(),
        ));
    }
    let next_version = current_version + 1;
    if permission == "inherit" {
        if let Some(group) = db["groups"].get_mut(&conversation_id) {
            if let Some(members) = group["members"].as_object_mut() {
                members.remove(&member_key);
            }
            group["version"] = serde_json::json!(next_version);
        }
    } else {
        let group = &mut db["groups"][&conversation_id];
        if group.is_null() {
            *group = serde_json::json!({"version": next_version, "members": {}});
        }
        group["version"] = serde_json::json!(next_version);
        group["members"][&member_key] = serde_json::json!({
            "permission": permission,
            "scope": scope,
            "expires_at_ms": expires_at_ms,
        });
    }
    let timestamp = now_ms();
    db["operations"][&operation_id] = serde_json::json!({
        "kind": "permission",
        "conversation_id": conversation_id,
        "member": member_key,
        "permission": permission,
        "scope": scope,
        "expires_at_ms": expires_at_ms,
        "base_version": base_version,
        "result_version": next_version,
        "result_ms": timestamp,
    });
    write_members(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "permission",
        "conversation_id": conversation_id,
        "member": member_key,
        "version": next_version,
    }))
}

fn validate_assistant_db(db: &serde_json::Value) -> Result<(), String> {
    let root = db.as_object().ok_or("assistant store must be an object")?;
    if !root.contains_key("drafts")
        || root.len() > 2
        || (root.len() == 2 && !root.contains_key("operations"))
    {
        return Err("assistant store fields mismatch".to_string());
    }
    let drafts = root["drafts"]
        .as_array()
        .ok_or("assistant drafts must be an array")?;
    if drafts.len() > 100 {
        return Err("too many assistant drafts".to_string());
    }
    for draft in drafts {
        let object = draft
            .as_object()
            .ok_or("assistant draft must be an object")?;
        if !has_exact_keys(
            object,
            &[
                "draft_id",
                "kind",
                "audience",
                "claims",
                "status",
                "updated_ms",
            ],
        ) {
            return Err("assistant draft fields mismatch".to_string());
        }
        if !object["draft_id"].as_str().is_some_and(valid_operation_id)
            || !enum_field(object, "kind", &["summary", "announcement"])
            || !enum_field(object, "status", &["draft", "confirmed"])
            || !str_field_len(object, "audience", 1, 256)
            || !u64_field(object, "updated_ms")
        {
            return Err("assistant draft fields invalid".to_string());
        }
        let claims = object["claims"]
            .as_array()
            .ok_or("assistant claims must be an array")?;
        if !(1..=50).contains(&claims.len()) {
            return Err("assistant claims count invalid".to_string());
        }
        for claim in claims {
            let claim = claim
                .as_object()
                .ok_or("assistant claim must be an object")?;
            if !has_exact_keys(claim, &["text", "citations"]) {
                return Err("assistant claim fields mismatch".to_string());
            }
            validate_notice_body(
                claim["text"]
                    .as_str()
                    .ok_or("assistant claim text missing")?,
            )?;
            let citations = claim["citations"]
                .as_array()
                .ok_or("assistant citations must be an array")?;
            if citations.is_empty() {
                return Err("assistant claim citations empty".to_string());
            }
            for citation in citations {
                let citation = citation
                    .as_object()
                    .ok_or("assistant citation must be an object")?;
                let ok = has_exact_keys(citation, &["source_notice_id", "version", "locator"])
                    && citation["source_notice_id"]
                        .as_str()
                        .is_some_and(valid_notice_id)
                    && positive_u64_field(citation, "version")
                    && citation["locator"].as_str().is_some_and(|locator| {
                        !locator.is_empty() && locator.len() <= 128 && locator.starts_with("chars:")
                    });
                if !ok {
                    return Err("assistant citation invalid".to_string());
                }
            }
        }
    }
    let operations = root
        .get("operations")
        .and_then(|operations| operations.as_object())
        .cloned()
        .unwrap_or_default();
    for (operation_id, operation) in operations {
        if !valid_operation_id(&operation_id) {
            return Err("assistant operation id invalid".to_string());
        }
        validate_assistant_operation(&operation)?;
    }
    Ok(())
}
fn load_assistant(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(ASSISTANT_FILE);
    if !path.exists() {
        return Ok(default_assistant_db());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read assistant: {error}")))?;
    let mut db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_ASSISTANT",
            "assistant file is not valid JSON".to_string(),
        )
    })?;
    validate_assistant_db(&db).map_err(|error| (500, "CORRUPT_ASSISTANT", error))?;
    if !db
        .as_object()
        .is_some_and(|object| object.contains_key("operations"))
    {
        db["operations"] = serde_json::json!({});
    }
    Ok(db)
}

fn write_assistant(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_assistant_db(db).map_err(|error| (500, "CORRUPT_ASSISTANT", error))?;
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(ASSISTANT_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check assistant", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "assistant file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-assistant.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write assistant", error));
    }
    Ok(())
}

fn assistant_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db = load_assistant(data_dir)?;
    let notices = load_notices(data_dir)?;
    let mut visible = Vec::new();
    let mut hidden = 0usize;
    for draft in db["drafts"].as_array().into_iter().flatten() {
        let mut accessible = true;
        'claims: for claim in draft["claims"].as_array().into_iter().flatten() {
            for citation in claim["citations"].as_array().into_iter().flatten() {
                let notice_id = citation["source_notice_id"].as_str().unwrap_or("");
                let version = citation["version"].as_u64().unwrap_or(0);
                match notices["notices"].get(notice_id) {
                    Some(notice) if notice["version"].as_u64() == Some(version) => {}
                    _ => {
                        accessible = false;
                        break 'claims;
                    }
                }
            }
        }
        if accessible {
            visible.push(draft);
        } else {
            hidden += 1;
        }
    }
    Ok(serde_json::json!({
        "api_version": 1,
        "provider": null,
        "provider_state": "local_deterministic_core_assist",
        "capabilities": {
            "generate": true,
            "confirm": true,
            "publish_notice": true,
            "cleanup": true,
        },
        "drafts": visible,
        "hidden_drafts": hidden,
        "source_rule": "all citations must match current notice version; stale drafts are hidden without content",
    }))
}

fn notice_source_id(notice_id: &str) -> [u8; 16] {
    let digest = asend_core::files::blake3_32(notice_id.as_bytes());
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    id
}

type SourceLookup = HashMap<[u8; 16], (String, u64)>;
type AssistSourceSet = (Vec<asend_core::assist::Source>, SourceLookup);
type DraftSourceSet = (
    Vec<asend_core::assist::Source>,
    SourceLookup,
    Vec<asend_core::assist::Claim>,
);

struct AllowedSources {
    versions: HashMap<[u8; 16], u64>,
}

impl asend_core::assist::SourceAccess for AllowedSources {
    fn can_read(&self, source_id: [u8; 16], version: u64) -> bool {
        self.versions.get(&source_id) == Some(&version)
    }
}

fn build_sources_from_notices(
    notices: &serde_json::Value,
    notice_ids: &[String],
) -> Result<AssistSourceSet, ApiFailure> {
    if notice_ids.is_empty() || notice_ids.len() > 20 {
        return Err((
            400,
            "INVALID_ASSISTANT",
            "source_notice_ids must contain 1..=20 ids".to_string(),
        ));
    }
    let mut sources = Vec::new();
    let mut lookup = HashMap::new();
    for notice_id in notice_ids {
        let notice = notices["notices"].get(notice_id).ok_or_else(|| {
            (
                409,
                "SOURCE_CHANGED",
                "selected source notice is unavailable".to_string(),
            )
        })?;
        let version = notice["version"]
            .as_u64()
            .filter(|version| *version >= 1)
            .ok_or_else(|| (500, "CORRUPT_NOTICES", "notice version invalid".to_string()))?;
        let body = notice["body"]
            .as_str()
            .ok_or_else(|| (500, "CORRUPT_NOTICES", "notice body invalid".to_string()))?;
        let source_id = notice_source_id(notice_id);
        if source_id.iter().all(|byte| *byte == 0)
            || lookup
                .insert(source_id, (notice_id.clone(), version))
                .is_some()
        {
            return Err((
                400,
                "INVALID_ASSISTANT",
                "source id collision or zero".to_string(),
            ));
        }
        sources.push(asend_core::assist::Source {
            id: source_id,
            version,
            text: body.to_string(),
        });
    }
    Ok((sources, lookup))
}

fn sources_from_draft(
    draft: &serde_json::Value,
    notices: &serde_json::Value,
) -> Result<DraftSourceSet, ApiFailure> {
    let mut notice_ids = Vec::new();
    for claim in draft["claims"].as_array().into_iter().flatten() {
        for citation in claim["citations"].as_array().into_iter().flatten() {
            let notice_id = citation["source_notice_id"].as_str().ok_or_else(|| {
                (
                    500,
                    "CORRUPT_ASSISTANT",
                    "citation notice id missing".to_string(),
                )
            })?;
            let version = citation["version"].as_u64().ok_or_else(|| {
                (
                    500,
                    "CORRUPT_ASSISTANT",
                    "citation version missing".to_string(),
                )
            })?;
            let notice = notices["notices"].get(notice_id).ok_or_else(|| {
                (
                    409,
                    "SOURCE_CHANGED",
                    "citation source is no longer available".to_string(),
                )
            })?;
            if notice["version"].as_u64() != Some(version) {
                return Err((
                    409,
                    "SOURCE_CHANGED",
                    "citation source changed version".to_string(),
                ));
            }
            if !notice_ids.iter().any(|id| id == notice_id) {
                notice_ids.push(notice_id.to_string());
            }
        }
    }
    let (sources, lookup) = build_sources_from_notices(notices, &notice_ids)?;
    let mut claims = Vec::new();
    for claim in draft["claims"].as_array().into_iter().flatten() {
        let text = claim["text"]
            .as_str()
            .ok_or_else(|| (500, "CORRUPT_ASSISTANT", "claim text missing".to_string()))?
            .to_string();
        let mut citations = Vec::new();
        for citation in claim["citations"].as_array().into_iter().flatten() {
            let notice_id = citation["source_notice_id"].as_str().unwrap_or("");
            let version = citation["version"].as_u64().unwrap_or(0);
            let locator = citation["locator"].as_str().unwrap_or("").to_string();
            citations.push(asend_core::assist::Citation {
                source_id: notice_source_id(notice_id),
                version,
                locator,
            });
        }
        claims.push(asend_core::assist::Claim { text, citations });
    }
    Ok((sources, lookup, claims))
}

fn assistant_operation_replay(
    operation_id: &str,
    operation: &serde_json::Value,
) -> serde_json::Value {
    let kind = operation["kind"].as_str().unwrap_or("");
    let mut value = serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": kind,
        "draft_id": operation["draft_id"],
    });
    if kind == "publish_notice" {
        value["notice_id"] = operation["notice_id"].clone();
        value["version"] = operation["result_version"].clone();
    }
    value
}

fn parse_assistant_generate_body(
    body: &str,
) -> Result<(String, String, String, String, Vec<String>), ApiFailure> {
    const CODE: &str = "INVALID_ASSISTANT";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "draft_id",
            "kind",
            "audience",
            "source_notice_ids",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    let draft_id = req_str(object, "draft_id", CODE)?;
    if !valid_operation_id(operation_id) || !valid_operation_id(draft_id) {
        return Err((400, CODE, "invalid id".to_string()));
    }
    let kind = req_enum(object, "kind", &["summary", "announcement"], CODE)?;
    let audience = req_str(object, "audience", CODE)?;
    if audience.trim().is_empty() || audience.len() > 256 {
        return Err((400, CODE, "audience invalid".to_string()));
    }
    let raw_ids = object["source_notice_ids"]
        .as_array()
        .ok_or_else(|| (400, CODE, "source_notice_ids must be an array".to_string()))?;
    if !(1..=20).contains(&raw_ids.len()) {
        return Err((400, CODE, "source_notice_ids count invalid".to_string()));
    }
    let mut source_ids = Vec::new();
    for raw in raw_ids {
        let id = raw
            .as_str()
            .filter(|id| valid_notice_id(id))
            .ok_or_else(|| (400, CODE, "invalid source notice id".to_string()))?;
        if source_ids.iter().any(|existing| existing == id) {
            return Err((400, CODE, "duplicate source notice id".to_string()));
        }
        source_ids.push(id.to_string());
    }
    Ok((
        operation_id.to_string(),
        draft_id.to_string(),
        kind.to_string(),
        audience.to_string(),
        source_ids,
    ))
}
fn generate_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, draft_id, kind, audience, source_notice_ids) =
        parse_assistant_generate_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_assistant(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "generate"
            && existing["draft_id"] == draft_id
            && existing["request_kind"] == kind
            && existing["audience"] == audience
            && existing["source_notice_ids"] == serde_json::json!(source_notice_ids);
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(assistant_operation_replay(&operation_id, existing));
    }
    if db["drafts"]
        .as_array()
        .is_some_and(|drafts| drafts.iter().any(|draft| draft["draft_id"] == draft_id))
    {
        return Err((409, "DRAFT_EXISTS", "draft_id already exists".to_string()));
    }
    let notices = load_notices(&state.data_dir)?;
    let (sources, lookup) = build_sources_from_notices(&notices, &source_notice_ids)?;
    let versions: HashMap<[u8; 16], u64> = sources
        .iter()
        .map(|source| (source.id, source.version))
        .collect();
    let access = AllowedSources { versions };
    let core_kind = if kind == "summary" {
        asend_core::assist::DraftKind::Summary
    } else {
        asend_core::assist::DraftKind::Announcement
    };
    let generated = asend_core::assist::generate_draft(core_kind, &sources, &audience, &access)
        .map_err(|error| match error {
            asend_core::assist::AssistError::SourceUnavailable => (
                409,
                "SOURCE_CHANGED",
                "source notice unavailable".to_string(),
            ),
            other => (400, "INVALID_ASSISTANT", other.to_string()),
        })?;
    let mut claims = Vec::new();
    for claim in &generated.claims {
        let mut citations = Vec::new();
        for citation in &claim.citations {
            let (notice_id, version) = lookup.get(&citation.source_id).ok_or_else(|| {
                (
                    500,
                    "INVALID_ASSISTANT",
                    "missing source mapping".to_string(),
                )
            })?;
            citations.push(serde_json::json!({
                "source_notice_id": notice_id,
                "version": version,
                "locator": citation.locator,
            }));
        }
        claims.push(serde_json::json!({
            "text": claim.text,
            "citations": citations,
        }));
    }
    let timestamp = now_ms();
    let draft = serde_json::json!({
        "draft_id": draft_id,
        "kind": kind,
        "audience": audience,
        "claims": claims,
        "status": "draft",
        "updated_ms": timestamp,
    });
    let operation = serde_json::json!({
        "kind": "generate",
        "draft_id": draft_id,
        "request_kind": kind,
        "audience": audience,
        "source_notice_ids": source_notice_ids,
        "result_ms": timestamp,
    });
    let drafts = db["drafts"]
        .as_array_mut()
        .ok_or_else(|| (500, "CORRUPT_ASSISTANT", "drafts invalid".to_string()))?;
    drafts.push(draft);
    db["operations"][&operation_id] = operation;
    write_assistant(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "generate",
        "draft_id": draft_id,
        "requires_confirmation": true,
    }))
}

fn parse_assistant_action_body(
    body: &str,
    expected: &str,
) -> Result<(String, serde_json::Value), ApiFailure> {
    const CODE: &str = "INVALID_ASSISTANT";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    if expected == "confirm" {
        if !has_exact_keys(object, &["operation_id", "confirmed"])
            || object["confirmed"].as_bool() != Some(true)
        {
            return Err((
                400,
                "CONFIRMATION_REQUIRED",
                "explicit confirmed=true is required".to_string(),
            ));
        }
    } else {
        exact_body_keys(object, &["operation_id"], CODE)?;
    }
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    Ok((operation_id.to_string(), document))
}
fn confirm_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    let (operation_id, _) = parse_assistant_action_body(body, "confirm")?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_assistant(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "confirm" && existing["draft_id"] == draft_id;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(assistant_operation_replay(&operation_id, existing));
    }
    let notices = load_notices(&state.data_dir)?;
    let draft = db["drafts"]
        .as_array()
        .and_then(|drafts| drafts.iter().find(|draft| draft["draft_id"] == draft_id))
        .cloned()
        .ok_or_else(|| {
            (
                404,
                "DRAFT_NOT_FOUND",
                "assistant draft not found".to_string(),
            )
        })?;
    let (sources, _lookup, claims) = sources_from_draft(&draft, &notices)?;
    let versions: HashMap<[u8; 16], u64> = sources
        .iter()
        .map(|source| (source.id, source.version))
        .collect();
    let access = AllowedSources { versions };
    let core_kind = if draft["kind"] == "summary" {
        asend_core::assist::DraftKind::Summary
    } else {
        asend_core::assist::DraftKind::Announcement
    };
    let core_draft = asend_core::assist::AssistDraft {
        kind: core_kind,
        audience: draft["audience"].as_str().unwrap_or("").to_string(),
        claims,
        requires_confirmation: true,
    };
    asend_core::assist::confirm_draft(&core_draft, &sources, &access, true).map_err(|error| {
        match error {
            asend_core::assist::AssistError::SourceUnavailable => {
                (409, "SOURCE_CHANGED", "citation source changed".to_string())
            }
            asend_core::assist::AssistError::NotConfirmed => (
                400,
                "CONFIRMATION_REQUIRED",
                "confirmation required".to_string(),
            ),
            other => (400, "INVALID_ASSISTANT", other.to_string()),
        }
    })?;
    let timestamp = now_ms();
    let drafts = db["drafts"]
        .as_array_mut()
        .ok_or_else(|| (500, "CORRUPT_ASSISTANT", "drafts invalid".to_string()))?;
    let target = drafts
        .iter_mut()
        .find(|draft| draft["draft_id"] == draft_id)
        .ok_or_else(|| {
            (
                404,
                "DRAFT_NOT_FOUND",
                "assistant draft not found".to_string(),
            )
        })?;
    target["status"] = serde_json::json!("confirmed");
    target["updated_ms"] = serde_json::json!(timestamp);
    db["operations"][&operation_id] = serde_json::json!({
        "kind": "confirm",
        "draft_id": draft_id,
        "result_ms": timestamp,
    });
    write_assistant(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "confirm",
        "draft_id": draft_id,
    }))
}

fn publish_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    const CODE: &str = "INVALID_ASSISTANT";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["operation_id", "notice_id", "base_version"], CODE)?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let notice_id = req_str(object, "notice_id", CODE)?;
    if !valid_notice_id(notice_id) {
        return Err((400, CODE, "invalid notice_id".to_string()));
    }
    let base_version = req_u64(object, "base_version", CODE)?;
    let operation_id = operation_id.to_string();
    let notice_id = notice_id.to_string();
    recheck_write_permission(state, token, origin)?;
    let mut db = load_assistant(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "publish_notice"
            && existing["draft_id"] == draft_id
            && existing["notice_id"] == notice_id
            && existing["base_version"] == base_version;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(assistant_operation_replay(&operation_id, existing));
    }
    let draft = db["drafts"]
        .as_array()
        .and_then(|drafts| drafts.iter().find(|draft| draft["draft_id"] == draft_id))
        .cloned()
        .ok_or_else(|| {
            (
                404,
                "DRAFT_NOT_FOUND",
                "assistant draft not found".to_string(),
            )
        })?;
    if draft["status"] != "confirmed" {
        return Err((
            409,
            "NOT_CONFIRMED",
            "draft must be confirmed first".to_string(),
        ));
    }
    let notices = load_notices(&state.data_dir)?;
    let (_sources, _lookup, claims) = sources_from_draft(&draft, &notices)?;
    let notice_body = claims
        .iter()
        .map(|claim| claim.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    validate_notice_body(&notice_body).map_err(|error| (400, "INVALID_ASSISTANT", error))?;
    let assistant_notice_operation = format!("assistant-{operation_id}");
    if !valid_operation_id(&assistant_notice_operation) {
        return Err((
            400,
            "INVALID_ASSISTANT",
            "operation_id too long".to_string(),
        ));
    }
    let publish_body = serde_json::json!({
        "operation_id": assistant_notice_operation,
        "notice_id": notice_id,
        "base_version": base_version,
        "body": notice_body,
    })
    .to_string();
    let published = publish_notice(state, token, origin, &publish_body)?;
    let result_version = published["version"].as_u64().ok_or_else(|| {
        (
            500,
            "IO_ERROR",
            "publish result missing version".to_string(),
        )
    })?;
    let timestamp = now_ms();
    db["operations"][&operation_id] = serde_json::json!({
        "kind": "publish_notice",
        "draft_id": draft_id,
        "notice_id": notice_id,
        "base_version": base_version,
        "result_version": result_version,
        "result_ms": timestamp,
    });
    write_assistant(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "publish_notice",
        "draft_id": draft_id,
        "notice_id": notice_id,
        "version": result_version,
    }))
}

fn discard_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    let (operation_id, _) = parse_assistant_action_body(body, "discard")?;
    recheck_write_permission(state, token, origin)?;
    let mut db = load_assistant(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        let same = existing["kind"] == "cleanup" && existing["draft_id"] == draft_id;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(assistant_operation_replay(&operation_id, existing));
    }
    let mut removed = false;
    if let Some(drafts) = db["drafts"].as_array_mut() {
        let before = drafts.len();
        drafts.retain(|draft| draft["draft_id"] != draft_id);
        removed = drafts.len() != before;
    }
    if !removed {
        return Err((
            404,
            "DRAFT_NOT_FOUND",
            "assistant draft not found".to_string(),
        ));
    }
    let timestamp = now_ms();
    db["operations"][&operation_id] = serde_json::json!({
        "kind": "cleanup",
        "draft_id": draft_id,
        "result_ms": timestamp,
    });
    write_assistant(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "cleanup",
        "draft_id": draft_id,
    }))
}

fn flows_json() -> serde_json::Value {
    let flow = |local: bool, loopback: bool, missing: &[&str]| {
        serde_json::json!({
            "local_verified": local,
            "loopback_verified": loopback,
            "dual_machine_verified": false,
            "missing": missing,
        })
    };
    serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "flows": {
            "pairing": flow(true, true, &["dual_machine_platform"]),
            "send": flow(true, true, &["dual_machine_platform"]),
            "relay": flow(true, true, &["offline_retry", "dual_machine_platform"]),
            "files": flow(true, false, &["file_data_transfer_runtime", "dual_machine_platform"]),
            "group": flow(true, true, &["dual_machine_platform"]),
            "assistant": flow(true, false, &["real_model_provider", "cross_device_draft_sync"]),
            "hosting": flow(false, false, &["grant_model", "hosting_storage", "double_authorization"]),
            "recovery": flow(false, false, &["governance_replica", "file_source_health", "operator_views"]),
            "platform": flow(true, false, &["taskbar", "system_clipboard", "screen_reader_high_dpi"]),
        },
        "rules": {
            "preview_only": false,
            "does_not_claim_dual_machine": true,
        },
    })
}

fn devices_json() -> serde_json::Value {
    let unavailable = |missing: [&str; 3]| {
        serde_json::json!({
            "state": "unavailable",
            "reason_code": "NOT_IMPLEMENTED",
            "items": [],
            "missing": missing,
        })
    };
    serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "relay": unavailable([
            "relay_store",
            "target_confirmation",
            "dedup_loop_prevention",
        ]),
        "sync": unavailable([
            "sync_preferences",
            "authorized_device_rules",
            "expiry_and_dedup",
        ]),
        "capabilities": {
            "relay_send": false,
            "relay_receive": false,
            "clipboard_sync": false,
            "sync_preferences": false,
        },
    })
}

fn hosting_json() -> serde_json::Value {
    unavailable_projection(
        &[
            "grant_model",
            "hosting_storage",
            "double_authorization",
            "revocation_health_evidence",
        ],
        false,
    )
}

fn recovery_json() -> serde_json::Value {
    unavailable_projection(
        &[
            "governance_replica",
            "file_source_health",
            "operator_views",
            "drill_records",
        ],
        false,
    )
}

type PairingStart = (
    String,
    Option<SocketAddr>,
    Option<SocketAddr>,
    [u8; 16],
    [u8; 16],
);

fn parse_pairing_start(body: &str) -> Result<PairingStart, ApiFailure> {
    let document: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| (400, "INVALID_PAIRING", "body must be JSON".to_string()))?;
    let object = document
        .as_object()
        .ok_or_else(|| (400, "INVALID_PAIRING", "body must be an object".to_string()))?;
    let mode = object
        .get("mode")
        .and_then(|mode| mode.as_str())
        .filter(|mode| matches!(*mode, "listen" | "connect"))
        .ok_or_else(|| {
            (
                400,
                "INVALID_PAIRING",
                "mode must be listen or connect".to_string(),
            )
        })?;
    let domain = object
        .get("domain")
        .and_then(|value| value.as_str())
        .and_then(hex_field_16)
        .filter(|id| !id.iter().all(|byte| *byte == 0))
        .ok_or_else(|| (400, "INVALID_PAIRING", "invalid domain".to_string()))?;
    let peer = object
        .get("peer")
        .and_then(|value| value.as_str())
        .and_then(hex_field_16)
        .filter(|id| !id.iter().all(|byte| *byte == 0))
        .ok_or_else(|| (400, "INVALID_PAIRING", "invalid peer".to_string()))?;
    let listen = match object.get("listen") {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| {
                    (
                        400,
                        "INVALID_PAIRING",
                        "listen must be a string".to_string(),
                    )
                })?
                .parse::<SocketAddr>()
                .map_err(|_| (400, "INVALID_PAIRING", "invalid listen address".to_string()))?,
        ),
    };
    let addr = match object.get("addr") {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| (400, "INVALID_PAIRING", "addr must be a string".to_string()))?
                .parse::<SocketAddr>()
                .map_err(|_| (400, "INVALID_PAIRING", "invalid addr".to_string()))?,
        ),
    };
    if object.len() > 5 {
        return Err((400, "INVALID_PAIRING", "unexpected fields".to_string()));
    }
    match mode {
        "listen" if listen.is_some() && addr.is_none() => {
            Ok((mode.to_string(), listen, None, domain, peer))
        }
        "connect" if addr.is_some() && listen.is_none() => {
            Ok((mode.to_string(), None, addr, domain, peer))
        }
        _ => Err((
            400,
            "INVALID_PAIRING",
            "listen mode needs listen; connect mode needs addr".to_string(),
        )),
    }
}

fn valid_pairing_session_id(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

async fn pairing_start(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (mode, listen, addr, domain, peer) = parse_pairing_start(body)?;
    recheck_write_permission(state, token, origin)?;
    {
        let host = state.runtime.lock().await;
        if host.stop.is_some() {
            return Err((
                409,
                "RUNTIME_RUNNING",
                "stop runtime before pairing".to_string(),
            ));
        }
    }
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let now = SystemTime::now();
    let deadline = now + Duration::from_secs(120);
    let channel = if let Some(addr) = listen {
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|error| (400, "PAIRING_LISTEN", error.to_string()))?;
        let config = pairing_server_config(&identity, None, &[], PAIR_ALPN)
            .map_err(|error| (500, "PAIRING_CONFIG", error.to_string()))?;
        accept_pairing(
            &listener, config, &identity, domain, peer, None, deadline, now,
        )
        .await
    } else if let Some(addr) = addr {
        let config = pairing_client_config(&identity, None, &[], PAIR_ALPN)
            .map_err(|error| (500, "PAIRING_CONFIG", error.to_string()))?;
        connect_pairing(addr, config, &identity, domain, peer, None, deadline, now).await
    } else {
        return Err((400, "INVALID_PAIRING", "mode/address mismatch".to_string()));
    }
    .map_err(|error| (409, "PAIRING_FAILED", error.to_string()))?;
    let mut channel = channel;
    channel
        .start(SystemTime::now())
        .await
        .map_err(|error| (409, "PAIRING_FAILED", error.to_string()))?;
    let local_code = channel.session().local_pair_code();
    let remote_code = channel
        .remote_pair_code()
        .ok_or_else(|| (409, "PAIRING_FAILED", "remote code missing".to_string()))?;
    let remote_endpoint = channel
        .session()
        .remote_endpoint_id()
        .ok_or_else(|| (409, "PAIRING_FAILED", "remote endpoint missing".to_string()))?;
    let mut session_id_bytes = [0u8; 16];
    getrandom::fill(&mut session_id_bytes).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let session_id = hex(&session_id_bytes);
    let verification_code = channel.session().verification_code();
    state
        .pairing_sessions
        .lock()
        .await
        .insert(session_id.clone(), channel);
    Ok(serde_json::json!({
        "api_version": 1,
        "session_id": session_id,
        "mode": mode,
        "local_code": local_code,
        "remote_code_preview": remote_code,
        "verification_code": verification_code,
        "remote_endpoint_id": hex(&remote_endpoint),
        "state": "awaiting_confirmation",
        "requires_explicit_confirmation": true,
        "expires_window_secs": 120,
    }))
}

async fn pairing_confirm(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    session_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_pairing_session_id(session_id) {
        return Err((
            400,
            "INVALID_PAIRING_SESSION",
            "invalid session id".to_string(),
        ));
    }
    const CODE: &str = "INVALID_PAIRING";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["remote_code"], CODE)?;
    let remote_code = req_str(object, "remote_code", CODE)?;
    if remote_code.is_empty() || remote_code.len() > 200 {
        return Err((400, CODE, "remote_code invalid".to_string()));
    }
    let remote_code = remote_code.to_string();
    recheck_write_permission(state, token, origin)?;
    let host = state.runtime.lock().await;
    if host.stop.is_some() {
        return Err((
            409,
            "RUNTIME_RUNNING",
            "stop runtime before pairing".to_string(),
        ));
    }
    let mut channel = {
        let mut sessions = state.pairing_sessions.lock().await;
        sessions.remove(session_id).ok_or_else(|| {
            (
                404,
                "PAIRING_SESSION_NOT_FOUND",
                "pairing session not found".to_string(),
            )
        })?
    };
    let now = SystemTime::now();
    let outcome = match channel.confirm(Some(&remote_code), 1, now).await {
        Ok(outcome) => outcome,
        Err(error) => {
            return Err((409, "PAIRING_FAILED", error.to_string()));
        }
    };
    if outcome != PairingOutcome::Confirmed {
        return Err((
            409,
            "PAIRING_FAILED",
            format!("pairing outcome {outcome:?}"),
        ));
    }
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    channel
        .session()
        .register_pending_if_confirmed(&mut bindings, now, now + Duration::from_secs(300))
        .map_err(|error| (409, "PAIRING_FAILED", error.to_string()))?;
    let remote_endpoint = channel
        .session()
        .remote_endpoint_id()
        .ok_or_else(|| (409, "PAIRING_FAILED", "remote endpoint missing".to_string()))?;
    save_runtime_bindings(&state.data_dir, &bindings)?;
    drop(host);
    Ok(serde_json::json!({
        "api_version": 1,
        "session_id": session_id,
        "state": "confirmed",
        "remote_endpoint_id": hex(&remote_endpoint),
        "bindings": bindings.len(),
    }))
}

async fn pairing_cancel(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    session_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_pairing_session_id(session_id) {
        return Err((
            400,
            "INVALID_PAIRING_SESSION",
            "invalid session id".to_string(),
        ));
    }
    let document: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| (400, "INVALID_PAIRING", "body must be JSON".to_string()))?;
    let object = document
        .as_object()
        .ok_or_else(|| (400, "INVALID_PAIRING", "body must be an object".to_string()))?;
    if !object.is_empty() {
        return Err((
            400,
            "INVALID_PAIRING",
            "cancel body must be empty object".to_string(),
        ));
    }
    recheck_write_permission(state, token, origin)?;
    let mut channel = {
        let mut sessions = state.pairing_sessions.lock().await;
        sessions.remove(session_id).ok_or_else(|| {
            (
                404,
                "PAIRING_SESSION_NOT_FOUND",
                "pairing session not found".to_string(),
            )
        })?
    };
    let _ = channel.confirm(None, 2, SystemTime::now()).await;
    Ok(serde_json::json!({
        "api_version": 1,
        "session_id": session_id,
        "state": "cancelled",
    }))
}

fn validate_send_ops(db: &serde_json::Value) -> Result<(), String> {
    let root = db
        .as_object()
        .ok_or("send operations store must be an object")?;
    if !has_exact_keys(root, &["operations"]) {
        return Err("send operations store fields mismatch".to_string());
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("send operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("send operation id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("send operation must be an object")?;
        let ok = has_exact_keys(
            object,
            &[
                "message_id",
                "conversation_id",
                "request_hash",
                "state",
                "result",
                "endpoint_id",
                "result_ms",
            ],
        ) && hex_field(object, "message_id", 16)
            && hex_field(object, "conversation_id", 16)
            && object
                .get("request_hash")
                .and_then(|v| v.as_str())
                .is_some_and(|v| hex_string_len(v, 32))
            && object.get("state").and_then(|v| v.as_str()).is_some()
            && hex_field(object, "endpoint_id", 32)
            && object.contains_key("result")
            && u64_field(object, "result_ms");
        if !ok {
            return Err("send operation fields mismatch".to_string());
        }
        match &object["result"] {
            serde_json::Value::Null => {}
            value if value.as_u64().is_some_and(|result| result <= 4) => {}
            _ => return Err("send operation result invalid".to_string()),
        }
    }
    Ok(())
}
fn load_send_ops(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(SEND_FILE);
    if !path.exists() {
        return Ok(serde_json::json!({ "operations": {} }));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read send operations: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_SEND",
            "send operations file is not valid JSON".to_string(),
        )
    })?;
    validate_send_ops(&db).map_err(|error| (500, "CORRUPT_SEND", error))?;
    Ok(db)
}

fn write_send_ops(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_send_ops(db).map_err(|error| (500, "CORRUPT_SEND", error))?;
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(SEND_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check send operations", error))?
            .permissions()
            .readonly()
    {
        return Err((
            403,
            "DENIED",
            "send operations file is read-only".to_string(),
        ));
    }
    let temp = data_dir.join(".desktop-send.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write send operations", error));
    }
    Ok(())
}

type SendRequest = (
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

fn parse_send_body(body: &str) -> Result<SendRequest, ApiFailure> {
    const CODE: &str = "INVALID_SEND";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "local_domain",
            "local_peer",
            "conversation_id",
            "addr",
            "target_domain",
            "target_peer",
            "target_endpoint",
            "delivery",
            "text",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let local_domain = req_hex::<16>(object, "local_domain", CODE)?;
    let local_peer = req_hex::<16>(object, "local_peer", CODE)?;
    let conversation_id = req_hex::<16>(object, "conversation_id", CODE)?;
    if conversation_id.iter().all(|byte| *byte == 0) {
        return Err((400, CODE, "zero conversation_id".to_string()));
    }
    let target_domain = req_hex::<16>(object, "target_domain", CODE)?;
    let target_peer = req_hex::<16>(object, "target_peer", CODE)?;
    if [local_domain, local_peer, target_domain, target_peer]
        .iter()
        .any(|id| id.iter().all(|byte| *byte == 0))
    {
        return Err((400, CODE, "zero subject id".to_string()));
    }
    let addr = req_str(object, "addr", CODE)?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid addr".to_string()))?;
    let target_endpoint = req_hex::<32>(object, "target_endpoint", CODE)?;
    let delivery = req_u64(object, "delivery", CODE)?;
    if !(1..=3).contains(&delivery) {
        return Err((400, CODE, "delivery must be 1..=3".to_string()));
    }
    let text = req_str(object, "text", CODE)?;
    if text.trim().is_empty() || text.len() > 4096 {
        return Err((400, CODE, "text must be 1..=4096 bytes".to_string()));
    }
    Ok((
        operation_id.to_string(),
        local_domain,
        local_peer,
        conversation_id,
        addr,
        target_domain,
        target_peer,
        target_endpoint,
        delivery as u32,
        text.to_string(),
    ))
}
#[derive(Clone)]
struct GroupMemberInput {
    domain: [u8; 16],
    peer: [u8; 16],
    endpoint: [u8; 32],
    addr: SocketAddr,
    key: [u8; 16],
}

type GroupSendRequest = (
    String,
    [u8; 16],
    [u8; 16],
    [u8; 16],
    Vec<GroupMemberInput>,
    String,
);

fn validate_group_ops(db: &serde_json::Value) -> Result<(), String> {
    let root = db
        .as_object()
        .ok_or("group operations store must be an object")?;
    if !has_exact_keys(root, &["operations"]) {
        return Err("group operations store fields mismatch".to_string());
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("group operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("group operation id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("group operation must be an object")?;
        let ok = has_exact_keys(
            object,
            &[
                "message_id",
                "conversation_id",
                "request_hash",
                "delivered",
                "offline",
                "failed",
                "result_ms",
            ],
        ) && hex_field(object, "message_id", 16)
            && hex_field(object, "conversation_id", 16)
            && object
                .get("request_hash")
                .and_then(|v| v.as_str())
                .is_some_and(|v| hex_string_len(v, 32))
            && u64_field(object, "delivered")
            && u64_field(object, "offline")
            && u64_field(object, "failed")
            && u64_field(object, "result_ms");
        if !ok {
            return Err("group operation fields mismatch".to_string());
        }
    }
    Ok(())
}

fn load_group_ops(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(GROUP_FILE);
    if !path.exists() {
        return Ok(serde_json::json!({ "operations": {} }));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read group operations: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_GROUP",
            "group operations file is not valid JSON".to_string(),
        )
    })?;
    validate_group_ops(&db).map_err(|error| (500, "CORRUPT_GROUP", error))?;
    Ok(db)
}

fn write_group_ops(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_group_ops(db).map_err(|error| (500, "CORRUPT_GROUP", error))?;
    let temp = data_dir.join(".desktop-group.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, data_dir.join(GROUP_FILE))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write group operations", error));
    }
    Ok(())
}

fn parse_group_send_body(body: &str) -> Result<GroupSendRequest, ApiFailure> {
    const CODE: &str = "INVALID_GROUP";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "local_domain",
            "local_peer",
            "conversation_id",
            "members",
            "text",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let local_domain = req_hex::<16>(object, "local_domain", CODE)?;
    let local_peer = req_hex::<16>(object, "local_peer", CODE)?;
    let conversation_id = req_hex::<16>(object, "conversation_id", CODE)?;
    if local_domain.iter().all(|v| *v == 0)
        || local_peer.iter().all(|v| *v == 0)
        || conversation_id.iter().all(|v| *v == 0)
    {
        return Err((400, CODE, "zero local subject or conversation".to_string()));
    }
    let text = req_str(object, "text", CODE)?;
    if text.trim().is_empty() || text.len() > 4096 {
        return Err((400, CODE, "text must be 1..=4096 bytes".to_string()));
    }
    let raw_members = object["members"]
        .as_array()
        .ok_or_else(|| (400, CODE, "members must be an array".to_string()))?;
    if !(1..=32).contains(&raw_members.len()) {
        return Err((400, CODE, "members must contain 1..=32 entries".to_string()));
    }
    let mut members = Vec::new();
    for raw in raw_members {
        let member = object_body(raw, CODE)?;
        exact_body_keys(member, &["domain", "peer", "endpoint", "addr", "key"], CODE)?;
        let domain = req_hex::<16>(member, "domain", CODE)?;
        let peer = req_hex::<16>(member, "peer", CODE)?;
        let endpoint = req_hex::<32>(member, "endpoint", CODE)?;
        let key = req_hex::<16>(member, "key", CODE)?;
        if domain.iter().all(|v| *v == 0)
            || peer.iter().all(|v| *v == 0)
            || key.iter().all(|v| *v == 0)
        {
            return Err((400, CODE, "zero member subject or key".to_string()));
        }
        let addr = req_str(member, "addr", CODE)?
            .parse::<SocketAddr>()
            .map_err(|_| (400, CODE, "invalid member addr".to_string()))?;
        members.push(GroupMemberInput {
            domain,
            peer,
            endpoint,
            addr,
            key,
        });
    }
    Ok((
        operation_id.to_string(),
        local_domain,
        local_peer,
        conversation_id,
        members,
        text.to_string(),
    ))
}

async fn send_group(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, local_domain, local_peer, conversation_id, member_inputs, text) =
        parse_group_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let _guard = state.send_lock.lock().await;
    let request_hash = hex(&asend_core::files::blake3_32(
        format!(
            "{}:{}:{}:{}:{}",
            hex(&local_domain),
            hex(&local_peer),
            hex(&conversation_id),
            text.len(),
            text
        )
        .as_bytes(),
    ));
    let mut ops = load_group_ops(&state.data_dir)?;
    if let Some(existing) = ops["operations"].get(&operation_id) {
        if existing["request_hash"] != request_hash {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "message_id": existing["message_id"],
            "conversation_id": existing["conversation_id"],
            "delivered": existing["delivered"],
            "offline": existing["offline"],
            "failed": existing["failed"],
        }));
    }
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    let now = SystemTime::now();
    let sender = Subject::new(local_domain, local_peer);
    let mut group_members = vec![GroupMember::new(sender, identity.endpoint_id())];
    let mut addresses = HashMap::new();
    let mut keys = GroupEndpointKeys::default();
    for input in &member_inputs {
        let subject = Subject::new(input.domain, input.peer);
        if subject == sender {
            return Err((
                400,
                "INVALID_GROUP",
                "member cannot duplicate local sender".to_string(),
            ));
        }
        match bindings.validate_business_identity(input.domain, input.peer, input.endpoint, now) {
            Ok(BindingState::Active) => {}
            _ => {
                return Err((
                    403,
                    "NOT_TRUSTED",
                    "group member is not an active binding".to_string(),
                ))
            }
        }
        group_members.push(GroupMember::new(subject, input.endpoint));
        addresses.insert(subject, input.addr);
        keys.insert(subject, input.key)
            .map_err(|error| (400, "INVALID_GROUP", error.to_string()))?;
    }
    let group = FixedGroup::new(conversation_id, group_members)
        .map_err(|error| (400, "INVALID_GROUP", error.to_string()))?;
    let message_id = deterministic_id(format!("group:{operation_id}").as_bytes(), 5);
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let created_ms = member_inputs
        .iter()
        .find_map(|input| {
            store
                .delivery_created_ms(
                    sender,
                    Subject::new(input.domain, input.peer),
                    input.endpoint,
                    &message_id,
                )
                .ok()
                .flatten()
        })
        .unwrap_or_else(now_ms);
    let template = Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: sender.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: text.into_bytes(),
        created_ms,
        ttl_seconds: 60,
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
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load);
    let policy = ProviderPolicy::default();
    let config = BusinessConfig::new(
        local_domain,
        local_peer,
        &["durable_receipt", "envelope", "group_v1"],
        &[],
        65_536,
    )
    .map_err(|error| (400, "INVALID_GROUP", error.to_string()))?;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        dispatch_fixed_group_scheduled(
            &policy,
            &identity,
            &config,
            &group,
            sender,
            &template,
            &addresses,
            &mut bindings,
            &store,
            64,
            now,
            &scheduler,
            &keys,
        ),
    )
    .await
    .map_err(|_| (409, "GROUP_FAILED", "GROUP_TIMEOUT".to_string()))?
    .map_err(|error| (409, "GROUP_FAILED", error.to_string()))?;
    let message_id_hex = hex(&message_id);
    let conversation_id_hex = hex(&conversation_id);
    let delivered = result.delivered.len() as u64;
    let offline = result.offline.len() as u64;
    let failed = result.failed.len() as u64;
    ops["operations"][&operation_id] = serde_json::json!({
        "message_id": message_id_hex,
        "conversation_id": conversation_id_hex,
        "request_hash": request_hash,
        "delivered": delivered,
        "offline": offline,
        "failed": failed,
        "result_ms": now_ms(),
    });
    write_group_ops(&state.data_dir, &ops)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "message_id": message_id_hex,
        "conversation_id": conversation_id_hex,
        "delivered": delivered,
        "offline": offline,
        "failed": failed,
    }))
}

fn deterministic_id(seed: &[u8], nonzero_fallback: u8) -> [u8; 16] {
    let digest = asend_core::files::blake3_32(seed);
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    if id.iter().all(|byte| *byte == 0) {
        id = [nonzero_fallback; 16];
    }
    id
}

fn send_response(
    operation_id: &str,
    message_id: &str,
    conversation_id: &str,
    state: &str,
    result: Option<u32>,
    endpoint_id: &str,
) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "message_id": message_id,
        "conversation_id": conversation_id,
        "state": state,
        "result": result,
        "endpoint_id": endpoint_id,
    })
}

type CreateConversationRequest = (String, [u8; 16], [u8; 16], [u8; 16], [u8; 16], [u8; 32]);

fn parse_create_conversation_body(body: &str) -> Result<CreateConversationRequest, ApiFailure> {
    const CODE: &str = "INVALID_CONVERSATION";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "local_domain",
            "local_peer",
            "target_domain",
            "target_peer",
            "target_endpoint",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let local_domain = req_hex::<16>(object, "local_domain", CODE)?;
    let local_peer = req_hex::<16>(object, "local_peer", CODE)?;
    let target_domain = req_hex::<16>(object, "target_domain", CODE)?;
    let target_peer = req_hex::<16>(object, "target_peer", CODE)?;
    let target_endpoint = req_hex::<32>(object, "target_endpoint", CODE)?;
    if [local_domain, local_peer, target_domain, target_peer]
        .iter()
        .any(|id| id.iter().all(|byte| *byte == 0))
        || target_endpoint.iter().all(|byte| *byte == 0)
    {
        return Err((400, CODE, "zero subject or endpoint id".to_string()));
    }
    if local_domain == target_domain && local_peer == target_peer {
        return Err((
            400,
            CODE,
            "local and target subject must differ".to_string(),
        ));
    }
    Ok((
        operation_id.to_string(),
        local_domain,
        local_peer,
        target_domain,
        target_peer,
        target_endpoint,
    ))
}

async fn create_conversation(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, local_domain, local_peer, target_domain, target_peer, target_endpoint) =
        parse_create_conversation_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let bindings = load_runtime_bindings(&state.data_dir)?;
    match bindings.validate_business_identity(
        target_domain,
        target_peer,
        target_endpoint,
        SystemTime::now(),
    ) {
        Ok(BindingState::Active) => {}
        _ => {
            return Err((
                403,
                "NOT_TRUSTED",
                "target endpoint is not an active binding".to_string(),
            ));
        }
    }
    let db = state.data_dir.join("messages.db");
    let store = MessageStore::open(&db).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let summary = store
        .create_direct_conversation(
            Subject::new(local_domain, local_peer),
            Subject::new(target_domain, target_peer),
            &operation_id,
            now_ms(),
        )
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationConflict => {
                (409, "OPERATION_CONFLICT", error.to_string())
            }
            other => (400, "INVALID_CONVERSATION", other.to_string()),
        })?;
    let contacts = contacts::load(&state.data_dir)?;
    let mut value = conversation_summary_json(&summary, &contacts);
    value["api_version"] = serde_json::json!(1);
    value["status"] = serde_json::json!("created");
    Ok(value)
}

async fn send_message(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (
        operation_id,
        local_domain,
        local_peer,
        conversation_id,
        addr,
        target_domain,
        target_peer,
        target_endpoint,
        delivery,
        text,
    ) = parse_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let _send_guard = state.send_lock.lock().await;
    let request_hash = hex(&asend_core::files::blake3_32(
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
            hex(&local_domain),
            hex(&local_peer),
            hex(&conversation_id),
            addr,
            hex(&target_domain),
            hex(&target_peer),
            hex(&target_endpoint),
            delivery,
            text.len(),
            text
        )
        .as_bytes(),
    ));
    let mut ops = load_send_ops(&state.data_dir)?;
    if let Some(existing) = ops["operations"].get(&operation_id) {
        if existing["request_hash"] != request_hash {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(send_response(
            &operation_id,
            existing["message_id"].as_str().unwrap_or(""),
            existing["conversation_id"].as_str().unwrap_or(""),
            existing["state"].as_str().unwrap_or("Unknown"),
            existing["result"].as_u64().map(|value| value as u32),
            existing["endpoint_id"].as_str().unwrap_or(""),
        ));
    }
    {
        let status = state.runtime_status.lock().await;
        if status.running {
            let matches = status.domain_id.as_deref() == Some(hex(&local_domain).as_str())
                && status.peer_id.as_deref() == Some(hex(&local_peer).as_str());
            if !matches {
                return Err((
                    409,
                    "RUNTIME_SUBJECT_MISMATCH",
                    "running runtime uses a different local subject".to_string(),
                ));
            }
        }
    }
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    let now = SystemTime::now();
    match bindings.validate_business_identity(target_domain, target_peer, target_endpoint, now) {
        Ok(BindingState::Active) => {}
        _ => {
            return Err((
                403,
                "NOT_TRUSTED",
                "target endpoint is not an active binding".to_string(),
            ));
        }
    }
    let message_id = deterministic_id(operation_id.as_bytes(), 1);
    let sender = Subject::new(local_domain, local_peer);
    let target = Subject::new(target_domain, target_peer);
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    store
        .validate_direct_conversation(conversation_id, sender, target)
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationNotFound => {
                (404, "CONVERSATION_NOT_FOUND", error.to_string())
            }
            asend_core::storage::StorageError::ConversationConflict => {
                (409, "CONVERSATION_CONFLICT", error.to_string())
            }
            other => (400, "INVALID_SEND", other.to_string()),
        })?;
    let created_ms_ts = store
        .delivery_created_ms(sender, target, target_endpoint, &message_id)
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?
        .unwrap_or_else(now_ms);
    let envelope = Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: text.into_bytes(),
        created_ms: created_ms_ts,
        ttl_seconds: 60,
        delivery,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    store
        .prepare_outbound(sender, target, target_endpoint, &envelope, created_ms_ts)
        .map_err(|error| (400, "INVALID_SEND", error.to_string()))?;
    let config = BusinessConfig::new(
        local_domain,
        local_peer,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .map_err(|error| (400, "INVALID_SEND", error.to_string()))?;
    let revoked = bindings.revoked().to_vec();
    let policy = ProviderPolicy::default();
    let mut outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        send_envelope(
            SendContext {
                addr,
                policy: &policy,
                identity: &identity,
                config: &config,
                peer_pin: target_endpoint,
                revoked: &revoked,
                bindings: &mut bindings,
                store: &store,
                sender,
                target,
                target_endpoint,
                now,
            },
            &envelope,
        ),
    )
    .await;
    if matches!(
        outcome,
        Ok(Err(asend_core::node::NodeSendError::Connect(_)))
    ) {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        outcome = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            send_envelope(
                SendContext {
                    addr,
                    policy: &policy,
                    identity: &identity,
                    config: &config,
                    peer_pin: target_endpoint,
                    revoked: &revoked,
                    bindings: &mut bindings,
                    store: &store,
                    sender,
                    target,
                    target_endpoint,
                    now,
                },
                &envelope,
            ),
        )
        .await;
    }
    let outcome = outcome
        .map_err(|_| (409, "SEND_FAILED", "SEND_TIMEOUT".to_string()))?
        .map_err(|error| (409, "SEND_FAILED", error.to_string()))?;
    let message_id_hex = hex(&message_id);
    let conversation_id_hex = hex(&conversation_id);
    let state_text = format!("{:?}", outcome.state);
    let endpoint_id_hex = hex(&outcome.endpoint_id);
    ops["operations"][&operation_id] = serde_json::json!({
        "message_id": message_id_hex,
        "conversation_id": conversation_id_hex,
        "request_hash": request_hash,
        "state": state_text,
        "result": outcome.result,
        "endpoint_id": endpoint_id_hex,
        "result_ms": now_ms(),
    });
    write_send_ops(&state.data_dir, &ops)?;
    Ok(send_response(
        &operation_id,
        &message_id_hex,
        &conversation_id_hex,
        &state_text,
        outcome.result,
        &endpoint_id_hex,
    ))
}

fn default_relay_db() -> serde_json::Value {
    serde_json::json!({ "records": {}, "operations": {} })
}

fn validate_relay_db(db: &serde_json::Value) -> Result<(), String> {
    let root = db.as_object().ok_or("relay store must be an object")?;
    if root.len() != 2 || !root.contains_key("records") || !root.contains_key("operations") {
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
    let operations = root["operations"]
        .as_object()
        .ok_or("relay operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("relay operation id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("relay operation must be an object")?;
        const KEYS: [&str; 3] = ["message_id", "request_hash", "result_ms"];
        if !has_exact_keys(object, &KEYS)
            || !hex_field(object, "message_id", 16)
            || !object
                .get("request_hash")
                .and_then(|value| value.as_str())
                .is_some_and(|value| hex_string_len(value, 32))
            || !u64_field(object, "result_ms")
        {
            return Err("relay operation fields mismatch".to_string());
        }
    }
    Ok(())
}

fn load_relay_db(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(RELAY_FILE);
    if !path.exists() {
        return Ok(default_relay_db());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read relay: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_RELAY",
            "relay file is not valid JSON".to_string(),
        )
    })?;
    validate_relay_db(&db).map_err(|error| (500, "CORRUPT_RELAY", error))?;
    Ok(db)
}

fn write_relay_db(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_relay_db(db).map_err(|error| (500, "CORRUPT_RELAY", error))?;
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(RELAY_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check relay", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "relay file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-relay.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write relay", error));
    }
    Ok(())
}

fn relay_record_view(message_id: &str, record: &serde_json::Value) -> serde_json::Value {
    let mut value = record.clone();
    value["message_id"] = serde_json::json!(message_id);
    let expired = record["expires_at_ms"]
        .as_u64()
        .is_some_and(|expires| expires <= now_ms());
    if expired && record["state"] == "pending_confirmation" {
        value["state"] = serde_json::json!("expired");
    }
    value["expired"] = serde_json::json!(expired);
    value["requires_explicit_action"] = serde_json::json!(
        record["direction"] == "incoming" && record["state"] == "pending_confirmation" && !expired
    );
    value
}

fn relay_list_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db = load_relay_db(data_dir)?;
    let mut records: Vec<(&String, &serde_json::Value)> = db["records"]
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
    let items: Vec<serde_json::Value> = records
        .iter()
        .map(|(id, record)| relay_record_view(id, record))
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "records": items,
        "counts": {
            "incoming_pending": items.iter().filter(|r| r["requires_explicit_action"] == true).count(),
            "total": items.len(),
        },
        "rules": {
            "auto_copy": false,
            "auto_execute": false,
            "auto_open_link": false,
        },
    }))
}

fn record_incoming_relay(
    data_dir: &Path,
    kind: &str,
    text: &str,
    message_id: [u8; 16],
    conversation_id: [u8; 16],
    origin: Subject,
    timestamp: u64,
) -> Result<(), ApiFailure> {
    if text.len() > 4096 || text.trim().is_empty() {
        return Ok(());
    }
    let mut db = load_relay_db(data_dir)?;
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
        "expires_at_ms": timestamp.saturating_add(300_000),
        "failed_reason": null,
    });
    write_relay_db(data_dir, &db)
}

async fn relay_send(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_RELAY";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "local_domain",
            "local_peer",
            "addr",
            "target_domain",
            "target_peer",
            "target_endpoint",
            "delivery",
            "relay_kind",
            "text",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let local_domain = req_hex::<16>(object, "local_domain", CODE)?;
    let local_peer = req_hex::<16>(object, "local_peer", CODE)?;
    let target_domain = req_hex::<16>(object, "target_domain", CODE)?;
    let target_peer = req_hex::<16>(object, "target_peer", CODE)?;
    if [local_domain, local_peer, target_domain, target_peer]
        .iter()
        .any(|id| id.iter().all(|byte| *byte == 0))
    {
        return Err((400, CODE, "zero subject id".to_string()));
    }
    let addr = req_str(object, "addr", CODE)?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid addr".to_string()))?;
    let target_endpoint = req_hex::<32>(object, "target_endpoint", CODE)?;
    let delivery = req_u64(object, "delivery", CODE)?;
    if !(1..=3).contains(&delivery) {
        return Err((400, CODE, "delivery must be 1..=3".to_string()));
    }
    let relay_kind = req_enum(object, "relay_kind", &["text", "link", "command"], CODE)?;
    let text = req_str(object, "text", CODE)?;
    if text.trim().is_empty() || text.len() > 4096 {
        return Err((400, CODE, "text must be 1..=4096 bytes".to_string()));
    }
    let operation_id = operation_id.to_string();
    let relay_kind = relay_kind.to_string();
    let text = text.to_string();
    let delivery = delivery as u32;
    recheck_write_permission(state, token, origin)?;
    let _guard = state.relay_lock.lock().await;
    let request_hash = hex(&asend_core::files::blake3_32(
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
            hex(&local_domain),
            hex(&local_peer),
            addr,
            hex(&target_domain),
            hex(&target_peer),
            hex(&target_endpoint),
            delivery,
            relay_kind,
            text.len(),
            text
        )
        .as_bytes(),
    ));
    let mut db = load_relay_db(&state.data_dir)?;
    if let Some(existing) = db["operations"].get(&operation_id) {
        if existing["request_hash"] != request_hash {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        let message_id = existing["message_id"].as_str().unwrap_or("").to_string();
        let record = db["records"]
            .get(&message_id)
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        return Ok(serde_json::json!({
            "api_version": 1, "operation_id": operation_id,
            "status": "applied", "record": relay_record_view(&message_id, &record),
        }));
    }
    {
        let status = state.runtime_status.lock().await;
        if status.running {
            let ok = status.domain_id.as_deref() == Some(hex(&local_domain).as_str())
                && status.peer_id.as_deref() == Some(hex(&local_peer).as_str());
            if !ok {
                return Err((
                    409,
                    "RUNTIME_SUBJECT_MISMATCH",
                    "running runtime uses different local subject".to_string(),
                ));
            }
        }
    }
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    let now = SystemTime::now();
    match bindings.validate_business_identity(target_domain, target_peer, target_endpoint, now) {
        Ok(BindingState::Active) => {}
        _ => {
            return Err((
                403,
                "NOT_TRUSTED",
                "target endpoint is not an active binding".to_string(),
            ))
        }
    }
    let message_id = deterministic_id(format!("relay:{operation_id}").as_bytes(), 3);
    let message_id_hex = hex(&message_id);
    let created = db["records"]
        .get(&message_id_hex)
        .and_then(|record| record["created_ms"].as_u64())
        .unwrap_or_else(now_ms);
    let conversation_id = deterministic_id(format!("relay-conv:{operation_id}").as_bytes(), 4);
    let sender = Subject::new(local_domain, local_peer);
    let target = Subject::new(target_domain, target_peer);
    let envelope = Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: format!("{RELAY_CONTENT_PREFIX}{relay_kind}"),
        content: text.clone().into_bytes(),
        created_ms: created,
        ttl_seconds: 60,
        delivery,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    store
        .prepare_outbound(sender, target, target_endpoint, &envelope, created)
        .map_err(|error| (400, "INVALID_RELAY", error.to_string()))?;
    let config = BusinessConfig::new(
        local_domain,
        local_peer,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .map_err(|error| (400, "INVALID_RELAY", error.to_string()))?;
    let revoked = bindings.revoked().to_vec();
    let policy = ProviderPolicy::default();
    let mut outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        send_envelope(
            SendContext {
                addr,
                policy: &policy,
                identity: &identity,
                config: &config,
                peer_pin: target_endpoint,
                revoked: &revoked,
                bindings: &mut bindings,
                store: &store,
                sender,
                target,
                target_endpoint,
                now,
            },
            &envelope,
        ),
    )
    .await;
    if matches!(
        outcome,
        Ok(Err(asend_core::node::NodeSendError::Connect(_)))
    ) {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        outcome = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            send_envelope(
                SendContext {
                    addr,
                    policy: &policy,
                    identity: &identity,
                    config: &config,
                    peer_pin: target_endpoint,
                    revoked: &revoked,
                    bindings: &mut bindings,
                    store: &store,
                    sender,
                    target,
                    target_endpoint,
                    now,
                },
                &envelope,
            ),
        )
        .await;
    }
    let (state_text, failed_reason) = match outcome {
        Ok(Ok(outcome)) => (
            match outcome.state {
                asend_core::storage::DeliveryState::LocalWrite => "sent",
                asend_core::storage::DeliveryState::Accepted => "accepted",
                asend_core::storage::DeliveryState::Delivered => "delivered",
                _ => "sent",
            },
            None,
        ),
        Ok(Err(error)) => {
            let reason = match error {
                asend_core::node::NodeSendError::Connect(_) => "CONNECT_FAILED",
                asend_core::node::NodeSendError::Send(_) => "SEND_FAILED",
                asend_core::node::NodeSendError::Receipt(_) => "RECEIPT_FAILED",
                asend_core::node::NodeSendError::Store(_) => "STORE_FAILED",
            };
            ("failed", Some(reason))
        }
        Err(_) => ("failed", Some("TIMEOUT")),
    };
    let record = serde_json::json!({
        "direction": "outgoing",
        "relay_kind": relay_kind,
        "text": text,
        "state": state_text,
        "confirmation": "none",
        "peer_domain": hex(&target_domain),
        "peer_peer": hex(&target_peer),
        "endpoint_id": hex(&target_endpoint),
        "conversation_id": hex(&conversation_id),
        "created_ms": created,
        "updated_ms": now_ms(),
        "executable": false,
        "expires_at_ms": null,
        "failed_reason": failed_reason,
    });
    db["records"][&message_id_hex] = record;
    if failed_reason.is_none() {
        db["operations"][&operation_id] = serde_json::json!({
            "message_id": message_id_hex,
            "request_hash": request_hash,
            "result_ms": now_ms(),
        });
    }
    write_relay_db(&state.data_dir, &db)?;
    if failed_reason.is_some() {
        return Err((
            409,
            "RELAY_FAILED",
            "relay delivery failed; record marked failed".to_string(),
        ));
    }
    Ok(serde_json::json!({
        "api_version": 1, "operation_id": operation_id, "status": "applied",
        "record": relay_record_view(&message_id_hex, &db["records"][&message_id_hex]),
    }))
}

fn validate_relay_settings(db: &serde_json::Value) -> Result<(), String> {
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
fn default_relay_settings() -> serde_json::Value {
    serde_json::json!({
        "revision": 0,
        "settings": { "mode": "manual", "authorized_endpoints": [], "expires_at_ms": null },
    })
}

fn load_relay_settings(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(RELAY_SETTINGS_FILE);
    if !path.exists() {
        return Ok(default_relay_settings());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read relay settings: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_RELAY_SETTINGS",
            "relay settings file is not valid JSON".to_string(),
        )
    })?;
    validate_relay_settings(&db).map_err(|error| (500, "CORRUPT_RELAY_SETTINGS", error))?;
    Ok(db)
}

fn write_relay_settings(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_relay_settings(db).map_err(|error| (500, "CORRUPT_RELAY_SETTINGS", error))?;
    let temp = data_dir.join(".desktop-relay-settings.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, data_dir.join(RELAY_SETTINGS_FILE))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write relay settings", error));
    }
    Ok(())
}

fn relay_settings_view(db: &serde_json::Value) -> serde_json::Value {
    let mode = db["settings"]["mode"].as_str().unwrap_or("manual");
    let expired = db["settings"]["expires_at_ms"]
        .as_u64()
        .is_some_and(|expires| expires <= now_ms());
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

async fn relay_settings_get(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    Ok(relay_settings_view(&load_relay_settings(data_dir)?))
}

async fn relay_settings_update(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_RELAY_SETTINGS";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "base_revision",
            "mode",
            "authorized_endpoints",
            "expires_at_ms",
        ],
        CODE,
    )?;
    let base_revision = req_u64(object, "base_revision", CODE)?;
    let mode = req_enum(object, "mode", &["manual", "quick", "auto"], CODE)?;
    let raw = object["authorized_endpoints"]
        .as_array()
        .ok_or_else(|| (400, CODE, "authorized_endpoints invalid".to_string()))?;
    if raw.len() > 100 {
        return Err((400, CODE, "too many endpoints".to_string()));
    }
    let mut endpoints = Vec::new();
    for endpoint in raw {
        let endpoint = endpoint
            .as_str()
            .filter(|value| hex_string_len(value, 32))
            .ok_or_else(|| (400, CODE, "endpoint invalid".to_string()))?
            .to_string();
        if endpoints.contains(&endpoint) {
            return Err((400, CODE, "duplicate endpoint".to_string()));
        }
        endpoints.push(endpoint);
    }
    endpoints.sort();
    if mode == "auto" && endpoints.is_empty() {
        return Err((
            400,
            CODE,
            "auto mode requires authorized endpoints".to_string(),
        ));
    }
    let expires_at_ms = match &object["expires_at_ms"] {
        serde_json::Value::Null => None,
        _ => {
            let value = req_u64(object, "expires_at_ms", CODE)?;
            if value == 0 {
                return Err((400, CODE, "expires_at_ms invalid".to_string()));
            }
            Some(value)
        }
    };
    recheck_write_permission(state, token, origin)?;
    let _guard = state.relay_lock.lock().await;
    let mut db = load_relay_settings(&state.data_dir)?;
    let current = db["revision"].as_u64().unwrap_or(0);
    let next_settings = serde_json::json!({"mode": mode, "authorized_endpoints": endpoints, "expires_at_ms": expires_at_ms});
    let same = db["settings"] == next_settings;
    if base_revision > current || (base_revision < current && !same) {
        return Err((
            409,
            "VERSION_CONFLICT",
            "relay settings changed; reload first".to_string(),
        ));
    }
    if same {
        return Ok(relay_settings_view(&db));
    }
    let next_revision = current + 1;
    db["revision"] = serde_json::json!(next_revision);
    db["settings"] = next_settings;
    write_relay_settings(&state.data_dir, &db)?;
    Ok(relay_settings_view(&db))
}

async fn relay_clear(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let document: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| (400, "INVALID_RELAY", "body must be JSON".to_string()))?;
    let object = document
        .as_object()
        .ok_or_else(|| (400, "INVALID_RELAY", "body must be an object".to_string()))?;
    if !object.is_empty() {
        return Err((
            400,
            "INVALID_RELAY",
            "clear body must be empty object".to_string(),
        ));
    }
    recheck_write_permission(state, token, origin)?;
    let _guard = state.relay_lock.lock().await;
    let mut db = load_relay_db(&state.data_dir)?;
    let cleared = db["records"].as_object().map(|r| r.len()).unwrap_or(0);
    db["records"] = serde_json::json!({});
    write_relay_db(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "cleared": cleared,
        "peer_content_preserved": true,
    }))
}

async fn relay_action(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    message_id: &str,
    action: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if decode_hex_exact(message_id, 16).is_none() {
        return Err((400, "INVALID_RELAY", "invalid message_id".to_string()));
    }
    recheck_write_permission(state, token, origin)?;
    let _guard = state.relay_lock.lock().await;
    let mut db = load_relay_db(&state.data_dir)?;
    let Some(record) = db["records"].get(message_id).cloned() else {
        return Err((404, "RELAY_NOT_FOUND", "relay record not found".to_string()));
    };
    if record["direction"] != "incoming" {
        return Err((
            409,
            "INVALID_RELAY_STATE",
            "only incoming relay can be copied or ignored".to_string(),
        ));
    }
    if record["state"] == "copied" || record["state"] == "ignored" {
        if (action == "copy" && record["state"] == "copied")
            || (action == "ignore" && record["state"] == "ignored")
        {
            return Ok(serde_json::json!({
                "api_version": 1, "message_id": message_id, "state": record["state"],
                "record": relay_record_view(message_id, &record),
            }));
        }
        return Err((
            409,
            "INVALID_RELAY_STATE",
            "relay already confirmed".to_string(),
        ));
    }
    if record["state"] == "expired"
        || (record["state"] == "pending_confirmation"
            && record["expires_at_ms"]
                .as_u64()
                .is_some_and(|expires| expires <= now_ms()))
    {
        if record["state"] == "pending_confirmation" {
            db["records"][message_id]["state"] = serde_json::json!("expired");
            db["records"][message_id]["updated_ms"] = serde_json::json!(now_ms());
            write_relay_db(&state.data_dir, &db)?;
        }
        return Err((
            409,
            "RELAY_EXPIRED",
            "relay confirmation window expired".to_string(),
        ));
    }
    if record["state"] != "pending_confirmation" {
        return Err((
            409,
            "INVALID_RELAY_STATE",
            "relay is not pending confirmation".to_string(),
        ));
    }
    let new_state = if action == "copy" {
        "copied"
    } else {
        "ignored"
    };
    db["records"][message_id]["state"] = serde_json::json!(new_state);
    db["records"][message_id]["confirmation"] = serde_json::json!(new_state);
    db["records"][message_id]["updated_ms"] = serde_json::json!(now_ms());
    write_relay_db(&state.data_dir, &db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "message_id": message_id,
        "state": new_state,
        "record": relay_record_view(message_id, &db["records"][message_id]),
    }))
}

fn pair_code_json(code: &PairCode) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "valid": true,
        "code": code.format(),
        "domain_id": hex(&code.domain_id),
        "peer_id": hex(&code.peer_id),
        "endpoint_id": hex(&code.spki_sha256),
        "nonce": hex(&code.nonce),
        "requires_remote_code_verification": true,
        "network_pairing": false,
    })
}

fn parse_pair_code_strict(text: &str) -> Result<PairCode, ApiFailure> {
    let code = PairCode::parse(text.trim()).map_err(|_| {
        (
            400,
            "INVALID_PAIR_CODE",
            "malformed pairing code".to_string(),
        )
    })?;
    if code.domain_id.iter().all(|byte| *byte == 0)
        || code.peer_id.iter().all(|byte| *byte == 0)
        || code.spki_sha256.iter().all(|byte| *byte == 0)
        || code.nonce.iter().all(|byte| *byte == 0)
    {
        return Err((
            400,
            "INVALID_PAIR_CODE",
            "pairing code contains zero field".to_string(),
        ));
    }
    Ok(code)
}

fn connect_preview(
    token: &str,
    state: &ServerState,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !token_matches(&state.token, token) {
        return Err((
            401,
            "UNAUTHORIZED",
            "missing or invalid session token".to_string(),
        ));
    }
    const CODE: &str = "INVALID_PAIR_CODE";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["code"], CODE)?;
    let text = req_str(object, "code", CODE)?;
    let code = parse_pair_code_strict(text)?;
    let mut value = pair_code_json(&code);
    value["preview_only"] = serde_json::json!(true);
    Ok(value)
}

fn connect_invite(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_PAIRING_INVITE";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["domain", "peer"], CODE)?;
    let domain = req_hex::<16>(object, "domain", CODE)?;
    let peer = req_hex::<16>(object, "peer", CODE)?;
    if domain.iter().all(|byte| *byte == 0) || peer.iter().all(|byte| *byte == 0) {
        return Err((400, CODE, "domain/peer must be non-zero".to_string()));
    }
    recheck_write_permission(state, token, origin)?;
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    if nonce.iter().all(|byte| *byte == 0) {
        nonce[0] = 1;
    }
    let code = PairCode {
        domain_id: domain,
        peer_id: peer,
        spki_sha256: identity.endpoint_id(),
        nonce,
    };
    let mut value = pair_code_json(&code);
    value["preview_only"] = serde_json::json!(true);
    value["expires_window_secs"] = serde_json::json!(120);
    Ok(value)
}

fn hex_field_16(value: &str) -> Option<[u8; 16]> {
    decode_hex_exact(value, 16)?.try_into().ok()
}

fn load_runtime_bindings(data_dir: &Path) -> Result<BindingStore, ApiFailure> {
    let path = data_dir.join("bindings.json");
    if !path.exists() {
        return Ok(BindingStore::new());
    }
    BindingStore::load(&path).map_err(|error| (500, "CORRUPT_BINDINGS", error.to_string()))
}

fn save_runtime_bindings(data_dir: &Path, bindings: &BindingStore) -> Result<(), ApiFailure> {
    bindings
        .save(&data_dir.join("bindings.json"))
        .map_err(|error| (500, "IO_ERROR", format!("save bindings: {error}")))
}

fn binding_counts(bindings: &BindingStore) -> (usize, usize) {
    let trusted = bindings.entries(SystemTime::now()).len();
    (trusted, bindings.revoked().len())
}

async fn runtime_info(state: &ServerState) -> Result<serde_json::Value, ApiFailure> {
    let status = state.runtime_status.lock().await.clone();
    let bindings = load_runtime_bindings(&state.data_dir)?;
    let (trusted, revoked) = binding_counts(&bindings);
    let identity_present =
        state.data_dir.join("cert.der").exists() && state.data_dir.join("key.pk8").exists();
    Ok(serde_json::json!({
        "api_version": 1,
        "state": if status.running { "running" } else { "stopped" },
        "running": status.running,
        "listen_addr": status.listen_addr,
        "data_listen_addr": status.data_listen_addr,
        "endpoint_id": status.endpoint_id,
        "domain_id": status.domain_id,
        "peer_id": status.peer_id,
        "started_ms": status.started_ms,
        "last_error": status.last_error,
        "identity_present": identity_present,
        "bindings": { "trusted": trusted, "revoked": revoked },
        "capabilities": {
            "start": true,
            "stop": true,
            "trust": true,
            "revoke": true,
            "listen": true,
            "shutdown": true,
            "file_receive": true,
            "resource_references": true,
        },
    }))
}

struct RuntimeStartRequest {
    listen: SocketAddr,
    data_listen: Option<SocketAddr>,
    discover_listen: Option<SocketAddr>,
    domain: [u8; 16],
    peer: [u8; 16],
}

fn parse_runtime_start(body: &str) -> Result<RuntimeStartRequest, ApiFailure> {
    const CODE: &str = "INVALID_RUNTIME";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys_optional(
        object,
        &["listen", "domain", "peer"],
        &["data_listen", "discover_listen"],
        CODE,
    )?;
    let listen = req_str(object, "listen", CODE)?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid listen address".to_string()))?;
    let data_listen = match object.get("data_listen") {
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| (400, CODE, "invalid data_listen address".to_string()))?
                .parse::<SocketAddr>()
                .map_err(|_| (400, CODE, "invalid data_listen address".to_string()))?,
        ),
        None => None,
    };
    let discover_listen = match object.get("discover_listen") {
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| (400, CODE, "invalid discover_listen address".to_string()))?
                .parse::<SocketAddr>()
                .map_err(|_| (400, CODE, "invalid discover_listen address".to_string()))?,
        ),
        None => None,
    };
    let domain = req_hex::<16>(object, "domain", CODE)?;
    let peer = req_hex::<16>(object, "peer", CODE)?;
    if domain.iter().all(|byte| *byte == 0) || peer.iter().all(|byte| *byte == 0) {
        return Err((400, CODE, "domain/peer must be non-zero".to_string()));
    }
    Ok(RuntimeStartRequest {
        listen,
        data_listen,
        discover_listen,
        domain,
        peer,
    })
}
async fn runtime_start(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let RuntimeStartRequest {
        listen,
        data_listen: data_bind,
        discover_listen,
        domain,
        peer,
    } = parse_runtime_start(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut host = state.runtime.lock().await;
    if host.stop.is_some() {
        return Err((
            409,
            "RUNTIME_RUNNING",
            "node runtime is already running".to_string(),
        ));
    }
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map(std::sync::Arc::new)
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let config = BusinessConfig::new(
        domain,
        peer,
        &[
            "durable_receipt",
            "envelope",
            "file_v1",
            "group_v1",
            "resource_ref_v1",
            "route_epoch",
        ],
        &[],
        65_536,
    )
    .map_err(|error| (400, "INVALID_RUNTIME", error.to_string()))?;
    let bindings = load_runtime_bindings(&state.data_dir)?;
    let bindings_path = state.data_dir.join("bindings.json");
    let runtime_config = RuntimeConfig::default();
    let mut runtime = NodeRuntime::start(runtime_config.clone())
        .map_err(|error| (500, "RUNTIME_START", error.to_string()))?;
    let local_addr = match runtime.listen(listen).await {
        Ok(addr) => addr,
        Err(error) => {
            let _ = runtime.shutdown(SystemTime::now()).await;
            return Err((400, "RUNTIME_LISTEN", error.to_string()));
        }
    };
    let data_bind = match data_bind {
        Some(addr) => {
            if discover_listen.is_some() && addr.port() != local_addr.port().saturating_add(1) {
                let _ = runtime.shutdown(SystemTime::now()).await;
                return Err((
                    400,
                    "RUNTIME_LISTEN",
                    "discover mode requires data port = control port + 1".to_string(),
                ));
            }
            addr
        }
        None if discover_listen.is_some() => {
            let Some(port) = local_addr.port().checked_add(1) else {
                let _ = runtime.shutdown(SystemTime::now()).await;
                return Err((
                    400,
                    "RUNTIME_LISTEN",
                    "control port has no adjacent data port".to_string(),
                ));
            };
            SocketAddr::new(local_addr.ip(), port)
        }
        None => SocketAddr::new(listen.ip(), 0),
    };
    let data_listener = match TcpListener::bind(data_bind).await {
        Ok(listener) => listener,
        Err(error) => {
            let _ = runtime.shutdown(SystemTime::now()).await;
            return Err((400, "RUNTIME_LISTEN", format!("data listener: {error}")));
        }
    };
    let data_listen_addr = data_listener
        .local_addr()
        .map_err(|error| (500, "RUNTIME_LISTEN", error.to_string()))?;
    let discovery_socket = match discover_listen {
        Some(addr) => match tokio::net::UdpSocket::bind(addr).await {
            Ok(socket) => Some(socket),
            Err(error) => {
                let _ = runtime.shutdown(SystemTime::now()).await;
                return Err((
                    400,
                    "RUNTIME_LISTEN",
                    format!("discovery listener: {error}"),
                ));
            }
        },
        None => None,
    };
    let files_manager = FileManager::open(
        &state.data_dir.join("files.sqlite"),
        &state.data_dir.join("files"),
    )
    .map(Arc::new)
    .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let endpoint_id = hex(&identity.endpoint_id());
    let local_endpoint = identity.endpoint_id();
    let identity = Arc::new(identity);
    let local_subject = Subject::new(domain, peer);
    let (stop_tx, stop_rx) = watch::channel(false);
    let status = Arc::clone(&state.runtime_status);
    let runtime_data_dir = state.data_dir.clone();
    let runtime_relay_lock = Arc::clone(&state.relay_lock);
    let started_ms = now_ms();
    {
        let mut current = status.lock().await;
        *current = RuntimeStatus {
            running: true,
            listen_addr: Some(local_addr.to_string()),
            data_listen_addr: Some(data_listen_addr.to_string()),
            endpoint_id: Some(endpoint_id.clone()),
            domain_id: Some(hex(&domain)),
            peer_id: Some(hex(&peer)),
            started_ms: Some(started_ms),
            last_error: None,
        };
    }
    let discovery_task = if let Some(socket) = discovery_socket {
        let mut hint = [0u8; 16];
        hint.copy_from_slice(&local_endpoint[..16]);
        let mut responder = DiscoveryResponder::new(hint, local_addr.port(), Some("asend-desktop"))
            .map_err(|error| (500, "RUNTIME_START", error.to_string()))?;
        let mut discovery_stop = stop_rx.clone();
        Some(tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = discovery_stop.changed() => {
                        if changed.is_err() || *discovery_stop.borrow() {
                            break;
                        }
                    }
                    result = responder.respond_once(&socket, SystemTime::now()) => {
                        if result.is_err() {
                            tokio::task::yield_now().await;
                        }
                    }
                }
            }
        }))
    } else {
        None
    };
    let _discovery_task = discovery_task;
    let task = tokio::spawn(run_runtime_host(
        runtime,
        identity,
        config,
        store,
        files_manager,
        bindings,
        bindings_path,
        stop_rx,
        local_subject,
        local_endpoint,
        status,
        runtime_data_dir,
        runtime_relay_lock,
        Arc::new(data_listener),
    ));
    host.stop = Some(stop_tx);
    host.task = Some(task);
    drop(host);
    runtime_info(state).await
}

async fn runtime_stop(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let document: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| (400, "INVALID_RUNTIME", "body must be JSON".to_string()))?;
    let object = document
        .as_object()
        .ok_or_else(|| (400, "INVALID_RUNTIME", "body must be an object".to_string()))?;
    if !object.is_empty() {
        return Err((
            400,
            "INVALID_RUNTIME",
            "stop body must be empty object".to_string(),
        ));
    }
    recheck_write_permission(state, token, origin)?;
    let (stop, task) = {
        let mut host = state.runtime.lock().await;
        (host.stop.take(), host.task.take())
    };
    if let Some(stop) = stop {
        let _ = stop.send(true);
    }
    if let Some(mut task) = task {
        if tokio::time::timeout(Duration::from_secs(10), &mut task)
            .await
            .is_err()
        {
            task.abort();
            let _ = task.await;
            let mut status = state.runtime_status.lock().await;
            status.running = false;
            status.listen_addr = None;
            status.last_error = Some("shutdown timeout; runtime aborted".to_string());
        }
    }
    let mut host = state.runtime.lock().await;
    host.stop = None;
    host.task = None;
    drop(host);
    runtime_info(state).await
}

type RuntimeTrust = ([u8; 16], [u8; 16], [u8; 32]);

fn parse_runtime_trust(body: &str) -> Result<RuntimeTrust, ApiFailure> {
    const CODE: &str = "INVALID_RUNTIME";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["domain", "peer", "endpoint"], CODE)?;
    Ok((
        req_hex::<16>(object, "domain", CODE)?,
        req_hex::<16>(object, "peer", CODE)?,
        req_hex::<32>(object, "endpoint", CODE)?,
    ))
}
async fn runtime_trust(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (domain, peer, endpoint) = parse_runtime_trust(body)?;
    recheck_write_permission(state, token, origin)?;
    let _host = state.runtime.lock().await;
    if _host.stop.is_some() {
        return Err((
            409,
            "RUNTIME_RUNNING",
            "stop runtime before changing bindings".to_string(),
        ));
    }
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    let now = SystemTime::now();
    let deadline = now + Duration::from_secs(3600);
    bindings
        .register_pending(domain, peer, endpoint, now, deadline)
        .and_then(|_| bindings.activate_after_agree(endpoint, now, true))
        .map_err(|error| (400, "INVALID_RUNTIME", error.to_string()))?;
    save_runtime_bindings(&state.data_dir, &bindings)?;
    let (trusted, revoked) = binding_counts(&bindings);
    Ok(serde_json::json!({
        "api_version": 1,
        "trusted": trusted,
        "revoked": revoked,
    }))
}

async fn runtime_revoke(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_RUNTIME";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["endpoint"], CODE)?;
    let endpoint = req_hex::<32>(object, "endpoint", CODE)?;
    recheck_write_permission(state, token, origin)?;
    let _host = state.runtime.lock().await;
    if _host.stop.is_some() {
        return Err((
            409,
            "RUNTIME_RUNNING",
            "stop runtime before changing bindings".to_string(),
        ));
    }
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    bindings.revoke(endpoint);
    save_runtime_bindings(&state.data_dir, &bindings)?;
    let (trusted, revoked) = binding_counts(&bindings);
    Ok(serde_json::json!({
        "api_version": 1,
        "trusted": trusted,
        "revoked": revoked,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn run_runtime_host(
    runtime: NodeRuntime,
    identity: Arc<asend_core::identity::EndpointIdentity>,
    config: BusinessConfig,
    store: Arc<MessageStore>,
    files: Arc<FileManager>,
    mut bindings: BindingStore,
    bindings_path: PathBuf,
    stop: watch::Receiver<bool>,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    status: Arc<TokioMutex<RuntimeStatus>>,
    data_dir: PathBuf,
    relay_lock: Arc<TokioMutex<()>>,
    data_listener: Arc<TcpListener>,
) {
    let policy = ProviderPolicy::default();
    let timeout = runtime.config().shutdown_timeout;
    let mut connections = JoinSet::new();
    let mut last_error = None;
    loop {
        while let Some(finished) = connections.try_join_next() {
            if let Err(error) = finished {
                if !error.is_cancelled() {
                    last_error = Some(error.to_string());
                }
            }
        }
        let revoked = bindings.revoked().to_vec();
        let mut stop_rx = stop.clone();
        tokio::select! {
            _ = stop_rx.changed() => break,
            result = runtime.accept_one(
                &policy,
                identity.as_ref(),
                &config,
                None,
                &revoked,
                &mut bindings,
                SystemTime::now(),
            ) => match result {
                Ok(connection) => {
                    let hello = connection.peer_hello();
                    let origin = match (
                        hello.domain_id.as_slice().try_into(),
                        hello.peer_id.as_slice().try_into(),
                    ) {
                        (Ok(domain), Ok(peer)) => Subject::new(domain, peer),
                        _ => {
                            last_error = Some("invalid peer subject".to_string());
                            continue;
                        }
                    };
                    connections.spawn(serve_runtime_connection(
                        connection,
                        stop.clone(),
                        store.clone(),
                        IdentityAndFiles {
                            identity: Arc::clone(&identity),
                            files: Arc::clone(&files),
                            data_listener: Arc::clone(&data_listener),
                        },
                        local_subject,
                        local_endpoint,
                        origin,
                        data_dir.clone(),
                        Arc::clone(&relay_lock),
                        revoked.clone(),
                    ));
                }
                Err(asend_core::business::BusinessError::HandshakeTimeout) => continue,
                Err(error) => {
                    last_error = Some(error.to_string());
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
    }
    let drain = async { while connections.join_next().await.is_some() {} };
    if tokio::time::timeout(timeout, drain).await.is_err() {
        connections.abort_all();
        while connections.join_next().await.is_some() {}
    }
    let _ = bindings.save(&bindings_path);
    let _ = runtime.shutdown(SystemTime::now()).await;
    let mut current = status.lock().await;
    current.running = false;
    current.listen_addr = None;
    current.data_listen_addr = None;
    current.last_error = last_error;
}

struct IdentityAndFiles {
    identity: Arc<asend_core::identity::EndpointIdentity>,
    files: Arc<FileManager>,
    data_listener: Arc<TcpListener>,
}

#[allow(clippy::too_many_arguments)]
async fn serve_runtime_connection(
    mut connection: BusinessConnection,
    mut shutdown: watch::Receiver<bool>,
    store: Arc<MessageStore>,
    runtime_files: IdentityAndFiles,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    origin: Subject,
    data_dir: PathBuf,
    relay_lock: Arc<TokioMutex<()>>,
    revoked: Vec<[u8; 32]>,
) {
    connection.set_read_timeout(Duration::from_secs(30));
    loop {
        let received = tokio::select! {
            _ = shutdown.changed() => break,
            message = connection.receive() => message,
        };
        let message = match received {
            Ok(message) => message,
            Err(_) => break,
        };
        let current_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        if let Message::Offer(offer) = message {
            let load = Arc::new(LoadControl::new(8));
            let peer_pin = connection.peer_endpoint_id();
            if let Err(error) = receive_file_transfer_from_offer(
                &mut connection,
                offer,
                runtime_files.data_listener.as_ref(),
                runtime_files.identity.as_ref(),
                Some(peer_pin),
                runtime_files.files.as_ref(),
                local_subject,
                current_ms,
                &revoked,
                load,
                local_subject,
            )
            .await
            {
                eprintln!("asend-desktop file receive failed: {error}");
            }
            break;
        }
        let relay_candidate = match &message {
            Message::Envelope(envelope)
                if envelope.content_type.starts_with(RELAY_CONTENT_PREFIX) =>
            {
                let kind = envelope
                    .content_type
                    .strip_prefix(RELAY_CONTENT_PREFIX)
                    .unwrap_or("text");
                let text = String::from_utf8(envelope.content.clone()).ok();
                let message_id = envelope.message_id.as_slice().try_into().ok();
                let conversation_id = envelope.conversation_id.as_slice().try_into().ok();
                Some((kind.to_string(), text, message_id, conversation_id))
            }
            _ => None,
        };
        let outcome = handle_message(
            &mut connection,
            message,
            &store,
            local_subject,
            local_endpoint,
            origin,
            current_ms,
        )
        .await;
        match outcome {
            Ok(NodeSessionEvent::Envelope {
                resource_reference, ..
            }) => {
                if let Some(reference) = resource_reference {
                    let files_db = data_dir.join("files.sqlite");
                    if let Ok(manager) = FileManager::open(&files_db, &data_dir.join("files")) {
                        if let Err(error) = manager.associate_conversation(
                            reference.transfer_id,
                            reference.conversation_id,
                        ) {
                            eprintln!("asend-desktop file association failed: {error}");
                        }
                    }
                }
                if let Some((kind, Some(text), Some(message_id), Some(conversation_id))) =
                    relay_candidate
                {
                    if matches!(kind.as_str(), "text" | "link" | "command") {
                        let _guard = relay_lock.lock().await;
                        let _ = record_incoming_relay(
                            &data_dir,
                            &kind,
                            &text,
                            message_id,
                            conversation_id,
                            origin,
                            current_ms,
                        );
                    }
                }
            }
            Ok(NodeSessionEvent::Unsupported(_)) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
}

fn projection_json(value: &serde_json::Value) -> String {
    respond(
        "200 OK",
        "application/json; charset=utf-8",
        &value.to_string(),
    )
}

fn decode_hex_exact(value: &str, bytes: usize) -> Option<Vec<u8>> {
    if value.len() != bytes * 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    for chunk in value.as_bytes().chunks(2) {
        let pair = std::str::from_utf8(chunk).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
    }
    Some(out)
}

fn valid_inbox_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn default_inbox_db() -> serde_json::Value {
    serde_json::json!({ "read_messages": [], "drafts": [], "operations": {} })
}

fn validate_inbox_db(db: &serde_json::Value) -> Result<(), String> {
    let root = db.as_object().ok_or("inbox store must be an object")?;
    if !has_exact_keys(root, &["read_messages", "drafts", "operations"]) {
        return Err("inbox store fields mismatch".to_string());
    }
    let read = root["read_messages"]
        .as_array()
        .ok_or("read_messages must be an array")?;
    if read.iter().any(|id| {
        id.as_str()
            .is_none_or(|text| decode_hex_exact(text, 16).is_none())
    }) {
        return Err("read message id must be 32 hex chars".to_string());
    }
    let drafts = root["drafts"].as_array().ok_or("drafts must be an array")?;
    for draft in drafts {
        let object = draft.as_object().ok_or("draft must be an object")?;
        if !has_exact_keys(
            object,
            &["draft_id", "conversation_id", "text", "updated_ms"],
        ) {
            return Err("draft fields mismatch".to_string());
        }
        let text_valid = object
            .get("text")
            .and_then(|value| value.as_str())
            .is_some_and(|text| !text.trim().is_empty() && text.len() <= MAX_NOTICE_BODY);
        if !object["draft_id"].as_str().is_some_and(valid_inbox_id)
            || !hex_field(object, "conversation_id", 16)
            || !text_valid
            || !u64_field(object, "updated_ms")
        {
            return Err("draft fields invalid".to_string());
        }
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("inbox operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("inbox operation id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("inbox operation must be an object")?;
        let ok = has_exact_keys(
            object,
            &["kind", "conversation_id", "message_ids", "result_ms"],
        ) && object.get("kind").and_then(|v| v.as_str()) == Some("read")
            && hex_field(object, "conversation_id", 16)
            && u64_field(object, "result_ms")
            && object
                .get("message_ids")
                .and_then(|v| v.as_array())
                .is_some_and(|ids| {
                    ids.iter()
                        .all(|id| id.as_str().is_some_and(|text| hex_string_len(text, 16)))
                });
        if !ok {
            return Err("inbox operation fields mismatch".to_string());
        }
    }
    Ok(())
}
fn load_inbox(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(INBOX_FILE);
    if !path.exists() {
        return Ok(default_inbox_db());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read inbox: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_INBOX",
            "inbox file is not valid JSON".to_string(),
        )
    })?;
    validate_inbox_db(&db).map_err(|error| (500, "CORRUPT_INBOX", error))?;
    Ok(db)
}

fn write_inbox(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(INBOX_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check inbox", error))?
            .permissions()
            .readonly()
    {
        return Err((403, "DENIED", "inbox file is read-only".to_string()));
    }
    let temp = data_dir.join(".desktop-inbox.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write inbox", error));
    }
    Ok(())
}

fn parse_inbox_filter(query: &str) -> Result<String, ApiFailure> {
    let mut filter = "all".to_string();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "filter" {
            if !matches!(value, "all" | "unread" | "devices") {
                return Err((
                    400,
                    "INVALID_FILTER",
                    "filter must be all, unread or devices".to_string(),
                ));
            }
            filter = value.to_string();
        }
    }
    Ok(filter)
}

fn conversation_summary_json(
    summary: &asend_core::storage::ConversationSummary,
    contacts: &contacts::Contacts,
) -> serde_json::Value {
    let participants: Vec<serde_json::Value> = summary
        .participants
        .iter()
        .map(|subject| participant_summary_json(subject, contacts))
        .collect();
    let last_message = summary.last_message_id.map(|id| {
        serde_json::json!({
            "message_id": hex(&id),
            "content_type": summary.last_content_type,
            "preview": serde_json::Value::Null,
            "delivery": summary.last_delivery,
            "created_ms": summary.last_created_ms,
        })
    });
    serde_json::json!({
        "conversation_id": hex(&summary.conversation_id),
        "kind": summary.kind,
        "title": null,
        "name_trusted": false,
        "participants": participants,
        "message_count": summary.message_count,
        "unread_count": summary.unread_count,
        "last_created_ms": summary.last_created_ms,
        "last_message": last_message,
    })
}

fn participant_summary_json(subject: &Subject, contacts: &contacts::Contacts) -> serde_json::Value {
    let (display_name, initials, seed) = contacts::profile(contacts, subject);
    serde_json::json!({
        "domain_id": hex(&subject.domain_id),
        "peer_id": hex(&subject.peer_id),
        "display_name": display_name,
        "name_trusted": false,
        "avatar": {"kind": "generated", "initials": initials, "seed": seed},
    })
}

fn draft_json(draft: &ConversationDraft) -> serde_json::Value {
    serde_json::json!({
        "draft_id": draft.draft_id,
        "conversation_id": hex(&draft.conversation_id),
        "text": draft.text,
        "updated_ms": draft.updated_ms,
    })
}

fn put_conversation_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    path: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_DRAFT";
    let conversation_hex = path
        .strip_prefix("/api/v1/conversations/")
        .and_then(|value| value.strip_suffix("/draft"))
        .ok_or_else(|| (404, "NOT_FOUND", "unknown path".to_string()))?;
    let conversation_id: [u8; 16] = decode_hex_exact(conversation_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            (
                400,
                "INVALID_CONVERSATION",
                "invalid conversation_id".to_string(),
            )
        })?;
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["text"], CODE)?;
    let text = req_str(object, "text", CODE)?;
    if text.len() > 4096 {
        return Err((400, CODE, "draft text must be <=4096 bytes".to_string()));
    }
    recheck_write_permission(state, token, origin)?;
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let draft = store
        .set_conversation_draft(conversation_id, text, now_ms())
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationNotFound => {
                (404, "CONVERSATION_NOT_FOUND", error.to_string())
            }
            asend_core::storage::StorageError::QuotaExceeded => {
                (400, CODE, "draft text must be <=4096 bytes".to_string())
            }
            other => (500, "DB_ERROR", other.to_string()),
        })?;
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation_id": hex(&conversation_id),
        "status": "saved",
        "draft": draft.as_ref().map(draft_json),
    }))
}

fn inbox_json(data_dir: &Path, filter: &str) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store = MessageStore::open(&db).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let all = store
        .list_conversations(false)
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let total_messages: u64 = all.iter().map(|item| item.message_count).sum();
    let unread_messages: u64 = all.iter().map(|item| item.unread_count).sum();
    let contacts = contacts::load(data_dir)?;
    let conversations: Vec<serde_json::Value> = all
        .iter()
        .filter(|item| match filter {
            "unread" => item.unread_count > 0,
            "devices" => item.kind == "direct",
            _ => true,
        })
        .map(|item| conversation_summary_json(item, &contacts))
        .collect();
    let drafts: Vec<serde_json::Value> = store
        .list_conversation_drafts()
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?
        .iter()
        .map(draft_json)
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "filters": {
            "available": ["all", "unread", "devices"],
            "unavailable": ["contacts", "groups", "assistant"],
        },
        "counts": {
            "conversations": conversations.len(),
            "total_messages": total_messages,
            "unread_messages": unread_messages,
        },
        "conversations": conversations,
        "drafts": drafts,
        "draft_source": "messages.db",
    }))
}

fn conversation_detail_json(
    data_dir: &Path,
    conversation_id: [u8; 16],
    contacts: &contacts::Contacts,
) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store = MessageStore::open(&db).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let summary = store
        .conversation(conversation_id)
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?
        .ok_or_else(|| {
            (
                404,
                "CONVERSATION_NOT_FOUND",
                "conversation not found".to_string(),
            )
        })?;
    let conversation_hex = hex(&conversation_id);
    let bindings = load_runtime_bindings(data_dir)?;
    let entries = bindings.entries(SystemTime::now());
    let participants: Vec<serde_json::Value> = summary
        .participants
        .iter()
        .map(|subject| {
            let domain_id = hex(&subject.domain_id);
            let peer_id = hex(&subject.peer_id);
            let (display_name, initials, seed) = contacts::profile(contacts, subject);
            let endpoints: Vec<serde_json::Value> = entries
                .iter()
                .filter(|entry| {
                    entry.domain_id == subject.domain_id && entry.peer_id == subject.peer_id
                })
                .map(|entry| {
                    let state = if entry.expired {
                        "Expired"
                    } else {
                        match entry.state {
                            asend_core::pairing::BindingState::Pending => "Pending",
                            asend_core::pairing::BindingState::Active => "Active",
                        }
                    };
                    serde_json::json!({
                        "endpoint_id": hex(&entry.endpoint_id),
                        "state": state,
                        "expired": entry.expired,
                    })
                })
                .collect();
            serde_json::json!({
                "domain_id": domain_id,
                "peer_id": peer_id,
                "display_name": display_name,
                "name_trusted": false,
                "avatar": {"kind": "generated", "initials": initials, "seed": seed},
                "endpoints": endpoints,
            })
        })
        .collect();
    let rules_db = load_members(data_dir)?;
    let group_rules = rules_db["groups"].get(&conversation_hex);
    let member_rules = group_rules.and_then(|group| group["members"].as_object());
    let now = now_ms();
    let members: Vec<serde_json::Value> = store
        .load_group(conversation_id)
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?
        .map(|group| {
            group
                .members
                .into_iter()
                .map(|member| {
                    let key = format!(
                        "{}:{}",
                        hex(&member.subject.domain_id),
                        hex(&member.subject.peer_id)
                    );
                    let rule = member_rules.and_then(|rules| rules.get(&key));
                    let effective = member_effective(rule, member.revoked, now);
                    serde_json::json!({
                        "domain_id": hex(&member.subject.domain_id),
                        "peer_id": hex(&member.subject.peer_id),
                        "endpoint_id": hex(&member.endpoint_id),
                        "revoked": member.revoked,
                        "effective": effective["effective"],
                        "reason": effective["reason"],
                        "expired": effective["expired"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let notices_db = load_notices(data_dir)?;
    let mut notice_entries: Vec<(&String, &serde_json::Value)> = notices_db["notices"]
        .as_object()
        .map(|map| {
            map.iter()
                .filter(|(_, notice)| {
                    notice.get("conversation_id").and_then(|v| v.as_str())
                        == Some(conversation_hex.as_str())
                })
                .collect()
        })
        .unwrap_or_default();
    notice_entries.sort_by(|a, b| a.0.cmp(b.0));
    let notices: Vec<serde_json::Value> = notice_entries
        .iter()
        .map(|(notice_id, notice)| notice_view(notice_id, notice))
        .collect();
    let file_transfers =
        asend_core::files::FileManager::sanitized_transfers(&data_dir.join("files.sqlite"))
            .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let file_items: Vec<serde_json::Value> = file_transfers
        .into_iter()
        .filter(|transfer| transfer.conversation_id == Some(conversation_id))
        .map(|transfer| {
            serde_json::json!({
                "transfer_id": hex(&transfer.transfer_id),
                "state": transfer.state.as_str(),
                "epoch": transfer.epoch,
                "file_count": transfer.file_count,
                "total_bytes": transfer.total_bytes,
                "saved_evidence": transfer.saved_evidence,
                "checkpoint_present": transfer.checkpoint_present,
            })
        })
        .collect();
    let mut conversation = conversation_summary_json(&summary, contacts);
    conversation["participants"] = serde_json::Value::Array(participants.clone());
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation": conversation,
        "conversation_id": conversation_hex,
        "kind": summary.kind,
        "participants": participants,
        "members": members,
        "notices": notices,
        "files": {
            "state": "available",
            "items": file_items,
        },
        "capabilities": {
            "conversation_history": true,
            "group_members": true,
            "conversation_notices": true,
            "conversation_files": true,
            "contact_profiles": true,
        },
    }))
}

type ConversationHistoryQuery = (usize, Option<u64>, Option<[u8; 16]>);

fn parse_conversation_history_query(query: &str) -> Result<ConversationHistoryQuery, ApiFailure> {
    const CODE: &str = "INVALID_HISTORY_QUERY";
    let mut limit = 50usize;
    let mut before_ms: Option<u64> = None;
    let mut before_id: Option<[u8; 16]> = None;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "limit" => {
                limit = value
                    .parse::<usize>()
                    .map_err(|_| (400, CODE, "invalid limit".to_string()))?;
                if !(1..=100).contains(&limit) {
                    return Err((400, CODE, "limit must be 1..=100".to_string()));
                }
            }
            "before_ms" => {
                before_ms = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| (400, CODE, "invalid before_ms".to_string()))?,
                );
            }
            "before_id" => {
                let Some(id) = decode_hex_exact(value, 16) else {
                    return Err((400, CODE, "invalid before_id".to_string()));
                };
                let mut bytes = [0u8; 16];
                bytes.copy_from_slice(&id);
                before_id = Some(bytes);
            }
            _ => return Err((400, CODE, "unknown query parameter".to_string())),
        }
    }
    if before_ms.is_some() != before_id.is_some() {
        return Err((
            400,
            CODE,
            "before_ms and before_id must be paired".to_string(),
        ));
    }
    Ok((limit, before_ms, before_id))
}

fn conversation_messages_json(
    data_dir: &Path,
    conversation_id: [u8; 16],
    limit: usize,
    before_ms: Option<u64>,
    before_id: Option<[u8; 16]>,
) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store = MessageStore::open(&db).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let page = store
        .conversation_messages(conversation_id, before_ms, before_id, limit)
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationNotFound => {
                (404, "CONVERSATION_NOT_FOUND", error.to_string())
            }
            other => (400, "INVALID_CONVERSATION", other.to_string()),
        })?;
    let next = if page.has_more {
        page.messages.first().map(|message| {
            serde_json::json!({
                "before_ms": message.created_ms,
                "before_id": hex(&message.message_id),
            })
        })
    } else {
        None
    };
    let messages: Vec<serde_json::Value> = page
        .messages
        .iter()
        .map(|message| {
            let outgoing = message.origin == message.local;
            let counterparty = if outgoing {
                message.target
            } else {
                message.origin
            };
            let resource_transfer_id = (message.content_type == "application/vnd.asend.resource"
                && message.content.len() == 16)
                .then(|| hex(&message.content));
            let text = if resource_transfer_id.is_some() {
                serde_json::Value::Null
            } else {
                serde_json::json!(String::from_utf8_lossy(&message.content))
            };
            serde_json::json!({
                "message_id": hex(&message.message_id),
                "direction": if outgoing { "outgoing" } else { "incoming" },
                "counterparty": {
                    "domain_id": hex(&counterparty.domain_id),
                    "peer_id": hex(&counterparty.peer_id),
                },
                "kind": message.kind,
                "content_type": message.content_type,
                "text": text,
                "resource_transfer_id": resource_transfer_id,
                "created_ms": message.created_ms,
                "ttl_seconds": message.ttl_seconds,
                "delivery": message.delivery,
                "unread": message.unread,
                "deliveries": message.deliveries.iter().map(|delivery| {
                    serde_json::json!({
                        "endpoint_id": hex(&delivery.endpoint_id),
                        "state": delivery.state,
                        "result": delivery.receipt_result,
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation_id": hex(&conversation_id),
        "messages": messages,
        "has_more": page.has_more,
        "next": next,
    }))
}

fn parse_inbox_read_body(body: &str) -> Result<(String, String, Vec<String>), ApiFailure> {
    const CODE: &str = "INVALID_INBOX";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &["operation_id", "conversation_id", "message_ids"],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let conversation_id = req_hex_vec(object, "conversation_id", 16, CODE)?;
    let raw_ids = object["message_ids"]
        .as_array()
        .ok_or_else(|| (400, CODE, "message_ids must be an array".to_string()))?;
    if !(1..=200).contains(&raw_ids.len()) {
        return Err((
            400,
            CODE,
            "message_ids must contain 1..=200 ids".to_string(),
        ));
    }
    let mut message_ids = Vec::new();
    for raw in raw_ids {
        let id = raw
            .as_str()
            .filter(|id| hex_string_len(id, 16))
            .ok_or_else(|| (400, CODE, "invalid message_id".to_string()))?;
        if message_ids.iter().any(|existing| existing == id) {
            return Err((400, CODE, "duplicate message_id".to_string()));
        }
        message_ids.push(id.to_string());
    }
    message_ids.sort();
    Ok((operation_id.to_string(), conversation_id, message_ids))
}
fn mark_inbox_read(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, conversation_id, message_ids) = parse_inbox_read_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut inbox_db = load_inbox(&state.data_dir)?;
    if let Some(existing) = inbox_db["operations"].get(&operation_id) {
        let same = existing["kind"] == "read"
            && existing["conversation_id"] == conversation_id
            && existing["message_ids"] == serde_json::json!(message_ids);
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "kind": "read",
            "conversation_id": conversation_id,
            "marked": message_ids.len(),
        }));
    }
    let db_path = state.data_dir.join("messages.db");
    if !db_path.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store =
        MessageStore::open(&db_path).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    let conversation_bytes: [u8; 16] = decode_hex_exact(&conversation_id, 16)
        .ok_or_else(|| (400, "INVALID_INBOX", "invalid conversation_id".to_string()))?
        .try_into()
        .map_err(|_| (400, "INVALID_INBOX", "invalid conversation_id".to_string()))?;
    let mut ids_bytes = Vec::with_capacity(message_ids.len());
    for id in &message_ids {
        let bytes: [u8; 16] = decode_hex_exact(id, 16)
            .ok_or_else(|| (400, "INVALID_INBOX", "invalid message_id".to_string()))?
            .try_into()
            .map_err(|_| (400, "INVALID_INBOX", "invalid message_id".to_string()))?;
        ids_bytes.push(bytes);
    }
    store
        .mark_conversation_read(conversation_bytes, &ids_bytes, now_ms())
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationNotFound => (
                400,
                "INVALID_INBOX",
                "message_id is not in this conversation".to_string(),
            ),
            other => (400, "INVALID_INBOX", other.to_string()),
        })?;
    inbox_db["operations"][&operation_id] = serde_json::json!({
        "kind": "read",
        "conversation_id": conversation_id,
        "message_ids": message_ids,
        "result_ms": now_ms(),
    });
    write_inbox(&state.data_dir, &inbox_db)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "read",
        "conversation_id": conversation_id,
        "marked": message_ids.len(),
    }))
}

fn validate_files_ops(db: &serde_json::Value) -> Result<(), String> {
    let root = db
        .as_object()
        .ok_or("files operations store must be an object")?;
    if !has_exact_keys(root, &["operations"]) {
        return Err("files operations store fields mismatch".to_string());
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("files operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("files operation id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("files operation must be an object")?;
        let kind = object
            .get("kind")
            .and_then(|value| value.as_str())
            .ok_or_else(|| "files operation kind missing".to_string())?;
        let ok = match kind {
            "pause" | "resume" => {
                has_exact_keys(
                    object,
                    &[
                        "kind",
                        "transfer_id",
                        "result_state",
                        "result_epoch",
                        "result_ms",
                    ],
                ) && hex_field(object, "transfer_id", 16)
                    && enum_field(object, "result_state", &["PAUSED", "ARMED"])
                    && u64_field(object, "result_epoch")
                    && u64_field(object, "result_ms")
            }
            "send" => {
                has_exact_keys(
                    object,
                    &[
                        "kind",
                        "transfer_id",
                        "request_hash",
                        "result_state",
                        "result_digest",
                        "result_epoch",
                        "result_ms",
                    ],
                ) && hex_field(object, "transfer_id", 16)
                    && hex_field(object, "request_hash", 32)
                    && enum_field(object, "result_state", &["SAVED"])
                    && hex_field(object, "result_digest", 32)
                    && u64_field(object, "result_epoch")
                    && u64_field(object, "result_ms")
            }
            _ => false,
        };
        if !ok {
            return Err("files operation fields mismatch".to_string());
        }
    }
    Ok(())
}
fn load_files_ops(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join(FILES_FILE);
    if !path.exists() {
        return Ok(serde_json::json!({ "operations": {} }));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read files operations: {error}")))?;
    let db: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        (
            500,
            "CORRUPT_FILES",
            "files operations file is not valid JSON".to_string(),
        )
    })?;
    validate_files_ops(&db).map_err(|error| (500, "CORRUPT_FILES", error))?;
    Ok(db)
}

fn write_files_ops(data_dir: &Path, db: &serde_json::Value) -> Result<(), ApiFailure> {
    validate_files_ops(db).map_err(|error| (500, "CORRUPT_FILES", error))?;
    let metadata =
        std::fs::metadata(data_dir).map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    let path = data_dir.join(FILES_FILE);
    if path.exists()
        && std::fs::metadata(&path)
            .map_err(|error| io_failure("check files operations", error))?
            .permissions()
            .readonly()
    {
        return Err((
            403,
            "DENIED",
            "files operations file is read-only".to_string(),
        ));
    }
    let temp = data_dir.join(".desktop-files.tmp");
    let bytes = serde_json::to_vec(db).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write files operations", error));
    }
    Ok(())
}

fn parse_file_action_body(body: &str) -> Result<(String, String), ApiFailure> {
    const CODE: &str = "INVALID_FILE_ACTION";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["operation_id", "transfer_id"], CODE)?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    Ok((
        operation_id.to_string(),
        req_hex_vec(object, "transfer_id", 16, CODE)?,
    ))
}
fn find_transfer(
    data_dir: &Path,
    transfer_id: &str,
) -> Result<(FileManager, TransferKey, String, u64), ApiFailure> {
    let db_path = data_dir.join("files.sqlite");
    if !db_path.exists() {
        return Err((404, "TRANSFER_NOT_FOUND", "transfer not found".to_string()));
    }
    let transfers = FileManager::sanitized_transfers(&db_path)
        .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let matches: Vec<_> = transfers
        .into_iter()
        .filter(|transfer| hex(&transfer.transfer_id) == transfer_id)
        .collect();
    if matches.is_empty() {
        return Err((404, "TRANSFER_NOT_FOUND", "transfer not found".to_string()));
    }
    if matches.len() > 1 {
        return Err((
            409,
            "AMBIGUOUS_TRANSFER",
            "multiple transfers share this id; endpoint-specific action unsupported".to_string(),
        ));
    }
    let summary = &matches[0];
    let manager = FileManager::open(&db_path, &data_dir.join("files"))
        .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let key = TransferKey::new(
        summary.local,
        summary.origin,
        summary.endpoint_id,
        summary.transfer_id,
    );
    Ok((
        manager,
        key,
        summary.state.as_str().to_string(),
        summary.epoch,
    ))
}

fn file_op_replay(operation_id: &str, operation: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": operation["kind"],
        "transfer_id": operation["transfer_id"],
        "state": operation["result_state"],
        "epoch": operation["result_epoch"],
    })
}

fn pause_file_transfer(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, transfer_id) = parse_file_action_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut ops = load_files_ops(&state.data_dir)?;
    if let Some(existing) = ops["operations"].get(&operation_id) {
        let same = existing["kind"] == "pause" && existing["transfer_id"] == transfer_id;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(file_op_replay(&operation_id, existing));
    }
    let (manager, key, current_state, _) = find_transfer(&state.data_dir, &transfer_id)?;
    if current_state != "PAUSED"
        && !matches!(
            current_state.as_str(),
            "ARMED" | "WRITING" | "CHECK" | "RECOVER" | "READY"
        )
    {
        return Err((
            409,
            "INVALID_FILE_STATE",
            format!("transfer in state {current_state} cannot be paused"),
        ));
    }
    let status = manager
        .pause_on_disconnect(&key)
        .map_err(|error| (409, "INVALID_FILE_STATE", error.to_string()))?;
    if status.state.as_str() != "PAUSED" {
        return Err((
            409,
            "INVALID_FILE_STATE",
            format!("transfer paused result was {}", status.state.as_str()),
        ));
    }
    let timestamp = now_ms();
    ops["operations"][&operation_id] = serde_json::json!({
        "kind": "pause",
        "transfer_id": transfer_id,
        "result_state": "PAUSED",
        "result_epoch": status.epoch,
        "result_ms": timestamp,
    });
    write_files_ops(&state.data_dir, &ops)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "pause",
        "transfer_id": transfer_id,
        "state": "PAUSED",
        "epoch": status.epoch,
    }))
}

fn resume_file_transfer(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, transfer_id) = parse_file_action_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut ops = load_files_ops(&state.data_dir)?;
    if let Some(existing) = ops["operations"].get(&operation_id) {
        let same = existing["kind"] == "resume" && existing["transfer_id"] == transfer_id;
        if !same {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(file_op_replay(&operation_id, existing));
    }
    let (manager, key, current_state, current_epoch) =
        find_transfer(&state.data_dir, &transfer_id)?;
    if current_state != "PAUSED" {
        return Err((
            409,
            "INVALID_FILE_STATE",
            format!("transfer in state {current_state} cannot resume"),
        ));
    }
    let mut resume_id = [0u8; 16];
    getrandom::fill(&mut resume_id).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
    let timestamp = now_ms();
    let info = manager
        .resume_at_on(&key, resume_id, current_epoch, timestamp, [0u8; 32])
        .map_err(|error| (409, "INVALID_FILE_STATE", error.to_string()))?;
    manager
        .accept_resume_on(&key, timestamp, [0u8; 32])
        .map_err(|error| (409, "INVALID_FILE_STATE", error.to_string()))?;
    let status = manager
        .status(&key)
        .map_err(|error| (409, "INVALID_FILE_STATE", error.to_string()))?;
    if status.state.as_str() != "ARMED" {
        return Err((
            409,
            "INVALID_FILE_STATE",
            format!("transfer resume result was {}", status.state.as_str()),
        ));
    }
    ops["operations"][&operation_id] = serde_json::json!({
        "kind": "resume",
        "transfer_id": transfer_id,
        "result_state": "ARMED",
        "result_epoch": status.epoch,
        "result_ms": timestamp,
    });
    write_files_ops(&state.data_dir, &ops)?;
    let ranges: Vec<serde_json::Value> = info
        .ranges
        .iter()
        .map(|(file_id, start, end)| serde_json::json!([file_id, start, end]))
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "resume",
        "transfer_id": transfer_id,
        "state": "ARMED",
        "epoch": status.epoch,
        "ranges": ranges,
    }))
}

fn put_contact(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    path: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_CONTACT";
    let suffix = path
        .strip_prefix("/api/v1/contacts/")
        .ok_or_else(|| (404, "NOT_FOUND", "unknown path".to_string()))?;
    let (domain_hex, peer_hex) = suffix
        .split_once('/')
        .filter(|(_, peer)| !peer.contains('/'))
        .ok_or_else(|| (404, "NOT_FOUND", "unknown path".to_string()))?;
    let domain_id: [u8; 16] = decode_hex_exact(domain_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| (400, CODE, "invalid domain id".to_string()))?;
    let peer_id: [u8; 16] = decode_hex_exact(peer_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| (400, CODE, "invalid peer id".to_string()))?;
    if [domain_id, peer_id]
        .iter()
        .any(|id| id.iter().all(|byte| *byte == 0))
    {
        return Err((400, CODE, "zero contact id".to_string()));
    }
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["display_name"], CODE)?;
    let display_name = match object.get("display_name") {
        Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(value)) => Some(value.as_str()),
        _ => return Err((400, CODE, "display_name must be string or null".to_string())),
    };
    recheck_write_permission(state, token, origin)?;
    let _guard = state
        .contacts_lock
        .lock()
        .map_err(|_| (500, "IO_ERROR", "contacts lock poisoned".to_string()))?;
    let mut contacts = contacts::load(&state.data_dir)?;
    contacts::put(
        &state.data_dir,
        &mut contacts,
        domain_id,
        peer_id,
        display_name,
    )?;
    let subject = Subject::new(domain_id, peer_id);
    Ok(serde_json::json!({
        "api_version": 1,
        "status": "saved",
        "contact": participant_summary_json(&subject, &contacts),
    }))
}

struct FileSendRequest {
    operation_id: String,
    local_domain: [u8; 16],
    local_peer: [u8; 16],
    conversation_id: [u8; 16],
    addr: SocketAddr,
    data_addr: SocketAddr,
    target_domain: [u8; 16],
    target_peer: [u8; 16],
    target_endpoint: [u8; 32],
    path: String,
}

fn parse_file_send_body(body: &str) -> Result<FileSendRequest, ApiFailure> {
    const CODE: &str = "INVALID_FILE_SEND";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(
        object,
        &[
            "operation_id",
            "local_domain",
            "local_peer",
            "conversation_id",
            "addr",
            "data_addr",
            "target_domain",
            "target_peer",
            "target_endpoint",
            "path",
        ],
        CODE,
    )?;
    let operation_id = req_str(object, "operation_id", CODE)?;
    if !valid_operation_id(operation_id) {
        return Err((400, CODE, "invalid operation_id".to_string()));
    }
    let addr = req_str(object, "addr", CODE)?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid addr".to_string()))?;
    let data_addr = req_str(object, "data_addr", CODE)?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid data_addr".to_string()))?;
    let path = req_str(object, "path", CODE)?;
    if path.is_empty() || path.len() > 4096 || path.contains('\0') {
        return Err((400, CODE, "invalid path".to_string()));
    }
    let local_domain = req_hex::<16>(object, "local_domain", CODE)?;
    let local_peer = req_hex::<16>(object, "local_peer", CODE)?;
    let target_domain = req_hex::<16>(object, "target_domain", CODE)?;
    let target_peer = req_hex::<16>(object, "target_peer", CODE)?;
    if [local_domain, local_peer, target_domain, target_peer]
        .iter()
        .any(|id| id.iter().all(|byte| *byte == 0))
    {
        return Err((400, CODE, "subject ids must be non-zero".to_string()));
    }
    Ok(FileSendRequest {
        operation_id: operation_id.to_string(),
        local_domain,
        local_peer,
        conversation_id: req_hex::<16>(object, "conversation_id", CODE)?,
        addr,
        data_addr,
        target_domain,
        target_peer,
        target_endpoint: req_hex::<32>(object, "target_endpoint", CODE)?,
        path: path.to_string(),
    })
}

fn file_send_request_hash(request: &FileSendRequest) -> String {
    let material = serde_json::json!([
        hex(&request.local_domain),
        hex(&request.local_peer),
        hex(&request.conversation_id),
        request.addr.to_string(),
        request.data_addr.to_string(),
        hex(&request.target_domain),
        hex(&request.target_peer),
        hex(&request.target_endpoint),
        request.path,
    ]);
    hex(&asend_core::files::blake3_32(
        &serde_json::to_vec(&material).unwrap_or_default(),
    ))
}

fn file_send_replay(operation_id: &str, operation: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "send",
        "transfer_id": operation["transfer_id"],
        "state": "SAVED",
        "final_digest": operation["result_digest"],
        "epoch": operation["result_epoch"],
    })
}

async fn send_file(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_FILE_SEND";
    let request = parse_file_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let _send_guard = state.file_send_lock.lock().await;
    let request_hash = file_send_request_hash(&request);
    let mut ops = load_files_ops(&state.data_dir)?;
    if let Some(existing) = ops["operations"].get(&request.operation_id) {
        if existing["kind"] != "send" || existing["request_hash"] != request_hash {
            return Err((
                409,
                "OPERATION_CONFLICT",
                "operation_id already used for a different request".to_string(),
            ));
        }
        return Ok(file_send_replay(&request.operation_id, existing));
    }
    let started = SystemTime::now();
    let mut bindings = load_runtime_bindings(&state.data_dir)?;
    if bindings
        .validate_business_identity(
            request.target_domain,
            request.target_peer,
            request.target_endpoint,
            started,
        )
        .ok()
        != Some(BindingState::Active)
    {
        return Err((
            403,
            "NOT_TRUSTED",
            "target endpoint is not an active binding".to_string(),
        ));
    }
    let local = Subject::new(request.local_domain, request.local_peer);
    let target = Subject::new(request.target_domain, request.target_peer);
    if local == target {
        return Err((400, CODE, "local and target must differ".to_string()));
    }
    let store = MessageStore::open(&state.data_dir.join("messages.db"))
        .map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    store
        .validate_direct_conversation(request.conversation_id, local, target)
        .map_err(|error| match error {
            asend_core::storage::StorageError::ConversationNotFound => {
                (404, "CONVERSATION_NOT_FOUND", error.to_string())
            }
            other => (400, "INVALID_CONVERSATION", other.to_string()),
        })?;
    let file_path = Path::new(&request.path);
    let metadata = std::fs::metadata(file_path)
        .map_err(|_| (400, CODE, "file is not accessible".to_string()))?;
    if !metadata.is_file() {
        return Err((400, CODE, "path must be a regular file".to_string()));
    }
    let name = file_path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| (400, CODE, "file name must be valid UTF-8".to_string()))?;
    let source_dir = file_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut transfer_id = [0u8; 16];
    getrandom::fill(&mut transfer_id)
        .map_err(|error| (500, "IO_ERROR", format!("file transfer id: {error}")))?;
    if transfer_id.iter().all(|byte| *byte == 0) {
        transfer_id[15] = 1;
    }
    let entry = ManifestEntry::new(1, name, metadata.len(), 1)
        .map_err(|error| (400, CODE, error.to_string()))?;
    let manifest = FileManifest::build(transfer_id, 65_536, vec![entry])
        .map_err(|error| (400, CODE, error.to_string()))?;
    let identity = load_or_generate_in_dir(&state.data_dir)
        .map_err(|error| (500, "RUNTIME_IDENTITY", error.to_string()))?;
    let config = BusinessConfig::new(
        request.local_domain,
        request.local_peer,
        &[
            "durable_receipt",
            "envelope",
            "file_v1",
            "group_v1",
            "resource_ref_v1",
            "route_epoch",
        ],
        &["file_v1"],
        65_536,
    )
    .map_err(|error| (400, CODE, error.to_string()))?;
    let revoked = bindings.revoked().to_vec();
    let mut connection = connect_business(
        request.addr,
        &ProviderPolicy::default(),
        &identity,
        &config,
        request.target_endpoint,
        &revoked,
        &mut bindings,
        started,
    )
    .await
    .map_err(|error| (409, "FILE_SEND_FAILED", error.to_string()))?;
    let echo = send_file_transfer(
        &mut connection,
        request.data_addr,
        &identity,
        request.target_endpoint,
        &manifest,
        &source_dir,
        &revoked,
    )
    .await
    .map_err(|error| (409, "FILE_SEND_FAILED", error.to_string()))?;
    let _ = connection.shutdown().await;
    let timestamp = now_ms();
    if let Ok(manager) = FileManager::open(
        &state.data_dir.join("files.sqlite"),
        &state.data_dir.join("files"),
    ) {
        let key = TransferKey::new(local, target, request.target_endpoint, echo.transfer_id);
        if let Err(error) = manager.record_outgoing_saved(
            &key,
            &manifest,
            echo.final_digest,
            timestamp,
            Some(request.conversation_id),
        ) {
            eprintln!("asend-desktop outgoing file record failed: {error}");
        }
    }
    let result = serde_json::json!({
        "api_version": 1,
        "operation_id": request.operation_id,
        "status": "applied",
        "kind": "send",
        "transfer_id": hex(&echo.transfer_id),
        "conversation_id": hex(&request.conversation_id),
        "state": "SAVED",
        "final_digest": hex(&echo.final_digest),
        "epoch": echo.route_epoch,
    });
    ops["operations"][&request.operation_id] = serde_json::json!({
        "kind": "send",
        "transfer_id": hex(&echo.transfer_id),
        "request_hash": request_hash,
        "result_state": "SAVED",
        "result_digest": hex(&echo.final_digest),
        "result_epoch": echo.route_epoch,
        "result_ms": timestamp,
    });
    write_files_ops(&state.data_dir, &ops)?;
    Ok(result)
}

fn bind_file_conversation(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_FILE_CONVERSATION";
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys(object, &["transfer_id", "conversation_id"], CODE)?;
    let transfer_id = req_hex::<16>(object, "transfer_id", CODE)?;
    if transfer_id.iter().all(|byte| *byte == 0) {
        return Err((400, CODE, "zero transfer_id".to_string()));
    }
    let conversation_id = match object.get("conversation_id") {
        Some(serde_json::Value::Null) => None,
        Some(_) => {
            let bytes = req_hex::<16>(object, "conversation_id", CODE)?;
            if bytes.iter().all(|byte| *byte == 0) {
                return Err((400, CODE, "zero conversation_id".to_string()));
            }
            Some(bytes)
        }
        None => return Err((400, CODE, "missing conversation_id".to_string())),
    };
    recheck_write_permission(state, token, origin)?;
    let db = state.data_dir.join("messages.db");
    if !db.exists() {
        return Err((500, "DB_ERROR", "db not found".to_string()));
    }
    let store = MessageStore::open(&db).map_err(|error| (500, "DB_ERROR", error.to_string()))?;
    if let Some(conversation_id) = conversation_id {
        if store
            .conversation(conversation_id)
            .map_err(|error| (500, "DB_ERROR", error.to_string()))?
            .is_none()
        {
            return Err((
                404,
                "CONVERSATION_NOT_FOUND",
                "conversation not found".to_string(),
            ));
        }
    }
    let manager = FileManager::open(
        &state.data_dir.join("files.sqlite"),
        &state.data_dir.join("files"),
    )
    .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let changed = manager
        .bind_conversation_by_transfer_id(transfer_id, conversation_id)
        .map_err(|error| (400, CODE, error.to_string()))?;
    if changed == 0 {
        return Err((404, "FILE_NOT_FOUND", "transfer not found".to_string()));
    }
    Ok(serde_json::json!({
        "api_version": 1,
        "transfer_id": hex(&transfer_id),
        "conversation_id": conversation_id.map(|id| hex(&id)),
        "status": "applied",
    }))
}

fn files_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("files.sqlite");
    let transfers = FileManager::sanitized_transfers(&db)
        .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let items: Vec<serde_json::Value> = transfers
        .into_iter()
        .map(|transfer| {
            serde_json::json!({
                "transfer_id": hex(&transfer.transfer_id),
                "local_domain": hex(&transfer.local.domain_id),
                "local_peer": hex(&transfer.local.peer_id),
                "origin_domain": hex(&transfer.origin.domain_id),
                "origin_peer": hex(&transfer.origin.peer_id),
                "endpoint_id": hex(&transfer.endpoint_id),
                "direction": transfer.direction,
                "state": transfer.state.as_str(),
                "epoch": transfer.epoch,
                "file_count": transfer.file_count,
                "total_bytes": transfer.total_bytes,
                "final_digest_present": transfer.final_digest_present,
                "saved_evidence": transfer.saved_evidence,
                "checkpoint_present": transfer.checkpoint_present,
                "conversation_id": transfer.conversation_id.map(|id| hex(&id)),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "source": "files.sqlite",
        "items": items,
        "capabilities": {
            "read_tasks": true,
            "pause": false,
            "resume": false,
        },
    }))
}

fn file_events_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let db = data_dir.join("files.sqlite");
    let events = FileManager::list_file_events(&db, 100)
        .map_err(|error| (500, "CORRUPT_FILES", error.to_string()))?;
    let items: Vec<serde_json::Value> = events
        .into_iter()
        .map(|event| {
            serde_json::json!({
                "event_id": event.event_id,
                "transfer_id": hex(&event.transfer_id),
                "conversation_id": event.conversation_id.map(|id| hex(&id)),
                "direction": event.direction,
                "state": event.state,
                "at_ms": event.at_ms,
            })
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "source": "files.sqlite",
        "events": items,
    }))
}

fn parse_nearby_scan(body: &str) -> Result<SocketAddr, ApiFailure> {
    const CODE: &str = "INVALID_NEARBY";
    let default_target: SocketAddr = "255.255.255.255:49214".parse().expect("broadcast address");
    if body.trim().is_empty() {
        return Ok(default_target);
    }
    let document = parse_json_body(body, CODE)?;
    let object = object_body(&document, CODE)?;
    exact_body_keys_optional(object, &[], &["target"], CODE)?;
    let Some(value) = object.get("target") else {
        return Ok(default_target);
    };
    let target = value
        .as_str()
        .ok_or_else(|| (400, CODE, "target must be a string".to_string()))?
        .parse::<SocketAddr>()
        .map_err(|_| (400, CODE, "invalid target address".to_string()))?;
    if target.port() == 0 {
        return Err((400, CODE, "target port must be non-zero".to_string()));
    }
    Ok(target)
}

async fn nearby_scan(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    recheck_write_permission(state, token, origin)?;
    let target = parse_nearby_scan(body)?;
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|error| (500, "DISCOVERY_ERROR", error.to_string()))?;
    socket
        .set_broadcast(true)
        .map_err(|error| (500, "DISCOVERY_ERROR", error.to_string()))?;
    let mut probe_id = [0u8; 16];
    let mut instance_hint = [0u8; 16];
    loop {
        getrandom::fill(&mut probe_id).map_err(|error| (500, "IO_ERROR", error.to_string()))?;
        getrandom::fill(&mut instance_hint)
            .map_err(|error| (500, "IO_ERROR", error.to_string()))?;
        if probe_id.iter().any(|byte| *byte != 0) && instance_hint.iter().any(|byte| *byte != 0) {
            break;
        }
    }
    let candidates = browse_once(
        &socket,
        target,
        probe_id,
        instance_hint,
        Duration::from_secs(2),
    )
    .await
    .map_err(|error| (500, "DISCOVERY_ERROR", error.to_string()))?;
    let items: Vec<serde_json::Value> = candidates
        .into_iter()
        .map(|candidate| {
            serde_json::json!({
                "address": candidate.address.to_string(),
                "alias": candidate.alias,
                "instance_id": hex(&candidate.instance_hint),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "state": "ok",
        "items": items,
        "auto_trusted": false,
        "requires_explicit_trust": true,
    }))
}

fn directory_json(data_dir: &Path) -> Result<serde_json::Value, ApiFailure> {
    let path = data_dir.join("bindings.json");
    let bindings = if path.exists() {
        BindingStore::load(&path).map_err(|error| (500, "CORRUPT_BINDINGS", error.to_string()))?
    } else {
        BindingStore::new()
    };
    let now = std::time::SystemTime::now();
    let mut devices: Vec<serde_json::Value> = bindings
        .entries(now)
        .into_iter()
        .map(|entry| {
            let state = if entry.expired {
                "Expired"
            } else {
                match entry.state {
                    asend_core::pairing::BindingState::Pending => "Pending",
                    asend_core::pairing::BindingState::Active => "Active",
                }
            };
            serde_json::json!({
                "domain_id": hex(&entry.domain_id),
                "peer_id": hex(&entry.peer_id),
                "endpoint_id": hex(&entry.endpoint_id),
                "state": state,
                "expired": entry.expired,
                "expires_at_secs": entry.expires_at_secs,
                "name": null,
                "name_trusted": false,
            })
        })
        .collect();
    devices.sort_by(|a, b| a["endpoint_id"].as_str().cmp(&b["endpoint_id"].as_str()));
    let mut revoked: Vec<String> = bindings
        .revoked()
        .iter()
        .map(|endpoint| hex(endpoint))
        .collect();
    revoked.sort();
    let unavailable = serde_json::json!({
        "state": "unavailable",
        "reason_code": "NOT_IMPLEMENTED",
        "items": [],
    });
    Ok(serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "devices": devices,
        "revoked_endpoints": revoked,
        "sections": {
            "contacts": unavailable,
            "groups": unavailable,
            "assistants": unavailable,
            "apps": unavailable,
            "nearby": unavailable,
        },
        "capabilities": {
            "bindings": true,
            "contacts": false,
            "groups": false,
            "assistants": false,
            "apps": false,
            "nearby": false,
            "presence": false,
        },
    }))
}

fn respond(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn header_value<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.split("\r\n").skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

async fn handle_connection(mut stream: TcpStream, state: Arc<ServerState>) {
    let mut request = Vec::new();
    let mut buf = [0u8; 1024];
    let mut expected_total: Option<usize> = None;
    let mut too_large = false;
    loop {
        match tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(0)) | Err(_) => return,
            Ok(Ok(n)) => {
                request.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(pos) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                        let head_end = pos + 4;
                        let head = String::from_utf8_lossy(&request[..head_end]);
                        match header_value(&head, "content-length") {
                            Some(value) => match value.parse::<usize>() {
                                Ok(length) if length <= MAX_BODY => {
                                    expected_total = Some(head_end + length);
                                }
                                Ok(_) => {
                                    too_large = true;
                                    break;
                                }
                                Err(_) => break,
                            },
                            None => expected_total = Some(head_end),
                        }
                    }
                    if head_too_large(&request) {
                        return;
                    }
                }
                if expected_total.is_some_and(|total| request.len() >= total) {
                    break;
                }
                if request.len() > MAX_BODY + MAX_HEADERS {
                    too_large = true;
                    break;
                }
            }
            Ok(Err(_)) => return,
        }
    }
    let text = String::from_utf8_lossy(&request);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut parts = head.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let host = header_value(head, "host").unwrap_or("");
    let origin = header_value(head, "origin");
    let token = header_value(head, "x-asend-token").unwrap_or("");
    let response = if !state
        .allowed_hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        api_error(&(
            403,
            "INVALID_HOST",
            "host must match local server".to_string(),
        ))
    } else if origin.is_some_and(|origin| {
        !state
            .allowed_origins
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    }) {
        api_error(&(
            403,
            "INVALID_ORIGIN",
            "origin must match local server".to_string(),
        ))
    } else if method == "GET" {
        match path {
            "/" => respond(
                "200 OK",
                "text/html; charset=utf-8",
                &INDEX_HTML.replace("__ASEND_TOKEN__", &state.token),
            ),
            "/style.css" => respond("200 OK", "text/css; charset=utf-8", STYLE_CSS),
            "/app.js" => respond("200 OK", "text/javascript; charset=utf-8", APP_JS),
            "/api/snapshot" | "/api/v1/snapshot" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match parse_snapshot_query(query)
                        .and_then(|(offset, limit)| snapshot_json(&state.data_dir, offset, limit))
                    {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/preferences" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.preferences_lock.lock() {
                        Ok(_guard) => match get_preferences_json(&state.data_dir) {
                            Ok(value) => respond(
                                "200 OK",
                                "application/json; charset=utf-8",
                                &value.to_string(),
                            ),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "preferences lock poisoned".to_string()))
                        }
                    }
                }
            }
            "/api/v1/runtime" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match runtime_info(&state).await {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/members" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.members_lock.lock() {
                        Ok(_guard) => match members_json(&state.data_dir) {
                            Ok(value) => projection_json(&value),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "members lock poisoned".to_string()))
                        }
                    }
                }
            }
            path if path.starts_with("/api/v1/conversations/") && path.ends_with("/messages") => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let conversation_hex =
                        &path["/api/v1/conversations/".len()..path.len() - "/messages".len()];
                    match decode_hex_exact(conversation_hex, 16)
                        .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
                    {
                        None => api_error(&(
                            400,
                            "INVALID_CONVERSATION",
                            "invalid conversation_id".to_string(),
                        )),
                        Some(conversation_id) => {
                            match parse_conversation_history_query(query).and_then(
                                |(limit, before_ms, before_id)| {
                                    conversation_messages_json(
                                        &state.data_dir,
                                        conversation_id,
                                        limit,
                                        before_ms,
                                        before_id,
                                    )
                                },
                            ) {
                                Ok(value) => projection_json(&value),
                                Err(failure) => api_error(&failure),
                            }
                        }
                    }
                }
            }
            path if path.starts_with("/api/v1/conversations/") => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let conversation_hex = &path["/api/v1/conversations/".len()..];
                    match decode_hex_exact(conversation_hex, 16)
                        .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
                    {
                        None => api_error(&(
                            400,
                            "INVALID_CONVERSATION",
                            "invalid conversation_id".to_string(),
                        )),
                        Some(conversation_id) => {
                            match contacts::load(&state.data_dir).and_then(|contacts| {
                                conversation_detail_json(
                                    &state.data_dir,
                                    conversation_id,
                                    &contacts,
                                )
                            }) {
                                Ok(value) => projection_json(&value),
                                Err(failure) => api_error(&failure),
                            }
                        }
                    }
                }
            }
            "/api/v1/inbox" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match parse_inbox_filter(query).and_then(|filter| {
                        match state.inbox_lock.lock() {
                            Ok(_guard) => inbox_json(&state.data_dir, &filter),
                            Err(_) => Err((500, "IO_ERROR", "inbox lock poisoned".to_string())),
                        }
                    }) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/assistant" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.assistant_lock.lock() {
                        Ok(_guard) => match assistant_json(&state.data_dir) {
                            Ok(value) => projection_json(&value),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string()))
                        }
                    }
                }
            }
            "/api/v1/files/events" => match file_events_json(&state.data_dir) {
                Ok(value) => projection_json(&value),
                Err(failure) => api_error(&failure),
            },
            "/api/v1/files" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match files_json(&state.data_dir) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/directory" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match directory_json(&state.data_dir) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/relay/settings" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let _guard = state.relay_lock.lock().await;
                    match relay_settings_get(&state.data_dir).await {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/flows" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&flows_json())
                }
            }
            "/api/v1/relay" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let _guard = state.relay_lock.lock().await;
                    match relay_list_json(&state.data_dir) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            "/api/v1/devices" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&devices_json())
                }
            }
            "/api/v1/hosting" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&hosting_json())
                }
            }
            "/api/v1/recovery" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&recovery_json())
                }
            }
            "/api/v1/notices" => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.notices_lock.lock() {
                        Ok(_guard) => match notice_list_json(&state.data_dir) {
                            Ok(value) => respond(
                                "200 OK",
                                "application/json; charset=utf-8",
                                &value.to_string(),
                            ),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "notices lock poisoned".to_string()))
                        }
                    }
                }
            }
            path if path.starts_with("/api/v1/notices/operations/") => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let operation_id = &path["/api/v1/notices/operations/".len()..];
                    match state.notices_lock.lock() {
                        Ok(_guard) => match notice_operation_json(&state.data_dir, operation_id) {
                            Ok(value) => respond(
                                "200 OK",
                                "application/json; charset=utf-8",
                                &value.to_string(),
                            ),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "notices lock poisoned".to_string()))
                        }
                    }
                }
            }
            _ => api_error(&(404, "NOT_FOUND", "not found".to_string())),
        }
    } else if !token_matches(&state.token, token) {
        api_error(&(
            401,
            "UNAUTHORIZED",
            "missing or invalid session token".to_string(),
        ))
    } else if origin.is_none() {
        api_error(&(
            403,
            "INVALID_ORIGIN",
            "write requires same-origin".to_string(),
        ))
    } else if too_large {
        api_error(&(413, "PAYLOAD_TOO_LARGE", "body exceeds 16 KiB".to_string()))
    } else if method == "POST" && path == "/api/v1/relay/clear" {
        match relay_clear(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/relay/settings" {
        match relay_settings_update(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/relay/send" {
        match relay_send(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/relay/")
        && (path.ends_with("/copy") || path.ends_with("/ignore"))
    {
        let action = if path.ends_with("/copy") {
            "copy"
        } else {
            "ignore"
        };
        let message_id = &path["/api/v1/relay/".len()..path.len() - action.len() - 1];
        match relay_action(&state, token, origin, message_id, action).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/group/send" {
        match send_group(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/conversations" {
        match create_conversation(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/messages/send" {
        match send_message(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/connect/session/start" {
        match pairing_start(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/connect/session/")
        && path.ends_with("/confirm")
    {
        let session_id = &path["/api/v1/connect/session/".len()..path.len() - "/confirm".len()];
        match pairing_confirm(&state, token, origin, session_id, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/connect/session/")
        && path.ends_with("/cancel")
    {
        let session_id = &path["/api/v1/connect/session/".len()..path.len() - "/cancel".len()];
        match pairing_cancel(&state, token, origin, session_id, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/connect/preview" {
        match connect_preview(token, &state, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/connect/invite" {
        match connect_invite(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/nearby/scan" {
        match nearby_scan(&state, token, origin, body).await {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/files/conversation" {
        match bind_file_conversation(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/files/send" {
        match send_file(&state, token, origin, body).await {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/files/pause" {
        match pause_file_transfer(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/files/resume" {
        match resume_file_transfer(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/runtime/start" {
        match runtime_start(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/runtime/stop" {
        match runtime_stop(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/runtime/trust" {
        match runtime_trust(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == "/api/v1/runtime/revoke" {
        match runtime_revoke(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT" && path == "/api/v1/members" {
        match state.members_lock.lock() {
            Ok(_guard) => match update_member_permission(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "members lock poisoned".to_string())),
        }
    } else if method == "PUT" && path.starts_with("/api/v1/contacts/") {
        match put_contact(&state, token, origin, path, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT"
        && path.starts_with("/api/v1/conversations/")
        && path.ends_with("/draft")
    {
        match put_conversation_draft(&state, token, origin, path, body) {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT" && path == "/api/v1/preferences" {
        match state.preferences_lock.lock() {
            Ok(_guard) => match put_preferences(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "preferences lock poisoned".to_string())),
        }
    } else if method == "POST" && path == "/api/v1/inbox/read" {
        match state.inbox_lock.lock() {
            Ok(_guard) => match mark_inbox_read(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "inbox lock poisoned".to_string())),
        }
    } else if method == "POST" && path == "/api/v1/assistant/drafts" {
        match state.assistant_lock.lock() {
            Ok(_guard) => match generate_assistant_draft(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/assistant/drafts/")
        && path.ends_with("/confirm")
    {
        let draft_id = &path["/api/v1/assistant/drafts/".len()..path.len() - "/confirm".len()];
        match state.assistant_lock.lock() {
            Ok(_guard) => match confirm_assistant_draft(&state, token, origin, draft_id, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/assistant/drafts/")
        && path.ends_with("/discard")
    {
        let draft_id = &path["/api/v1/assistant/drafts/".len()..path.len() - "/discard".len()];
        match state.assistant_lock.lock() {
            Ok(_guard) => match discard_assistant_draft(&state, token, origin, draft_id, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with("/api/v1/assistant/drafts/")
        && path.ends_with("/publish-notice")
    {
        let draft_id =
            &path["/api/v1/assistant/drafts/".len()..path.len() - "/publish-notice".len()];
        match state.notices_lock.lock() {
            Ok(_notices_guard) => match state.assistant_lock.lock() {
                Ok(_assistant_guard) => {
                    match publish_assistant_draft(&state, token, origin, draft_id, body) {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(failure) => api_error(&failure),
                    }
                }
                Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "notices lock poisoned".to_string())),
        }
    } else if method == "POST" && path == "/api/v1/notices" {
        match state.notices_lock.lock() {
            Ok(_guard) => match publish_notice(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "notices lock poisoned".to_string())),
        }
    } else if method == "POST" && path.starts_with("/api/v1/notices/") && path.ends_with("/ack") {
        let notice_id = &path["/api/v1/notices/".len()..path.len() - "/ack".len()];
        match state.notices_lock.lock() {
            Ok(_guard) => match acknowledge_notice(&state, token, origin, notice_id, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "notices lock poisoned".to_string())),
        }
    } else {
        api_error(&(405, "METHOD_NOT_ALLOWED", "method not allowed".to_string()))
    };
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn head_too_large(request: &[u8]) -> bool {
    let Some(pos) = request.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    pos + 4 > MAX_HEADERS
}

async fn serve(data_dir: &Path, bind: SocketAddr) -> i32 {
    if !bind.ip().is_loopback() {
        eprintln!("asend-desktop serve requires a loopback --bind address");
        return 2;
    }
    let listener = match TcpListener::bind(bind).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let local = match listener.local_addr() {
        Ok(local) => local,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let token = match random_token() {
        Ok(token) => token,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let allowed_hosts = vec![local.to_string(), format!("localhost:{}", local.port())];
    let allowed_origins = allowed_hosts
        .iter()
        .map(|host| format!("http://{host}"))
        .collect();
    let state = Arc::new(ServerState {
        data_dir: data_dir.to_path_buf(),
        token,
        allowed_hosts,
        allowed_origins,
        preferences_lock: Mutex::new(()),
        notices_lock: Mutex::new(()),
        inbox_lock: Mutex::new(()),
        assistant_lock: Mutex::new(()),
        members_lock: Mutex::new(()),
        contacts_lock: Mutex::new(()),
        file_send_lock: Arc::new(TokioMutex::new(())),
        runtime: Arc::new(TokioMutex::new(RuntimeHost::default())),
        runtime_status: Arc::new(TokioMutex::new(RuntimeStatus::default())),
        pairing_sessions: Arc::new(TokioMutex::new(HashMap::new())),
        send_lock: Arc::new(TokioMutex::new(())),
        relay_lock: Arc::new(TokioMutex::new(())),
    });
    println!("asend-desktop listening addr=http://{local}");
    let _ = std::io::stdout().flush();
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                eprintln!("asend-desktop shutting down");
                let (stop, task) = {
                    let mut host = state.runtime.lock().await;
                    (host.stop.take(), host.task.take())
                };
                if let Some(stop) = stop {
                    let _ = stop.send(true);
                }
                if let Some(mut task) = task {
                    if tokio::time::timeout(Duration::from_secs(10), &mut task).await.is_err() {
                        task.abort();
                        let _ = task.await;
                    }
                }
                return 130;
            }
            result = listener.accept() => match result {
                Ok((stream, _)) => {
                    tokio::spawn(handle_connection(stream, Arc::clone(&state)));
                }
                Err(_) => continue,
            },
        }
    }
}

fn run(data_dir: &Path) -> i32 {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        eprintln!("asend-desktop failed: db not found");
        return 1;
    }
    let store = match MessageStore::open(&db) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("asend-desktop failed: {error}");
            return 1;
        }
    };
    let snapshot = match read_snapshot(&store) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("asend-desktop failed: {error}");
            return 1;
        }
    };
    println!(
        "asend-desktop snapshot messages={} deliveries={} receipt_evidence={}",
        snapshot.counts.messages, snapshot.counts.deliveries, snapshot.counts.receipt_evidence
    );
    for delivery in snapshot.deliveries {
        println!(
            "delivery message={} state={:?} result={} endpoint={} target_domain={} target_peer={}",
            hex(&delivery.message_id),
            delivery.state,
            delivery
                .receipt_result
                .map(|value| value.to_string())
                .unwrap_or_else(|| "none".to_string()),
            hex(&delivery.endpoint_id),
            hex(&delivery.target.domain_id),
            hex(&delivery.target.peer_id)
        );
    }
    0
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("serve") {
        let mut data_dir: Option<PathBuf> = None;
        let mut bind: SocketAddr = "127.0.0.1:0".parse().expect("default bind");
        let mut index = 1;
        while index < args.len() {
            let flag = args[index].as_str();
            let Some(value) = args.get(index + 1) else {
                eprintln!("usage: asend-desktop serve --data-dir DIR [--bind ADDR]");
                std::process::exit(2);
            };
            let parsed = match flag {
                "--data-dir" if !value.is_empty() => {
                    data_dir = Some(PathBuf::from(value));
                    Ok(())
                }
                "--bind" => value
                    .parse::<SocketAddr>()
                    .map(|addr| bind = addr)
                    .map_err(|_| "invalid --bind".to_string()),
                _ => Err(format!("invalid serve flag: {flag}")),
            };
            if let Err(error) = parsed {
                eprintln!("{error}");
                eprintln!("usage: asend-desktop serve --data-dir DIR [--bind ADDR]");
                std::process::exit(2);
            }
            index += 2;
        }
        let Some(data_dir) = data_dir else {
            eprintln!("usage: asend-desktop serve --data-dir DIR [--bind ADDR]");
            std::process::exit(2);
        };
        let code = serve(&data_dir, bind).await;
        std::process::exit(code);
    }
    let data_dir = match args.as_slice() {
        [flag, value] if flag == "--data-dir" && !value.is_empty() => PathBuf::from(value),
        _ => {
            eprintln!("usage: asend-desktop --data-dir DIR");
            std::process::exit(2);
        }
    };
    std::process::exit(run(&data_dir));
}
