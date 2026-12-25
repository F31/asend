use crate::prelude::*;
use crate::*;

pub(crate) fn publish_notice(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, notice_id, base_version, notice_body, conversation_id) =
        parse_publish_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let request = NoticePublishRequest {
        operation_id,
        notice_id,
        base_version,
        body: notice_body,
        conversation_id,
    };
    state.app.publish_notice(&request).map_err(api_failure)
}

pub(crate) fn acknowledge_notice(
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
    state
        .app
        .acknowledge_notice(notice_id, &operation_id, version)
        .map_err(api_failure)
}

pub(crate) fn update_member_permission(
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
    let request = MemberPermissionRequest {
        operation_id,
        conversation_id,
        member_domain,
        member_peer,
        base_version,
        permission,
        scope,
        expires_at_ms,
    };
    state
        .app
        .update_member_permission(&request)
        .map_err(api_failure)
}
