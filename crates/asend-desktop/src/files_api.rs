use crate::prelude::*;
use crate::*;

pub(crate) fn pause_file_transfer(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, transfer_id_hex) = parse_file_action_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let transfer_id: [u8; 16] = decode_hex_exact(&transfer_id_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            (
                400,
                "INVALID_FILE_ACTION",
                "invalid transfer_id".to_string(),
            )
        })?;
    let outcome = state
        .app
        .pause_file(&operation_id, transfer_id)
        .map_err(api_failure)?
        .value;
    let response = FileActionResponse {
        api_version: 1,
        operation_id: outcome.operation_id,
        status: "applied",
        kind: outcome.kind,
        transfer_id: hex(&outcome.transfer_id),
        state: outcome.state,
        epoch: outcome.epoch,
        ranges: None,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) fn resume_file_transfer(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, transfer_id_hex) = parse_file_action_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let transfer_id: [u8; 16] = decode_hex_exact(&transfer_id_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            (
                400,
                "INVALID_FILE_ACTION",
                "invalid transfer_id".to_string(),
            )
        })?;
    let outcome = state
        .app
        .resume_file(&operation_id, transfer_id)
        .map_err(api_failure)?
        .value;
    let response = FileActionResponse {
        api_version: 1,
        operation_id: outcome.operation_id,
        status: "applied",
        kind: outcome.kind,
        transfer_id: hex(&outcome.transfer_id),
        state: outcome.state,
        epoch: outcome.epoch,
        ranges: Some(outcome.ranges),
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) fn put_contact(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    path: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    const CODE: &str = "INVALID_CONTACT";
    let suffix = path
        .strip_prefix(ROUTE_CONTACTS_PREFIX)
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
    let display_name = parse_contact_update_body(body)?;
    recheck_write_permission(state, token, origin)?;
    state
        .app
        .put_contact(domain_id, peer_id, display_name.as_deref())
        .map_err(api_failure)?;
    let contacts = state.app.contacts().map_err(api_failure)?;
    let subject = Subject::new(domain_id, peer_id);
    Ok(serde_json::json!({
        "api_version": 1,
        "status": "saved",
        "contact": participant_summary_json(&subject, &contacts),
    }))
}

pub(crate) async fn send_file(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let request = parse_file_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let local = Subject::new(request.local_domain, request.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, local)
        .map_err(api_failure)?;
    let app_request = FileSendRequest {
        operation_id: request.operation_id.clone(),
        caller,
        conversation_id: Some(request.conversation_id),
        addr: request.addr,
        data_addr: request.data_addr,
        target_selector: TargetSelector::Explicit {
            domain: request.target_domain,
            peer: request.target_peer,
            endpoint: request.target_endpoint,
        },
        transfer_id: None,
        path: PathBuf::from(request.path),
        trust_policy: TrustPolicy::RequireActive,
        require_conversation: true,
        record_local_commit: true,
        activate_binding_after_success: false,
    };
    let context = state.runtime_engine.context();
    let outcome: FileSendOutcome = state
        .app
        .send_file(&app_request, &context)
        .await
        .map_err(api_failure)?
        .value;
    let response = FileSendResponse {
        api_version: 1,
        operation_id: outcome.operation_id,
        status: "applied",
        kind: "send",
        transfer_id: hex(&outcome.transfer_id),
        conversation_id: outcome
            .conversation_id
            .map(|id| hex(&id))
            .unwrap_or_default(),
        state: "SAVED",
        final_digest: hex(&outcome.final_digest),
        epoch: outcome.route_epoch,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) async fn resume_send_file(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let request = parse_file_resume_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let local = Subject::new(request.local_domain, request.local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, local)
        .map_err(api_failure)?;
    let app_request = FileResumeSendRequest {
        operation_id: request.operation_id.clone(),
        caller,
        conversation_id: Some(request.conversation_id),
        addr: request.addr,
        data_addr: request.data_addr,
        target_selector: TargetSelector::Explicit {
            domain: request.target_domain,
            peer: request.target_peer,
            endpoint: request.target_endpoint,
        },
        transfer_id: request.transfer_id,
        last_epoch: request.last_epoch,
        path: PathBuf::from(request.path),
        trust_policy: TrustPolicy::RequireActive,
        require_conversation: true,
        record_local_commit: true,
        activate_binding_after_success: false,
    };
    let context = state.runtime_engine.context();
    let outcome: FileSendOutcome = state
        .app
        .resume_file_send(&app_request, &context)
        .await
        .map_err(api_failure)?
        .value;
    let response = FileSendResponse {
        api_version: 1,
        operation_id: outcome.operation_id,
        status: "applied",
        kind: "resume_send",
        transfer_id: hex(&outcome.transfer_id),
        conversation_id: outcome
            .conversation_id
            .map(|id| hex(&id))
            .unwrap_or_default(),
        state: "SAVED",
        final_digest: hex(&outcome.final_digest),
        epoch: outcome.route_epoch,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) fn bind_file_conversation(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (transfer_id, conversation_id) = parse_bind_file_conversation_body(body)?;
    recheck_write_permission(state, token, origin)?;
    state
        .app
        .bind_file_conversation(transfer_id, conversation_id)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "transfer_id": hex(&transfer_id),
        "conversation_id": conversation_id.map(|id| hex(&id)),
        "status": "applied",
    }))
}

pub(crate) fn files_json(app: &AppService) -> Result<serde_json::Value, ApiFailure> {
    let transfers = app.sanitized_transfers().map_err(api_failure)?;
    let recoveries: HashMap<[u8; 16], FileSendRecovery> = app
        .recoverable_file_sends()
        .map_err(api_failure)?
        .into_iter()
        .map(|recovery| (recovery.transfer_id, recovery))
        .collect();
    let items: Vec<serde_json::Value> = transfers
        .into_iter()
        .map(|transfer| {
            let recovery = if transfer.direction == "outgoing"
                && transfer.state.as_str() == "FAILED"
                && transfer.conversation_id.is_some()
            {
                recoveries.get(&transfer.transfer_id).filter(|recovery| {
                    recovery.local == transfer.local
                        && recovery.target == transfer.origin
                        && recovery.endpoint_id == transfer.endpoint_id
                })
            } else {
                None
            };
            let mut item = serde_json::json!({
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
            });
            if let Some(recovery) = recovery {
                item["name"] = serde_json::json!(recovery.file_name);
                item["retry"] = serde_json::json!({
                    "path": recovery.path,
                    "addr": recovery.addr,
                    "data_addr": recovery.data_addr,
                    "last_epoch": recovery.last_epoch,
                });
            }
            item
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "source": FILES_DB_FILE,
        "items": items,
        "capabilities": {
            "read_tasks": true,
            "pause": true,
            "resume": true,
            "resume_send": true,
        },
    }))
}

pub(crate) fn file_events_json(app: &AppService) -> Result<serde_json::Value, ApiFailure> {
    let events = app.file_events(100).map_err(api_failure)?;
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
        "source": FILES_DB_FILE,
        "events": items,
    }))
}

pub(crate) async fn nearby_scan(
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
        DEFAULT_DISCOVERY_BROWSE_TIMEOUT,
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
