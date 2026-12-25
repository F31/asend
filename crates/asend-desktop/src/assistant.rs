use crate::prelude::*;
use crate::*;

pub(crate) fn assistant_json(app: &AppService) -> Result<serde_json::Value, ApiFailure> {
    let db = app.assistant_document().map_err(api_failure)?;
    let notices = app.notices_document().map_err(api_failure)?;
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

pub(crate) fn notice_source_id(notice_id: &str) -> [u8; 16] {
    let digest = asend_kernel::blake3_32(notice_id.as_bytes());
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    id
}

pub(crate) type SourceLookup = HashMap<[u8; 16], (String, u64)>;

pub(crate) type AssistSourceSet = (Vec<asend_core::assist::Source>, SourceLookup);

pub(crate) type DraftSourceSet = (
    Vec<asend_core::assist::Source>,
    SourceLookup,
    Vec<asend_core::assist::Claim>,
);

pub(crate) struct AllowedSources {
    versions: HashMap<[u8; 16], u64>,
}

impl asend_core::assist::SourceAccess for AllowedSources {
    fn can_read(&self, source_id: [u8; 16], version: u64) -> bool {
        self.versions.get(&source_id) == Some(&version)
    }
}

pub(crate) fn build_sources_from_notices(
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

pub(crate) fn sources_from_draft(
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

pub(crate) fn assistant_operation_replay(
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

pub(crate) fn generate_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, draft_id, kind, audience, source_notice_ids) =
        parse_assistant_generate_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = state.app.assistant_document().map_err(api_failure)?;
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
    let notices = state.app.notices_document().map_err(api_failure)?;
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
    state
        .app
        .save_assistant_document(&db)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "generate",
        "draft_id": draft_id,
        "requires_confirmation": true,
    }))
}

pub(crate) fn confirm_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    let operation_id = parse_assistant_action_body(body, "confirm")?;
    recheck_write_permission(state, token, origin)?;
    let mut db = state.app.assistant_document().map_err(api_failure)?;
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
    let notices = state.app.notices_document().map_err(api_failure)?;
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
    state
        .app
        .save_assistant_document(&db)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "confirm",
        "draft_id": draft_id,
    }))
}

pub(crate) fn publish_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    let (operation_id, notice_id, base_version) = parse_assistant_publish_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let mut db = state.app.assistant_document().map_err(api_failure)?;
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
    let notices = state.app.notices_document().map_err(api_failure)?;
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
    state
        .app
        .save_assistant_document(&db)
        .map_err(api_failure)?;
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

pub(crate) fn discard_assistant_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    draft_id: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    if !valid_operation_id(draft_id) {
        return Err((400, "INVALID_ASSISTANT", "invalid draft_id".to_string()));
    }
    let operation_id = parse_assistant_action_body(body, "discard")?;
    recheck_write_permission(state, token, origin)?;
    let mut db = state.app.assistant_document().map_err(api_failure)?;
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
    state
        .app
        .save_assistant_document(&db)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "cleanup",
        "draft_id": draft_id,
    }))
}
