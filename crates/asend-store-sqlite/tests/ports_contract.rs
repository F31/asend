#![allow(clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_kernel::BindingSnapshot;
use asend_kernel::BindingStore;
use asend_kernel::PersistError;
use asend_kernel::{BindingRepository, Clock};
use asend_kernel::{
    CommitEcho, FileError, FileEvent, FileManifest, ManifestEntry, ResumeInfo, TransferKey,
    TransferOperations, TransferState, TransferStatus, TransferStore, TransferSummary,
};
use asend_kernel::{
    ConversationCommit, ConversationCursor, ConversationDraft, ConversationFilter,
    ConversationMessagePage, ConversationPage, ConversationQuery, ConversationSummary,
    ConversationTotals, DeliveryCommit, DeliveryQuery, DeliverySnapshot, DeliveryState,
    GroupRepository, MessageSummary, ReceiveResult, StorageError, StoreCounts, StoredGroup,
    StoredGroupMember, Subject,
};
use asend_protocol::{Envelope, Receipt};
use asend_store_sqlite::{FileManager, MessageStore};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-ports-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn subject(tag: u8) -> Subject {
    Subject::new([tag; 16], [tag + 1; 16])
}

fn envelope(
    message_id: u8,
    conversation_id: [u8; 16],
    target: Subject,
    content: &[u8],
    created_ms: u64,
    delivery: u32,
) -> Envelope {
    Envelope {
        message_id: vec![message_id; 16],
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: content.to_vec(),
        created_ms,
        ttl_seconds: 60,
        delivery,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    }
}

// ---------------------------------------------------------------------------
// In-memory message/delivery adapter used as the contract peer of SQLite.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct MemConversation {
    conversation_id: [u8; 16],
    kind: String,
    created_ms: u64,
    last_message_id: Option<[u8; 16]>,
    last_created_ms: u64,
    last_content_type: Option<String>,
    last_delivery: Option<u32>,
    last_preview: Option<String>,
    last_direction: Option<String>,
    participants: Vec<Subject>,
}

#[derive(Clone)]
struct MemDelivery {
    local: Subject,
    origin: Subject,
    target: Subject,
    endpoint_id: [u8; 32],
    message_id: [u8; 16],
    conversation_id: [u8; 16],
    state: DeliveryState,
    receipt_result: Option<u32>,
    delivery: u32,
    created_ms: u64,
    ttl_seconds: u32,
    content_type: String,
    content: Vec<u8>,
}

#[derive(Default)]
struct MemMessageState {
    conversations: HashMap<[u8; 16], MemConversation>,
    operations: HashMap<String, [u8; 16]>,
    deliveries: Vec<MemDelivery>,
    messages: HashSet<([u8; 16], [u8; 16], [u8; 16])>,
    receipt_evidence: HashSet<([u8; 16], [u8; 32], String)>,
    drafts: HashMap<[u8; 16], ConversationDraft>,
    reads: HashSet<([u8; 16], [u8; 16], [u8; 16])>,
    groups: HashMap<[u8; 16], StoredGroup>,
}

struct MemMessageStore {
    state: Mutex<MemMessageState>,
}

impl MemMessageStore {
    fn new() -> Self {
        Self {
            state: Mutex::new(MemMessageState::default()),
        }
    }

    fn ensure_direct_conversation(
        state: &mut MemMessageState,
        conversation_id: [u8; 16],
        local: Subject,
        target: Subject,
        created_ms: u64,
    ) -> Result<(), StorageError> {
        if let Some(existing) = state.conversations.get(&conversation_id) {
            if existing.kind != "direct" {
                return Err(StorageError::ConversationConflict);
            }
            if existing.participants.len() != 2
                || !existing.participants.contains(&local)
                || !existing.participants.contains(&target)
            {
                return Err(StorageError::ConversationConflict);
            }
            return Ok(());
        }
        let mut participants = vec![local, target];
        participants.sort_by_key(|s| (s.domain_id, s.peer_id));
        state.conversations.insert(
            conversation_id,
            MemConversation {
                conversation_id,
                kind: "direct".into(),
                created_ms,
                last_message_id: None,
                last_created_ms: 0,
                last_content_type: None,
                last_delivery: None,
                last_preview: None,
                last_direction: None,
                participants,
            },
        );
        Ok(())
    }

    fn touch_conversation(
        state: &mut MemMessageState,
        conversation_id: [u8; 16],
        message_id: [u8; 16],
        created_ms: u64,
        content_type: &str,
        delivery: u32,
        content: &[u8],
        direction: &str,
    ) {
        if let Some(conversation) = state.conversations.get_mut(&conversation_id) {
            let preview: String = String::from_utf8_lossy(content).chars().take(120).collect();
            if conversation.last_created_ms <= created_ms {
                conversation.last_message_id = Some(message_id);
                conversation.last_created_ms = created_ms;
                conversation.last_content_type = Some(content_type.to_string());
                conversation.last_delivery = Some(delivery);
                conversation.last_preview = Some(preview);
                conversation.last_direction = Some(direction.to_string());
            }
        }
    }

    fn summary(state: &MemMessageState, conversation_id: [u8; 16]) -> Option<ConversationSummary> {
        let conversation = state.conversations.get(&conversation_id)?;
        let mut message_ids = HashSet::new();
        let mut unread_ids = HashSet::new();
        for delivery in state
            .deliveries
            .iter()
            .filter(|d| d.conversation_id == conversation_id)
        {
            message_ids.insert(delivery.message_id);
            if delivery.origin != delivery.local
                && !state.reads.contains(&(
                    delivery.local.domain_id,
                    delivery.local.peer_id,
                    delivery.message_id,
                ))
            {
                unread_ids.insert(delivery.message_id);
            }
        }
        Some(ConversationSummary {
            conversation_id,
            kind: conversation.kind.clone(),
            created_ms: conversation.created_ms,
            last_created_ms: conversation.last_created_ms,
            last_message_id: conversation.last_message_id,
            last_content_type: conversation.last_content_type.clone(),
            last_delivery: conversation.last_delivery,
            last_preview: conversation.last_preview.clone(),
            last_direction: conversation.last_direction.clone(),
            participants: conversation.participants.clone(),
            message_count: message_ids.len() as u64,
            unread_count: unread_ids.len() as u64,
        })
    }

    fn filtered_ids(state: &MemMessageState, filter: ConversationFilter) -> Vec<[u8; 16]> {
        let mut ids: Vec<[u8; 16]> = state
            .conversations
            .values()
            .filter(|conversation| match filter {
                ConversationFilter::All => true,
                ConversationFilter::Direct => conversation.kind == "direct",
                ConversationFilter::Unread => Self::summary(state, conversation.conversation_id)
                    .is_some_and(|summary| summary.unread_count > 0),
            })
            .map(|conversation| conversation.conversation_id)
            .collect();
        ids.sort_by_key(|id| {
            let last = state
                .conversations
                .get(id)
                .map(|c| c.last_created_ms)
                .unwrap_or(0);
            (std::cmp::Reverse(last), *id)
        });
        ids
    }

    fn delivery_index(
        state: &MemMessageState,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: [u8; 16],
    ) -> Option<usize> {
        state.deliveries.iter().position(|delivery| {
            delivery.local == sender
                && delivery.origin == sender
                && delivery.target == target
                && delivery.endpoint_id == target_endpoint
                && delivery.message_id == message_id
        })
    }
}

impl ConversationQuery for MemMessageStore {
    fn list_conversations_page(
        &self,
        filter: ConversationFilter,
        cursor: Option<ConversationCursor>,
        limit: usize,
    ) -> Result<ConversationPage, StorageError> {
        if !(1..=100).contains(&limit) {
            return Err(StorageError::BadFrame);
        }
        let state = self.state.lock().unwrap();
        let ids = Self::filtered_ids(&state, filter);
        let filtered: Vec<[u8; 16]> = ids
            .into_iter()
            .filter(|id| match cursor {
                None => true,
                Some(cursor) => {
                    let last = state
                        .conversations
                        .get(id)
                        .map(|c| c.last_created_ms)
                        .unwrap_or(0);
                    last < cursor.last_created_ms
                        || (last == cursor.last_created_ms && *id > cursor.conversation_id)
                }
            })
            .collect();
        let has_more = filtered.len() > limit;
        let page_ids: Vec<[u8; 16]> = filtered.into_iter().take(limit).collect();
        let next_cursor = if has_more {
            page_ids.last().map(|id| {
                ConversationCursor::new(
                    state
                        .conversations
                        .get(id)
                        .map(|c| c.last_created_ms)
                        .unwrap_or(0),
                    *id,
                )
            })
        } else {
            None
        };
        let conversations = page_ids
            .into_iter()
            .filter_map(|id| Self::summary(&state, id))
            .collect();
        Ok(ConversationPage {
            conversations,
            has_more,
            next_cursor,
        })
    }

