use crate::prelude::*;
use crate::*;

pub(crate) fn snapshot_json(
    app: &AppService,
    offset: usize,
    limit: usize,
) -> Result<serde_json::Value, ApiFailure> {
    let snapshot = app.snapshot().map_err(api_failure)?;
    let mut deliveries = snapshot.deliveries;
    deliveries.sort_by(|a, b| {
        (
            a.target.domain_id,
            a.target.peer_id,
            a.endpoint_id,
            a.message_id,
        )
            .cmp(&(
                b.target.domain_id,
                b.target.peer_id,
                b.endpoint_id,
                b.message_id,
            ))
    });
    let total = deliveries.len();
    let start = offset.min(total);
    let end = start.saturating_add(limit).min(total);
    let next_cursor = if end < total {
        Some(format!("{end:x}"))
    } else {
        None
    };
    let page: Vec<serde_json::Value> = deliveries[start..end].iter().map(delivery_json).collect();
    let generated_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Ok(serde_json::json!({
        "api_version": 1,
        "read_only": true,
        "meta": {
            "account_generation": null,
            "policy_version": null,
            "service_state": "unknown",
            "generated_ms": generated_ms,
        },
        "counts": {
            "messages": snapshot.counts.messages,
            "deliveries": snapshot.counts.deliveries,
            "receipt_evidence": snapshot.counts.receipt_evidence,
        },
        "deliveries": page,
        "next_cursor": next_cursor,
    }))
}

pub(crate) fn parse_snapshot_query(query: &str) -> Result<(usize, usize), ApiFailure> {
    let params = QueryParams::parse(query);
    let limit = match params.get("limit") {
        None => 50,
        Some(value) => value
            .parse::<usize>()
            .ok()
            .filter(|value| (1..=100).contains(value))
            .ok_or_else(|| (400, "INVALID_LIMIT", "limit must be 1..=100".to_string()))?,
    };
    let offset = match params.get("cursor") {
        None => 0,
        Some(value) => usize::from_str_radix(value, 16)
            .map_err(|_| (400, "INVALID_CURSOR", "invalid opaque cursor".to_string()))?,
    };
    Ok((offset, limit))
}

pub(crate) fn unavailable_projection(
    missing: &[&str],
    promised_auto_takeover: bool,
) -> serde_json::Value {
    serde_json::json!({
        "api_version": 1,
        "available": false,
        "state": "unavailable",
        "reason_code": "NOT_IMPLEMENTED",
        "missing": missing,
        "promised_auto_takeover": promised_auto_takeover,
        "checked_at_ms": now_ms(),
        "items": [],
    })
}

pub(crate) fn flows_json() -> serde_json::Value {
    let flow = |local: bool, loopback: bool, missing: &[&str]| {
        serde_json::json!({
            "local_verified": local,
            "loopback_verified": loopback,
            "dual_machine_verified": false,
            "missing": missing,
        })
    };
    serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "flows": {
            "pairing": flow(true, true, &["dual_machine_platform"]),
            "send": flow(true, true, &["dual_machine_platform"]),
            "relay": flow(true, true, &["offline_retry", "dual_machine_platform"]),
            "files": flow(true, false, &["file_data_transfer_runtime", "dual_machine_platform"]),
            "group": flow(true, true, &["dual_machine_platform"]),
            "assistant": flow(true, false, &["real_model_provider", "cross_device_draft_sync"]),
            "hosting": flow(false, false, &["grant_model", "hosting_storage", "double_authorization"]),
            "recovery": flow(false, false, &["governance_replica", "file_source_health", "operator_views"]),
            "platform": flow(true, false, &["taskbar", "system_clipboard", "screen_reader_high_dpi"]),
        },
        "rules": {
            "preview_only": false,
            "does_not_claim_dual_machine": true,
        },
    })
}

pub(crate) fn devices_json() -> serde_json::Value {
    let unavailable = |missing: [&str; 3]| {
        serde_json::json!({
            "state": "unavailable",
            "reason_code": "NOT_IMPLEMENTED",
            "items": [],
            "missing": missing,
        })
    };
    serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "relay": unavailable([
            "relay_store",
            "target_confirmation",
            "dedup_loop_prevention",
        ]),
        "sync": unavailable([
            "sync_preferences",
            "authorized_device_rules",
            "expiry_and_dedup",
        ]),
        "capabilities": {
            "relay_send": false,
            "relay_receive": false,
            "clipboard_sync": false,
            "sync_preferences": false,
        },
    })
}

pub(crate) fn hosting_json() -> serde_json::Value {
    unavailable_projection(
        &[
            "grant_model",
            "hosting_storage",
            "double_authorization",
            "revocation_health_evidence",
        ],
        false,
    )
}

