use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};

use crate::protocol::{
    decode_frame_with_limit, decode_message, encode_message, Envelope, Message, Receipt,
    MAX_DATA_FRAME,
};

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
    ConversationConflict,
    ConversationNotFound,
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
            Self::ConversationConflict => {
                f.write_str("CONVERSATION_CONFLICT: conversation participants mismatch")
            }
            Self::ConversationNotFound => f.write_str("conversation not found"),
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
pub struct MessageSummary {
    pub local: Subject,
    pub origin: Subject,
    pub target: Subject,
    pub message_id: [u8; 16],
    pub conversation_id: [u8; 16],
    pub kind: u32,
    pub content_type: String,
    pub delivery: u32,
    pub created_ms: u64,
    pub ttl_seconds: u32,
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
pub struct StoredGroupMember {
    pub subject: Subject,
    pub endpoint_id: [u8; 32],
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredGroup {
    pub conversation_id: [u8; 16],
    pub epoch: u64,
    pub members: Vec<StoredGroupMember>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveResult {
    pub receipt: Option<Receipt>,
    pub duplicate: bool,
    pub message_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationSummary {
    pub conversation_id: [u8; 16],
    pub kind: String,
    pub created_ms: u64,
    pub last_created_ms: u64,
    pub last_message_id: Option<[u8; 16]>,
    pub last_content_type: Option<String>,
    pub last_delivery: Option<u32>,
    pub last_preview: Option<String>,
    pub participants: Vec<Subject>,
    pub message_count: u64,
    pub unread_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationDraft {
    pub draft_id: String,
    pub conversation_id: [u8; 16],
    pub text: String,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageDeliveryState {
    pub endpoint_id: [u8; 32],
    pub state: String,
    pub receipt_result: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationMessage {
    pub message_id: [u8; 16],
    pub conversation_id: [u8; 16],
    pub local: Subject,
    pub origin: Subject,
    pub target: Subject,
    pub kind: u32,
    pub content_type: String,
    pub content: Vec<u8>,
    pub created_ms: u64,
    pub ttl_seconds: u32,
    pub delivery: u32,
    pub unread: bool,
    pub deliveries: Vec<MessageDeliveryState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationMessagePage {
    pub messages: Vec<ConversationMessage>,
    pub has_more: bool,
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

fn preview_text(content: &[u8]) -> String {
    String::from_utf8_lossy(content).chars().take(120).collect()
}

fn random_conversation_id() -> Result<[u8; 16], StorageError> {
    for _ in 0..8 {
        let mut id = [0u8; 16];
        getrandom::fill(&mut id)
            .map_err(|error| StorageError::Sqlite(format!("random: {error}")))?;
        if id.iter().any(|byte| *byte != 0) {
            return Ok(id);
        }
    }
    Err(StorageError::Sqlite("random conversation id failed".into()))
}

fn conversation_participants_tx(
    tx: &rusqlite::Transaction<'_>,
    conversation_id: &[u8],
) -> Result<Vec<Subject>, StorageError> {
    let mut stmt = tx.prepare(
        "SELECT domain_id, peer_id FROM conversation_participants
         WHERE conversation_id=?1 ORDER BY domain_id, peer_id",
    )?;
    let rows = stmt.query_map(params![conversation_id], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut participants = Vec::new();
    for row in rows {
        let (domain, peer) = row?;
        participants.push(Subject::new(
            domain.try_into().map_err(|_| StorageError::BadFrame)?,
            peer.try_into().map_err(|_| StorageError::BadFrame)?,
        ));
    }
    Ok(participants)
}

fn ensure_conversation_tx(
    tx: &rusqlite::Transaction<'_>,
    conversation_id: &[u8],
    kind: &str,
    local: Subject,
    target: Subject,
    created_ms: u64,
) -> Result<(), StorageError> {
    if conversation_id.len() != 16 || conversation_id.iter().all(|byte| *byte == 0) {
        return Err(StorageError::BadFrame);
    }
    let existing_kind: Option<String> = tx
        .query_row(
            "SELECT kind FROM conversations WHERE conversation_id=?1",
            params![conversation_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(existing_kind) = existing_kind {
        if existing_kind != kind {
            return Err(StorageError::ConversationConflict);
        }
        if kind == "direct" {
            let participants = conversation_participants_tx(tx, conversation_id)?;
            if participants.len() != 2
                || !participants.contains(&local)
                || !participants.contains(&target)
            {
                return Err(StorageError::ConversationConflict);
            }
        }
        return Ok(());
    }
    tx.execute(
        "INSERT INTO conversations (conversation_id, kind, created_ms)
         VALUES (?1, ?2, ?3)",
        params![conversation_id, kind, created_ms as i64],
    )?;
    if kind == "direct" {
        for subject in [local, target] {
            tx.execute(
                "INSERT OR IGNORE INTO conversation_participants
                     (conversation_id, domain_id, peer_id) VALUES (?1, ?2, ?3)",
                params![
                    conversation_id,
                    subject.domain_id.as_slice(),
                    subject.peer_id.as_slice()
                ],
            )?;
        }
    }
    Ok(())
}

fn touch_conversation_tx(
    tx: &rusqlite::Transaction<'_>,
    conversation_id: &[u8],
    message_id: &[u8],
    created_ms: u64,
    content_type: &str,
    delivery: u32,
    preview: &str,
) -> Result<(), StorageError> {
    tx.execute(
        "UPDATE conversations
         SET last_message_id=?2, last_created_ms=?3, last_content_type=?4,
             last_delivery=?5, last_preview=?6
         WHERE conversation_id=?1
           AND (last_message_id IS NULL OR last_created_ms <= ?3)",
        params![
            conversation_id,
            message_id,
            created_ms as i64,
            content_type,
            i64::from(delivery),
            preview
        ],
    )?;
    Ok(())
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

fn ensure_conversation_columns(conn: &Connection) -> Result<(), StorageError> {
    for table in ["messages", "deliveries"] {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let columns: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        if columns.iter().any(|column| column == "conversation_id") {
            continue;
        }
        conn.execute(
            &format!(
                "ALTER TABLE {table} ADD COLUMN conversation_id BLOB NOT NULL DEFAULT X'00000000000000000000000000000000'"
            ),
            [],
        )?;
        conn.execute(
            &format!(
                "UPDATE {table} SET conversation_id = message_id WHERE conversation_id = X'00000000000000000000000000000000'"
            ),
            [],
        )?;
    }
    Ok(())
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
                 conversation_id BLOB NOT NULL,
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
                 conversation_id BLOB NOT NULL,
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
             );
             CREATE TABLE IF NOT EXISTS group_conversations (
                 conversation_id BLOB PRIMARY KEY,
                 epoch INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS group_members (
                 conversation_id BLOB NOT NULL,
                 member_domain BLOB NOT NULL,
                 member_peer BLOB NOT NULL,
                 endpoint_id BLOB NOT NULL,
                 display_order INTEGER NOT NULL,
                 revoked INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (conversation_id, member_domain, member_peer)
             );
             CREATE TABLE IF NOT EXISTS conversations (
                 conversation_id BLOB PRIMARY KEY,
                 kind TEXT NOT NULL,
                 created_ms INTEGER NOT NULL,
                 last_message_id BLOB,
                 last_created_ms INTEGER NOT NULL DEFAULT 0,
                 last_content_type TEXT,
                 last_delivery INTEGER,
                 last_preview TEXT,
                 creation_operation_id TEXT UNIQUE
             );
             CREATE TABLE IF NOT EXISTS conversation_participants (
                 conversation_id BLOB NOT NULL,
                 domain_id BLOB NOT NULL,
                 peer_id BLOB NOT NULL,
                 PRIMARY KEY (conversation_id, domain_id, peer_id)
             );
             CREATE TABLE IF NOT EXISTS message_reads (
                 local_domain BLOB NOT NULL,
                 local_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL,
                 read_ms INTEGER NOT NULL,
                 PRIMARY KEY (local_domain, local_peer, message_id)
             );
             CREATE TABLE IF NOT EXISTS conversation_drafts (
                 conversation_id BLOB PRIMARY KEY,
                 text TEXT NOT NULL,
                 updated_ms INTEGER NOT NULL
             );",
        )?;
        ensure_conversation_columns(&conn)?;
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_deliveries_conversation
                 ON deliveries (conversation_id, created_ms, message_id);",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_read_only(path: &Path) -> Result<Self, StorageError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA busy_timeout=0; PRAGMA query_only=ON;")?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn save_group(
        &self,
        conversation_id: [u8; 16],
        epoch: u64,
        members: &[(Subject, [u8; 32])],
    ) -> Result<(), StorageError> {
        if conversation_id.iter().all(|b| *b == 0) || epoch == 0 || members.is_empty() {
            return Err(StorageError::BadFrame);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        tx.execute(
            "INSERT OR REPLACE INTO group_conversations (conversation_id, epoch) VALUES (?1, ?2)",
            params![conversation_id.as_slice(), epoch as i64],
        )
        .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        tx.execute(
            "DELETE FROM group_members WHERE conversation_id=?1",
            params![conversation_id.as_slice()],
        )
        .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        for (order, (subject, endpoint)) in members.iter().enumerate() {
            tx.execute(
                "INSERT INTO group_members (
                     conversation_id, member_domain, member_peer, endpoint_id, display_order, revoked
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![
                    conversation_id.as_slice(),
                    subject.domain_id.as_slice(),
                    subject.peer_id.as_slice(),
                    endpoint.as_slice(),
                    order as i64
                ],
            )
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        }
        tx.commit()
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        Ok(())
    }

    pub fn revoke_group_member(
        &self,
        conversation_id: [u8; 16],
        subject: Subject,
    ) -> Result<bool, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let changed = conn
            .execute(
                "UPDATE group_members SET revoked=1
                 WHERE conversation_id=?1 AND member_domain=?2 AND member_peer=?3",
                params![
                    conversation_id.as_slice(),
                    subject.domain_id.as_slice(),
                    subject.peer_id.as_slice()
                ],
            )
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        Ok(changed > 0)
    }

    pub fn list_groups(&self) -> Result<Vec<StoredGroup>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT conversation_id, epoch FROM group_conversations ORDER BY conversation_id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut groups = Vec::new();
        for row in rows {
            let (conversation, epoch) = row?;
            let conversation_id: [u8; 16] = conversation
                .try_into()
                .map_err(|_| StorageError::BadFrame)?;
            let mut members_stmt = conn.prepare(
                "SELECT member_domain, member_peer, endpoint_id, revoked
                 FROM group_members WHERE conversation_id=?1
                 ORDER BY display_order, member_domain, member_peer",
            )?;
            let members = members_stmt
                .query_map(params![conversation_id.as_slice()], |row| {
                    Ok((
                        row.get::<_, Vec<u8>>(0)?,
                        row.get::<_, Vec<u8>>(1)?,
                        row.get::<_, Vec<u8>>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })?
                .map(|member| {
                    let (domain, peer, endpoint, revoked) = member?;
                    Ok(StoredGroupMember {
                        subject: Subject::new(
                            domain.try_into().map_err(|_| StorageError::BadFrame)?,
                            peer.try_into().map_err(|_| StorageError::BadFrame)?,
                        ),
                        endpoint_id: endpoint.try_into().map_err(|_| StorageError::BadFrame)?,
                        revoked: revoked != 0,
                    })
                })
                .collect::<Result<Vec<_>, StorageError>>()?;
            groups.push(StoredGroup {
                conversation_id,
                epoch: epoch.try_into().map_err(|_| StorageError::BadFrame)?,
                members,
            });
        }
        Ok(groups)
    }

    pub fn load_group(
        &self,
        conversation_id: [u8; 16],
    ) -> Result<Option<StoredGroup>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let epoch: Option<i64> = conn
            .query_row(
                "SELECT epoch FROM group_conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        let Some(epoch) = epoch else {
            return Ok(None);
        };
        let mut stmt = conn
            .prepare(
                "SELECT member_domain, member_peer, endpoint_id, revoked
                 FROM group_members WHERE conversation_id=?1
                 ORDER BY display_order, member_domain, member_peer",
            )
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map(params![conversation_id.as_slice()], |r| {
                let domain: Vec<u8> = r.get(0)?;
                let peer: Vec<u8> = r.get(1)?;
                let endpoint: Vec<u8> = r.get(2)?;
                let revoked: i64 = r.get(3)?;
                Ok((domain, peer, endpoint, revoked != 0))
            })
            .map_err(|e| StorageError::Sqlite(e.to_string()))?;
        let mut members = Vec::new();
        for row in rows {
            let (domain, peer, endpoint, revoked) =
                row.map_err(|e| StorageError::Sqlite(e.to_string()))?;
            let domain: [u8; 16] = domain.try_into().map_err(|_| StorageError::BadFrame)?;
            let peer: [u8; 16] = peer.try_into().map_err(|_| StorageError::BadFrame)?;
            let endpoint_id: [u8; 32] = endpoint.try_into().map_err(|_| StorageError::BadFrame)?;
            members.push(StoredGroupMember {
                subject: Subject::new(domain, peer),
                endpoint_id,
                revoked,
            });
        }
        Ok(Some(StoredGroup {
            conversation_id,
            epoch: epoch.max(0) as u64,
            members,
        }))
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
        now_ms: u64,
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
        let kind = if envelope.group_epoch.is_some() {
            "group"
        } else {
            "direct"
        };
        ensure_conversation_tx(
            &tx,
            &envelope.conversation_id,
            kind,
            sender,
            target,
            if envelope.created_ms > 0 {
                envelope.created_ms
            } else {
                now_ms
            },
        )?;
        tx.execute(
            "INSERT INTO deliveries (
                 local_domain, local_peer, origin_domain, origin_peer, message_id,
                 conversation_id, target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                 delivery, created_ms, ttl_seconds
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                sender.domain_id.as_slice(),
                sender.peer_id.as_slice(),
                message_id.as_slice(),
                envelope.conversation_id.as_slice(),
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
        touch_conversation_tx(
            &tx,
            &envelope.conversation_id,
            &message_id,
            envelope.created_ms,
            &envelope.content_type,
            envelope.delivery,
            &preview_text(&envelope.content),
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
        ensure_conversation_tx(&tx, &template.conversation_id, "group", sender, sender, 0)?;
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
                     conversation_id, target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                     delivery, created_ms, ttl_seconds
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                params![
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    sender.domain_id.as_slice(),
                    sender.peer_id.as_slice(),
                    message_id.as_slice(),
                    template.conversation_id.as_slice(),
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
        touch_conversation_tx(
            &tx,
            &template.conversation_id,
            &message_id,
            template.created_ms,
            &template.content_type,
            template.delivery,
            &preview_text(&template.content),
        )?;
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
        let kind = if envelope.group_epoch.is_some() {
            "group"
        } else {
            "direct"
        };
        ensure_conversation_tx(
            &tx,
            &envelope.conversation_id,
            kind,
            local,
            origin,
            if envelope.created_ms > 0 {
                envelope.created_ms
            } else {
                now_ms
            },
        )?;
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
                     message_id, conversation_id, canonical, delivery
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    origin.domain_id.as_slice(),
                    origin.peer_id.as_slice(),
                    message_id.as_slice(),
                    envelope.conversation_id.as_slice(),
                    canonical,
                    i64::from(envelope.delivery)
                ],
            )?;
            tx.execute(
                "INSERT INTO deliveries (
                     local_domain, local_peer, origin_domain, origin_peer, message_id,
                     conversation_id, target_domain, target_peer, endpoint_id, state, receipt_result, canonical,
                     delivery, created_ms, ttl_seconds
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                params![
                    local.domain_id.as_slice(),
                    local.peer_id.as_slice(),
                    origin.domain_id.as_slice(),
                    origin.peer_id.as_slice(),
                    message_id.as_slice(),
                    envelope.conversation_id.as_slice(),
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
        touch_conversation_tx(
            &tx,
            &envelope.conversation_id,
            &message_id,
            envelope.created_ms,
            &envelope.content_type,
            envelope.delivery,
            &preview_text(&envelope.content),
        )?;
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

    pub fn complete_local_write(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError> {
        let message_id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        if !sender.valid()
            || !target.valid()
            || target_endpoint.iter().all(|b| *b == 0)
            || message_id.iter().all(|b| *b == 0)
        {
            return Err(StorageError::BadFrame);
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
            return Err(StorageError::DeliveryNotFound);
        };
        if level != 1 {
            return Err(StorageError::BadFrame);
        }
        let old_state = DeliveryState::parse(&old_state)?;
        let final_state = match old_state {
            DeliveryState::LocalWrite => DeliveryState::LocalWrite,
            DeliveryState::Queued
            | DeliveryState::Sending
            | DeliveryState::AckWait
            | DeliveryState::Unknown => DeliveryState::LocalWrite,
            stronger => stronger,
        };
        let final_result = if final_state == DeliveryState::LocalWrite {
            None
        } else {
            old_result.map(|value| value as u32)
        };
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

    pub fn sanitized_messages(&self) -> Result<Vec<MessageSummary>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT local_domain, local_peer, origin_domain, origin_peer,
                    target_domain, target_peer, message_id, canonical
             FROM deliveries
             ORDER BY local_domain, local_peer, origin_domain, origin_peer,
                      message_id, target_domain, target_peer, endpoint_id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Vec<u8>>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, Vec<u8>>(4)?,
                row.get::<_, Vec<u8>>(5)?,
                row.get::<_, Vec<u8>>(6)?,
                row.get::<_, Vec<u8>>(7)?,
            ))
        })?;
        let mut seen: Vec<(Subject, Subject, [u8; 16])> = Vec::new();
        let mut summaries = Vec::new();
        for row in rows {
            let (local_d, local_p, origin_d, origin_p, target_d, target_p, message_id, canonical) =
                row?;
            let local = Subject::new(
                local_d.try_into().map_err(|_| StorageError::BadFrame)?,
                local_p.try_into().map_err(|_| StorageError::BadFrame)?,
            );
            let origin = Subject::new(
                origin_d.try_into().map_err(|_| StorageError::BadFrame)?,
                origin_p.try_into().map_err(|_| StorageError::BadFrame)?,
            );
            let target = Subject::new(
                target_d.try_into().map_err(|_| StorageError::BadFrame)?,
                target_p.try_into().map_err(|_| StorageError::BadFrame)?,
            );
            let message_id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
            if seen
                .iter()
                .any(|(l, o, id)| *l == local && *o == origin && *id == message_id)
            {
                continue;
            }
            seen.push((local, origin, message_id));
            let frame = decode_frame_with_limit(&canonical, MAX_DATA_FRAME)
                .map_err(|_| StorageError::BadFrame)?;
            let envelope = match decode_message(&frame).map_err(|_| StorageError::BadFrame)? {
                Message::Envelope(envelope) => envelope,
                _ => return Err(StorageError::BadFrame),
            };
            summaries.push(MessageSummary {
                local,
                origin,
                target,
                message_id,
                conversation_id: envelope
                    .conversation_id
                    .as_slice()
                    .try_into()
                    .map_err(|_| StorageError::BadFrame)?,
                kind: envelope.kind,
                content_type: envelope.content_type,
                delivery: envelope.delivery,
                created_ms: envelope.created_ms,
                ttl_seconds: envelope.ttl_seconds,
            });
        }
        Ok(summaries)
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

    pub fn delivery_created_ms(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<Option<u64>, StorageError> {
        let id: [u8; 16] = message_id.try_into().map_err(|_| StorageError::BadFrame)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let row: Option<i64> = conn
            .query_row(
                "SELECT created_ms FROM deliveries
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
                |r| r.get(0),
            )
            .optional()?;
        Ok(row.map(|value| value as u64))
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
    pub fn create_direct_conversation(
        &self,
        local: Subject,
        target: Subject,
        operation_id: &str,
        now_ms: u64,
    ) -> Result<ConversationSummary, StorageError> {
        if !local.valid() || !target.valid() || local == target || operation_id.is_empty() {
            return Err(StorageError::BadFrame);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT conversation_id FROM conversations WHERE creation_operation_id=?1",
                params![operation_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            let conversation_id: [u8; 16] =
                existing.try_into().map_err(|_| StorageError::BadFrame)?;
            let kind: String = tx.query_row(
                "SELECT kind FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |row| row.get(0),
            )?;
            if kind != "direct" {
                return Err(StorageError::ConversationConflict);
            }
            let participants = conversation_participants_tx(&tx, &conversation_id)?;
            if participants.len() != 2
                || !participants.contains(&local)
                || !participants.contains(&target)
            {
                return Err(StorageError::ConversationConflict);
            }
            tx.commit()?;
            drop(conn);
            return self.conversation_summary_by_id(&conversation_id);
        }
        let conversation_id = random_conversation_id()?;
        tx.execute(
            "INSERT INTO conversations
                 (conversation_id, kind, created_ms, creation_operation_id)
             VALUES (?1, 'direct', ?2, ?3)",
            params![conversation_id.as_slice(), now_ms as i64, operation_id],
        )?;
        for subject in [local, target] {
            tx.execute(
                "INSERT OR IGNORE INTO conversation_participants
                     (conversation_id, domain_id, peer_id) VALUES (?1, ?2, ?3)",
                params![
                    conversation_id.as_slice(),
                    subject.domain_id.as_slice(),
                    subject.peer_id.as_slice()
                ],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.conversation_summary_by_id(&conversation_id)
    }

    pub fn conversation(
        &self,
        conversation_id: [u8; 16],
    ) -> Result<Option<ConversationSummary>, StorageError> {
        match self.conversation_summary_by_id(&conversation_id) {
            Ok(summary) => Ok(Some(summary)),
            Err(StorageError::ConversationNotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn validate_direct_conversation(
        &self,
        conversation_id: [u8; 16],
        local: Subject,
        target: Subject,
    ) -> Result<(), StorageError> {
        if !local.valid() || !target.valid() || local == target {
            return Err(StorageError::BadFrame);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let kind: Option<String> = conn
            .query_row(
                "SELECT kind FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |row| row.get(0),
            )
            .optional()?;
        match kind {
            None => return Err(StorageError::ConversationNotFound),
            Some(kind) if kind != "direct" => return Err(StorageError::ConversationConflict),
            Some(_) => {}
        }
        let participants = {
            let mut stmt = conn.prepare(
                "SELECT domain_id, peer_id FROM conversation_participants
                 WHERE conversation_id=?1 ORDER BY domain_id, peer_id",
            )?;
            let rows = stmt.query_map(params![conversation_id.as_slice()], |row| {
                Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?;
            let mut list = Vec::new();
            for row in rows {
                let (domain, peer) = row?;
                list.push(Subject::new(
                    domain.try_into().map_err(|_| StorageError::BadFrame)?,
                    peer.try_into().map_err(|_| StorageError::BadFrame)?,
                ));
            }
            list
        };
        if participants.len() != 2
            || !participants.contains(&local)
            || !participants.contains(&target)
        {
            return Err(StorageError::ConversationConflict);
        }
        Ok(())
    }

    fn conversation_summary_by_id(
        &self,
        conversation_id: &[u8; 16],
    ) -> Result<ConversationSummary, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let row = conn
            .query_row(
                "SELECT kind, created_ms, last_created_ms, last_message_id,
                        last_content_type, last_delivery, last_preview
                 FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, Option<Vec<u8>>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ))
                },
            )
            .optional()?
            .ok_or(StorageError::ConversationNotFound)?;
        let mut stmt = conn.prepare(
            "SELECT domain_id, peer_id FROM conversation_participants
             WHERE conversation_id=?1 ORDER BY domain_id, peer_id",
        )?;
        let participants = stmt
            .query_map(params![conversation_id.as_slice()], |row| {
                Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?
            .map(|row| {
                let (domain, peer) = row?;
                Ok(Subject::new(
                    domain.try_into().map_err(|_| StorageError::BadFrame)?,
                    peer.try_into().map_err(|_| StorageError::BadFrame)?,
                ))
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        let message_count: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT message_id) FROM deliveries WHERE conversation_id=?1",
            params![conversation_id.as_slice()],
            |row| row.get(0),
        )?;
        let unread_count: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT d.message_id) FROM deliveries d
             WHERE d.conversation_id=?1
               AND (d.origin_domain != d.local_domain OR d.origin_peer != d.local_peer)
               AND NOT EXISTS (
                   SELECT 1 FROM message_reads r
                   WHERE r.local_domain=d.local_domain AND r.local_peer=d.local_peer
                     AND r.message_id=d.message_id
               )",
            params![conversation_id.as_slice()],
            |row| row.get(0),
        )?;
        Ok(ConversationSummary {
            conversation_id: *conversation_id,
            kind: row.0,
            created_ms: row.1.max(0) as u64,
            last_created_ms: row.2.max(0) as u64,
            last_message_id: row
                .3
                .map(|bytes| bytes.try_into().map_err(|_| StorageError::BadFrame))
                .transpose()?,
            last_content_type: row.4,
            last_delivery: row.5.map(|value| value as u32),
            last_preview: row.6,
            participants,
            message_count: message_count as u64,
            unread_count: unread_count as u64,
        })
    }

    pub fn list_conversations(
        &self,
        unread_only: bool,
    ) -> Result<Vec<ConversationSummary>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT conversation_id, kind, created_ms, last_created_ms, last_message_id,
                    last_content_type, last_delivery, last_preview
             FROM conversations
             ORDER BY last_created_ms DESC, conversation_id ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, Vec<u8>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<Vec<u8>>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for row in rows {
            let conversation_id: [u8; 16] = row.0.try_into().map_err(|_| StorageError::BadFrame)?;
            let participants = {
                let mut pstmt = conn.prepare(
                    "SELECT domain_id, peer_id FROM conversation_participants
                     WHERE conversation_id=?1 ORDER BY domain_id, peer_id",
                )?;
                let rows = pstmt.query_map(params![conversation_id.as_slice()], |r| {
                    Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
                })?;
                let mut list = Vec::new();
                for participant in rows {
                    let (domain, peer) = participant?;
                    list.push(Subject::new(
                        domain.try_into().map_err(|_| StorageError::BadFrame)?,
                        peer.try_into().map_err(|_| StorageError::BadFrame)?,
                    ));
                }
                list
            };
            let message_count: i64 = conn.query_row(
                "SELECT COUNT(DISTINCT message_id) FROM deliveries WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |r| r.get(0),
            )?;
            let unread_count: i64 = conn.query_row(
                "SELECT COUNT(DISTINCT d.message_id) FROM deliveries d
                 WHERE d.conversation_id=?1
                   AND (d.origin_domain != d.local_domain OR d.origin_peer != d.local_peer)
                   AND NOT EXISTS (
                       SELECT 1 FROM message_reads r
                       WHERE r.local_domain=d.local_domain AND r.local_peer=d.local_peer
                         AND r.message_id=d.message_id
                   )",
                params![conversation_id.as_slice()],
                |r| r.get(0),
            )?;
            if unread_only && unread_count == 0 {
                continue;
            }
            out.push(ConversationSummary {
                conversation_id,
                kind: row.1,
                created_ms: row.2.max(0) as u64,
                last_created_ms: row.3.max(0) as u64,
                last_message_id: row
                    .4
                    .map(|bytes| bytes.try_into().map_err(|_| StorageError::BadFrame))
                    .transpose()?,
                last_content_type: row.5,
                last_delivery: row.6.map(|value| value as u32),
                last_preview: row.7,
                participants,
                message_count: message_count as u64,
                unread_count: unread_count as u64,
            });
        }
        Ok(out)
    }

    pub fn conversation_messages(
        &self,
        conversation_id: [u8; 16],
        before_ms: Option<u64>,
        before_id: Option<[u8; 16]>,
        limit: usize,
    ) -> Result<ConversationMessagePage, StorageError> {
        if !(1..=100).contains(&limit) {
            return Err(StorageError::BadFrame);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(StorageError::ConversationNotFound);
        }
        let before_id_bytes = before_id
            .map(|id| id.to_vec())
            .unwrap_or_else(|| vec![0xffu8; 16]);
        let mut stmt = conn.prepare(
            "SELECT d.message_id, d.local_domain, d.local_peer, d.origin_domain, d.origin_peer,
                    d.canonical, d.delivery, d.created_ms, d.ttl_seconds
             FROM deliveries d
             WHERE d.conversation_id=?1
               AND d.rowid = (
                   SELECT MIN(d2.rowid) FROM deliveries d2
                   WHERE d2.conversation_id=d.conversation_id AND d2.message_id=d.message_id
               )
               AND (?2 IS NULL OR d.created_ms < ?2 OR (d.created_ms = ?2 AND d.message_id < ?3))
             ORDER BY d.created_ms DESC, d.message_id DESC
             LIMIT ?4",
        )?;
        let before_ms_i = before_ms.map(|value| value as i64);
        let rows = stmt.query_map(
            params![
                conversation_id.as_slice(),
                before_ms_i,
                before_id_bytes,
                (limit + 1) as i64
            ],
            |row| {
                Ok((
                    row.get::<_, Vec<u8>>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                    row.get::<_, Vec<u8>>(4)?,
                    row.get::<_, Vec<u8>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                ))
            },
        )?;
        let mut found = Vec::new();
        for row in rows {
            found.push(row?);
        }
        let has_more = found.len() > limit;
        found.truncate(limit);
        found.reverse();
        let mut messages = Vec::with_capacity(found.len());
        for row in found {
            let message_id: [u8; 16] = row.0.try_into().map_err(|_| StorageError::BadFrame)?;
            let local = Subject::new(
                row.1.try_into().map_err(|_| StorageError::BadFrame)?,
                row.2.try_into().map_err(|_| StorageError::BadFrame)?,
            );
            let origin = Subject::new(
                row.3.try_into().map_err(|_| StorageError::BadFrame)?,
                row.4.try_into().map_err(|_| StorageError::BadFrame)?,
            );
            let frame = decode_frame_with_limit(&row.5, MAX_DATA_FRAME)
                .map_err(|_| StorageError::BadFrame)?;
            let envelope = match decode_message(&frame).map_err(|_| StorageError::BadFrame)? {
                Message::Envelope(envelope) => envelope,
                _ => return Err(StorageError::BadFrame),
            };
            let target = if envelope.target.len() == 32 {
                Subject::new(
                    envelope.target[..16]
                        .try_into()
                        .map_err(|_| StorageError::BadFrame)?,
                    envelope.target[16..]
                        .try_into()
                        .map_err(|_| StorageError::BadFrame)?,
                )
            } else {
                return Err(StorageError::BadFrame);
            };
            let read: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM message_reads
                     WHERE local_domain=?1 AND local_peer=?2 AND message_id=?3",
                    params![
                        local.domain_id.as_slice(),
                        local.peer_id.as_slice(),
                        message_id.as_slice()
                    ],
                    |r| r.get(0),
                )
                .optional()?;
            let unread = origin != local && read.is_none();
            let mut dstmt = conn.prepare(
                "SELECT endpoint_id, state, receipt_result FROM deliveries
                 WHERE conversation_id=?1 AND message_id=?2
                 ORDER BY endpoint_id",
            )?;
            let deliveries = dstmt
                .query_map(
                    params![conversation_id.as_slice(), message_id.as_slice()],
                    |r| {
                        Ok((
                            r.get::<_, Vec<u8>>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<i64>>(2)?,
                        ))
                    },
                )?
                .map(|item| {
                    let (endpoint, state, result) = item?;
                    Ok(MessageDeliveryState {
                        endpoint_id: endpoint.try_into().map_err(|_| StorageError::BadFrame)?,
                        state,
                        receipt_result: result.map(|value| value as u32),
                    })
                })
                .collect::<Result<Vec<_>, StorageError>>()?;
            messages.push(ConversationMessage {
                message_id,
                conversation_id,
                local,
                origin,
                target,
                kind: envelope.kind,
                content_type: envelope.content_type,
                content: envelope.content,
                created_ms: envelope.created_ms,
                ttl_seconds: envelope.ttl_seconds,
                delivery: envelope.delivery,
                unread,
                deliveries,
            });
        }
        Ok(ConversationMessagePage { messages, has_more })
    }

    pub fn set_conversation_draft(
        &self,
        conversation_id: [u8; 16],
        text: &str,
        updated_ms: u64,
    ) -> Result<Option<ConversationDraft>, StorageError> {
        if text.len() > 4096 {
            return Err(StorageError::QuotaExceeded);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let exists = conn
            .query_row(
                "SELECT 1 FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Err(StorageError::ConversationNotFound);
        }
        if text.is_empty() {
            conn.execute(
                "DELETE FROM conversation_drafts WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
            )?;
            return Ok(None);
        }
        conn.execute(
            "INSERT INTO conversation_drafts (conversation_id, text, updated_ms)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(conversation_id) DO UPDATE SET text=excluded.text, updated_ms=excluded.updated_ms",
            params![conversation_id.as_slice(), text, updated_ms as i64],
        )?;
        Ok(Some(ConversationDraft {
            draft_id: format!("draft-{}", hex_lower(&conversation_id)),
            conversation_id,
            text: text.to_string(),
            updated_ms,
        }))
    }

    pub fn list_conversation_drafts(&self) -> Result<Vec<ConversationDraft>, StorageError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let mut stmt = conn.prepare(
            "SELECT conversation_id, text, updated_ms
             FROM conversation_drafts
             ORDER BY updated_ms DESC, conversation_id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Vec<u8>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut drafts = Vec::new();
        for row in rows {
            let (conversation_id, text, updated_ms) = row?;
            let conversation_id: [u8; 16] = conversation_id
                .try_into()
                .map_err(|_| StorageError::BadFrame)?;
            drafts.push(ConversationDraft {
                draft_id: format!("draft-{}", hex_lower(&conversation_id)),
                conversation_id,
                text,
                updated_ms: updated_ms.max(0) as u64,
            });
        }
        Ok(drafts)
    }

    pub fn mark_conversation_read(
        &self,
        conversation_id: [u8; 16],
        message_ids: &[[u8; 16]],
        read_ms: u64,
    ) -> Result<usize, StorageError> {
        if message_ids.is_empty() || message_ids.len() > 200 {
            return Err(StorageError::BadFrame);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| StorageError::Sqlite("lock poisoned".into()))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM conversations WHERE conversation_id=?1",
                params![conversation_id.as_slice()],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(StorageError::ConversationNotFound);
        }
        let mut updated = 0usize;
        for message_id in message_ids {
            let local_rows: Vec<(Vec<u8>, Vec<u8>)> = {
                let mut stmt = tx.prepare(
                    "SELECT DISTINCT local_domain, local_peer FROM deliveries
                     WHERE conversation_id=?1 AND message_id=?2
                       AND (origin_domain != local_domain OR origin_peer != local_peer)",
                )?;
                let rows = stmt.query_map(
                    params![conversation_id.as_slice(), message_id.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                rows.collect::<Result<Vec<_>, _>>()?
            };
            if local_rows.is_empty() {
                return Err(StorageError::ConversationNotFound);
            }
            for (local_domain, local_peer) in local_rows {
                tx.execute(
                    "INSERT INTO message_reads (local_domain, local_peer, message_id, read_ms)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(local_domain, local_peer, message_id)
                     DO UPDATE SET read_ms=excluded.read_ms",
                    params![
                        local_domain,
                        local_peer,
                        message_id.as_slice(),
                        read_ms as i64
                    ],
                )?;
            }
            updated += 1;
        }
        tx.commit()?;
        Ok(updated)
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