    fn conversation_totals(
        &self,
        filter: ConversationFilter,
    ) -> Result<ConversationTotals, StorageError> {
        let state = self.state.lock().unwrap();
        let ids = Self::filtered_ids(&state, filter);
        let mut total_messages = 0;
        let mut unread_messages = 0;
        for id in &ids {
            if let Some(summary) = Self::summary(&state, *id) {
                total_messages += summary.message_count;
                unread_messages += summary.unread_count;
            }
        }
        Ok(ConversationTotals {
            conversations: ids.len() as u64,
            total_messages,
            unread_messages,
        })
    }

    fn list_conversation_drafts(&self) -> Result<Vec<ConversationDraft>, StorageError> {
        let state = self.state.lock().unwrap();
        let mut drafts: Vec<_> = state.drafts.values().cloned().collect();
        drafts.sort_by(|a, b| {
            b.updated_ms
                .cmp(&a.updated_ms)
                .then_with(|| a.conversation_id.cmp(&b.conversation_id))
        });
        Ok(drafts)
    }

    fn conversation(
        &self,
        conversation_id: [u8; 16],
    ) -> Result<Option<ConversationSummary>, StorageError> {
        let state = self.state.lock().unwrap();
        Ok(Self::summary(&state, conversation_id))
    }

    fn conversation_messages(
        &self,
        conversation_id: [u8; 16],
        before_ms: Option<u64>,
        before_id: Option<[u8; 16]>,
        limit: usize,
    ) -> Result<ConversationMessagePage, StorageError> {
        if !(1..=100).contains(&limit) {
            return Err(StorageError::BadFrame);
        }
        let state = self.state.lock().unwrap();
        if !state.conversations.contains_key(&conversation_id) {
            return Err(StorageError::ConversationNotFound);
        }
        let mut seen = HashSet::new();
        let mut rows: Vec<&MemDelivery> = Vec::new();
        for delivery in state
            .deliveries
            .iter()
            .filter(|d| d.conversation_id == conversation_id)
        {
            if seen.insert(delivery.message_id) {
                rows.push(delivery);
            }
        }
        rows.sort_by(|a, b| {
            b.created_ms
                .cmp(&a.created_ms)
                .then_with(|| b.message_id.cmp(&a.message_id))
        });
        rows.retain(|row| match (before_ms, before_id) {
            (None, _) => true,
            (Some(ms), None) => row.created_ms < ms,
            (Some(ms), Some(id)) => {
                row.created_ms < ms || (row.created_ms == ms && row.message_id < id)
            }
        });
        let has_more = rows.len() > limit;
        rows.truncate(limit);
        rows.reverse();
        let mut messages = Vec::new();
        for row in rows {
            let deliveries = state
                .deliveries
                .iter()
                .filter(|d| d.conversation_id == conversation_id && d.message_id == row.message_id)
                .map(|d| asend_kernel::MessageDeliveryState {
                    endpoint_id: d.endpoint_id,
                    state: d.state.as_str().to_string(),
                    receipt_result: d.receipt_result,
                })
                .collect();
            let unread = row.origin != row.local
                && !state
                    .reads
                    .contains(&(row.local.domain_id, row.local.peer_id, row.message_id));
            messages.push(asend_kernel::ConversationMessage {
                message_id: row.message_id,
                conversation_id,
                local: row.local,
                origin: row.origin,
                target: row.target,
                kind: 1,
                content_type: row.content_type.clone(),
                content: row.content.clone(),
                created_ms: row.created_ms,
                ttl_seconds: row.ttl_seconds,
                delivery: row.delivery,
                unread,
                deliveries,
            });
        }
        Ok(ConversationMessagePage { messages, has_more })
    }
}

impl ConversationCommit for MemMessageStore {
    fn create_direct_conversation(
        &self,
        local: Subject,
        target: Subject,
        operation_id: &str,
        now_ms: u64,
    ) -> Result<ConversationSummary, StorageError> {
        if !local.valid() || !target.valid() || local == target || operation_id.is_empty() {
            return Err(StorageError::BadFrame);
        }
        let mut state = self.state.lock().unwrap();
        if let Some(existing) = state.operations.get(operation_id).copied() {
            let conversation = state
                .conversations
                .get(&existing)
                .ok_or(StorageError::ConversationNotFound)?;
            if conversation.kind != "direct" {
                return Err(StorageError::ConversationConflict);
            }
            if conversation.participants.len() != 2
                || !conversation.participants.contains(&local)
                || !conversation.participants.contains(&target)
            {
                return Err(StorageError::ConversationConflict);
            }
            return Ok(Self::summary(&state, existing).unwrap());
        }
        let mut conversation_id = [0u8; 16];
        conversation_id[0] = 0x55;
        let mut counter = 0u8;
        while state.conversations.contains_key(&conversation_id) {
            counter += 1;
            conversation_id[15] = counter;
        }
        Self::ensure_direct_conversation(&mut state, conversation_id, local, target, now_ms)?;
        state
            .operations
            .insert(operation_id.to_string(), conversation_id);
        Ok(Self::summary(&state, conversation_id).unwrap())
    }

    fn validate_direct_conversation(
        &self,
        conversation_id: [u8; 16],
        local: Subject,
        target: Subject,
    ) -> Result<(), StorageError> {
        if !local.valid() || !target.valid() || local == target {
            return Err(StorageError::BadFrame);
        }
        let state = self.state.lock().unwrap();
        let conversation = state
            .conversations
            .get(&conversation_id)
            .ok_or(StorageError::ConversationNotFound)?;
        if conversation.kind != "direct" {
            return Err(StorageError::ConversationConflict);
        }
        if conversation.participants.len() != 2
            || !conversation.participants.contains(&local)
            || !conversation.participants.contains(&target)
        {
            return Err(StorageError::ConversationConflict);
        }
        Ok(())
    }

    fn set_conversation_draft(
        &self,
        conversation_id: [u8; 16],
        text: &str,
        updated_ms: u64,
    ) -> Result<Option<ConversationDraft>, StorageError> {
        if text.len() > 4096 {
            return Err(StorageError::QuotaExceeded);
        }
        let mut state = self.state.lock().unwrap();
        if !state.conversations.contains_key(&conversation_id) {
            return Err(StorageError::ConversationNotFound);
        }
        if text.is_empty() {
            state.drafts.remove(&conversation_id);
            return Ok(None);
        }
        let draft = ConversationDraft {
            draft_id: format!(
                "draft-{}",
                conversation_id
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            ),
            conversation_id,
            text: text.to_string(),
            updated_ms,
        };
        state.drafts.insert(conversation_id, draft.clone());
        Ok(Some(draft))
    }

    fn mark_conversation_read(
        &self,
        conversation_id: [u8; 16],
        message_ids: &[[u8; 16]],
        _read_ms: u64,
    ) -> Result<usize, StorageError> {
        if message_ids.is_empty() || message_ids.len() > 200 {
            return Err(StorageError::BadFrame);
        }
        let mut state = self.state.lock().unwrap();
        if !state.conversations.contains_key(&conversation_id) {
            return Err(StorageError::ConversationNotFound);
        }
        let mut updated = 0;
        for message_id in message_ids {
            let locals: Vec<(Subject, Subject)> = state
                .deliveries
                .iter()
                .filter(|d| {
                    d.conversation_id == conversation_id
                        && d.message_id == *message_id
                        && d.origin != d.local
                })
                .map(|d| (d.local, d.origin))
                .collect();
            if locals.is_empty() {
                return Err(StorageError::ConversationNotFound);
            }
            for (local, origin) in locals {
                let _ = origin;
                state
                    .reads
                    .insert((local.domain_id, local.peer_id, *message_id));
            }
            updated += 1;
        }
        Ok(updated)
    }
}

impl DeliveryQuery for MemMessageStore {
    fn counts(&self) -> Result<StoreCounts, StorageError> {
        let state = self.state.lock().unwrap();
        Ok(StoreCounts {
            messages: state.messages.len() as u64,
            deliveries: state.deliveries.len() as u64,
            receipt_evidence: state.receipt_evidence.len() as u64,
        })
    }