pub(crate) fn recovery_json() -> serde_json::Value {
    unavailable_projection(
        &[
            "governance_replica",
            "file_source_health",
            "operator_views",
            "drill_records",
        ],
        false,
    )
}

pub(crate) struct InboxQuery {
    filter: ConversationFilter,
    limit: usize,
    cursor: Option<ConversationCursor>,
}

pub(crate) fn parse_inbox_filter(query: &str) -> Result<InboxQuery, ApiFailure> {
    let params = QueryParams::parse(query);
    let filter = match params.get("filter") {
        None | Some("all") => ConversationFilter::All,
        Some("unread") => ConversationFilter::Unread,
        Some("devices") => ConversationFilter::Direct,
        Some(_) => {
            return Err((
                400,
                "INVALID_FILTER",
                "filter must be all, unread or devices".to_string(),
            ))
        }
    };
    let limit = match params.get("limit") {
        None => 50,
        Some(value) => value
            .parse::<usize>()
            .ok()
            .filter(|limit| (1..=100).contains(limit))
            .ok_or_else(|| (400, "INVALID_FILTER", "limit must be 1..=100".to_string()))?,
    };
    let before_ms = match params.get("before_ms") {
        None => None,
        Some(value) => Some(
            value
                .parse::<u64>()
                .map_err(|_| (400, "INVALID_FILTER", "invalid before_ms".to_string()))?,
        ),
    };
    let before_id = match params.get("before_id") {
        None => None,
        Some(value) => Some(
            decode_hex_exact(value, 16)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(|| (400, "INVALID_FILTER", "invalid before_id".to_string()))?,
        ),
    };
    if before_ms.is_some() != before_id.is_some() {
        return Err((
            400,
            "INVALID_FILTER",
            "before_ms and before_id must be paired".to_string(),
        ));
    }
    Ok(InboxQuery {
        filter,
        limit,
        cursor: before_ms
            .map(|last_created_ms| ConversationCursor::new(last_created_ms, before_id.unwrap())),
    })
}

pub(crate) fn show_preview_enabled(app: &AppService) -> Result<bool, ApiFailure> {
    let document = app.preferences_json().map_err(api_failure)?;
    Ok(document
        .get("preferences")
        .and_then(|value| value.get("alerts"))
        .and_then(|value| value.get("show_preview"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true))
}

pub(crate) fn conversation_summary_json(
    summary: &asend_kernel::ConversationSummary,
    contacts: &Contacts,
    show_preview: bool,
    title: Option<&str>,
) -> serde_json::Value {
    let participants: Vec<serde_json::Value> = summary
        .participants
        .iter()
        .map(|subject| participant_summary_json(subject, contacts))
        .collect();
    let preview = if show_preview && summary.last_content_type.as_deref() == Some("text/plain") {
        summary.last_preview.clone()
    } else {
        None
    };
    let direction = summary
        .last_direction
        .as_deref()
        .filter(|value| matches!(*value, "incoming" | "outgoing"));
    let last_message = summary.last_message_id.map(|id| {
        serde_json::json!({
            "message_id": hex(&id),
            "content_type": summary.last_content_type,
            "direction": direction,
            "preview": preview,
            "delivery": summary.last_delivery,
            "created_ms": summary.last_created_ms,
        })
    });
    serde_json::json!({
        "conversation_id": hex(&summary.conversation_id),
        "kind": summary.kind,
        "title": title,
        "name_trusted": false,
        "participants": participants,
        "message_count": summary.message_count,
        "unread_count": summary.unread_count,
        "last_created_ms": summary.last_created_ms,
        "last_message": last_message,
    })
}

pub(crate) fn participant_summary_json(
    subject: &Subject,
    contacts: &Contacts,
) -> serde_json::Value {
    let (display_name, initials, seed) = contacts_profile(contacts, subject);
    serde_json::json!({
        "domain_id": hex(&subject.domain_id),
        "peer_id": hex(&subject.peer_id),
        "display_name": display_name,
        "name_trusted": false,
        "avatar": {"kind": "generated", "initials": initials, "seed": seed},
    })
}

pub(crate) fn draft_json(draft: &ConversationDraft) -> serde_json::Value {
    serde_json::json!({
        "draft_id": draft.draft_id,
        "conversation_id": hex(&draft.conversation_id),
        "text": draft.text,
        "updated_ms": draft.updated_ms,
    })
}

pub(crate) fn put_conversation_draft(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    path: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let conversation_hex = path
        .strip_prefix(ROUTE_CONVERSATIONS_PREFIX)
        .and_then(|value| value.strip_suffix(ROUTE_CONVERSATION_DRAFT_SUFFIX))
        .ok_or_else(|| (404, "NOT_FOUND", "unknown path".to_string()))?;
    let conversation_id: [u8; 16] = decode_hex_exact(conversation_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            (
                400,
                "INVALID_CONVERSATION",
                "invalid conversation_id".to_string(),
            )
        })?;
    let text = parse_draft_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let draft = state
        .app
        .set_conversation_draft(conversation_id, &text)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation_id": hex(&conversation_id),
        "status": "saved",
        "draft": draft.as_ref().map(draft_json),
    }))
}

