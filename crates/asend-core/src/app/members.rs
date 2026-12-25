use serde_json::Value;

use super::{
    decode_hex_exact, enum_field, has_exact_keys, hex, hex_field, optional_positive_u64,
    positive_u64_field, u64_field, valid_operation_id, AppError, AppResult, AppService,
};
use crate::persist::PersistentJson;

pub const MEMBERS_FILE: &str = "desktop-members.json";
pub const MEMBERS_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub struct MemberPermissionRequest {
    pub operation_id: String,
    pub conversation_id: String,
    pub member_domain: String,
    pub member_peer: String,
    pub base_version: u64,
    pub permission: String,
    pub scope: String,
    pub expires_at_ms: Option<u64>,
}

impl AppService {
    fn members_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, MEMBERS_FILE, MEMBERS_FORMAT_VERSION)
    }

    fn load_members_db(&self) -> AppResult<Value> {
        let file = self.members_file();
        let Some(db) = super::load_doc(&file, "CORRUPT_MEMBERS", "members")? else {
            return Ok(default_members_db());
        };
        validate_members_db(&db).map_err(|error| AppError::internal("CORRUPT_MEMBERS", error))?;
        Ok(db)
    }

    fn write_members_db(&self, db: &Value) -> AppResult<()> {
        validate_members_db(db).map_err(|error| AppError::internal("CORRUPT_MEMBERS", error))?;
        super::save_doc(&self.members_file(), db, "CORRUPT_MEMBERS", "members")
    }

    pub fn members_document(&self) -> AppResult<Value> {
        let _guard = self
            .members_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.load_members_db()
    }

    pub fn members_json(&self) -> AppResult<Value> {
        let _guard = self
            .members_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let groups = self.list_groups()?;
        let rules = self.load_members_db()?;
        let now = self.now_ms();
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

    pub fn update_member_permission(&self, request: &MemberPermissionRequest) -> AppResult<Value> {
        if !valid_operation_id(&request.operation_id) {
            return Err(AppError::invalid("INVALID_MEMBER", "invalid operation_id"));
        }
        if decode_hex_exact(&request.conversation_id, 16).is_none()
            || decode_hex_exact(&request.member_domain, 16).is_none()
            || decode_hex_exact(&request.member_peer, 16).is_none()
        {
            return Err(AppError::invalid("INVALID_MEMBER", "invalid ids"));
        }
        if !matches!(request.permission.as_str(), "allow" | "deny" | "inherit") {
            return Err(AppError::invalid("INVALID_MEMBER", "permission invalid"));
        }
        if !matches!(request.scope.as_str(), "all" | "messages" | "files") {
            return Err(AppError::invalid("INVALID_MEMBER", "scope invalid"));
        }
        if request.expires_at_ms == Some(0) {
            return Err(AppError::invalid(
                "INVALID_MEMBER",
                "expires_at_ms must be >= 1",
            ));
        }
        let _guard = self
            .members_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut db = self.load_members_db()?;
        let member_key = format!("{}:{}", request.member_domain, request.member_peer);
        if let Some(existing) = db["operations"].get(&request.operation_id) {
            let same = existing["kind"] == "permission"
                && existing["conversation_id"] == request.conversation_id
                && existing["member"] == member_key
                && existing["permission"] == request.permission
                && existing["scope"] == request.scope
                && existing["expires_at_ms"] == serde_json::json!(request.expires_at_ms)
                && existing["base_version"] == request.base_version;
            if !same {
                return Err(AppError::conflict(
                    "OPERATION_CONFLICT",
                    "operation_id already used for a different request",
                ));
            }
            return Ok(serde_json::json!({
                "api_version": 1,
                "operation_id": request.operation_id,
                "status": "applied",
                "kind": "permission",
                "conversation_id": request.conversation_id,
                "member": member_key,
                "version": existing["result_version"],
            }));
        }
        let groups = self.list_groups()?;
        let group = groups
            .iter()
            .find(|group| hex(&group.conversation_id) == request.conversation_id)
            .ok_or_else(|| AppError::not_found("GROUP_NOT_FOUND", "group not found"))?;
        let member = group
            .members
            .iter()
            .find(|member| {
                hex(&member.subject.domain_id) == request.member_domain
                    && hex(&member.subject.peer_id) == request.member_peer
            })
            .ok_or_else(|| AppError::not_found("MEMBER_NOT_FOUND", "member not found"))?;
        if member.revoked {
            return Err(AppError::conflict(
                "MEMBER_REVOKED",
                "revoked member cannot change permissions",
            ));
        }
        let current_version = db["groups"]
            .get(&request.conversation_id)
            .and_then(|group| group["version"].as_u64())
            .unwrap_or(0);
        if request.base_version != current_version {
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "member permissions changed; reload first",
            ));
        }
        let next_version = current_version + 1;
        if request.permission == "inherit" {
            if let Some(group) = db["groups"].get_mut(&request.conversation_id) {
                if let Some(members) = group["members"].as_object_mut() {
                    members.remove(&member_key);
                }
                group["version"] = serde_json::json!(next_version);
            }
        } else {
            let group = &mut db["groups"][&request.conversation_id];
            if group.is_null() {
                *group = serde_json::json!({"version": next_version, "members": {}});
            }
            group["version"] = serde_json::json!(next_version);
            group["members"][&member_key] = serde_json::json!({
                "permission": request.permission,
                "scope": request.scope,
                "expires_at_ms": request.expires_at_ms,
            });
        }
        let timestamp = self.now_ms();
        db["operations"][&request.operation_id] = serde_json::json!({
            "kind": "permission",
            "conversation_id": request.conversation_id,
            "member": member_key,
            "permission": request.permission,
            "scope": request.scope,
            "expires_at_ms": request.expires_at_ms,
            "base_version": request.base_version,
            "result_version": next_version,
            "result_ms": timestamp,
        });
        self.write_members_db(&db)?;
        Ok(serde_json::json!({
            "api_version": 1,
            "operation_id": request.operation_id,
            "status": "applied",
            "kind": "permission",
            "conversation_id": request.conversation_id,
            "member": member_key,
            "version": next_version,
        }))
    }
}

pub fn member_effective(rule: Option<&Value>, revoked: bool, now: u64) -> Value {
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

fn default_members_db() -> Value {
    serde_json::json!({ "groups": {}, "operations": {} })
}

fn valid_member_key(value: &str) -> bool {
    let Some((domain, peer)) = value.split_once(':') else {
        return false;
    };
    decode_hex_exact(domain, 16).is_some() && decode_hex_exact(peer, 16).is_some()
}

fn validate_member_rule(rule: &Value) -> Result<(), String> {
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

fn validate_members_operation(value: &Value) -> Result<(), String> {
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

fn validate_members_db(db: &Value) -> Result<(), String> {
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