    fn sanitized_snapshot(&self) -> Result<Vec<DeliverySnapshot>, StorageError> {
        let state = self.state.lock().unwrap();
        let mut deliveries: Vec<&MemDelivery> = state.deliveries.iter().collect();
        deliveries.sort_by_key(|d| {
            (
                d.local.domain_id,
                d.local.peer_id,
                d.target.domain_id,
                d.target.peer_id,
                d.message_id,
            )
        });
        Ok(deliveries
            .into_iter()
            .map(|d| DeliverySnapshot {
                local: d.local,
                origin: d.origin,
                target: d.target,
                endpoint_id: d.endpoint_id,
                message_id: d.message_id,
                state: d.state,
                receipt_result: d.receipt_result,
            })
            .collect())
    }

    fn sanitized_messages(&self) -> Result<Vec<MessageSummary>, StorageError> {
        let state = self.state.lock().unwrap();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for delivery in &state.deliveries {
            if seen.insert((delivery.local, delivery.origin, delivery.message_id)) {
                out.push(MessageSummary {
                    local: delivery.local,
                    origin: delivery.origin,
                    target: delivery.target,
                    message_id: delivery.message_id,
                    conversation_id: delivery.conversation_id,
                    kind: 1,
                    content_type: delivery.content_type.clone(),
                    delivery: delivery.delivery,
                    created_ms: delivery.created_ms,
                    ttl_seconds: delivery.ttl_seconds,
                });
            }
        }
        out.sort_by_key(|m| {
            (
                m.local.domain_id,
                m.local.peer_id,
                m.origin.domain_id,
                m.origin.peer_id,
                m.message_id,
            )
        });
        Ok(out)
    }

    fn delivery(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let state = self.state.lock().unwrap();
        let index = Self::delivery_index(&state, sender, target, target_endpoint, id)
            .ok_or(StorageError::DeliveryNotFound)?;
        let d = &state.deliveries[index];
        Ok(DeliverySnapshot {
            local: d.local,
            origin: d.origin,
            target: d.target,
            endpoint_id: d.endpoint_id,
            message_id: d.message_id,
            state: d.state,
            receipt_result: d.receipt_result,
        })
    }

    fn delivery_created_ms(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<Option<u64>, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let state = self.state.lock().unwrap();
        Ok(
            Self::delivery_index(&state, sender, target, target_endpoint, id)
                .map(|index| state.deliveries[index].created_ms),
        )
    }
}

impl DeliveryCommit for MemMessageStore {
    fn prepare_outbound(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        envelope: &Envelope,
        now_ms: u64,
    ) -> Result<DeliverySnapshot, StorageError> {
        let message_id: [u8; 16] = envelope
            .message_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let conversation_id: [u8; 16] = envelope
            .conversation_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        if let Some(index) =
            Self::delivery_index(&state, sender, target, target_endpoint, message_id)
        {
            let old = &state.deliveries[index];
            if old.conversation_id != conversation_id
                || old.content != envelope.content
                || old.delivery != envelope.delivery
            {
                return Err(StorageError::IdConflict);
            }
            return Ok(DeliverySnapshot {
                local: sender,
                origin: sender,
                target,
                endpoint_id: target_endpoint,
                message_id,
                state: old.state,
                receipt_result: old.receipt_result,
            });
        }
        let created_ms = if envelope.created_ms > 0 {
            envelope.created_ms
        } else {
            now_ms
        };
        Self::ensure_direct_conversation(&mut state, conversation_id, sender, target, created_ms)?;
        state.deliveries.push(MemDelivery {
            local: sender,
            origin: sender,
            target,
            endpoint_id: target_endpoint,
            message_id,
            conversation_id,
            state: DeliveryState::Queued,
            receipt_result: None,
            delivery: envelope.delivery,
            created_ms: envelope.created_ms,
            ttl_seconds: envelope.ttl_seconds,
            content_type: envelope.content_type.clone(),
            content: envelope.content.clone(),
        });
        Self::touch_conversation(
            &mut state,
            conversation_id,
            message_id,
            envelope.created_ms,
            &envelope.content_type,
            envelope.delivery,
            &envelope.content,
            "outgoing",
        );
        Ok(DeliverySnapshot {
            local: sender,
            origin: sender,
            target,
            endpoint_id: target_endpoint,
            message_id,
            state: DeliveryState::Queued,
            receipt_result: None,
        })
    }

    fn prepare_group_outbound(
        &self,
        sender: Subject,
        targets: &[(Subject, [u8; 32])],
        template: &Envelope,
        quota: usize,
    ) -> Result<Vec<DeliverySnapshot>, StorageError> {
        let message_id: [u8; 16] = template
            .message_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let conversation_id: [u8; 16] = template
            .conversation_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        let new_count = targets
            .iter()
            .filter(|(subject, endpoint)| {
                Self::delivery_index(&state, sender, *subject, *endpoint, message_id).is_none()
            })
            .count();
        if new_count > 0 && state.deliveries.len() + new_count > quota {
            return Err(StorageError::QuotaExceeded);
        }
        state
            .conversations
            .entry(conversation_id)
            .or_insert_with(|| {
                let mut participants = vec![sender];
                for (target, _) in targets {
                    participants.push(*target);
                }
                MemConversation {
                    conversation_id,
                    kind: "group".into(),
                    created_ms: 0,
                    last_message_id: None,
                    last_created_ms: 0,
                    last_content_type: None,
                    last_delivery: None,
                    last_preview: None,
                    last_direction: None,
                    participants,
                }
            });
        let mut out = Vec::new();
        for (target, endpoint) in targets {
            if Self::delivery_index(&state, sender, *target, *endpoint, message_id).is_none() {
                state.deliveries.push(MemDelivery {
                    local: sender,
                    origin: sender,
                    target: *target,
                    endpoint_id: *endpoint,
                    message_id,
                    conversation_id,
                    state: DeliveryState::Queued,
                    receipt_result: None,
                    delivery: template.delivery,
                    created_ms: template.created_ms,
                    ttl_seconds: template.ttl_seconds,
                    content_type: template.content_type.clone(),
                    content: template.content.clone(),
                });
            }
            out.push(DeliverySnapshot {
                local: sender,
                origin: sender,
                target: *target,
                endpoint_id: *endpoint,
                message_id,
                state: DeliveryState::Queued,
                receipt_result: None,
            });
        }
        Self::touch_conversation(
            &mut state,
            conversation_id,
            message_id,
            template.created_ms,
            &template.content_type,
            template.delivery,
            &template.content,
            "outgoing",
        );
        Ok(out)
    }

    fn receive_envelope(
        &self,
        local: Subject,
        origin: Subject,
        local_endpoint: [u8; 32],
        envelope: &Envelope,
        now_ms: u64,
    ) -> Result<ReceiveResult, StorageError> {
        let message_id: [u8; 16] = envelope
            .message_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let conversation_id: [u8; 16] = envelope
            .conversation_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        let created_ms = if envelope.created_ms > 0 {
            envelope.created_ms
        } else {
            now_ms
        };
        if envelope.group_epoch.is_some() {
            state
                .conversations
                .entry(conversation_id)
                .or_insert_with(|| MemConversation {
                    conversation_id,
                    kind: "group".into(),
                    created_ms,
                    last_message_id: None,
                    last_created_ms: 0,
                    last_content_type: None,
                    last_delivery: None,
                    last_preview: None,
                    last_direction: None,
                    participants: Vec::new(),
                });
        } else {
            Self::ensure_direct_conversation(
                &mut state,
                conversation_id,
                local,
                origin,
                created_ms,
            )?;
        }
        let key = (local.domain_id, local.peer_id, message_id);
        let duplicate = state.messages.contains(&key);
        if !duplicate {
            state.messages.insert(key);
            let (state_name, result_code) = match envelope.delivery {
                3 => (DeliveryState::Delivered, Some(2)),
                2 => (DeliveryState::Accepted, Some(1)),
                _ => (DeliveryState::LocalWrite, None),
            };
            state.deliveries.push(MemDelivery {
                local,
                origin,
                target: local,
                endpoint_id: local_endpoint,
                message_id,
                conversation_id,
                state: state_name,
                receipt_result: result_code,
                delivery: envelope.delivery,
                created_ms: envelope.created_ms,
                ttl_seconds: envelope.ttl_seconds,
                content_type: envelope.content_type.clone(),
                content: envelope.content.clone(),
            });
        }
        Self::touch_conversation(
            &mut state,
            conversation_id,
            message_id,
            envelope.created_ms,
            &envelope.content_type,
            envelope.delivery,
            &envelope.content,
            "incoming",
        );
        let receipt = match envelope.delivery {
            3 => Some(Receipt {
                message_id: message_id.to_vec(),
                result: 2,
                endpoint_id: local_endpoint.to_vec(),
            }),
            2 => Some(Receipt {
                message_id: message_id.to_vec(),
                result: 1,
                endpoint_id: local_endpoint.to_vec(),
            }),
            _ => None,
        };
        Ok(ReceiveResult {
            receipt,
            duplicate,
            message_count: state.messages.len() as u64,
        })
    }

