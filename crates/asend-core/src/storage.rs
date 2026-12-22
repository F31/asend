use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use crate::protocol::{encode_message, Envelope, Message, Receipt};

const MAX_CONTENT_BYTES: usize = 32_768;
const MAX_TTL_SECONDS: u32 = 604_800;
const MAX_CLOCK_SKEW_MS: u64 = 300_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    BadFrame,
    InvalidTarget,
    IdConflict,
    ImmutableTargetViolation,
    ReceiptEndpointMismatch,
    ReceiptUnknownDelivery,
    DeliveryNotFound,
    ReceiptInvalidForLevel,
    QuotaExceeded,
    Expired,
    ClockUntrusted,
    Sqlite(String),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadFrame => f.write_str("bad frame or immutable field"),
            Self::InvalidTarget => f.write_str("envelope target does not match local subject"),
            Self::IdConflict => f.write_str("ID_CONFLICT: same key with different content"),
            Self::ImmutableTargetViolation => f.write_str("message target cannot change"),
            Self::ReceiptEndpointMismatch => f.write_str("receipt endpoint/subject mismatch"),
            Self::ReceiptUnknownDelivery => f.write_str("receipt has no matching delivery"),
            Self::DeliveryNotFound => f.write_str("delivery not found"),
            Self::ReceiptInvalidForLevel => {
                f.write_str("receipt result invalid for delivery level")
            }
            Self::QuotaExceeded => f.write_str("outbound quota exceeded; no partial reservation"),
            Self::Expired => f.write_str("message expired"),
            Self::ClockUntrusted => f.write_str("CLOCK_UNTRUSTED: created_ms too far ahead"),
            Self::Sqlite(e) => write!(f, "sqlite error: {e}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Subject {
    pub domain_id: [u8; 16],
    pub peer_id: [u8; 16],
}

impl Subject {
    pub fn new(domain_id: [u8; 16], peer_id: [u8; 16]) -> Self {
        Self { domain_id, peer_id }
    }

