use crate::prelude::*;
use crate::*;

pub(crate) async fn send_group(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, local_domain, local_peer, conversation_id, member_inputs, text) =
        parse_group_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let sender = Subject::new(local_domain, local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, sender)
        .map_err(api_failure)?;
    let members = member_inputs
        .into_iter()
        .map(|member| GroupMemberRequest {
            domain: member.domain,
            peer: member.peer,
            endpoint: member.endpoint,
            addr: member.addr,
            key: member.key,
        })
        .collect();
    let request = GroupSendRequest {
        operation_id: operation_id.clone(),
        caller,
        conversation_id,
        members,
        text,
        trust_policy: TrustPolicy::RequireActive,
        timeout: Some(DEFAULT_GROUP_SEND_TIMEOUT),
        quota: 64,
        save_bindings: false,
    };
    let context = state.runtime_engine.context();
    let outcome = state
        .app
        .send_group(&request, &context)
        .await
        .map_err(api_failure)?
        .value;
    let response = GroupSendResponse {
        api_version: 1,
        operation_id,
        status: "applied",
        message_id: hex(&outcome.message_id),
        conversation_id: hex(&outcome.conversation_id),
        delivered: outcome.delivered,
        offline: outcome.offline,
        failed: outcome.failed,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) fn send_response(
    operation_id: &str,
    message_id: &str,
    conversation_id: &str,
    state: &str,
    result: Option<u32>,
    endpoint_id: &str,
) -> serde_json::Value {
    let response = MessageSendResponse {
        api_version: 1,
        operation_id: operation_id.to_string(),
        status: "applied",
        message_id: message_id.to_string(),
        conversation_id: conversation_id.to_string(),
        state: state.to_string(),
        result,
        endpoint_id: endpoint_id.to_string(),
    };
    serde_json::to_value(response).unwrap_or_default()
}

pub(crate) async fn create_conversation(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, local_domain, local_peer, target_domain, target_peer, target_endpoint) =
        parse_create_conversation_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let local = Subject::new(local_domain, local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, local)
        .map_err(api_failure)?;
    let target = Subject::new(target_domain, target_peer);
    let summary = state
        .app
        .create_conversation(&caller, &operation_id, target, target_endpoint)
        .map_err(api_failure)?;
    let app = state.app.clone();
    let (contacts, show_preview) = async_db(move || {
        let contacts = app.contacts().map_err(api_failure)?;
        let show_preview = show_preview_enabled(&app)?;
        Ok((contacts, show_preview))
    })
    .await?;
    let mut value = conversation_summary_json(&summary, &contacts, show_preview, None);
    value["api_version"] = serde_json::json!(1);
    value["status"] = serde_json::json!("created");
    Ok(value)
}

pub(crate) async fn send_message(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (
        operation_id,
        local_domain,
        local_peer,
        conversation_id,
        addr,
        target_domain,
        target_peer,
        target_endpoint,
        delivery,
        text,
    ) = parse_send_body(body)?;
    recheck_write_permission(state, token, origin)?;
    {
        let status = state.runtime_status.lock().await;
        if status.running {
            let matches = status.domain_id.as_deref() == Some(hex(&local_domain).as_str())
                && status.peer_id.as_deref() == Some(hex(&local_peer).as_str());
            if !matches {
                return Err((
                    409,
                    "RUNTIME_SUBJECT_MISMATCH",
                    "running runtime uses a different local subject".to_string(),
                ));
            }
        }
    }
    let local = Subject::new(local_domain, local_peer);
    let caller = state
        .app
        .caller(CallerKind::Desktop, local)
        .map_err(api_failure)?;
    let target = Subject::new(target_domain, target_peer);
    let request = MessageSendRequest {
        operation_id: operation_id.clone(),
        caller,
        conversation_id,
        addr,
        target,
        trust_subject: target,
        target_endpoint,
        text,
        delivery,
        message_id: None,
        trust_policy: TrustPolicy::RequireActive,
        validate_conversation: true,
        attempts: 2,
        retry_delay: DEFAULT_MESSAGE_RETRY_DELAY,
        retry_connect_only: true,
        timeout: Some(DEFAULT_MESSAGE_SEND_TIMEOUT),
        save_binding_on_success: false,
    };
    let context = state.runtime_engine.context();
    let outcome: MessageSendOutcome = state
        .app
        .send_message(&request, &context)
        .await
        .map_err(api_failure)?
        .value;
    Ok(send_response(
        &operation_id,
        &hex(&outcome.message_id),
        &hex(&outcome.conversation_id),
        &format!("{:?}", outcome.state),
        outcome.result,
        &hex(&outcome.endpoint_id),
    ))
}