    fn begin_attempt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        let index = Self::delivery_index(&state, sender, target, target_endpoint, id)
            .ok_or(StorageError::ReceiptUnknownDelivery)?;
        let delivery = &mut state.deliveries[index];
        delivery.state = match delivery.state {
            DeliveryState::Queued
            | DeliveryState::Unknown
            | DeliveryState::AckWait
            | DeliveryState::Sending => DeliveryState::AckWait,
            DeliveryState::Delivered => DeliveryState::Delivered,
            _ => return Err(StorageError::ReceiptInvalidForLevel),
        };
        Ok(DeliverySnapshot {
            local: delivery.local,
            origin: delivery.origin,
            target: delivery.target,
            endpoint_id: delivery.endpoint_id,
            message_id: delivery.message_id,
            state: delivery.state,
            receipt_result: delivery.receipt_result,
        })
    }

    fn mark_unknown(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        let index = Self::delivery_index(&state, sender, target, target_endpoint, id)
            .ok_or(StorageError::ReceiptUnknownDelivery)?;
        let delivery = &mut state.deliveries[index];
        delivery.state = match delivery.state {
            DeliveryState::AckWait | DeliveryState::Sending | DeliveryState::Unknown => {
                DeliveryState::Unknown
            }
            DeliveryState::Delivered => DeliveryState::Delivered,
            _ => return Err(StorageError::ReceiptInvalidForLevel),
        };
        Ok(DeliverySnapshot {
            local: delivery.local,
            origin: delivery.origin,
            target: delivery.target,
            endpoint_id: delivery.endpoint_id,
            message_id: delivery.message_id,
            state: delivery.state,
            receipt_result: delivery.receipt_result,
        })
    }

    fn apply_receipt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        actual_peer_endpoint: [u8; 32],
        receipt: &Receipt,
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = receipt
            .message_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let endpoint: [u8; 32] = receipt
            .endpoint_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::ReceiptEndpointMismatch)?;
        if endpoint != target_endpoint || actual_peer_endpoint != target_endpoint {
            return Err(StorageError::ReceiptEndpointMismatch);
        }
        let mut state = self.state.lock().unwrap();
        let index = Self::delivery_index(&state, sender, target, target_endpoint, id)
            .ok_or(StorageError::ReceiptUnknownDelivery)?;
        let snapshot = {
            let delivery = &mut state.deliveries[index];
            let new_state = match (delivery.delivery, receipt.result) {
                (3, 2) => DeliveryState::Delivered,
                (2, 1) => DeliveryState::Accepted,
                (3, 3) | (2, 3) => DeliveryState::Rejected,
                (3, 4) | (2, 4) => DeliveryState::Expired,
                _ => return Err(StorageError::ReceiptInvalidForLevel),
            };
            let final_state = match delivery.state {
                DeliveryState::Delivered => DeliveryState::Delivered,
                DeliveryState::Accepted if new_state != DeliveryState::Delivered => {
                    DeliveryState::Accepted
                }
                _ => new_state,
            };
            delivery.state = final_state;
            delivery.receipt_result = match final_state {
                DeliveryState::Delivered => Some(2),
                _ => delivery.receipt_result.or(Some(receipt.result)),
            };
            DeliverySnapshot {
                local: delivery.local,
                origin: delivery.origin,
                target: delivery.target,
                endpoint_id: delivery.endpoint_id,
                message_id: delivery.message_id,
                state: delivery.state,
                receipt_result: delivery.receipt_result,
            }
        };
        state.receipt_evidence.insert((
            sender.domain_id,
            target_endpoint,
            format!("receipt:{}:{}", endpoint[0], receipt.result),
        ));
        Ok(snapshot)
    }

    fn complete_local_write(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let mut state = self.state.lock().unwrap();
        let index = Self::delivery_index(&state, sender, target, target_endpoint, id)
            .ok_or(StorageError::DeliveryNotFound)?;
        let delivery = &mut state.deliveries[index];
        if delivery.delivery != 1 {
            return Err(StorageError::BadFrame);
        }
        delivery.state = match delivery.state {
            DeliveryState::LocalWrite => DeliveryState::LocalWrite,
            DeliveryState::Queued
            | DeliveryState::Sending
            | DeliveryState::AckWait
            | DeliveryState::Unknown => DeliveryState::LocalWrite,
            stronger => stronger,
        };
        if delivery.state == DeliveryState::LocalWrite {
            delivery.receipt_result = None;
        }
        Ok(DeliverySnapshot {
            local: delivery.local,
            origin: delivery.origin,
            target: delivery.target,
            endpoint_id: delivery.endpoint_id,
            message_id: delivery.message_id,
            state: delivery.state,
            receipt_result: delivery.receipt_result,
        })
    }
}

impl GroupRepository for MemMessageStore {
    fn save_group(
        &self,
        conversation_id: [u8; 16],
        epoch: u64,
        members: &[(Subject, [u8; 32])],
    ) -> Result<(), StorageError> {
        if conversation_id.iter().all(|b| *b == 0) || epoch == 0 || members.is_empty() {
            return Err(StorageError::BadFrame);
        }
        let mut state = self.state.lock().unwrap();
        state.groups.insert(
            conversation_id,
            StoredGroup {
                conversation_id,
                epoch,
                members: members
                    .iter()
                    .map(|(subject, endpoint)| StoredGroupMember {
                        subject: *subject,
                        endpoint_id: *endpoint,
                        revoked: false,
                    })
                    .collect(),
            },
        );
        Ok(())
    }

    fn revoke_group_member(
        &self,
        conversation_id: [u8; 16],
        subject: Subject,
    ) -> Result<bool, StorageError> {
        let mut state = self.state.lock().unwrap();
        let Some(group) = state.groups.get_mut(&conversation_id) else {
            return Ok(false);
        };
        if let Some(member) = group.members.iter_mut().find(|m| m.subject == subject) {
            member.revoked = true;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn list_groups(&self) -> Result<Vec<StoredGroup>, StorageError> {
        let state = self.state.lock().unwrap();
        let mut groups: Vec<_> = state.groups.values().cloned().collect();
        groups.sort_by_key(|g| g.conversation_id);
        Ok(groups)
    }

    fn load_group(&self, conversation_id: [u8; 16]) -> Result<Option<StoredGroup>, StorageError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .groups
            .get(&conversation_id)
            .cloned())
    }
}

trait MessagePorts:
    ConversationQuery + ConversationCommit + DeliveryQuery + DeliveryCommit + GroupRepository
{
}
impl<T> MessagePorts for T where
    T: ConversationQuery + ConversationCommit + DeliveryQuery + DeliveryCommit + GroupRepository
{
}

