use std::fmt;

use asend_protocol::Receipt;
use serde::{Deserialize, Serialize};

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
    SchemaUnsupported { found: u32, expected: u32 },
    ReadOnly,
    Busy,
    Storage(String),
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
            Self::SchemaUnsupported { found, expected } => {
                write!(
                    f,
                    "unsupported storage schema version: found {found}, expected {expected}"
                )
            }
            Self::ReadOnly => f.write_str("storage is read-only"),
            Self::Busy => f.write_str("storage write queue is full"),
            Self::Storage(e) => write!(f, "storage error: {e}"),
        }
    }
}

impl std::error::Error for StorageError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

    pub fn valid(&self) -> bool {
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
    pub fn as_str(self) -> &'static str {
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

    pub fn parse(text: &str) -> Result<Self, StorageError> {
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
            other => return Err(StorageError::Storage(format!("unknown state {other}"))),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationFilter {
    All,
    Unread,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConversationCursor {
    pub last_created_ms: u64,
    pub conversation_id: [u8; 16],
}

impl ConversationCursor {
    pub fn new(last_created_ms: u64, conversation_id: [u8; 16]) -> Self {
        Self {
            last_created_ms,
            conversation_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationPage {
    pub conversations: Vec<ConversationSummary>,
    pub has_more: bool,
    pub next_cursor: Option<ConversationCursor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConversationTotals {
    pub conversations: u64,
    pub total_messages: u64,
    pub unread_messages: u64,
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
    pub last_direction: Option<String>,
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
