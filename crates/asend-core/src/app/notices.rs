use serde_json::Value;

use super::{
    decode_hex_exact, has_exact_keys, hex, positive_u64_field, u64_field, valid_operation_id,
    AppError, AppResult, AppService,
};
use crate::persist::PersistentJson;

pub const NOTICES_FILE: &str = "desktop-notices.json";
pub const NOTICES_FORMAT_VERSION: u32 = 1;
pub const NOTICE_BODY_LIMIT: usize = 4096;

#[derive(Debug, Clone)]
pub struct NoticePublishRequest {
    pub operation_id: String,
    pub notice_id: String,
    pub base_version: u64,
    pub body: String,
    pub conversation_id: Option<[u8; 16]>,
}

impl AppService {
    fn notices_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, NOTICES_FILE, NOTICES_FORMAT_VERSION)
    }

    fn load_notices_db(&self) -> AppResult<Value> {
        let file = self.notices_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_NOTICES", "notices")? else {
            return Ok(default_notices_db());
        };
        validate_notices_db(&db).map_err(|error| AppError::internal("CORRUPT_NOTICES", error))?;
        Ok(db)
    }

    fn write_notices(&self, db: &Value) -> AppResult<()> {
        validate_notices_db(db).map_err(|error| AppError::internal("CORRUPT_NOTICES", error))?;
        super::save_doc(&self.notices_file(), db, "CORRUPT_NOTICES", "notices")
    }

    pub fn notices_document(&self) -> AppResult<Value> {
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.load_notices_db()
    }

    pub fn notice_list_json(&self) -> AppResult<Value> {
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let db = self.load_notices_db()?;
        let mut entries: Vec<(&String, &Value)> = db["notices"]
            .as_object()
            .map(|map| map.iter().collect())
            .unwrap_or_default();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        let notices: Vec<Value> = entries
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

    pub fn notices_for_conversation(&self, conversation_id: [u8; 16]) -> AppResult<Vec<Value>> {
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let db = self.load_notices_db()?;
        let conversation_hex = hex(&conversation_id);
        let mut entries: Vec<(&String, &Value)> = db["notices"]
            .as_object()
            .map(|map| {
                map.iter()
                    .filter(|(_, notice)| {
                        notice
                            .get("conversation_id")
                            .and_then(|value| value.as_str())
                            == Some(conversation_hex.as_str())
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        Ok(entries
            .iter()
            .map(|(notice_id, notice)| notice_view(notice_id, notice))
            .collect())
    }

    pub fn publish_notice(&self, request: &NoticePublishRequest) -> AppResult<Value> {
        if !valid_operation_id(&request.operation_id) {
            return Err(AppError::invalid("INVALID_NOTICE", "invalid operation_id"));
        }
        if !valid_notice_id(&request.notice_id) {
            return Err(AppError::invalid("INVALID_NOTICE", "invalid notice_id"));
        }
        validate_notice_body(&request.body)
            .map_err(|error| AppError::invalid("INVALID_NOTICE", error))?;
        if request
            .conversation_id
            .is_some_and(|id| id.iter().all(|byte| *byte == 0))
        {
            return Err(AppError::invalid("INVALID_NOTICE", "zero conversation_id"));
        }
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut db = self.load_notices_db()?;
        if let Some(existing) = db["operations"].get(&request.operation_id) {
            let same = existing["kind"] == "publish"
                && existing["notice_id"] == request.notice_id
                && existing["base_version"] == request.base_version
                && existing["body"] == request.body;
            if !same {
                return Err(AppError::conflict(
                    "OPERATION_CONFLICT",
                    "operation_id already used for a different request",
                ));
            }
            return Ok(operation_replay(&request.operation_id, existing));
        }
        let current_version = db["notices"]
            .get(&request.notice_id)
            .and_then(|notice| notice["version"].as_u64())
            .unwrap_or(0);
        if request.base_version != current_version {
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "notice changed; reload before publishing",
            ));
        }
        let next_version = current_version + 1;
        let timestamp = self.now_ms();
        let mut notice = serde_json::json!({
            "version": next_version,
            "body": request.body,
            "updated_ms": timestamp,
            "acknowledged_version": null,
        });
        if let Some(conversation_id) = request.conversation_id {
            notice["conversation_id"] = serde_json::json!(hex(&conversation_id));
        }
        let operation = serde_json::json!({
            "kind": "publish",
            "notice_id": request.notice_id,
            "base_version": request.base_version,
            "version": next_version,
            "body": request.body,
            "result_ms": timestamp,
        });
        db["notices"][&request.notice_id] = notice;
        db["operations"][&request.operation_id] = operation;
        self.write_notices(&db)?;
        Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": request.operation_id,
            "status": "applied",
            "kind": "publish",
            "notice_id": request.notice_id,
            "version": next_version,
        }))
    }

    pub fn acknowledge_notice(
        &self,
        notice_id: &str,
        operation_id: &str,
        version: u64,
    ) -> AppResult<Value> {
        if !valid_notice_id(notice_id) {
            return Err(AppError::invalid("INVALID_NOTICE", "invalid notice_id"));
        }
        if !valid_operation_id(operation_id) {
            return Err(AppError::invalid("INVALID_ACK", "invalid operation_id"));
        }
        if version == 0 {
            return Err(AppError::invalid("INVALID_ACK", "version must be >= 1"));
        }
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut db = self.load_notices_db()?;
        if let Some(existing) = db["operations"].get(operation_id) {
            let same = existing["kind"] == "ack"
                && existing["notice_id"] == notice_id
                && existing["version"] == version;
            if !same {
                return Err(AppError::conflict(
                    "OPERATION_CONFLICT",
                    "operation_id already used for a different request",
                ));
            }
            return Ok(operation_replay(operation_id, existing));
        }
        let Some(notice) = db["notices"].get(notice_id) else {
            return Err(AppError::not_found("NOTICE_NOT_FOUND", "notice not found"));
        };
        let current_version = notice["version"].as_u64().unwrap_or(0);
        if version != current_version {
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "notice was corrected; reload before acknowledging",
            ));
        }
        let timestamp = self.now_ms();
        db["notices"][notice_id]["acknowledged_version"] = serde_json::json!(version);
        db["operations"][operation_id] = serde_json::json!({
            "kind": "ack",
            "notice_id": notice_id,
            "version": version,
            "result_ms": timestamp,
        });
        self.write_notices(&db)?;
        Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "kind": "ack",
            "notice_id": notice_id,
            "version": version,
        }))
    }

    pub fn notice_operation_json(&self, operation_id: &str) -> AppResult<Value> {
        if !valid_operation_id(operation_id) {
            return Err(AppError::invalid("INVALID_NOTICE", "invalid operation_id"));
        }
        let _guard = self
            .notices_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let db = self.load_notices_db()?;
        match db["operations"].get(operation_id) {
            Some(operation) => Ok(operation_replay(operation_id, operation)),
            None => Ok(serde_json::json!({
                "api_version": 1,
                "operation_id": operation_id,
                "status": "unknown",
            })),
        }
    }
}