fn exercise_message_ports(store: &dyn MessagePorts) {
    let local = subject(0x11);
    let remote = subject(0x21);
    let other = subject(0x31);
    let endpoint = [0x41u8; 32];

    let summary = store
        .create_direct_conversation(local, remote, "conv-contract", 1_000)
        .unwrap();
    let conversation_id = summary.conversation_id;
    assert_eq!(summary.kind, "direct");
    assert_eq!(summary.participants.len(), 2);
    assert!(summary.participants.contains(&local));
    assert!(summary.participants.contains(&remote));
    assert_eq!(summary.message_count, 0);
    let replay = store
        .create_direct_conversation(local, remote, "conv-contract", 1_001)
        .unwrap();
    assert_eq!(replay.conversation_id, conversation_id);
    assert!(matches!(
        store.create_direct_conversation(local, other, "conv-contract", 1_002),
        Err(StorageError::ConversationConflict)
    ));
    assert!(store
        .validate_direct_conversation(conversation_id, local, remote)
        .is_ok());
    assert!(matches!(
        store.validate_direct_conversation(conversation_id, local, other),
        Err(StorageError::ConversationConflict)
    ));
    assert!(store.conversation(conversation_id).unwrap().is_some());

    let draft = store
        .set_conversation_draft(conversation_id, "hello draft", 1_100)
        .unwrap()
        .unwrap();
    assert_eq!(draft.text, "hello draft");
    assert_eq!(store.list_conversation_drafts().unwrap().len(), 1);
    assert!(store
        .set_conversation_draft(conversation_id, "", 1_101)
        .unwrap()
        .is_none());
    assert!(store.list_conversation_drafts().unwrap().is_empty());

    let outbound = envelope(0x51, conversation_id, remote, b"hello-out", 5_000, 3);
    let prepared = store
        .prepare_outbound(local, remote, endpoint, &outbound, 5_000)
        .unwrap();
    assert_eq!(prepared.state, DeliveryState::Queued);
    assert_eq!(store.counts().unwrap().deliveries, 1);
    let outbound_id = [0x51u8; 16];
    assert_eq!(
        store
            .delivery(local, remote, endpoint, &outbound_id)
            .unwrap()
            .state,
        DeliveryState::Queued
    );
    assert_eq!(
        store
            .delivery_created_ms(local, remote, endpoint, &outbound_id)
            .unwrap(),
        Some(5_000)
    );
    let messages = store
        .conversation_messages(conversation_id, None, None, 20)
        .unwrap()
        .messages;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].content, b"hello-out");
    assert!(!messages[0].unread);
    assert_eq!(messages[0].deliveries[0].state, "QUEUED");
    let loaded = store.conversation(conversation_id).unwrap().unwrap();
    assert_eq!(loaded.message_count, 1);
    assert_eq!(loaded.unread_count, 0);
    assert_eq!(loaded.last_preview.as_deref(), Some("hello-out"));

    assert_eq!(
        store
            .begin_attempt(local, remote, endpoint, &outbound_id)
            .unwrap()
            .state,
        DeliveryState::AckWait
    );
    assert_eq!(
        store
            .mark_unknown(local, remote, endpoint, &outbound_id)
            .unwrap()
            .state,
        DeliveryState::Unknown
    );
    assert_eq!(
        store
            .begin_attempt(local, remote, endpoint, &outbound_id)
            .unwrap()
            .state,
        DeliveryState::AckWait
    );
    let receipt = Receipt {
        message_id: outbound_id.to_vec(),
        result: 2,
        endpoint_id: endpoint.to_vec(),
    };
    let delivered = store
        .apply_receipt(local, remote, endpoint, endpoint, &receipt)
        .unwrap();
    assert_eq!(delivered.state, DeliveryState::Delivered);
    assert_eq!(delivered.receipt_result, Some(2));
    assert_eq!(store.counts().unwrap().receipt_evidence, 1);
    assert_eq!(store.sanitized_snapshot().unwrap().len(), 1);
    assert_eq!(store.sanitized_messages().unwrap().len(), 1);

    let local_write = envelope(0x52, conversation_id, remote, b"local", 6_000, 1);
    let local_write_id = [0x52u8; 16];
    store
        .prepare_outbound(local, remote, endpoint, &local_write, 6_000)
        .unwrap();
    let local_state = store
        .complete_local_write(local, remote, endpoint, &local_write_id)
        .unwrap();
    assert_eq!(local_state.state, DeliveryState::LocalWrite);
    assert_eq!(local_state.receipt_result, None);

    let inbound = Envelope {
        target: remote.target_bytes().to_vec(),
        ..envelope(0x53, conversation_id, remote, b"inbound", 7_000, 3)
    };
    let inbound_id = [0x53u8; 16];
    let received = store
        .receive_envelope(remote, local, [0x42u8; 32], &inbound, 7_000)
        .unwrap();
    assert!(!received.duplicate);
    assert_eq!(received.message_count, 1);
    let inbound_receipt = received.receipt.unwrap();
    assert_eq!(inbound_receipt.result, 2);
    assert_eq!(inbound_receipt.endpoint_id, vec![0x42u8; 32]);
    let duplicate = store
        .receive_envelope(remote, local, [0x42u8; 32], &inbound, 7_000)
        .unwrap();
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.message_count, 1);
    assert!(duplicate.receipt.is_some());
    let counts = store.counts().unwrap();
    assert_eq!(counts.messages, 1);
    assert_eq!(counts.deliveries, 3);
    assert_eq!(counts.receipt_evidence, 1);

    let page = store
        .list_conversations_page(ConversationFilter::All, None, 20)
        .unwrap();
    assert_eq!(page.conversations.len(), 1);
    assert_eq!(page.conversations[0].message_count, 3);
    assert_eq!(page.conversations[0].unread_count, 1);
    let totals = store.conversation_totals(ConversationFilter::All).unwrap();
    assert_eq!(totals.conversations, 1);
    assert_eq!(totals.total_messages, 3);
    assert_eq!(totals.unread_messages, 1);
    let unread_totals = store
        .conversation_totals(ConversationFilter::Unread)
        .unwrap();
    assert_eq!(unread_totals.conversations, 1);
    assert_eq!(
        store
            .mark_conversation_read(conversation_id, &[inbound_id], 8_000)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .conversation_totals(ConversationFilter::All)
            .unwrap()
            .unread_messages,
        0
    );
    let paged = store
        .list_conversations_page(ConversationFilter::All, None, 1)
        .unwrap();
    assert!(!paged.has_more);

    let group_conv = [0x61u8; 16];
    let endpoint_a = [0x71u8; 32];
    let endpoint_b = [0x72u8; 32];
    store
        .save_group(group_conv, 2, &[(local, endpoint_a), (remote, endpoint_b)])
        .unwrap();
    let groups = store.list_groups().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].epoch, 2);
    assert_eq!(groups[0].members.len(), 2);
    assert!(store.revoke_group_member(group_conv, remote).unwrap());
    assert!(!store.revoke_group_member(group_conv, other).unwrap());
    let stored = store.load_group(group_conv).unwrap().unwrap();
    assert!(
        stored
            .members
            .iter()
            .find(|member| member.subject == remote)
            .unwrap()
            .revoked
    );
}

#[test]
fn conversation_and_delivery_ports_match_memory_and_sqlite_contracts() {
    let memory = MemMessageStore::new();
    exercise_message_ports(&memory);

    let dir = temp_dir("messages");
    let sqlite = MessageStore::open(&dir.join("messages.db")).unwrap();
    exercise_message_ports(&sqlite);
    drop(sqlite);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------------
// Binding and clock port contracts.
// ---------------------------------------------------------------------------

struct MemBindings {
    state: Mutex<(BindingStore, u64)>,
}

impl MemBindings {
    fn new() -> Self {
        Self {
            state: Mutex::new((BindingStore::new(), 0)),
        }
    }
}

impl BindingRepository for MemBindings {
    fn load(&self) -> Result<BindingSnapshot, PersistError> {
        let guard = self.state.lock().unwrap();
        Ok(BindingSnapshot {
            store: guard.0.clone(),
            revision: guard.1,
        })
    }

    fn save(&self, expected_revision: u64, store: &BindingStore) -> Result<u64, PersistError> {
        let mut guard = self.state.lock().unwrap();
        if guard.1 != expected_revision {
            return Err(PersistError::RevisionConflict {
                path: PathBuf::from("memory-bindings"),
                expected: expected_revision,
                actual: guard.1,
            });
        }
        guard.0 = store.clone();
        guard.1 += 1;
        Ok(guard.1)
    }

    fn revoke(&self, endpoint: [u8; 32]) -> Result<BindingSnapshot, PersistError> {
        let mut guard = self.state.lock().unwrap();
        guard.0.revoke(endpoint);
        guard.1 += 1;
        Ok(BindingSnapshot {
            store: guard.0.clone(),
            revision: guard.1,
        })
    }
}

fn exercise_binding_port(repo: &dyn BindingRepository) {
    let empty = repo.load().unwrap();
    assert_eq!(empty.revision, 0);
    assert!(empty.store.entries(SystemTime::now()).is_empty());

    let now = SystemTime::now();
    let mut store = BindingStore::new();
    store
        .register_pending(
            [0x11; 16],
            [0x22; 16],
            [0x33; 32],
            now,
            now + Duration::from_secs(300),
        )
        .unwrap();
    store.activate_after_agree([0x33; 32], now, true).unwrap();
    let revision = repo.save(0, &store).unwrap();
    assert_eq!(revision, 1);
    let loaded = repo.load().unwrap();
    assert_eq!(loaded.revision, 1);
    assert_eq!(loaded.store.entries(now).len(), 1);
    assert!(matches!(
        repo.save(0, &store),
        Err(PersistError::RevisionConflict { .. })
    ));
    let revoked = repo.revoke([0x33; 32]).unwrap();
    assert_eq!(revoked.revision, 2);
    assert!(revoked.store.revoked().contains(&[0x33; 32]));
}

struct MemClock(SystemTime);

impl Clock for MemClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

#[test]
fn binding_and_clock_ports_have_reference_implementations() {
    let memory = MemBindings::new();
    exercise_binding_port(&memory);

    let dir = temp_dir("bindings");
    let file_backed = JsonBindingRepository::from_path(&dir.join("bindings.json"));
    exercise_binding_port(&file_backed);
    std::fs::remove_dir_all(&dir).unwrap();

    let fixed = SystemTime::UNIX_EPOCH + Duration::from_millis(123_456);
    let memory_clock = MemClock(fixed);
    assert_eq!(memory_clock.now(), fixed);
    let system_clock = asend_kernel::SystemClock;
    assert!(system_clock.now() >= fixed);
}

// ---------------------------------------------------------------------------
// In-memory file transfer adapter and contract.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct MemTransfer {
    key: TransferKey,
    manifest: FileManifest,
    state: TransferState,
    epoch: u64,
    ticket: Option<[u8; 32]>,
    ticket_consumed: bool,
    confirmed: HashMap<u32, u64>,
    final_digest: Option<[u8; 32]>,
    conversation_id: Option<[u8; 16]>,
    direction: String,
}

