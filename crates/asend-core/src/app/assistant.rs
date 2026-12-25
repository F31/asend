use serde_json::Value;

use super::{
    enum_field, has_exact_keys, positive_u64_field, str_field_len, u64_field, valid_notice_id,
    valid_operation_id, validate_notice_body, AppError, AppResult, AppService,
};
use crate::persist::PersistentJson;

pub const ASSISTANT_FILE: &str = "desktop-assistant.json";
pub const ASSISTANT_FORMAT_VERSION: u32 = 1;

impl AppService {
    fn assistant_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, ASSISTANT_FILE, ASSISTANT_FORMAT_VERSION)
    }

    pub fn assistant_document(&self) -> AppResult<Value> {
        let file = self.assistant_file();
        let Some(mut db) = super::load_doc(&file, "CORRUPT_ASSISTANT", "assistant")? else {
            return Ok(default_assistant_db());
        };
        validate_assistant_db(&db)
            .map_err(|error| AppError::internal("CORRUPT_ASSISTANT", error))?;
        if !db
            .as_object()
            .is_some_and(|object| object.contains_key("operations"))
        {
            db["operations"] = serde_json::json!({});
        }
        Ok(db)
    }

    pub fn save_assistant_document(&self, db: &Value) -> AppResult<()> {
        validate_assistant_db(db)
            .map_err(|error| AppError::internal("CORRUPT_ASSISTANT", error))?;
        super::save_doc(&self.assistant_file(), db, "CORRUPT_ASSISTANT", "assistant")
    }
}

fn default_assistant_db() -> Value {
    serde_json::json!({ "drafts": [], "operations": {} })
}

fn validate_assistant_operation(value: &Value) -> Result<(), String> {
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

fn validate_assistant_db(db: &Value) -> Result<(), String> {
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