pub(crate) fn put_conversation_title(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    path: &str,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let conversation_hex = path
        .strip_prefix(ROUTE_CONVERSATIONS_PREFIX)
        .and_then(|value| value.strip_suffix(ROUTE_CONVERSATION_TITLE_SUFFIX))
        .ok_or_else(|| (404, "NOT_FOUND", "unknown path".to_string()))?;
    let conversation_id: [u8; 16] = decode_hex_exact(conversation_hex, 16)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            (
                400,
                "INVALID_CONVERSATION",
                "invalid conversation_id".to_string(),
            )
        })?;
    let (operation_id, title) = parse_group_title_body(body)?;
    recheck_write_permission(state, token, origin)?;
    state
        .app
        .set_group_title(&operation_id, conversation_id, &title)
        .map_err(api_failure)
}

pub(crate) fn inbox_json(
    app: &AppService,
    query: &InboxQuery,
) -> Result<serde_json::Value, ApiFailure> {
    let (page, totals) = app
        .conversation_page(query.filter, query.cursor, query.limit)
        .map_err(api_failure)?;
    let contacts = app.contacts().map_err(api_failure)?;
    let group_titles = app.group_titles().map_err(api_failure)?;
    let show_preview = show_preview_enabled(app)?;
    let conversations: Vec<serde_json::Value> = page
        .conversations
        .iter()
        .map(|item| {
            let title = if item.kind == "group" {
                group_titles
                    .get(&hex(&item.conversation_id))
                    .map(String::as_str)
            } else {
                None
            };
            conversation_summary_json(item, &contacts, show_preview, title)
        })
        .collect();
    let drafts: Vec<serde_json::Value> = app
        .conversation_drafts()
        .map_err(api_failure)?
        .iter()
        .map(draft_json)
        .collect();
    let next_cursor = page.next_cursor.map(|cursor| {
        serde_json::json!({
            "before_ms": cursor.last_created_ms,
            "before_id": hex(&cursor.conversation_id),
        })
    });
    Ok(serde_json::json!({
        "api_version": 1,
        "filters": {
            "available": ["all", "unread", "devices"],
            "unavailable": ["contacts", "groups", "assistant"],
        },
        "counts": {
            "conversations": totals.conversations,
            "total_messages": totals.total_messages,
            "unread_messages": totals.unread_messages,
        },
        "conversations": conversations,
        "has_more": page.has_more,
        "next_cursor": next_cursor,
        "drafts": drafts,
        "draft_source": MESSAGES_DB_FILE,
    }))
}