struct MemFileState {
    transfers: Vec<MemTransfer>,
    links: HashMap<[u8; 16], [u8; 16]>,
    events: Vec<FileEvent>,
}

struct MemFileManager {
    root: PathBuf,
    state: Mutex<MemFileState>,
}

impl MemFileManager {
    fn new(root: PathBuf) -> Self {
        std::fs::create_dir_all(&root).unwrap();
        Self {
            root,
            state: Mutex::new(MemFileState {
                transfers: Vec::new(),
                links: HashMap::new(),
                events: Vec::new(),
            }),
        }
    }

    fn find(&self, key: &TransferKey) -> Option<TransferStatus> {
        let state = self.state.lock().unwrap();
        state
            .transfers
            .iter()
            .find(|t| t.key == *key)
            .map(|t| TransferStatus {
                state: t.state,
                epoch: t.epoch,
                final_digest: t.final_digest,
                reason: None,
            })
    }

    fn create_offer_sync(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        now_ms: u64,
    ) -> Result<(), FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        let mut state = self.state.lock().unwrap();
        state.transfers.retain(|t| t.key != *key);
        let conversation_id = state.links.get(&key.transfer_id).copied();
        state.transfers.push(MemTransfer {
            key: key.clone(),
            manifest: manifest.clone(),
            state: TransferState::List,
            epoch: 0,
            ticket: None,
            ticket_consumed: false,
            confirmed: HashMap::new(),
            final_digest: None,
            conversation_id,
            direction: "incoming".into(),
        });
        let next_id = state.events.len() as i64 + 1;
        state.events.push(FileEvent {
            event_id: next_id,
            transfer_id: key.transfer_id,
            conversation_id,
            direction: "incoming".into(),
            state: TransferState::List.as_str().into(),
            at_ms: now_ms,
        });
        Ok(())
    }

    fn accept_on_sync(
        &self,
        key: &TransferKey,
        now_ms: u64,
        _control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let conversation_id = {
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state != TransferState::List {
                return Err(FileError::InvalidState);
            }
            transfer.state = TransferState::Armed;
            transfer.epoch = 1;
            transfer.ticket = Some([0x77; 32]);
            transfer.ticket_consumed = false;
            transfer.conversation_id
        };
        let next_id = state.events.len() as i64 + 1;
        state.events.push(FileEvent {
            event_id: next_id,
            transfer_id: key.transfer_id,
            conversation_id,
            direction: "incoming".into(),
            state: TransferState::Armed.as_str().into(),
            at_ms: now_ms,
        });
        Ok(())
    }

    fn ticket_sync(&self, key: &TransferKey) -> Result<[u8; 32], FileError> {
        let state = self.state.lock().unwrap();
        state
            .transfers
            .iter()
            .find(|t| t.key == *key)
            .and_then(|t| t.ticket)
            .ok_or(FileError::InvalidState)
    }
}

impl TransferOperations for MemFileManager {
    fn root(&self) -> &Path {
        &self.root
    }

    fn status(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        Ok(self.find(key).unwrap_or(TransferStatus {
            state: TransferState::Unknown,
            epoch: 0,
            final_digest: None,
            reason: None,
        }))
    }

    fn manifest(&self, key: &TransferKey) -> Result<FileManifest, FileError> {
        let state = self.state.lock().unwrap();
        state
            .transfers
            .iter()
            .find(|t| t.key == *key)
            .map(|t| t.manifest.clone())
            .ok_or(FileError::InvalidState)
    }

    fn pause_on_disconnect(&self, key: &TransferKey) -> Result<TransferStatus, FileError> {
        {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if matches!(
                transfer.state,
                TransferState::Armed
                    | TransferState::Writing
                    | TransferState::Check
                    | TransferState::Recover
                    | TransferState::Ready
            ) {
                transfer.state = TransferState::Paused;
            }
        }
        self.status(key)
    }

    fn resume_at_on(
        &self,
        key: &TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        _now_ms: u64,
        _control_id: [u8; 32],
    ) -> Result<ResumeInfo, FileError> {
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if resume_id.iter().all(|b| *b == 0) {
            return Err(FileError::InvalidState);
        }
        if last_epoch != transfer.epoch {
            return Err(FileError::StaleEpoch);
        }
        if !matches!(
            transfer.state,
            TransferState::Armed
                | TransferState::Writing
                | TransferState::Paused
                | TransferState::Ready
        ) {
            return Err(FileError::InvalidState);
        }
        let new_epoch = transfer.epoch + 1;
        let ranges = transfer
            .manifest
            .regular_entries()
            .into_iter()
            .filter_map(|entry| {
                let confirmed = transfer.confirmed.get(&entry.file_id).copied().unwrap_or(0);
                (confirmed < entry.size).then_some((entry.file_id, confirmed, entry.size))
            })
            .collect();
        transfer.epoch = new_epoch;
        transfer.state = TransferState::Recover;
        transfer.ticket = None;
        Ok(ResumeInfo {
            resume_id,
            new_epoch,
            ranges,
        })
    }

    fn accept_resume_on(
        &self,
        key: &TransferKey,
        _now_ms: u64,
        _control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.state != TransferState::Recover {
            return Err(FileError::InvalidState);
        }
        transfer.state = TransferState::Armed;
        transfer.ticket = Some([0x78; 32]);
        transfer.ticket_consumed = false;
        Ok(())
    }

