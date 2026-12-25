use crate::prelude::*;
use crate::*;

pub(crate) fn valid_pairing_session_id(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) async fn pairing_start(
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
    let identity = state.app.identity().map_err(api_failure)?;
    let now = SystemTime::now();
    let deadline = now + DEFAULT_PAIRING_WINDOW;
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

pub(crate) async fn pairing_confirm(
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
    let remote_code = parse_pairing_confirm_body(body)?;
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
    let remote_endpoint = state
        .app
        .confirm_pairing(channel.session(), now)
        .map_err(api_failure)?;
    let bindings = state.app.binding_counts(now).map_err(api_failure)?;
    drop(host);
    Ok(serde_json::json!({
        "api_version": 1,
        "session_id": session_id,
        "state": "confirmed",
        "remote_endpoint_id": hex(&remote_endpoint),
        "bindings": bindings.trusted,
    }))
}

pub(crate) async fn pairing_cancel(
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
    parse_empty_object(body, "INVALID_PAIRING")?;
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

pub(crate) fn pair_code_json(code: &PairCode) -> serde_json::Value {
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

pub(crate) fn parse_pair_code_strict(text: &str) -> Result<PairCode, ApiFailure> {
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

pub(crate) fn connect_preview(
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
    let text = parse_connect_preview_body(body)?;
    let code = parse_pair_code_strict(&text)?;
    let mut value = pair_code_json(&code);
    value["preview_only"] = serde_json::json!(true);
    Ok(value)
}

pub(crate) fn connect_invite(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (domain, peer) = parse_connect_invite_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let identity = state.app.identity().map_err(api_failure)?;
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