pub(crate) fn conversation_detail_json(
    app: &AppService,
    conversation_id: [u8; 16],
    contacts: &Contacts,
) -> Result<serde_json::Value, ApiFailure> {
    let summary = app
        .conversation(conversation_id)
        .map_err(api_failure)?
        .ok_or_else(|| {
            (
                404,
                "CONVERSATION_NOT_FOUND",
                "conversation not found".to_string(),
            )
        })?;
    let conversation_hex = hex(&conversation_id);
    let (_snapshot, entries, _counts) = app.binding_view(SystemTime::now()).map_err(api_failure)?;
    let group = app.load_group(conversation_id).map_err(api_failure)?;
    // Group conversations keep membership in the group store rather than the
    // direct-only conversation_participants table. Project those members as
    // participants so contact remarks/avatars resolve for group member chips
    // without claiming trusted remote identity.
    let group_subjects: Vec<Subject> = group
        .as_ref()
        .map(|group| group.members.iter().map(|member| member.subject).collect())
        .unwrap_or_default();
    let profile_subjects: &[Subject] = if summary.kind == "group" {
        &group_subjects
    } else {
        &summary.participants
    };
    let participants: Vec<serde_json::Value> = profile_subjects
        .iter()
        .map(|subject| {
            let domain_id = hex(&subject.domain_id);
            let peer_id = hex(&subject.peer_id);
            let (display_name, initials, seed) = contacts_profile(contacts, subject);
            let endpoints: Vec<serde_json::Value> = entries
                .iter()
                .filter(|entry| {
                    entry.domain_id == subject.domain_id && entry.peer_id == subject.peer_id
                })
                .map(|entry| {
                    let state = if entry.expired {
                        "Expired"
                    } else {
                        match entry.state {
                            asend_kernel::BindingState::Pending => "Pending",
                            asend_kernel::BindingState::Active => "Active",
                        }
                    };
                    serde_json::json!({
                        "endpoint_id": hex(&entry.endpoint_id),
                        "state": state,
                        "expired": entry.expired,
                    })
                })
                .collect();
            serde_json::json!({
                "domain_id": domain_id,
                "peer_id": peer_id,
                "display_name": display_name,
                "name_trusted": false,
                "avatar": {"kind": "generated", "initials": initials, "seed": seed},
                "endpoints": endpoints,
            })
        })
        .collect();
    let rules_db = app.members_document().map_err(api_failure)?;
    let group_rules = rules_db["groups"].get(&conversation_hex);
    let member_rules = group_rules.and_then(|group| group["members"].as_object());
    let now = now_ms();
    let members: Vec<serde_json::Value> = group
        .as_ref()
        .map(|group| {
            group
                .members
                .iter()
                .map(|member| {
                    let key = format!(
                        "{}:{}",
                        hex(&member.subject.domain_id),
                        hex(&member.subject.peer_id)
                    );
                    let rule = member_rules.and_then(|rules| rules.get(&key));
                    let effective = member_effective(rule, member.revoked, now);
                    serde_json::json!({
                        "domain_id": hex(&member.subject.domain_id),
                        "peer_id": hex(&member.subject.peer_id),
                        "endpoint_id": hex(&member.endpoint_id),
                        "revoked": member.revoked,
                        "effective": effective["effective"],
                        "reason": effective["reason"],
                        "expired": effective["expired"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let notices = app
        .notices_for_conversation(conversation_id)
        .map_err(api_failure)?;
    let file_transfers = app.sanitized_transfers().map_err(api_failure)?;
    let file_items: Vec<serde_json::Value> = file_transfers
        .into_iter()
        .filter(|transfer| transfer.conversation_id == Some(conversation_id))
        .map(|transfer| {
            serde_json::json!({
                "transfer_id": hex(&transfer.transfer_id),
                "state": transfer.state.as_str(),
                "epoch": transfer.epoch,
                "file_count": transfer.file_count,
                "total_bytes": transfer.total_bytes,
                "saved_evidence": transfer.saved_evidence,
                "checkpoint_present": transfer.checkpoint_present,
            })
        })
        .collect();
    let show_preview = show_preview_enabled(app)?;
    let title = if summary.kind == "group" {
        app.group_titles()
            .map_err(api_failure)?
            .get(&conversation_hex)
            .cloned()
    } else {
        None
    };
    let mut conversation =
        conversation_summary_json(&summary, contacts, show_preview, title.as_deref());
    conversation["participants"] = serde_json::Value::Array(participants.clone());
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation": conversation,
        "conversation_id": conversation_hex,
        "kind": summary.kind,
        "participants": participants,
        "members": members,
        "notices": notices,
        "files": {
            "state": "available",
            "items": file_items,
        },
        "capabilities": {
            "conversation_history": true,
            "group_members": true,
            "group_title": summary.kind == "group",
            "conversation_notices": true,
            "conversation_files": true,
            "contact_profiles": true,
        },
    }))
}

pub(crate) type ConversationHistoryQuery = (usize, Option<u64>, Option<[u8; 16]>);

pub(crate) fn parse_conversation_history_query(
    query: &str,
) -> Result<ConversationHistoryQuery, ApiFailure> {
    const CODE: &str = "INVALID_HISTORY_QUERY";
    let params = QueryParams::parse(query);
    if let Some(key) = params
        .keys()
        .find(|key| !matches!(*key, "limit" | "before_ms" | "before_id"))
    {
        let _ = key;
        return Err((400, CODE, "unknown query parameter".to_string()));
    }
    let limit = match params.get("limit") {
        None => 50,
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| (400, CODE, "invalid limit".to_string()))?,
    };
    if !(1..=100).contains(&limit) {
        return Err((400, CODE, "limit must be 1..=100".to_string()));
    }
    let before_ms = match params.get("before_ms") {
        None => None,
        Some(value) => Some(
            value
                .parse::<u64>()
                .map_err(|_| (400, CODE, "invalid before_ms".to_string()))?,
        ),
    };
    let before_id = match params.get("before_id") {
        None => None,
        Some(value) => Some(
            decode_hex_exact(value, 16)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(|| (400, CODE, "invalid before_id".to_string()))?,
        ),
    };
    if before_ms.is_some() != before_id.is_some() {
        return Err((
            400,
            CODE,
            "before_ms and before_id must be paired".to_string(),
        ));
    }
    Ok((limit, before_ms, before_id))
}

pub(crate) fn conversation_messages_json(
    app: &AppService,
    conversation_id: [u8; 16],
    limit: usize,
    before_ms: Option<u64>,
    before_id: Option<[u8; 16]>,
) -> Result<serde_json::Value, ApiFailure> {
    let page = app
        .conversation_messages(conversation_id, before_ms, before_id, limit)
        .map_err(api_failure)?;
    let next = if page.has_more {
        page.messages.first().map(|message| {
            serde_json::json!({
                "before_ms": message.created_ms,
                "before_id": hex(&message.message_id),
            })
        })
    } else {
        None
    };
    let messages: Vec<serde_json::Value> = page
        .messages
        .iter()
        .map(|message| {
            let outgoing = message.origin == message.local;
            let counterparty = if outgoing {
                message.target
            } else {
                message.origin
            };
            let resource_transfer_id = (message.content_type == "application/vnd.asend.resource"
                && message.content.len() == 16)
                .then(|| hex(&message.content));
            let text = if resource_transfer_id.is_some() {
                serde_json::Value::Null
            } else {
                serde_json::json!(String::from_utf8_lossy(&message.content))
            };
            serde_json::json!({
                "message_id": hex(&message.message_id),
                "direction": if outgoing { "outgoing" } else { "incoming" },
                "counterparty": {
                    "domain_id": hex(&counterparty.domain_id),
                    "peer_id": hex(&counterparty.peer_id),
                },
                "kind": message.kind,
                "content_type": message.content_type,
                "text": text,
                "resource_transfer_id": resource_transfer_id,
                "created_ms": message.created_ms,
                "ttl_seconds": message.ttl_seconds,
                "delivery": message.delivery,
                "unread": message.unread,
                "deliveries": message.deliveries.iter().map(|delivery| {
                    serde_json::json!({
                        "endpoint_id": hex(&delivery.endpoint_id),
                        "state": delivery.state,
                        "result": delivery.receipt_result,
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "api_version": 1,
        "conversation_id": hex(&conversation_id),
        "messages": messages,
        "has_more": page.has_more,
        "next": next,
    }))
}

pub(crate) fn mark_inbox_read(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (operation_id, conversation_id, message_ids) = parse_inbox_read_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let marked = state
        .app
        .mark_inbox_read(&operation_id, &conversation_id, &message_ids)
        .map_err(api_failure)?;
    Ok(serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "read",
        "conversation_id": conversation_id,
        "marked": marked,
    }))
}

pub(crate) fn directory_json(app: &AppService) -> Result<serde_json::Value, ApiFailure> {
    let now = std::time::SystemTime::now();
    let (snapshot, entries, _counts) = app.binding_view(now).map_err(api_failure)?;
    let mut devices: Vec<serde_json::Value> = entries
        .into_iter()
        .map(|entry| {
            let state = if entry.expired {
                "Expired"
            } else {
                match entry.state {
                    asend_kernel::BindingState::Pending => "Pending",
                    asend_kernel::BindingState::Active => "Active",
                }
            };
            serde_json::json!({
                "domain_id": hex(&entry.domain_id),
                "peer_id": hex(&entry.peer_id),
                "endpoint_id": hex(&entry.endpoint_id),
                "state": state,
                "expired": entry.expired,
                "expires_at_secs": entry.expires_at_secs,
                "name": null,
                "name_trusted": false,
            })
        })
        .collect();
    devices.sort_by(|a, b| a["endpoint_id"].as_str().cmp(&b["endpoint_id"].as_str()));
    let mut revoked: Vec<String> = snapshot
        .store
        .revoked()
        .iter()
        .map(|endpoint| hex(endpoint))
        .collect();
    revoked.sort();
    let unavailable = serde_json::json!({
        "state": "unavailable",
        "reason_code": "NOT_IMPLEMENTED",
        "items": [],
    });
    Ok(serde_json::json!({
        "api_version": 1,
        "generated_ms": now_ms(),
        "devices": devices,
        "revoked_endpoints": revoked,
        "sections": {
            "contacts": unavailable,
            "groups": unavailable,
            "assistants": unavailable,
            "apps": unavailable,
            "nearby": unavailable,
        },
        "capabilities": {
            "bindings": true,
            "contacts": false,
            "groups": false,
            "assistants": false,
            "apps": false,
            "nearby": false,
            "presence": false,
        },
    }))
}
