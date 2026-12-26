use std::collections::BTreeMap;

use serde_json::Value;

use super::{
    decode_hex_exact, has_exact_keys, hex, u64_field, valid_operation_id, AppError, AppResult,
    AppService,
};
use crate::persist::PersistentJson;

pub const GROUP_TITLES_FILE: &str = "desktop-group-titles.json";
pub const GROUP_TITLES_FORMAT_VERSION: u32 = 1;
pub const MAX_GROUP_TITLE_CHARS: usize = 64;

pub type GroupTitles = BTreeMap<String, String>;

impl AppService {
    fn group_titles_file(&self) -> PersistentJson {
        PersistentJson::new(
            &self.data_dir,
            GROUP_TITLES_FILE,
            GROUP_TITLES_FORMAT_VERSION,
        )
    }

    fn load_group_titles_db(&self) -> AppResult<Value> {
        let file = self.group_titles_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_GROUP_TITLES", "group titles")? else {
            return Ok(default_group_titles_db());
        };
        validate_group_titles_db(&db)
            .map_err(|error| AppError::internal("CORRUPT_GROUP_TITLES", error))?;
        Ok(db)
    }

    fn write_group_titles_db(&self, db: &Value) -> AppResult<()> {
        validate_group_titles_db(db)
            .map_err(|error| AppError::internal("CORRUPT_GROUP_TITLES", error))?;
        super::save_doc(
            &self.group_titles_file(),
            db,
            "CORRUPT_GROUP_TITLES",
            "group titles",
        )
    }

    pub fn group_titles(&self) -> AppResult<GroupTitles> {
        let _guard = self
            .group_titles_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let db = self.load_group_titles_db()?;
        let mut titles = GroupTitles::new();
        if let Some(entries) = db["titles"].as_object() {
            for (conversation_id, value) in entries {
                if let Some(title) = value.as_str() {
                    titles.insert(conversation_id.clone(), title.to_string());
                }
            }
        }
        Ok(titles)
    }

    pub fn set_group_title(
        &self,
        operation_id: &str,
        conversation_id: [u8; 16],
        title: &str,
    ) -> AppResult<Value> {
        if !valid_operation_id(operation_id) {
            return Err(AppError::invalid(
                "INVALID_GROUP_TITLE",
                "invalid operation_id",
            ));
        }
        if conversation_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_GROUP_TITLE",
                "zero conversation_id",
            ));
        }
        let title = validate_group_title(title)?;
        let conversation_hex = hex(&conversation_id);
        let _guard = self
            .group_titles_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut db = self.load_group_titles_db()?;
        if let Some(existing) = db["operations"].get(operation_id) {
            let same = existing["kind"] == "title"
                && existing["conversation_id"] == conversation_hex
                && existing["title"] == title;
            if !same {
                return Err(AppError::conflict(
                    "OPERATION_CONFLICT",
                    "operation_id already used for a different request",
                ));
            }
            return Ok(group_title_response(
                operation_id,
                &conversation_hex,
                &title,
            ));
        }
        let summary = self.conversation(conversation_id)?.ok_or_else(|| {
            AppError::not_found("CONVERSATION_NOT_FOUND", "conversation not found")
        })?;
        if summary.kind != "group" {
            return Err(AppError::invalid(
                "INVALID_GROUP_TITLE",
                "only group conversations have a local title",
            ));
        }
        let timestamp = self.now_ms();
        db["titles"][&conversation_hex] = Value::String(title.clone());
        db["operations"][operation_id] = serde_json::json!({
            "kind": "title",
            "conversation_id": conversation_hex,
            "title": title,
            "result_ms": timestamp,
        });
        self.write_group_titles_db(&db)?;
        Ok(group_title_response(
            operation_id,
            &conversation_hex,
            &title,
        ))
    }
}

fn group_title_response(operation_id: &str, conversation_hex: &str, title: &str) -> Value {
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "title",
        "conversation_id": conversation_hex,
        "title": title,
        "name_trusted": false,
    })
}

fn validate_group_title(title: &str) -> AppResult<String> {
    let trimmed = title.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > MAX_GROUP_TITLE_CHARS || trimmed.chars().any(char::is_control) {
        return Err(AppError::invalid(
            "INVALID_GROUP_TITLE",
            format!(
                "title must be 1..={MAX_GROUP_TITLE_CHARS} characters without control characters"
            ),
        ));
    }
    Ok(trimmed.to_string())
}

fn default_group_titles_db() -> Value {
    serde_json::json!({ "api_version": 1, "titles": {}, "operations": {} })
}

fn validate_group_titles_db(db: &Value) -> Result<(), String> {
    let root = db
        .as_object()
        .ok_or("group titles document must be an object")?;
    if !has_exact_keys(root, &["api_version", "titles", "operations"]) {
        return Err("group titles document fields mismatch".to_string());
    }
    if root.get("api_version").and_then(Value::as_u64) != Some(1) {
        return Err("group titles api_version must be 1".to_string());
    }
    let titles = root["titles"]
        .as_object()
        .ok_or("titles must be an object")?;
    for (conversation_id, title) in titles {
        if decode_hex_exact(conversation_id, 16).is_none() {
            return Err("group title conversation_id invalid".to_string());
        }
        let title = title.as_str().ok_or("group title must be a string")?;
        validate_group_title(title).map_err(|_| "group title invalid".to_string())?;
    }
    let operations = root["operations"]
        .as_object()
        .ok_or("operations must be an object")?;
    for (operation_id, operation) in operations {
        if !valid_operation_id(operation_id) {
            return Err("group title operation_id invalid".to_string());
        }
        let object = operation
            .as_object()
            .ok_or("group title operation must be an object")?;
        if !has_exact_keys(object, &["kind", "conversation_id", "title", "result_ms"]) {
            return Err("group title operation fields mismatch".to_string());
        }
        if object.get("kind").and_then(Value::as_str) != Some("title") {
            return Err("group title operation kind invalid".to_string());
        }
        let conversation_id = object
            .get("conversation_id")
            .and_then(Value::as_str)
            .ok_or("group title operation conversation_id missing")?;
        if decode_hex_exact(conversation_id, 16).is_none() {
            return Err("group title operation conversation_id invalid".to_string());
        }
        let title = object
            .get("title")
            .and_then(Value::as_str)
            .ok_or("group title operation title missing")?;
        validate_group_title(title)
            .map_err(|_| "group title operation title invalid".to_string())?;
        if !u64_field(object, "result_ms") {
            return Err("group title operation result_ms invalid".to_string());
        }
    }
    Ok(())
}
