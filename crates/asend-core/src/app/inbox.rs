use serde_json::Value;

use super::{
    decode_hex_exact, has_exact_keys, hex_field, hex_string_len, u64_field, valid_operation_id,
    AppError, AppResult, AppService,
};
use crate::persist::PersistentJson;

pub const INBOX_FILE: &str = "desktop-inbox.json";
pub const INBOX_FORMAT_VERSION: u32 = 1;

impl AppService {
    fn inbox_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, INBOX_FILE, INBOX_FORMAT_VERSION)
    }

    fn load_inbox_db(&self) -> AppResult<Value> {
        let file = self.inbox_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_INBOX", "inbox")? else {
            return Ok(default_inbox_db());
        };
        validate_inbox_db(&db).map_err(|error| AppError::internal("CORRUPT_INBOX", error))?;
        Ok(db)
    }

    fn write_inbox_db(&self, db: &Value) -> AppResult<()> {
        validate_inbox_db(db).map_err(|error| AppError::internal("CORRUPT_INBOX", error))?;
        super::save_doc(&self.inbox_file(), db, "CORRUPT_INBOX", "inbox")
    }

    pub fn mark_inbox_read(
        &self,
        operation_id: &str,
        conversation_id: &str,
        message_ids: &[String],
    ) -> AppResult<usize> {
        if !valid_operation_id(operation_id) {
            return Err(AppError::invalid("INVALID_INBOX", "invalid operation_id"));
        }
        decode_hex_exact(conversation_id, 16)
            .ok_or_else(|| AppError::invalid("INVALID_INBOX", "invalid conversation_id"))?;
        let mut ids_bytes = Vec::with_capacity(message_ids.len());
        for id in message_ids {
            let bytes: [u8; 16] = decode_hex_exact(id, 16)
                .ok_or_else(|| AppError::invalid("INVALID_INBOX", "invalid message_id"))?
                .try_into()
                .map_err(|_| AppError::invalid("INVALID_INBOX", "invalid message_id"))?;
            ids_bytes.push(bytes);
        }
        let conversation_bytes: [u8; 16] = decode_hex_exact(conversation_id, 16)
            .ok_or_else(|| AppError::invalid("INVALID_INBOX", "invalid conversation_id"))?
            .try_into()
            .map_err(|_| AppError::invalid("INVALID_INBOX", "invalid conversation_id"))?;
        let _guard = self
            .inbox_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut db = self.load_inbox_db()?;
        if let Some(existing) = db["operations"].get(operation_id) {
            let same = existing["kind"] == "read"
                && existing["conversation_id"] == conversation_id
                && existing["message_ids"] == serde_json::json!(message_ids);
            if !same {
                return Err(AppError::conflict(
                    "OPERATION_CONFLICT",
                    "operation_id already used for a different request",
                ));
            }
            return Ok(message_ids.len());
        }
        self.mark_conversation_read(conversation_bytes, &ids_bytes)?;
        db["operations"][operation_id] = serde_json::json!({
            "kind": "read",
            "conversation_id": conversation_id,
            "message_ids": message_ids,
            "result_ms": self.now_ms(),
        });
        self.write_inbox_db(&db)?;
        Ok(message_ids.len())
    }
}

fn default_inbox_db() -> Value {
    serde_json::json!({ "read_messages": [], "drafts": [], "operations": {} })
}

fn valid_inbox_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn validate_inbox_db(db: &Value) -> Result<(), String> {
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
            .is_some_and(|text| !text.trim().is_empty() && text.len() <= super::NOTICE_BODY_LIMIT);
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
        ) && object.get("kind").and_then(|value| value.as_str()) == Some("read")
            && hex_field(object, "conversation_id", 16)
            && u64_field(object, "result_ms")
            && object
                .get("message_ids")
                .and_then(|value| value.as_array())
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
