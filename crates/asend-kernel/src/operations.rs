//! Unified operation state machine and versioned persistence.
//!
//! Operations are recorded before network work begins with a stable business or
//! transfer ID. Updates use a short record version check plus the repository's
//! file revision commit so concurrent requests cannot overwrite each other.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::PersistError;

pub const OPERATIONS_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationState {
    Prepared,
    Running,
    Saved,
    Unknown,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationRecord {
    pub operation_id: String,
    pub kind: String,
    pub request_hash: String,
    pub target: Value,
    pub stable_id: String,
    pub state: OperationState,
    pub version: u64,
    pub remote_evidence: Value,
    pub result: Value,
    pub error: Option<String>,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationStore {
    pub operations: BTreeMap<String, OperationRecord>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewOperation {
    pub operation_id: String,
    pub kind: String,
    pub request_hash: String,
    pub target: Value,
    pub stable_id: String,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BeginOutcome {
    Created(OperationRecord),
    Existing(OperationRecord),
}

#[derive(Debug, Clone, PartialEq)]
pub enum OperationError {
    Storage(PersistError),
    Conflict {
        operation_id: String,
    },
    VersionConflict {
        operation_id: String,
        expected: u64,
        actual: u64,
    },
    NotFound {
        operation_id: String,
    },
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(error) => write!(f, "{error}"),
            Self::Conflict { operation_id } => write!(
                f,
                "operation_id {operation_id} is already used for a different request"
            ),
            Self::VersionConflict {
                operation_id,
                expected,
                actual,
            } => write!(
                f,
                "operation {operation_id} version conflict: expected {expected}, actual {actual}"
            ),
            Self::NotFound { operation_id } => write!(f, "operation {operation_id} not found"),
        }
    }
}

impl std::error::Error for OperationError {}