pub fn valid_notice_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub fn validate_notice_body(body: &str) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err("notice body must not be empty".to_string());
    }
    if body.len() > NOTICE_BODY_LIMIT {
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

fn operation_replay(operation_id: &str, operation: &Value) -> Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": operation["kind"],
        "notice_id": operation["notice_id"],
        "version": operation["version"],
    })
}

fn notice_view(notice_id: &str, notice: &Value) -> Value {
    let version = notice["version"].as_u64().unwrap_or(0);
    let acknowledged = notice["acknowledged_version"].as_u64();
    serde_json::json!({
        "notice_id": notice_id,
        "version": version,
        "body": notice["body"],
        "updated_ms": notice["updated_ms"],
        "acknowledged_version": notice["acknowledged_version"],
        "conversation_id": notice.get("conversation_id").cloned().unwrap_or(Value::Null),
        "needs_acknowledgement": acknowledged != Some(version),
    })
}

fn default_notices_db() -> Value {
    serde_json::json!({ "notices": {}, "operations": {} })
}

fn validate_notice_record(notice_id: &str, value: &Value) -> Result<(), String> {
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
        Value::Null => {}
        value
            if value
                .as_u64()
                .is_some_and(|acknowledged| (1..=version).contains(&acknowledged)) => {}
        _ => return Err("notice acknowledged_version out of range".to_string()),
    }
    Ok(())
}

fn validate_operation_record(value: &Value) -> Result<(), String> {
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

fn validate_notices_db(db: &Value) -> Result<(), String> {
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