    fn consume_ticket_on(
        &self,
        key: &TransferKey,
        ticket: &[u8; 32],
        epoch: u64,
        _now_ms: u64,
        _control_id: [u8; 32],
    ) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.state != TransferState::Armed
            || transfer.epoch != epoch
            || transfer.ticket.as_ref() != Some(ticket)
            || transfer.ticket_consumed
        {
            return Err(FileError::TicketInvalid);
        }
        transfer.ticket_consumed = true;
        Ok(())
    }

    fn open_data(&self, key: &TransferKey) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.state != TransferState::Armed || transfer.epoch == 0 {
            return Err(FileError::InvalidState);
        }
        transfer.state = TransferState::Writing;
        Ok(())
    }

    fn write_block(
        &self,
        key: &TransferKey,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        if asend_kernel::blake3_32(&data) != digest {
            return Err(FileError::BlockHashMismatch);
        }
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.state != TransferState::Writing {
            return Err(FileError::InvalidState);
        }
        transfer
            .confirmed
            .insert(file_id, offset + data.len() as u64);
        Ok(())
    }

    fn data_end(&self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.epoch != epoch {
            return Err(FileError::StaleEpoch);
        }
        transfer.state = TransferState::Ready;
        Ok(())
    }

    fn save_local_object(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        bytes: &[u8],
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<CommitEcho, FileError> {
        if key.transfer_id != manifest.transfer_id {
            return Err(FileError::InvalidManifest("transfer_id mismatch"));
        }
        let entry = match manifest.entries.as_slice() {
            [entry] if entry.kind == 1 && entry.size == bytes.len() as u64 => entry,
            _ => {
                return Err(FileError::InvalidManifest(
                    "local save requires one regular top-level file",
                ))
            }
        };
        let computed = asend_kernel::compute_final_digest(
            &manifest.manifest_id,
            &[asend_kernel::blake3_32(bytes)],
        );
        if computed != final_digest {
            return Err(FileError::FinalDigestMismatch);
        }
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        self.create_offer_sync(key, manifest, now_ms)?;
        self.accept_on_sync(key, now_ms, [0u8; 32])?;
        let mut state = self.state.lock().unwrap();
        let transfer = state
            .transfers
            .iter_mut()
            .find(|t| t.key == *key)
            .ok_or(FileError::InvalidState)?;
        if transfer.manifest.entries.len() != 1
            || transfer.manifest.entries[0].file_id != entry.file_id
        {
            return Err(FileError::InvalidState);
        }
        transfer.confirmed.insert(entry.file_id, entry.size);
        transfer.state = TransferState::Saved;
        transfer.final_digest = Some(final_digest);
        transfer.direction = "incoming".into();
        let conversation_id = transfer.conversation_id;
        let epoch = transfer.epoch;
        let next_id = state.events.len() as i64 + 1;
        state.events.push(FileEvent {
            event_id: next_id,
            transfer_id: key.transfer_id,
            conversation_id,
            direction: "incoming".into(),
            state: TransferState::Saved.as_str().into(),
            at_ms: now_ms,
        });
        Ok(CommitEcho {
            transfer_id: key.transfer_id,
            manifest_id: manifest.manifest_id,
            final_digest,
            route_epoch: epoch,
        })
    }

    fn status_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move { self.status(key) })
    }

    fn manifest_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<FileManifest, FileError>> + Send + 'a>> {
        Box::pin(async move { self.manifest(key) })
    }

    fn create_offer_async<'a>(
        &'a self,
        key: &'a TransferKey,
        manifest: &'a FileManifest,
        now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move { self.create_offer_sync(key, manifest, now_ms) })
    }

    fn accept_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move { self.accept_on_sync(key, now_ms, control_id) })
    }

    fn ticket_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<[u8; 32], FileError>> + Send + 'a>> {
        Box::pin(async move { self.ticket_sync(key) })
    }

    fn pause_on_disconnect_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move { self.pause_on_disconnect(key) })
    }

    fn cancel_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<TransferStatus, FileError>> + Send + 'a>> {
        Box::pin(async move {
            {
                let mut state = self.state.lock().unwrap();
                let transfer = state
                    .transfers
                    .iter_mut()
                    .find(|t| t.key == *key)
                    .ok_or(FileError::InvalidState)?;
                match transfer.state {
                    TransferState::List
                    | TransferState::Armed
                    | TransferState::Writing
                    | TransferState::Check
                    | TransferState::Recover
                    | TransferState::Paused
                    | TransferState::Ready => {
                        transfer.state = TransferState::Cancelled;
                    }
                    TransferState::Cancelled => {}
                    _ => return Err(FileError::InvalidState),
                }
            }
            self.status(key)
        })
    }

    fn resume_at_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        resume_id: [u8; 16],
        last_epoch: u64,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<ResumeInfo, FileError>> + Send + 'a>> {
        Box::pin(async move { self.resume_at_on(key, resume_id, last_epoch, now_ms, control_id) })
    }

    fn begin_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
        epoch: u64,
        _now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.epoch != epoch || transfer.state != TransferState::Writing {
                return Err(FileError::InvalidState);
            }
            transfer.state = TransferState::Check;
            Ok(())
        })
    }

    fn complete_check_with_digest_async<'a>(
        &'a self,
        key: &'a TransferKey,
        _now_ms: u64,
        _timeout: Duration,
        final_digest: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state != TransferState::Check {
                return Err(FileError::InvalidState);
            }
            transfer.state = TransferState::Ready;
            transfer.final_digest = Some(final_digest);
            Ok(())
        })
    }

    fn timeout_check_async<'a>(
        &'a self,
        key: &'a TransferKey,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state == TransferState::Check {
                transfer.state = TransferState::Paused;
            }
            Ok(())
        })
    }

    fn commit_prepare_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        final_digest: [u8; 32],
        _now_ms: u64,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state != TransferState::Ready {
                return Err(FileError::InvalidState);
            }
            if transfer.final_digest != Some(final_digest) {
                transfer.state = TransferState::Failed;
                return Err(FileError::FinalDigestMismatch);
            }
            transfer.state = TransferState::Committing;
            Ok(CommitEcho {
                transfer_id: key.transfer_id,
                manifest_id: transfer.manifest.manifest_id,
                final_digest,
                route_epoch: transfer.epoch,
            })
        })
    }

    fn publish_rename_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        _now_ms: u64,
        _timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move {
            let mut state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state != TransferState::Committing {
                return Err(FileError::InvalidState);
            }
            transfer.state = TransferState::Saved;
            Ok(())
        })
    }

    fn commit_finish_at_async<'a>(
        &'a self,
        key: &'a TransferKey,
        _now_ms: u64,
        _timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<CommitEcho, FileError>> + Send + 'a>> {
        Box::pin(async move {
            let state = self.state.lock().unwrap();
            let transfer = state
                .transfers
                .iter()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            if transfer.state != TransferState::Saved {
                return Err(FileError::InvalidState);
            }
            Ok(CommitEcho {
                transfer_id: key.transfer_id,
                manifest_id: transfer.manifest.manifest_id,
                final_digest: transfer.final_digest.ok_or(FileError::InvalidState)?,
                route_epoch: transfer.epoch,
            })
        })
    }

    fn accept_resume_on_async<'a>(
        &'a self,
        key: &'a TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Pin<Box<dyn Future<Output = Result<(), FileError>> + Send + 'a>> {
        Box::pin(async move { self.accept_resume_on(key, now_ms, control_id) })
    }
}

impl TransferStore for MemFileManager {
    fn sanitized_transfers(&self) -> Result<Vec<TransferSummary>, FileError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .transfers
            .iter()
            .map(|transfer| TransferSummary {
                local: transfer.key.local,
                origin: transfer.key.origin,
                endpoint_id: transfer.key.endpoint_id,
                transfer_id: transfer.key.transfer_id,
                direction: transfer.direction.clone(),
                state: transfer.state,
                epoch: transfer.epoch,
                file_count: transfer.manifest.entries.len(),
                total_bytes: transfer.manifest.total_bytes,
                final_digest_present: transfer.final_digest.is_some(),
                final_digest: transfer.final_digest,
                saved_evidence: transfer.state == TransferState::Saved
                    && transfer.final_digest.is_some(),
                checkpoint_present: false,
                conversation_id: transfer.conversation_id,
            })
            .collect())
    }

    fn list_file_events(&self, limit: usize) -> Result<Vec<FileEvent>, FileError> {
        let state = self.state.lock().unwrap();
        let limit = limit.clamp(1, 200);
        let mut events = state.events.clone();
        events.reverse();
        events.truncate(limit);
        Ok(events)
    }

    fn bind_conversation_by_transfer_id(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> Result<usize, FileError> {
        if conversation_id.is_some_and(|id| id.iter().all(|b| *b == 0)) {
            return Err(FileError::InvalidManifest("zero conversation_id"));
        }
        let mut state = self.state.lock().unwrap();
        let mut changed = 0;
        for transfer in &mut state.transfers {
            if transfer.key.transfer_id == transfer_id {
                transfer.conversation_id = conversation_id;
                changed += 1;
            }
        }
        if changed > 0 {
            match conversation_id {
                Some(conversation_id) => {
                    state.links.insert(transfer_id, conversation_id);
                }
                None => {
                    state.links.remove(&transfer_id);
                }
            }
        }
        Ok(changed)
    }

    fn record_outgoing_saved(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        final_digest: [u8; 32],
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        self.create_offer_sync(key, manifest, now_ms)?;
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        let mut state = self.state.lock().unwrap();
        let conversation_id = {
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            transfer.state = TransferState::Saved;
            transfer.epoch = 1;
            transfer.final_digest = Some(final_digest);
            transfer.direction = "outgoing".into();
            transfer.conversation_id
        };
        let next_id = state.events.len() as i64 + 1;
        state.events.push(FileEvent {
            event_id: next_id,
            transfer_id: key.transfer_id,
            conversation_id,
            direction: "outgoing".into(),
            state: TransferState::Saved.as_str().into(),
            at_ms: now_ms,
        });
        Ok(())
    }

    fn record_outgoing_failed(
        &self,
        key: &TransferKey,
        manifest: &FileManifest,
        epoch: u64,
        now_ms: u64,
        conversation_id: Option<[u8; 16]>,
    ) -> Result<(), FileError> {
        if epoch == 0 {
            return Err(FileError::InvalidManifest("zero epoch"));
        }
        self.create_offer_sync(key, manifest, now_ms)?;
        if let Some(conversation_id) = conversation_id {
            self.associate_conversation(key.transfer_id, conversation_id)?;
        }
        let mut state = self.state.lock().unwrap();
        let conversation_id = {
            let transfer = state
                .transfers
                .iter_mut()
                .find(|t| t.key == *key)
                .ok_or(FileError::InvalidState)?;
            transfer.state = TransferState::Failed;
            transfer.epoch = epoch;
            transfer.final_digest = None;
            transfer.direction = "outgoing".into();
            transfer.conversation_id
        };
        let next_id = state.events.len() as i64 + 1;
        state.events.push(FileEvent {
            event_id: next_id,
            transfer_id: key.transfer_id,
            conversation_id,
            direction: "outgoing".into(),
            state: TransferState::Failed.as_str().into(),
            at_ms: now_ms,
        });
        Ok(())
    }

    fn associate_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: [u8; 16],
    ) -> Result<usize, FileError> {
        let mut state = self.state.lock().unwrap();
        state.links.insert(transfer_id, conversation_id);
        let mut changed = 0;
        for transfer in &mut state.transfers {
            if transfer.key.transfer_id == transfer_id {
                transfer.conversation_id = Some(conversation_id);
                changed += 1;
            }
        }
        Ok(changed)
    }
}

