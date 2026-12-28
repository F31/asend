use crate::prelude::*;
use crate::*;

pub(crate) async fn handle_connection(
    mut stream: TcpStream,
    state: Arc<ServerState>,
    _connection_permit: tokio::sync::OwnedSemaphorePermit,
    request_permits: Arc<Semaphore>,
) {
    let read = tokio::time::timeout(HTTP_REQUEST_TIMEOUT, read_http_request(&mut stream)).await;
    let (request, too_large) = match read {
        Err(_) => {
            let response = api_error(&(
                408,
                "REQUEST_TIMEOUT",
                "request deadline exceeded".to_string(),
            ));
            finish_http_response(&mut stream, &response).await;
            return;
        }
        Ok(Err(())) => return,
        Ok(Ok(result)) => result,
    };
    let Ok(_request_permit) = request_permits.try_acquire_owned() else {
        let response = api_error(&(
            503,
            "SERVER_BUSY",
            "too many in-flight requests".to_string(),
        ));
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        return;
    };
    let text = String::from_utf8_lossy(&request);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut parts = head.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let host = header_value(head, "host").unwrap_or("");
    let origin = header_value(head, "origin");
    let token = header_value(head, "x-asend-token").unwrap_or("");
    let response = if !state
        .allowed_hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        api_error(&(
            403,
            "INVALID_HOST",
            "host must match local server".to_string(),
        ))
    } else if origin.is_some_and(|origin| {
        !state
            .allowed_origins
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    }) {
        api_error(&(
            403,
            "INVALID_ORIGIN",
            "origin must match local server".to_string(),
        ))
    } else if method == "GET" {
        match path {
            "/" => respond(
                "200 OK",
                "text/html; charset=utf-8",
                &INDEX_HTML.replace("__ASEND_TOKEN__", &state.token),
            ),
            "/style.css" => respond("200 OK", "text/css; charset=utf-8", style_css()),
            "/app.js" => respond("200 OK", "text/javascript; charset=utf-8", app_js()),
            ROUTE_SNAPSHOT => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let result = match parse_snapshot_query(query) {
                        Ok((offset, limit)) => {
                            let app = state.app.clone();
                            async_db(move || snapshot_json(&app, offset, limit)).await
                        }
                        Err(failure) => Err(failure),
                    };
                    match result {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_PREFERENCES => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.app.preferences_json() {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            ROUTE_RUNTIME => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match runtime_info(&state).await {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_MEMBERS => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.app.members_json() {
                        Ok(value) => projection_json(&value),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            path if path.starts_with(ROUTE_CONVERSATIONS_PREFIX)
                && path.ends_with(ROUTE_CONVERSATION_MESSAGES_SUFFIX) =>
            {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let conversation_hex = &path[ROUTE_CONVERSATIONS_PREFIX.len()
                        ..path.len() - ROUTE_CONVERSATION_MESSAGES_SUFFIX.len()];
                    match decode_hex_exact(conversation_hex, 16)
                        .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
                    {
                        None => api_error(&(
                            400,
                            "INVALID_CONVERSATION",
                            "invalid conversation_id".to_string(),
                        )),
                        Some(conversation_id) => {
                            let app = state.app.clone();
                            let result = match parse_conversation_history_query(query) {
                                Ok((limit, before_ms, before_id)) => {
                                    async_db(move || {
                                        conversation_messages_json(
                                            &app,
                                            conversation_id,
                                            limit,
                                            before_ms,
                                            before_id,
                                        )
                                    })
                                    .await
                                }
                                Err(failure) => Err(failure),
                            };
                            match result {
                                Ok(value) => projection_json(&value),
                                Err(failure) => api_error(&failure),
                            }
                        }
                    }
                }
            }
            path if path.starts_with(ROUTE_CONVERSATIONS_PREFIX) => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let conversation_hex = &path[ROUTE_CONVERSATIONS_PREFIX.len()..];
                    match decode_hex_exact(conversation_hex, 16)
                        .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
                    {
                        None => api_error(&(
                            400,
                            "INVALID_CONVERSATION",
                            "invalid conversation_id".to_string(),
                        )),
                        Some(conversation_id) => {
                            let app = state.app.clone();
                            match async_db(move || {
                                let contacts = app.contacts().map_err(api_failure)?;
                                conversation_detail_json(&app, conversation_id, &contacts)
                            })
                            .await
                            {
                                Ok(value) => projection_json(&value),
                                Err(failure) => api_error(&failure),
                            }
                        }
                    }
                }
            }
            ROUTE_INBOX => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let result = match parse_inbox_filter(query) {
                        Ok(query) => {
                            let app = state.app.clone();
                            async_db(move || inbox_json(&app, &query)).await
                        }
                        Err(failure) => Err(failure),
                    };
                    match result {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_ASSISTANT => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.assistant_lock.lock() {
                        Ok(_guard) => match assistant_json(&state.app) {
                            Ok(value) => projection_json(&value),
                            Err(failure) => api_error(&failure),
                        },
                        Err(_) => {
                            api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string()))
                        }
                    }
                }
            }
            ROUTE_FILES_EVENTS => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match file_events_json(&state.app) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_FILES => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let app = state.app.clone();
                    match async_db(move || files_json(&app)).await {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_DIRECTORY => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let app = state.app.clone();
                    match async_db(move || directory_json(&app)).await {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_RELAY_SETTINGS => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.app.relay_settings_get().await {
                        Ok(value) => projection_json(&value),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            ROUTE_FLOWS => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&flows_json())
                }
            }
            ROUTE_RELAY => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.app.relay_list_json().await {
                        Ok(value) => projection_json(&value),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            ROUTE_DEVICES => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&devices_json())
                }
            }
            ROUTE_HOSTING => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match hosting_health_json(&state) {
                        Ok(value) => projection_json(&value),
                        Err(failure) => api_error(&failure),
                    }
                }
            }
            ROUTE_RECOVERY => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    projection_json(&recovery_json())
                }
            }
            ROUTE_NOTICES => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    match state.app.notice_list_json() {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            path if path.starts_with(ROUTE_NOTICES_OPERATIONS_PREFIX) => {
                if !token_matches(&state.token, token) {
                    api_error(&(
                        401,
                        "UNAUTHORIZED",
                        "missing or invalid session token".to_string(),
                    ))
                } else {
                    let operation_id = &path[ROUTE_NOTICES_OPERATIONS_PREFIX.len()..];
                    match state.app.notice_operation_json(operation_id) {
                        Ok(value) => respond(
                            "200 OK",
                            "application/json; charset=utf-8",
                            &value.to_string(),
                        ),
                        Err(error) => api_error(&api_failure(error)),
                    }
                }
            }
            _ => api_error(&(404, "NOT_FOUND", "not found".to_string())),
        }
    } else if !token_matches(&state.token, token) {
        api_error(&(
            401,
            "UNAUTHORIZED",
            "missing or invalid session token".to_string(),
        ))
    } else if origin.is_none() {
        api_error(&(
            403,
            "INVALID_ORIGIN",
            "write requires same-origin".to_string(),
        ))
    } else if too_large {
        api_error(&(413, "PAYLOAD_TOO_LARGE", "body exceeds 16 KiB".to_string()))
    } else if method == "POST" && path == ROUTE_HOSTING_NODES {
        match register_hosting_node(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_DEVICE_GRANTS {
        match create_hosting_device_grant(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_GROUP_GRANTS {
        match create_hosting_group_grant(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_PERMITS {
        match issue_hosting_permit(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_AUTHORIZE {
        match authorize_hosting_action(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_ASSIGNMENTS {
        match create_hosting_assignment(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_LEASES {
        match acquire_hosting_lease(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_OBJECTS_IMPORT {
        match import_hosting_object(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_OBJECTS_SAVE {
        match save_hosting_object_local(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_CONTRIBUTIONS {
        match enable_hosting_contribution(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_CONTRIBUTIONS_UPLOAD {
        match record_hosting_contribution_upload(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_CONTRIBUTIONS_STOP {
        match stop_hosting_contribution(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_GRANTS_REVOKE {
        match revoke_hosting_grant(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_ASSIGNMENTS_REVOKE {
        match revoke_hosting_assignment(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_HOSTING_CLEANUP {
        match cleanup_hosting_assignment(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RELAY_CLEAR {
        match relay_clear(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RELAY_SETTINGS {
        match relay_settings_update(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RELAY_SEND {
        match relay_send(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_RELAY_PREFIX)
        && (path.ends_with(ROUTE_RELAY_COPY_SUFFIX) || path.ends_with(ROUTE_RELAY_IGNORE_SUFFIX))
    {
        let action = if path.ends_with(ROUTE_RELAY_COPY_SUFFIX) {
            "copy"
        } else {
            "ignore"
        };
        let message_id = &path[ROUTE_RELAY_PREFIX.len()..path.len() - action.len() - 1];
        match relay_action(&state, token, origin, message_id, action).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_GROUP_SEND {
        match send_group(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_CONVERSATIONS {
        match create_conversation(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_MESSAGES_SEND {
        match send_message(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_CONNECT_SESSION_START {
        match pairing_start(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_CONNECT_SESSION_PREFIX)
        && path.ends_with(ROUTE_CONFIRM_SUFFIX)
    {
        let session_id =
            &path[ROUTE_CONNECT_SESSION_PREFIX.len()..path.len() - ROUTE_CONFIRM_SUFFIX.len()];
        match pairing_confirm(&state, token, origin, session_id, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_CONNECT_SESSION_PREFIX)
        && path.ends_with(ROUTE_CONNECT_CANCEL_SUFFIX)
    {
        let session_id = &path
            [ROUTE_CONNECT_SESSION_PREFIX.len()..path.len() - ROUTE_CONNECT_CANCEL_SUFFIX.len()];
        match pairing_cancel(&state, token, origin, session_id, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_CONNECT_PREVIEW {
        match connect_preview(token, &state, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_CONNECT_INVITE {
        match connect_invite(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_NEARBY_SCAN {
        match nearby_scan(&state, token, origin, body).await {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_FILES_CONVERSATION {
        match bind_file_conversation(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_FILES_SEND {
        match send_file(&state, token, origin, body).await {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_FILES_SEND_RESUME {
        match resume_send_file(&state, token, origin, body).await {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_FILES_PAUSE {
        match pause_file_transfer(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_FILES_RESUME {
        match resume_file_transfer(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RUNTIME_START {
        match runtime_start(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RUNTIME_STOP {
        match runtime_stop(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RUNTIME_TRUST {
        match runtime_trust(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_RUNTIME_REVOKE {
        match runtime_revoke(&state, token, origin, body).await {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT" && path == ROUTE_MEMBERS {
        match update_member_permission(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT" && path.starts_with(ROUTE_CONTACTS_PREFIX) {
        match put_contact(&state, token, origin, path, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT"
        && path.starts_with(ROUTE_CONVERSATIONS_PREFIX)
        && path.ends_with(ROUTE_CONVERSATION_TITLE_SUFFIX)
    {
        match put_conversation_title(&state, token, origin, path, body) {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT"
        && path.starts_with(ROUTE_CONVERSATIONS_PREFIX)
        && path.ends_with(ROUTE_CONVERSATION_DRAFT_SUFFIX)
    {
        match put_conversation_draft(&state, token, origin, path, body) {
            Ok(value) => projection_json(&value),
            Err(failure) => api_error(&failure),
        }
    } else if method == "PUT" && path == ROUTE_PREFERENCES {
        match put_preferences(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_INBOX_READ {
        match mark_inbox_read(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST" && path == ROUTE_ASSISTANT_DRAFTS {
        match state.assistant_lock.lock() {
            Ok(_guard) => match generate_assistant_draft(&state, token, origin, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_ASSISTANT_DRAFTS_PREFIX)
        && path.ends_with(ROUTE_CONFIRM_SUFFIX)
    {
        let draft_id =
            &path[ROUTE_ASSISTANT_DRAFTS_PREFIX.len()..path.len() - ROUTE_CONFIRM_SUFFIX.len()];
        match state.assistant_lock.lock() {
            Ok(_guard) => match confirm_assistant_draft(&state, token, origin, draft_id, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_ASSISTANT_DRAFTS_PREFIX)
        && path.ends_with(ROUTE_ASSISTANT_DISCARD_SUFFIX)
    {
        let draft_id = &path[ROUTE_ASSISTANT_DRAFTS_PREFIX.len()
            ..path.len() - ROUTE_ASSISTANT_DISCARD_SUFFIX.len()];
        match state.assistant_lock.lock() {
            Ok(_guard) => match discard_assistant_draft(&state, token, origin, draft_id, body) {
                Ok(value) => respond(
                    "200 OK",
                    "application/json; charset=utf-8",
                    &value.to_string(),
                ),
                Err(failure) => api_error(&failure),
            },
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_ASSISTANT_DRAFTS_PREFIX)
        && path.ends_with(ROUTE_ASSISTANT_PUBLISH_SUFFIX)
    {
        let draft_id = &path[ROUTE_ASSISTANT_DRAFTS_PREFIX.len()
            ..path.len() - ROUTE_ASSISTANT_PUBLISH_SUFFIX.len()];
        match state.assistant_lock.lock() {
            Ok(_assistant_guard) => {
                match publish_assistant_draft(&state, token, origin, draft_id, body) {
                    Ok(value) => respond(
                        "200 OK",
                        "application/json; charset=utf-8",
                        &value.to_string(),
                    ),
                    Err(failure) => api_error(&failure),
                }
            }
            Err(_) => api_error(&(500, "IO_ERROR", "assistant lock poisoned".to_string())),
        }
    } else if method == "POST" && path == ROUTE_NOTICES {
        match publish_notice(&state, token, origin, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else if method == "POST"
        && path.starts_with(ROUTE_NOTICES_PREFIX)
        && path.ends_with(ROUTE_NOTICES_ACK_SUFFIX)
    {
        let notice_id =
            &path[ROUTE_NOTICES_PREFIX.len()..path.len() - ROUTE_NOTICES_ACK_SUFFIX.len()];
        match acknowledge_notice(&state, token, origin, notice_id, body) {
            Ok(value) => respond(
                "200 OK",
                "application/json; charset=utf-8",
                &value.to_string(),
            ),
            Err(failure) => api_error(&failure),
        }
    } else {
        api_error(&(405, "METHOD_NOT_ALLOWED", "method not allowed".to_string()))
    };
    finish_http_response(&mut stream, &response).await;
}