    pub fn target_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[..16].copy_from_slice(&self.domain_id);
        out[16..].copy_from_slice(&self.peer_id);
        out
    }

    fn valid(&self) -> bool {
        !self.domain_id.iter().all(|b| *b == 0) && !self.peer_id.iter().all(|b| *b == 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryState {
    Queued,
    Sending,
    AckWait,
    Unknown,
    Delivered,
    Accepted,
    Rejected,
    Expired,
    Failed,
    Cancelled,
    LocalWrite,
}

impl DeliveryState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Sending => "SENDING",
            Self::AckWait => "ACK_WAIT",
            Self::Unknown => "UNKNOWN",
            Self::Delivered => "DELIVERED",
            Self::Accepted => "ACCEPTED",
            Self::Rejected => "REJECTED",
            Self::Expired => "EXPIRED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
            Self::LocalWrite => "LOCAL_WRITE",
        }
    }

    fn parse(text: &str) -> Result<Self, StorageError> {
        Ok(match text {
            "QUEUED" => Self::Queued,
            "SENDING" => Self::Sending,
            "ACK_WAIT" => Self::AckWait,
            "UNKNOWN" => Self::Unknown,
            "DELIVERED" => Self::Delivered,
            "ACCEPTED" => Self::Accepted,
            "REJECTED" => Self::Rejected,
            "EXPIRED" => Self::Expired,
            "FAILED" => Self::Failed,
            "CANCELLED" => Self::Cancelled,
            "LOCAL_WRITE" => Self::LocalWrite,
            other => return Err(StorageError::Sqlite(format!("unknown state {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliverySnapshot {
    pub local: Subject,
    pub origin: Subject,
    pub target: Subject,
    pub endpoint_id: [u8; 32],
    pub message_id: [u8; 16],
    pub state: DeliveryState,
    pub receipt_result: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreCounts {
    pub messages: u64,
    pub deliveries: u64,
    pub receipt_evidence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveResult {
    pub receipt: Option<Receipt>,
    pub duplicate: bool,
    pub message_count: u64,
}

type ExistingDeliveryRow = (Vec<u8>, String, Vec<u8>, Vec<u8>, Vec<u8>, Option<i64>);
type GroupDeliveryKey = ([u8; 16], [u8; 16], [u8; 32]);
type GroupExistingRow = (GroupDeliveryKey, (Vec<u8>, String, Option<i64>));

pub struct MessageStore {
    conn: Mutex<Connection>,
}

fn encode_canonical(envelope: &Envelope) -> Result<Vec<u8>, StorageError> {
    encode_message(&Message::Envelope(envelope.clone())).map_err(|_| StorageError::BadFrame)
}

fn validate_envelope(
    envelope: &Envelope,
    local_target: Option<Subject>,
    now_ms: Option<u64>,
) -> Result<[u8; 16], StorageError> {
    let message_id: [u8; 16] = envelope
        .message_id
        .as_slice()
        .try_into()
        .map_err(|_| StorageError::BadFrame)?;
    if message_id.iter().all(|b| *b == 0) {
        return Err(StorageError::BadFrame);
    }
    if envelope.conversation_id.len() != 16 || envelope.conversation_id.iter().all(|b| *b == 0) {
        return Err(StorageError::BadFrame);
    }
    if envelope.target.len() != 32 {
        return Err(StorageError::BadFrame);
    }
    if let Some(local) = local_target {
        if envelope.target.as_slice() != local.target_bytes().as_slice() {
            return Err(StorageError::InvalidTarget);
        }
    }
    if !(1..=5).contains(&envelope.kind) {
        return Err(StorageError::BadFrame);
    }
    if envelope.content_type.is_empty() || envelope.content.len() > MAX_CONTENT_BYTES {
        return Err(StorageError::BadFrame);
    }
    if !(1..=MAX_TTL_SECONDS).contains(&envelope.ttl_seconds) {
        return Err(StorageError::BadFrame);
    }
    if !(1..=3).contains(&envelope.delivery) {
        return Err(StorageError::BadFrame);
    }
    let ttl_ms = u64::from(envelope.ttl_seconds)
        .checked_mul(1000)
        .ok_or(StorageError::BadFrame)?;
    let expires_ms = envelope
        .created_ms
        .checked_add(ttl_ms)
        .ok_or(StorageError::BadFrame)?;
    if let Some(now) = now_ms {
        if envelope.created_ms > now && envelope.created_ms - now > MAX_CLOCK_SKEW_MS {
            return Err(StorageError::ClockUntrusted);
        }
        if expires_ms <= now {
            return Err(StorageError::Expired);
        }
        let _remaining = ttl_ms.min(expires_ms - now);
    }
    Ok(message_id)
}

fn result_for_delivery_level(level: u32) -> Option<u32> {
    match level {
        3 => Some(2),
        2 => Some(1),
        _ => None,
    }
}

fn state_for_received_level(level: u32) -> DeliveryState {
    match level {
        3 => DeliveryState::Delivered,
        2 => DeliveryState::Accepted,
        _ => DeliveryState::LocalWrite,
    }
}

impl MessageStore {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| StorageError::Sqlite(e.to_string()))?;
            }
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             PRAGMA busy_timeout=0;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS messages (
                 local_domain BLOB NOT NULL,
                 local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL,
                 origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL,
                 canonical BLOB NOT NULL,
                 delivery INTEGER NOT NULL,
                 PRIMARY KEY (local_domain, local_peer, origin_domain, origin_peer, message_id)
             );
             CREATE TABLE IF NOT EXISTS deliveries (
                 local_domain BLOB NOT NULL,
                 local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL,
                 origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL,
                 target_domain BLOB NOT NULL,
                 target_peer BLOB NOT NULL,
                 endpoint_id BLOB NOT NULL,
                 state TEXT NOT NULL,
                 receipt_result INTEGER,
                 canonical BLOB NOT NULL,
                 delivery INTEGER NOT NULL,
                 created_ms INTEGER NOT NULL,
                 ttl_seconds INTEGER NOT NULL,
                 PRIMARY KEY (
                     local_domain, local_peer, origin_domain, origin_peer,
                     message_id, target_domain, target_peer, endpoint_id
                 )
             );
             CREATE TABLE IF NOT EXISTS receipt_evidence (
                 local_domain BLOB NOT NULL,
                 local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL,
                 origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL,
                 target_domain BLOB NOT NULL,
                 target_peer BLOB NOT NULL,
                 endpoint_id BLOB NOT NULL,
                 evidence_id TEXT NOT NULL,
                 result INTEGER NOT NULL,
                 evidence_endpoint BLOB NOT NULL,
                 PRIMARY KEY (
                     local_domain, local_peer, origin_domain, origin_peer,
                     message_id, target_domain, target_peer, endpoint_id, evidence_id
                 )
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn counts(&self) -> Result<StoreCounts, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let messages: i64 = conn.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))?;
        let deliveries: i64 =
            conn.query_row("SELECT COUNT(*) FROM deliveries", [], |r| r.get(0))?;
        let evidence: i64 =
            conn.query_row("SELECT COUNT(*) FROM receipt_evidence", [], |r| r.get(0))?;
        Ok(StoreCounts {
            messages: messages as u64,
            deliveries: deliveries as u64,
            receipt_evidence: evidence as u64,
        })
    }

    pub fn prepare_outbound(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        envelope: &Envelope,
        _now_ms: u64,
    ) -> Result<DeliverySnapshot, StorageError> {
        if !sender.valid() || !target.valid() || target_endpoint.iter().all(|b| *b == 0) {
            return Err(StorageError::BadFrame);
        }
        let message_id = validate_envelope(envelope, None, None)?;
        if envelope.target.as_slice() != target.target_bytes().as_slice() {
            return Err(StorageError::InvalidTarget);
        }
        let canonical = encode_canonical(envelope)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Option<ExistingDeliveryRow> = tx
            .query_row(
                "SELECT canonical, state, target_domain, target_peer, endpoint_id, receipt_result
                 FROM deliveries
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND message_id=?5",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    message_id.as_slice()
                ],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .optional()?;
        if let Some((old_canonical, old_state, td, tp, endpoint, result)) = existing {
            if td.as_slice() != target.domain_id
                || tp.as_slice() != target.peer_id
                || endpoint.as_slice() != target_endpoint
            {
                return Err(StorageError::ImmutableTargetViolation);
            }
            if old_canonical != canonical {
                return Err(StorageError::IdConflict);
            }
            tx.commit()?;
            return Ok(DeliverySnapshot {
                local: sender,
                origin: sender,
                target,
                endpoint_id: target_endpoint,
                message_id,
                state: DeliveryState::parse(&old_state)?,
                receipt_result: result.map(|v| v as u32),
            });
        }
        tx.execute(
            "INSERT INTO deliveries (
                 local_domain, local_peer, origin_domain, origin_peer, message_id,
                 target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                 delivery, created_ms, ttl_seconds
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                message_id.as_slice(),
                target.domain_id.as_slice(),
                target.peer_id.as_slice(),
                target_endpoint.as_slice(),
                DeliveryState::Queued.as_str(),
                Option::<i64>::None,
                canonical,
                i64::from(envelope.delivery),
                envelope.created_ms as i64,
                i64::from(envelope.ttl_seconds),
            ],
        )?;
        tx.commit()?;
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

    pub fn prepare_group_outbound(
        &self,
        sender: Subject,
        targets: &[(Subject, [u8; 32])],
        template: &Envelope,
        quota: usize,
    ) -> Result<Vec<DeliverySnapshot>, StorageError> {
        if !sender.valid() || targets.is_empty() {
            return Err(StorageError::BadFrame);
        }
        let mut seen_subjects = Vec::new();
        let mut seen_endpoints = Vec::new();
        for (subject, endpoint) in targets {
            if !subject.valid()
                || endpoint.iter().all(|b| *b == 0)
                || seen_subjects.contains(subject)
                || seen_endpoints.contains(endpoint)
            {
                return Err(StorageError::BadFrame);
            }
            seen_subjects.push(*subject);
            seen_endpoints.push(*endpoint);
        }
        let message_id = validate_envelope(template, None, None)?;
        let mut prepared = Vec::new();
        for (subject, endpoint) in targets {
            let mut env = template.clone();
            env.target = subject.target_bytes().to_vec();
            if validate_envelope(&env, None, None)? != message_id {
                return Err(StorageError::BadFrame);
            }
            let canonical = encode_canonical(&env)?;
            prepared.push((
                *subject,
                *endpoint,
                canonical,
                env.created_ms as i64,
                i64::from(env.ttl_seconds),
                i64::from(env.delivery),
            ));
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut existing: Vec<GroupExistingRow> = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT target_domain, target_peer, endpoint_id, canonical, state, receipt_result
                 FROM deliveries
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND message_id=?5",
            )?;
            let rows = stmt.query_map(
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    message_id.as_slice()
                ],
                |row| {
                    let td: Vec<u8> = row.get(0)?;
                    let tp: Vec<u8> = row.get(1)?;
                    let ep: Vec<u8> = row.get(2)?;
                    let canonical: Vec<u8> = row.get(3)?;
                    let state: String = row.get(4)?;
                    let result: Option<i64> = row.get(5)?;
                    Ok((td, tp, ep, (canonical, state, result)))
                },
            )?;
            for row in rows {
                let (td, tp, ep, data) = row?;
                let key = (
                    td.try_into().map_err(|_| StorageError::BadFrame)?,
                    tp.try_into().map_err(|_| StorageError::BadFrame)?,
                    ep.try_into().map_err(|_| StorageError::BadFrame)?,
                );
                existing.push((key, data));
            }
        }
        let total: i64 = tx.query_row("SELECT COUNT(*) FROM deliveries", [], |r| r.get(0))?;
        let mut new_count = 0usize;
        let mut results = Vec::with_capacity(targets.len());
        let mut insert_list = Vec::new();
        for (subject, endpoint, canonical, created_ms, ttl_seconds, delivery) in prepared {
            let key = (subject.domain_id, subject.peer_id, endpoint);
            if let Some((_, (old_canonical, state, result))) =
                existing.iter().find(|(k, _)| *k == key)
            {
                if *old_canonical != canonical {
                    return Err(StorageError::IdConflict);
                }
                results.push(DeliverySnapshot {
                    local: sender,
                    origin: sender,
                    target: subject,
                    endpoint_id: endpoint,
                    message_id,
                    state: DeliveryState::parse(state)?,
                    receipt_result: result.map(|v| v as u32),
                });
            } else {
                new_count += 1;
                results.push(DeliverySnapshot {
                    local: sender,
                    origin: sender,
                    target: subject,
                    endpoint_id: endpoint,
                    message_id,
                    state: DeliveryState::Queued,
                    receipt_result: None,
                });
                insert_list.push((
                    subject,
                    endpoint,
                    canonical,
                    created_ms,
                    ttl_seconds,
                    delivery,
                ));
            }
        }
        if new_count > 0 && total as usize + new_count > quota {
            return Err(StorageError::QuotaExceeded);
        }
        for (subject, endpoint, canonical, created_ms, ttl_seconds, delivery) in insert_list {
            tx.execute(
                "INSERT INTO deliveries (
                     local_domain, local_peer, origin_domain, origin_peer, message_id,
                     target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                     delivery, created_ms, ttl_seconds
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    message_id.as_slice(),
                    subject.domain_id.as_slice(),
                    subject.peer_id.as_slice(),
                    endpoint.as_slice(),
                    DeliveryState::Queued.as_str(),
                    Option::<i64>::None,
                    canonical,
                    delivery,
                    created_ms,
                    ttl_seconds,
                ],
            )?;
        }
        tx.commit()?;
        Ok(results)
    }

    pub fn receive_envelope(
        &self,
        local: Subject,
        origin: Subject,
        local_endpoint: [u8; 32],
        envelope: &Envelope,
        now_ms: u64,
    ) -> Result<ReceiveResult, StorageError> {
        if !local.valid() || !origin.valid() || local_endpoint.iter().all(|b| *b == 0) {
            return Err(StorageError::BadFrame);
        }
        let message_id = validate_envelope(envelope, Some(local), Some(now_ms))?;
        let canonical = encode_canonical(envelope)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT canonical FROM messages
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3
                   AND origin_peer=?4 AND message_id=?5",
                params![
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    origin.domain_id.as_slice(),
                    origin.peer_id.as_slice(),
                    message_id.as_slice()
                ],
                |r| r.get(0),
            )
            .optional()?;
        let duplicate = if let Some(old) = existing {
            if old != canonical {
                return Err(StorageError::IdConflict);
            }
            true
        } else {
            tx.execute(
                "INSERT INTO messages (
                     local_domain, local_peer, origin_domain, origin_peer,
                     message_id, canonical, delivery
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    origin.domain_id.as_slice(),
                    origin.peer_id.as_slice(),
                    message_id.as_slice(),
                    canonical,
                    i64::from(envelope.delivery)
                ],
            )?;
            tx.execute(
                "INSERT INTO deliveries (
                     local_domain, local_peer, origin_domain, origin_peer, message_id,
                     target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                     delivery, created_ms, ttl_seconds
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    origin.domain_id.as_slice(),
                    origin.peer_id.as_slice(),
                    message_id.as_slice(),
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    local_endpoint.as_slice(),
                    state_for_received_level(envelope.delivery).as_str(),
                    result_for_delivery_level(envelope.delivery).map(i64::from),
                    canonical,
                    i64::from(envelope.delivery),
                    envelope.created_ms as i64,
                    i64::from(envelope.ttl_seconds),
                ],
            )?;
            false
        };
        let message_count: i64 = tx.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))?;
        tx.commit()?;
        let receipt = result_for_delivery_level(envelope.delivery).map(|result| Receipt {
            message_id: message_id.to_vec(),
            result,
            endpoint_id: local_endpoint.to_vec(),
        });
        Ok(ReceiveResult {
            receipt,
            duplicate,
            message_count: message_count as u64,
        })
    }

    pub fn begin_attempt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        self.transition_for_attempt(sender, target, target_endpoint, message_id, true)
    }

    pub fn mark_unknown(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        self.transition_for_attempt(sender, target, target_endpoint, message_id, false)
    }

    fn transition_for_attempt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
        begin: bool,
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row: Option<(String, Option<i64>)> = tx
            .query_row(
                "SELECT state, receipt_result FROM deliveries
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND message_id=?5 AND target_domain=?6 AND target_peer=?7 AND endpoint_id=?8",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    id.as_slice(),
                    target.domain_id.as_slice(),
                    target.peer_id.as_slice(),
                    target_endpoint.as_slice()
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((old_state, result)) = row else {
            return Err(StorageError::ReceiptUnknownDelivery);
        };
        let old_state = DeliveryState::parse(&old_state)?;
        let new_state = if begin {
            match old_state {
                DeliveryState::Queued
                | DeliveryState::Unknown
                | DeliveryState::AckWait
                | DeliveryState::Sending => DeliveryState::AckWait,
                DeliveryState::Delivered => DeliveryState::Delivered,
                _ => return Err(StorageError::ReceiptInvalidForLevel),
            }
        } else {
            match old_state {
                DeliveryState::AckWait | DeliveryState::Sending | DeliveryState::Unknown => {
                    DeliveryState::Unknown
                }
                DeliveryState::Delivered => DeliveryState::Delivered,
                _ => return Err(StorageError::ReceiptInvalidForLevel),
            }
        };
        tx.execute(
            "UPDATE deliveries SET state=?1
             WHERE local_domain=?2 AND local_peer=?3 AND origin_domain=?4 AND origin_peer=?5
               AND message_id=?6 AND target_domain=?7 AND target_peer=?8 AND endpoint_id=?9",
            params![
                new_state.as_str(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                id.as_slice(),
                target.domain_id.as_slice(),
                target.peer_id.as_slice(),
                target_endpoint.as_slice(),
            ],
        )?;
        tx.commit()?;
        Ok(DeliverySnapshot {
            local: sender,
            origin: sender,
            target,
            endpoint_id: target_endpoint,
            message_id: id,
            state: new_state,
            receipt_result: result.map(|v| v as u32),
        })
    }

    pub fn apply_receipt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        actual_peer_endpoint: [u8; 32],
        receipt: &Receipt,
    ) -> Result<DeliverySnapshot, StorageError> {
        let message_id: [u8; 16] = receipt
            .message_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::BadFrame)?;
        let receipt_endpoint: [u8; 32] = receipt
            .endpoint_id
            .as_slice()
            .try_into()
            .map_err(|_| StorageError::ReceiptEndpointMismatch)?;
        if receipt_endpoint != target_endpoint || actual_peer_endpoint != target_endpoint {
            return Err(StorageError::ReceiptEndpointMismatch);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row: Option<(String, i64, Option<i64>)> = tx
            .query_row(
                "SELECT state, delivery, receipt_result FROM deliveries
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND message_id=?5 AND target_domain=?6 AND target_peer=?7 AND endpoint_id=?8",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    message_id.as_slice(),
                    target.domain_id.as_slice(),
                    target.peer_id.as_slice(),
                    target_endpoint.as_slice()
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((old_state, level, old_result)) = row else {
            return Err(StorageError::ReceiptUnknownDelivery);
        };
        let old_state = DeliveryState::parse(&old_state)?;
        let new_state = match (level as u32, receipt.result) {
            (3, 2) => DeliveryState::Delivered,
            (2, 1) => DeliveryState::Accepted,
            (3, 3) | (2, 3) => DeliveryState::Rejected,
            (3, 4) | (2, 4) => DeliveryState::Expired,
            _ => return Err(StorageError::ReceiptInvalidForLevel),
        };
        // Stronger terminal evidence is sticky against later weak evidence.
        let final_state = match old_state {
            DeliveryState::Delivered => DeliveryState::Delivered,
            DeliveryState::Accepted if new_state != DeliveryState::Delivered => {
                DeliveryState::Accepted
            }
            _ => new_state,
        };
        let final_result = match (final_state, old_result) {
            (DeliveryState::Delivered, Some(2)) => Some(2),
            (DeliveryState::Delivered, _) => Some(2),
            (_, Some(r)) => Some(r as u32),
            (_, None) => result_for_delivery_level(level as u32),
        };
        let evidence_id = format!(
            "receipt:{}:{}",
            hex_lower(receipt.endpoint_id.as_slice()),
            receipt.result
        );
        tx.execute(
            "INSERT OR IGNORE INTO receipt_evidence (
                 local_domain, local_peer, origin_domain, origin_peer, message_id,
                 target_domain, target_peer, endpoint_id, evidence_id, result, evidence_endpoint
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                message_id.as_slice(),
                target.domain_id.as_slice(),
                target.peer_id.as_slice(),
                target_endpoint.as_slice(),
                evidence_id,
                i64::from(receipt.result),
                receipt.endpoint_id.as_slice(),
            ],
        )?;
        tx.execute(
            "UPDATE deliveries SET state=?1, receipt_result=?2
             WHERE local_domain=?3 AND local_peer=?4 AND origin_domain=?5 AND origin_peer=?6
               AND message_id=?7 AND target_domain=?8 AND target_peer=?9 AND endpoint_id=?10",
            params![
                final_state.as_str(),
                final_result.map(i64::from),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                message_id.as_slice(),
                target.domain_id.as_slice(),
                target.peer_id.as_slice(),
                target_endpoint.as_slice(),
            ],
        )?;
        tx.commit()?;
        Ok(DeliverySnapshot {
            local: sender,
            origin: sender,
            target,
            endpoint_id: target_endpoint,
            message_id,
            state: final_state,
            receipt_result: final_result,
        })
    }

    pub fn delivery(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let row: Option<(String, Option<i64>)> = conn
            .query_row(
                "SELECT state, receipt_result FROM deliveries
                 WHERE local_domain=?1 AND local_peer=?2 AND origin_domain=?3 AND origin_peer=?4
                   AND message_id=?5 AND target_domain=?6 AND target_peer=?7 AND endpoint_id=?8",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    id.as_slice(),
                    target.domain_id.as_slice(),
                    target.peer_id.as_slice(),
                    target_endpoint.as_slice()
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((state, result)) = row else {
            return Err(StorageError::DeliveryNotFound);
        };
        Ok(DeliverySnapshot {
            local: sender,
            origin: sender,
            target,
            endpoint_id: target_endpoint,
            message_id: id,
            state: DeliveryState::parse(&state)?,
            receipt_result: result.map(|v| v as u32),
        })
    }

    pub fn sanitized_snapshot(&self) -> Result<Vec<DeliverySnapshot>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT local_domain, local_peer, origin_domain, origin_peer,
                    target_domain, target_peer, endpoint_id, message_id, state, receipt_result
             FROM deliveries ORDER BY local_domain, local_peer, target_domain, target_peer, message_id",
        )?;
        let rows = stmt.query_map([], |row| {
            let local_d: Vec<u8> = row.get(0)?;
            let local_p: Vec<u8> = row.get(1)?;
            let origin_d: Vec<u8> = row.get(2)?;
            let origin_p: Vec<u8> = row.get(3)?;
            let target_d: Vec<u8> = row.get(4)?;
            let target_p: Vec<u8> = row.get(5)?;
            let endpoint: Vec<u8> = row.get(6)?;
            let message_id: Vec<u8> = row.get(7)?;
            let state: String = row.get(8)?;
            let result: Option<i64> = row.get(9)?;
            Ok((
                local_d, local_p, origin_d, origin_p, target_d, target_p, endpoint, message_id,
                state, result,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                local_d,
                local_p,
                origin_d,
                origin_p,
                target_d,
                target_p,
                endpoint,
                message_id,
                state,
                result,
            ) = row?;
            out.push(DeliverySnapshot {
                local: Subject::new(
                    local_d.try_into().map_err(|_| StorageError::BadFrame)?,
                    local_p.try_into().map_err(|_| StorageError::BadFrame)?,
                ),
                origin: Subject::new(
                    origin_d.try_into().map_err(|_| StorageError::BadFrame)?,
                    origin_p.try_into().map_err(|_| StorageError::BadFrame)?,
                ),
                target: Subject::new(
                    target_d.try_into().map_err(|_| StorageError::BadFrame)?,
                    target_p.try_into().map_err(|_| StorageError::BadFrame)?,
                ),
                endpoint_id: endpoint.try_into().map_err(|_| StorageError::BadFrame)?,
                message_id: message_id.try_into().map_err(|_| StorageError::BadFrame)?,
                state: DeliveryState::parse(&state)?,
                receipt_result: result.map(|v| v as u32),
            });
        }
        Ok(out)
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
