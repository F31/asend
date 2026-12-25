use serde_json::Value;

use super::{AppError, AppResult, AppService, OperationMutation, OperationStore, ResultClass};
use asend_kernel::{BeginOutcome, NewOperation, OperationRecord, OperationState};

#[derive(Debug, Clone, PartialEq)]
pub enum OperationStart {
    Replay(OperationRecord),
    Claimed(OperationRecord),
}

pub fn classify_state(state: OperationState) -> ResultClass {
    match state {
        OperationState::Saved => ResultClass::Applied,
        OperationState::Unknown => ResultClass::Unknown,
        OperationState::Failed => ResultClass::Failed,
        OperationState::Prepared | OperationState::Running => ResultClass::Unknown,
    }
}

impl AppService {
    pub fn operation_load(&self) -> AppResult<OperationStore> {
        self.operations.load().map_err(AppError::from_operation)
    }

    pub fn operation_get(&self, operation_id: &str) -> AppResult<Option<OperationRecord>> {
        self.operations
            .get(operation_id)
            .map_err(AppError::from_operation)
    }

    pub fn existing_operation(
        &self,
        kind: &str,
        operation_id: &str,
        request_hash: &str,
    ) -> AppResult<Option<OperationRecord>> {
        let Some(record) = self.operation_get(operation_id)? else {
            return Ok(None);
        };
        if record.kind != kind || record.request_hash != request_hash {
            return Err(AppError::conflict(
                "OPERATION_CONFLICT",
                format!("operation_id {operation_id} already used for a different request"),
            ));
        }
        Ok(Some(record))
    }

    pub fn begin_claim_operation(
        &self,
        kind: &str,
        operation_id: &str,
        request_hash: &str,
        target: Value,
        stable_id: &str,
    ) -> AppResult<OperationStart> {
        let existing = self.existing_operation(kind, operation_id, request_hash)?;
        if let Some(record) = existing {
            if record.state == OperationState::Saved {
                return Ok(OperationStart::Replay(record));
            }
            if record.state == OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {operation_id} is already running"),
                ));
            }
            return Ok(OperationStart::Claimed(self.claim_operation(record)?));
        }
        let record = match self
            .operations
            .begin(NewOperation {
                operation_id: operation_id.to_string(),
                kind: kind.to_string(),
                request_hash: request_hash.to_string(),
                target,
                stable_id: stable_id.to_string(),
                updated_ms: self.now_ms(),
            })
            .map_err(AppError::from_operation)?
        {
            BeginOutcome::Created(record) | BeginOutcome::Existing(record) => record,
        };
        if record.state == OperationState::Saved {
            return Ok(OperationStart::Replay(record));
        }
        Ok(OperationStart::Claimed(self.claim_operation(record)?))
    }

    pub fn claim_operation(&self, record: OperationRecord) -> AppResult<OperationRecord> {
        match record.state {
            OperationState::Saved => Err(AppError::conflict(
                "OPERATION_CONFLICT",
                "operation is already saved",
            )),
            OperationState::Running => Err(AppError::in_progress(
                "OPERATION_IN_PROGRESS",
                format!("operation {} is already running", record.operation_id),
            )),
            OperationState::Prepared | OperationState::Failed | OperationState::Unknown => {
                let now_ms = self.now_ms();
                self.operations
                    .update(
                        &record.operation_id,
                        record.version,
                        OperationMutation::new(move |record| {
                            record.state = OperationState::Running;
                            record.error = None;
                            record.updated_ms = now_ms;
                        }),
                    )
                    .map_err(AppError::from_operation)
            }
        }
    }

    pub fn finish_saved(
        &self,
        record: &OperationRecord,
        result: Value,
        remote_evidence: Value,
    ) -> AppResult<OperationRecord> {
        let now_ms = self.now_ms();
        self.operations
            .update(
                &record.operation_id,
                record.version,
                OperationMutation::new(move |record| {
                    record.state = OperationState::Saved;
                    record.result = result;
                    record.remote_evidence = remote_evidence;
                    record.error = None;
                    record.updated_ms = now_ms;
                }),
            )
            .map_err(AppError::from_operation)
    }

    pub fn finish_state(
        &self,
        record: &OperationRecord,
        next: OperationState,
        error: impl Into<String>,
        remote_evidence: Option<Value>,
    ) -> AppResult<OperationRecord> {
        let error = error.into();
        let now_ms = self.now_ms();
        self.operations
            .update(
                &record.operation_id,
                record.version,
                OperationMutation::new(move |record| {
                    record.state = next;
                    record.error = Some(error);
                    if let Some(evidence) = remote_evidence {
                        record.remote_evidence = evidence;
                    }
                    record.updated_ms = now_ms;
                }),
            )
            .map_err(AppError::from_operation)
    }
}