async fn exercise_transfer_ports(operations: &dyn TransferOperations, store: &dyn TransferStore) {
    let local = subject(0x81);
    let origin = subject(0x82);
    let endpoint = [0x83u8; 32];
    let transfer_id = [0x91u8; 16];
    let key = TransferKey::new(local, origin, endpoint, transfer_id);
    let manifest = FileManifest::build(
        transfer_id,
        4096,
        vec![ManifestEntry::new(1, "contract.bin", 4, 1).unwrap()],
    )
    .unwrap();

    operations
        .create_offer_async(&key, &manifest, 1_000)
        .await
        .unwrap();
    assert_eq!(operations.status(&key).unwrap().state, TransferState::List);
    operations
        .accept_on_async(&key, 1_000, [0x01; 32])
        .await
        .unwrap();
    let status = operations.status_async(&key).await.unwrap();
    assert_eq!(status.state, TransferState::Armed);
    assert_eq!(status.epoch, 1);
    let ticket = operations.ticket_async(&key).await.unwrap();
    assert_ne!(ticket, [0u8; 32]);
    assert!(matches!(
        operations.consume_ticket_on(&key, &[0u8; 32], 1, 1_100, [0x01; 32]),
        Err(FileError::TicketInvalid)
    ));
    operations
        .consume_ticket_on(&key, &ticket, 1, 1_100, [0x01; 32])
        .unwrap();
    operations.open_data(&key).unwrap();
    assert_eq!(
        operations.status(&key).unwrap().state,
        TransferState::Writing
    );

    let conversation_id = [0xa1u8; 16];
    assert_eq!(
        store
            .bind_conversation_by_transfer_id(transfer_id, Some(conversation_id))
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .bind_conversation_by_transfer_id([0xbb; 16], Some(conversation_id))
            .unwrap(),
        0
    );
    let summaries = store.sanitized_transfers().unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].conversation_id, Some(conversation_id));
    assert_eq!(summaries[0].state, TransferState::Writing);

    let paused = operations.pause_on_disconnect_async(&key).await.unwrap();
    assert_eq!(paused.state, TransferState::Paused);
    let resume_id = [0xa2u8; 16];
    let info = operations
        .resume_at_on_async(&key, resume_id, 1, 2_000, [0x02; 32])
        .await
        .unwrap();
    assert_eq!(info.resume_id, resume_id);
    assert_eq!(info.new_epoch, 2);
    assert_eq!(info.ranges, vec![(1, 0, 4)]);
    assert_eq!(
        operations.status(&key).unwrap().state,
        TransferState::Recover
    );
    operations
        .accept_resume_on_async(&key, 2_000, [0x02; 32])
        .await
        .unwrap();
    assert_eq!(operations.status(&key).unwrap().state, TransferState::Armed);
    assert_eq!(operations.status(&key).unwrap().epoch, 2);
    let cancelled = operations.cancel_async(&key).await.unwrap();
    assert_eq!(cancelled.state, TransferState::Cancelled);

    let failed_id = [0x93u8; 16];
    let failed_key = TransferKey::new(local, origin, endpoint, failed_id);
    let failed_manifest = FileManifest::build(
        failed_id,
        4096,
        vec![ManifestEntry::new(1, "failed-upload.bin", 4, 1).unwrap()],
    )
    .unwrap();
    store
        .record_outgoing_failed(
            &failed_key,
            &failed_manifest,
            2,
            2_500,
            Some(conversation_id),
        )
        .unwrap();
    let summaries = store.sanitized_transfers().unwrap();
    let failed = summaries
        .iter()
        .find(|summary| summary.transfer_id == failed_id)
        .unwrap();
    assert_eq!(failed.direction, "outgoing");
    assert_eq!(failed.state, TransferState::Failed);
    assert_eq!(failed.epoch, 2);
    assert_eq!(failed.conversation_id, Some(conversation_id));
    assert!(!failed.final_digest_present);
    assert!(!failed.saved_evidence);

    let saved_id = [0x92u8; 16];
    let saved_key = TransferKey::new(local, origin, endpoint, saved_id);
    let saved_manifest = FileManifest::build(
        saved_id,
        4096,
        vec![ManifestEntry::new(1, "saved.bin", 4, 1).unwrap()],
    )
    .unwrap();
    store
        .record_outgoing_saved(
            &saved_key,
            &saved_manifest,
            [0x66; 32],
            3_000,
            Some(conversation_id),
        )
        .unwrap();
    let summaries = store.sanitized_transfers().unwrap();
    let saved = summaries
        .iter()
        .find(|summary| summary.transfer_id == saved_id)
        .unwrap();
    assert_eq!(saved.state, TransferState::Saved);
    assert_eq!(saved.conversation_id, Some(conversation_id));
    assert!(saved.final_digest_present);
    assert!(saved.saved_evidence);
    assert_eq!(saved.final_digest, Some([0x66; 32]));
    let events = store.list_file_events(2).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].transfer_id, saved_id);
    assert_eq!(events[0].state, "SAVED");
    assert_eq!(events[0].conversation_id, Some(conversation_id));

    let local_id = [0x94u8; 16];
    let local_key = TransferKey::new(local, origin, endpoint, local_id);
    let local_manifest = FileManifest::build(
        local_id,
        4096,
        vec![ManifestEntry::new(1, "local-save.bin", 4, 1).unwrap()],
    )
    .unwrap();
    let local_bytes = b"data";
    let local_digest = asend_kernel::compute_final_digest(
        &local_manifest.manifest_id,
        &[asend_kernel::blake3_32(local_bytes)],
    );
    let echo = operations
        .save_local_object(
            &local_key,
            &local_manifest,
            local_bytes,
            local_digest,
            3_500,
            Some(conversation_id),
        )
        .unwrap();
    assert_eq!(echo.final_digest, local_digest);
    let summaries = store.sanitized_transfers().unwrap();
    let local_saved = summaries
        .iter()
        .find(|summary| summary.transfer_id == local_id)
        .unwrap();
    assert_eq!(local_saved.state, TransferState::Saved);
    assert_eq!(local_saved.direction, "incoming");
    assert!(local_saved.saved_evidence);
    assert_eq!(local_saved.final_digest, Some(local_digest));
    assert_eq!(local_saved.conversation_id, Some(conversation_id));
    if operations.root().join("staging").exists() {
        // SQLite adapter stages and publishes under its configured root;
        // the in-memory contract double only tracks state.
        let local = operations.root().join("output").join("local-save.bin");
        if local.exists() {
            assert_eq!(std::fs::read(local).unwrap(), local_bytes);
        }
    }
    assert!(operations.root().is_dir());
}

#[tokio::test]
async fn transfer_ports_match_memory_and_sqlite_contracts() {
    let memory_dir = temp_dir("memory-files");
    let memory = MemFileManager::new(memory_dir.join("root"));
    exercise_transfer_ports(&memory, &memory).await;
    drop(memory);
    std::fs::remove_dir_all(&memory_dir).unwrap();

    let sqlite_dir = temp_dir("sqlite-files");
    let sqlite =
        FileManager::open(&sqlite_dir.join("files.sqlite"), &sqlite_dir.join("root")).unwrap();
    exercise_transfer_ports(&sqlite, &sqlite).await;
    drop(sqlite);
    std::fs::remove_dir_all(&sqlite_dir).unwrap();
}
