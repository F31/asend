use crate::prelude::*;
use crate::*;

pub(crate) async fn relay_send(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let request_body = parse_relay_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    {
        let status = state.runtime_status.lock().await;
        if status.running {
            let ok = status.domain_id.as_deref() == Some(hex(&request_body.local_domain).as_str())
                && status.peer_id.as_deref() == Some(hex(&request_body.local_peer).as_str());
            if !ok {
                return Err((
                    409,
                    "RUNTIME_SUBJECT_MISMATCH",
                    "running runtime uses different local subject".to_string(),
                ));
            }
        }
    }
    let caller = state
        .app
        .caller(
            CallerKind::Desktop,
            Subject::new(request_body.local_domain, request_body.local_peer),
        )
        .map_err(api_failure)?;
    let request = RelaySendRequest {
        operation_id: request_body.operation_id,
        caller,
        addr: request_body.addr,
        target: Subject::new(request_body.target_domain, request_body.target_peer),
        target_endpoint: request_body.target_endpoint,
        delivery: request_body.delivery,
        relay_kind: request_body.relay_kind,
        text: request_body.text,
    };
    let context = state.runtime_engine.context();
    Ok(state
        .app
        .relay_send(&request, &context)
        .await
        .map_err(api_failure)?
        .value)
}

pub(crate) async fn relay_settings_update(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let request = parse_relay_settings_body(body)?;
    recheck_write_permission(state, token, origin)?;
    state
        .app
        .relay_settings_update(
            request.base_revision,
            request.mode.as_str(),
            request.authorized_endpoints,
            request.expires_at_ms,
        )
        .await
        .map_err(api_failure)
}

pub(crate) async fn relay_clear(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    parse_empty_object(body, "INVALID_RELAY")?;
    recheck_write_permission(state, token, origin)?;
    state.app.relay_clear().await.map_err(api_failure)
}

pub(crate) async fn relay_action(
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
    state
        .app
        .relay_action(message_id, action)
        .await
        .map_err(api_failure)
}
