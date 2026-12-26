use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{
    deterministic_id, hex, operation_request_hash, random_id, valid_operation_id, valid_subject,
    AppError, AppResult, AppService, CallerContext, Classified, OperationMutation, OperationStart,
    TargetSelector, TrustPolicy,
};
use crate::business::{connect_business, BusinessConfig, BusinessConnection, ProviderPolicy};
use crate::runtime::RuntimeContext;
use crate::transfer::{FileTransferService, TransferOptions};
use asend_kernel::config::{CAPABILITY_FILE_SEND, DEFAULT_FILE_BLOCK_BYTES};
use asend_kernel::EndpointIdentity;
use asend_kernel::{
    FileError, FileEvent, FileManifest, ManifestEntry, TransferFactory, TransferKey,
    TransferOperations, TransferState, TransferSummary,
};
use asend_kernel::{OperationRecord, OperationState};
use asend_kernel::{StorageError, Subject};
use asend_protocol::{Commit, Message, Offer, Resume, State};

#[derive(Debug, Clone)]
pub struct FileSendRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub conversation_id: Option<[u8; 16]>,
    pub addr: SocketAddr,
    pub data_addr: SocketAddr,
    pub target_selector: TargetSelector,
    pub transfer_id: Option<[u8; 16]>,
    pub path: PathBuf,
    pub trust_policy: TrustPolicy,
    pub require_conversation: bool,
    pub record_local_commit: bool,
    pub activate_binding_after_success: bool,
}

#[derive(Debug, Clone)]
pub struct FileResumeSendRequest {
    pub operation_id: String,
    pub caller: CallerContext,
    pub conversation_id: Option<[u8; 16]>,
    pub addr: SocketAddr,
    pub data_addr: SocketAddr,
    pub target_selector: TargetSelector,
    pub transfer_id: [u8; 16],
    pub last_epoch: u64,
    pub path: PathBuf,
    pub trust_policy: TrustPolicy,
    pub require_conversation: bool,
    pub record_local_commit: bool,
    pub activate_binding_after_success: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSendOutcome {
    pub operation_id: String,
    pub transfer_id: [u8; 16],
    pub manifest_id: [u8; 32],
    pub final_digest: [u8; 32],
    pub route_epoch: u64,
    pub conversation_id: Option<[u8; 16]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSendRecovery {
    pub transfer_id: [u8; 16],
    pub local: Subject,
    pub target: Subject,
    pub endpoint_id: [u8; 32],
    pub path: String,
    pub addr: String,
    pub data_addr: String,
    pub last_epoch: u64,
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileActionOutcome {
    pub operation_id: String,
    pub transfer_id: [u8; 16],
    pub kind: &'static str,
    pub state: String,
    pub epoch: u64,
    pub ranges: Vec<(u32, u64, u64)>,
}

#[derive(Debug, Clone)]
pub struct ReceiveFileRequest {
    pub caller: CallerContext,
    pub local_subject: Subject,
    pub endpoint_key: [u8; 16],
    pub target: Subject,
    pub expected_sender_pin: Option<[u8; 32]>,
    pub now_ms: u64,
}

impl AppService {
    pub async fn send_file(
        &self,
        request: &FileSendRequest,
        context: &RuntimeContext,
    ) -> AppResult<Classified<FileSendOutcome>> {
        self.send_file_inner(request, context, None).await
    }

    pub async fn resume_file_send(
        &self,
        request: &FileResumeSendRequest,
        context: &RuntimeContext,
    ) -> AppResult<Classified<FileSendOutcome>> {
        if request.transfer_id.iter().all(|byte| *byte == 0) || request.last_epoch == 0 {
            return Err(AppError::invalid(
                "INVALID_FILE_SEND",
                "resume requires transfer_id and last_epoch >= 1",
            ));
        }
        let send_request = FileSendRequest {
            operation_id: request.operation_id.clone(),
            caller: request.caller,
            conversation_id: request.conversation_id,
            addr: request.addr,
            data_addr: request.data_addr,
            target_selector: request.target_selector,
            transfer_id: Some(request.transfer_id),
            path: request.path.clone(),
            trust_policy: request.trust_policy,
            require_conversation: request.require_conversation,
            record_local_commit: request.record_local_commit,
            activate_binding_after_success: request.activate_binding_after_success,
        };
        self.send_file_inner(
            &send_request,
            context,
            Some((request.transfer_id, request.last_epoch)),
        )
        .await
    }

    async fn send_file_inner(
        &self,
        request: &FileSendRequest,
        context: &RuntimeContext,
        resume: Option<([u8; 16], u64)>,
    ) -> AppResult<Classified<FileSendOutcome>> {
        validate_file_send_request(request)?;
        let path_text = request.path.to_string_lossy().to_string();
        let conversation_hex = request
            .conversation_id
            .map(|id| hex(&id))
            .unwrap_or_default();
        let selector_material = match request.target_selector {
            TargetSelector::Explicit {
                domain,
                peer,
                endpoint,
            } => serde_json::json!({
                "kind": "explicit",
                "domain": hex(&domain),
                "peer": hex(&peer),
                "endpoint": hex(&endpoint),
            }),
            TargetSelector::Saved { domain, peer } => serde_json::json!({
                "kind": "saved",
                "domain": hex(&domain),
                "peer": hex(&peer),
            }),
            TargetSelector::UniqueSaved => serde_json::json!({"kind": "unique_saved"}),
        };
        let request_hash = operation_request_hash(&serde_json::json!([
            hex(&request.caller.subject.domain_id),
            hex(&request.caller.subject.peer_id),
            conversation_hex,
            selector_material,
            &path_text,
            resume.map(|(transfer_id, last_epoch)| {
                serde_json::json!([hex(&transfer_id), last_epoch])
            }),
        ]));
        let operation_kind = if resume.is_some() {
            "file_resume_send"
        } else {
            "file_send"
        };
        let existing =
            self.existing_operation(operation_kind, &request.operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == OperationState::Saved {
                return Ok(Classified::replayed(parse_file_send_result(record)?));
            }
            if record.state == OperationState::Running && record.remote_evidence["saved"] != true {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {} is already running", request.operation_id),
                ));
            }
            if record.remote_evidence["saved"] == true {
                return self.reconcile_file_send_record(record.clone());
            }
        }
        let started = self.now();
        let (mut bindings, target) = self.prepare_target_binding(
            &request.caller,
            request.target_selector,
            request.trust_policy,
            started,
        )?;
        let identity = self.identity()?;
        self.validate_caller_identity(&request.caller, &identity)?;
        if request.require_conversation {
            let conversation_id = request.conversation_id.ok_or_else(|| {
                AppError::invalid("INVALID_FILE_SEND", "conversation_id required")
            })?;
            let store = self.message_store()?;
            store
                .validate_direct_conversation(
                    conversation_id,
                    request.caller.subject,
                    target.subject,
                )
                .map_err(|error| match error {
                    StorageError::ConversationNotFound => {
                        AppError::not_found("CONVERSATION_NOT_FOUND", error.to_string())
                    }
                    other => AppError::invalid("INVALID_CONVERSATION", other.to_string()),
                })?;
        }
        let metadata = std::fs::metadata(&request.path)
            .map_err(|_| AppError::invalid("INVALID_FILE_SEND", "file is not accessible"))?;
        if !metadata.is_file() {
            return Err(AppError::invalid(
                "INVALID_FILE_SEND",
                "path must be a regular file",
            ));
        }
        let name = request
            .path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| AppError::invalid("INVALID_FILE_SEND", "file name must be valid UTF-8"))?
            .to_string();
        let source_dir = request
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let mut target_description = serde_json::json!({
            "local_domain": hex(&request.caller.subject.domain_id),
            "local_peer": hex(&request.caller.subject.peer_id),
            "conversation_id": conversation_hex,
            "target_domain": hex(&target.subject.domain_id),
            "target_peer": hex(&target.subject.peer_id),
            "target_endpoint": hex(&target.endpoint_id),
            "file_name": name,
            "file_size": metadata.len(),
            "record_local_commit": request.record_local_commit,
            "path": path_text,
            "addr": request.addr.to_string(),
            "data_addr": request.data_addr.to_string(),
        });
        if let Some((_, last_epoch)) = resume {
            target_description["last_epoch"] = serde_json::json!(last_epoch);
        }
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => {
                let transfer_id = match resume {
                    Some((id, _)) => id,
                    None => match request.transfer_id {
                        Some(id) => id,
                        None => random_id(9)?,
                    },
                };
                match self.begin_claim_operation(
                    operation_kind,
                    &request.operation_id,
                    &request_hash,
                    target_description,
                    &hex(&transfer_id),
                )? {
                    OperationStart::Claimed(record) => record,
                    OperationStart::Replay(record) => {
                        return Ok(Classified::replayed(parse_file_send_result(&record)?))
                    }
                }
            }
        };
        let transfer_id = decode_hex_16(&record.stable_id).ok_or_else(|| {
            AppError::internal(
                "CORRUPT_OPERATIONS",
                "file send operation stable_id invalid",
            )
        })?;
        let entry = match ManifestEntry::new(1, &name, metadata.len(), 1) {
            Ok(entry) => entry,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::invalid("INVALID_FILE_SEND", error.to_string()));
            }
        };
        let manifest = match FileManifest::build(transfer_id, DEFAULT_FILE_BLOCK_BYTES, vec![entry])
        {
            Ok(manifest) => manifest,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::invalid("INVALID_FILE_SEND", error.to_string()));
            }
        };
        let config = BusinessConfig::from_profile(
            request.caller.subject.domain_id,
            request.caller.subject.peer_id,
            CAPABILITY_FILE_SEND,
        )
        .map_err(|error| AppError::invalid("INVALID_FILE_SEND", error.to_string()))?;
        let revoked = bindings.store.revoked().to_vec();
        let mut connection = match connect_business(
            request.addr,
            &ProviderPolicy::default(),
            &identity,
            &config,
            target.endpoint_id,
            &revoked,
            &mut bindings.store,
            started,
        )
        .await
        {
            Ok(connection) => connection,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::failed("FILE_SEND_FAILED", error.to_string()));
            }
        };
        let endpoint_key: [u8; 16] = target.endpoint_id[..16].try_into().unwrap_or([0u8; 16]);
        let service = FileTransferService::new(context.clone());
        let mut accepted_epoch: Option<u64> = None;
        let mut observed_epoch = resume.map(|(_, last_epoch)| last_epoch);
        let transfer_result = if let Some((_, requested_epoch)) = resume {
            let mut resume_epoch = requested_epoch;
            match service
                .probe_status(
                    &mut connection,
                    endpoint_key,
                    target.subject,
                    manifest.transfer_id,
                    TransferOptions::default().timeouts.manifest_page,
                )
                .await
            {
                Ok(status) => match status.state.as_str() {
                    "PAUSED" | "ARMED" | "WRITING" | "CHECK" | "RECOVER" | "READY" => {
                        if status.epoch == 0 {
                            Err(FileError::InvalidState)
                        } else {
                            resume_epoch = status.epoch;
                            observed_epoch = Some(status.epoch);
                            service
                                .resume_observed(
                                    &mut connection,
                                    endpoint_key,
                                    target.subject,
                                    request.data_addr,
                                    &identity,
                                    target.endpoint_id,
                                    &manifest,
                                    &source_dir,
                                    resume_epoch,
                                    &revoked,
                                    TransferOptions::default(),
                                    &mut accepted_epoch,
                                )
                                .await
                        }
                    }
                    "SAVED" => match (status.manifest_id, status.final_digest) {
                        (Some(manifest_id), Some(final_digest))
                            if manifest_id == manifest.manifest_id =>
                        {
                            match source_manifest_digest(&manifest, &source_dir) {
                                Ok(expected) if expected == final_digest => {
                                    Ok(asend_kernel::CommitEcho {
                                        transfer_id: manifest.transfer_id,
                                        manifest_id,
                                        final_digest,
                                        route_epoch: status.epoch,
                                    })
                                }
                                _ => Err(FileError::FinalDigestMismatch),
                            }
                        }
                        _ => Err(FileError::InvalidState),
                    },
                    _ => Err(FileError::InvalidState),
                },
                Err(_) => {
                    service
                        .resume_observed(
                            &mut connection,
                            endpoint_key,
                            target.subject,
                            request.data_addr,
                            &identity,
                            target.endpoint_id,
                            &manifest,
                            &source_dir,
                            resume_epoch,
                            &revoked,
                            TransferOptions::default(),
                            &mut accepted_epoch,
                        )
                        .await
                }
            }
        } else {
            service
                .send_observed(
                    &mut connection,
                    endpoint_key,
                    target.subject,
                    request.data_addr,
                    &identity,
                    target.endpoint_id,
                    &manifest,
                    &source_dir,
                    &revoked,
                    TransferOptions::default(),
                    &mut accepted_epoch,
                )
                .await
        };
        let echo = match transfer_result {
            Ok(echo) => echo,
            Err(error) => {
                let error_text = error.to_string();
                let failure_epoch = accepted_epoch.or(observed_epoch);
                let failed_record =
                    self.mark_file_send_failed(&record, error_text.clone(), failure_epoch)?;
                if let Some(epoch) = failure_epoch {
                    let transfers = self.transfers.clone();
                    let record_for_failure = failed_record.clone();
                    let manifest_for_failure = manifest.clone();
                    let persist_result = tokio::task::spawn_blocking(move || {
                        record_file_send_failure_local(
                            transfers.as_ref(),
                            &record_for_failure,
                            &manifest_for_failure,
                            epoch,
                        )
                    })
                    .await
                    .map_err(|error| AppError::internal("IO_ERROR", error.to_string()))?;
                    if let Err(persist_error) = persist_result {
                        return Err(AppError::unknown(
                            "FILE_SEND_FAILED",
                            format!(
                                "{error_text}; failed to persist recoverable outgoing task: {persist_error}"
                            ),
                        ));
                    }
                }
                return Err(AppError::unknown("FILE_SEND_FAILED", error_text));
            }
        };
        let _ = connection.shutdown().await;
        if request.activate_binding_after_success {
            self.activate_target_binding(&mut bindings, &target, self.now())?;
        }
        let timestamp = self.now_ms();
        let digest_hex = hex(&echo.final_digest);
        let remote_evidence = serde_json::json!({
            "saved": true,
            "transfer_id": hex(&echo.transfer_id),
            "digest": digest_hex,
            "epoch": echo.route_epoch,
        });
        let record_with_evidence = self
            .operations
            .update(
                &record.operation_id,
                record.version,
                OperationMutation::new({
                    let evidence = remote_evidence.clone();
                    move |record| {
                        record.remote_evidence = evidence;
                        record.updated_ms = timestamp;
                    }
                }),
            )
            .map_err(AppError::from_operation)?;
        if request.record_local_commit {
            let transfers = self.transfers.clone();
            let record_for_commit = record_with_evidence.clone();
            let digest_for_commit = digest_hex.clone();
            let commit_result = tokio::task::spawn_blocking(move || {
                commit_file_send_local(transfers.as_ref(), &record_for_commit, &digest_for_commit)
            })
            .await
            .map_err(|error| AppError::internal("IO_ERROR", error.to_string()))?;
            match commit_result {
                Ok(()) => {
                    let result = file_send_result(
                        &record.operation_id,
                        &record.stable_id,
                        &record.target,
                        &digest_hex,
                        echo.route_epoch,
                    );
                    self.finish_saved(&record_with_evidence, result, remote_evidence)?;
                }
                Err(error) => {
                    self.finish_state(
                        &record_with_evidence,
                        OperationState::Unknown,
                        "FILE_COMMIT_UNKNOWN",
                        Some(remote_evidence),
                    )?;
                    return Err(AppError::unknown(
                        "FILE_COMMIT_UNKNOWN",
                        format!("remote file saved but local commit failed: {error}"),
                    ));
                }
            }
        } else {
            let result = file_send_result(
                &record.operation_id,
                &record.stable_id,
                &record.target,
                &digest_hex,
                echo.route_epoch,
            );
            self.finish_saved(&record_with_evidence, result, remote_evidence)?;
        }
        Ok(Classified::applied(FileSendOutcome {
            operation_id: request.operation_id.clone(),
            transfer_id: echo.transfer_id,
            manifest_id: echo.manifest_id,
            final_digest: echo.final_digest,
            route_epoch: echo.route_epoch,
            conversation_id: request.conversation_id,
        }))
    }

    pub fn pause_file(
        &self,
        operation_id: &str,
        transfer_id: [u8; 16],
    ) -> AppResult<Classified<FileActionOutcome>> {
        validate_file_action(operation_id, transfer_id)?;
        let transfer_hex = hex(&transfer_id);
        let request_hash = operation_request_hash(&serde_json::json!(["pause", transfer_hex]));
        let existing = self.existing_operation("file_pause", operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == OperationState::Saved {
                return Ok(Classified::replayed(parse_file_action_result(record)?));
            }
            if record.state == OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {operation_id} is already running"),
                ));
            }
        }
        let (manager, key, current_state, _) = self.find_transfer(transfer_id)?;
        if current_state != "PAUSED"
            && !matches!(
                current_state.as_str(),
                "ARMED" | "WRITING" | "CHECK" | "RECOVER" | "READY"
            )
        {
            return Err(AppError::conflict(
                "INVALID_FILE_STATE",
                format!("transfer in state {current_state} cannot be paused"),
            ));
        }
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => match self.begin_claim_operation(
                "file_pause",
                operation_id,
                &request_hash,
                serde_json::json!({"transfer_id": transfer_hex}),
                &transfer_hex,
            )? {
                OperationStart::Claimed(record) => record,
                OperationStart::Replay(record) => {
                    return Ok(Classified::replayed(parse_file_action_result(&record)?))
                }
            },
        };
        let status = match manager.pause_on_disconnect(&key) {
            Ok(status) => status,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::conflict("INVALID_FILE_STATE", error.to_string()));
            }
        };
        if status.state.as_str() != "PAUSED" {
            let message = format!("transfer paused result was {}", status.state.as_str());
            self.finish_state(&record, OperationState::Failed, message.clone(), None)?;
            return Err(AppError::conflict("INVALID_FILE_STATE", message));
        }
        let response = serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "kind": "pause",
            "transfer_id": transfer_hex,
            "state": "PAUSED",
            "epoch": status.epoch,
        });
        let evidence = serde_json::json!({
            "saved": true,
            "state": "PAUSED",
            "epoch": status.epoch,
        });
        self.finish_saved(&record, response, evidence)?;
        Ok(Classified::applied(FileActionOutcome {
            operation_id: operation_id.to_string(),
            transfer_id,
            kind: "pause",
            state: "PAUSED".to_string(),
            epoch: status.epoch,
            ranges: Vec::new(),
        }))
    }

    pub fn resume_file(
        &self,
        operation_id: &str,
        transfer_id: [u8; 16],
    ) -> AppResult<Classified<FileActionOutcome>> {
        validate_file_action(operation_id, transfer_id)?;
        let transfer_hex = hex(&transfer_id);
        let request_hash = operation_request_hash(&serde_json::json!(["resume", transfer_hex]));
        let existing = self.existing_operation("file_resume", operation_id, &request_hash)?;
        if let Some(record) = &existing {
            if record.state == OperationState::Saved {
                return Ok(Classified::replayed(parse_file_action_result(record)?));
            }
            if record.state == OperationState::Running {
                return Err(AppError::in_progress(
                    "OPERATION_IN_PROGRESS",
                    format!("operation {operation_id} is already running"),
                ));
            }
        }
        let (manager, key, current_state, current_epoch) = self.find_transfer(transfer_id)?;
        if current_state != "PAUSED" {
            return Err(AppError::conflict(
                "INVALID_FILE_STATE",
                format!("transfer in state {current_state} cannot resume"),
            ));
        }
        let record = match existing {
            Some(record) => self.claim_operation(record)?,
            None => match self.begin_claim_operation(
                "file_resume",
                operation_id,
                &request_hash,
                serde_json::json!({"transfer_id": transfer_hex}),
                &transfer_hex,
            )? {
                OperationStart::Claimed(record) => record,
                OperationStart::Replay(record) => {
                    return Ok(Classified::replayed(parse_file_action_result(&record)?))
                }
            },
        };
        let resume_id = deterministic_id(format!("resume:{operation_id}").as_bytes(), 7);
        let timestamp = self.now_ms();
        let info = match manager.resume_at_on(&key, resume_id, current_epoch, timestamp, [0u8; 32])
        {
            Ok(info) => info,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::conflict("INVALID_FILE_STATE", error.to_string()));
            }
        };
        if let Err(error) = manager.accept_resume_on(&key, timestamp, [0u8; 32]) {
            self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
            return Err(AppError::conflict("INVALID_FILE_STATE", error.to_string()));
        }
        let status = match manager.status(&key) {
            Ok(status) => status,
            Err(error) => {
                self.finish_state(&record, OperationState::Failed, error.to_string(), None)?;
                return Err(AppError::conflict("INVALID_FILE_STATE", error.to_string()));
            }
        };
        if status.state.as_str() != "ARMED" {
            let message = format!("transfer resume result was {}", status.state.as_str());
            self.finish_state(&record, OperationState::Failed, message.clone(), None)?;
            return Err(AppError::conflict("INVALID_FILE_STATE", message));
        }
        let ranges_json: Vec<Value> = info
            .ranges
            .iter()
            .map(|(file_id, start, end)| serde_json::json!([file_id, start, end]))
            .collect();
        let response = serde_json::json!({
            "api_version": 1,
            "operation_id": operation_id,
            "status": "applied",
            "kind": "resume",
            "transfer_id": transfer_hex,
            "state": "ARMED",
            "epoch": status.epoch,
            "ranges": ranges_json,
        });
        let evidence = serde_json::json!({
            "saved": true,
            "state": "ARMED",
            "epoch": status.epoch,
        });
        self.finish_saved(&record, response, evidence)?;
        Ok(Classified::applied(FileActionOutcome {
            operation_id: operation_id.to_string(),
            transfer_id,
            kind: "resume",
            state: "ARMED".to_string(),
            epoch: status.epoch,
            ranges: info.ranges,
        }))
    }

    pub async fn file_status_message(
        &self,
        local: Subject,
        local_endpoint: [u8; 32],
        peer: Subject,
        transfer_id: [u8; 16],
    ) -> AppResult<Option<Message>> {
        if transfer_id.iter().all(|byte| *byte == 0) {
            return Ok(None);
        }
        let manager = self.transfer_operations()?;
        let key = TransferKey::new(local, peer, local_endpoint, transfer_id);
        let status = manager
            .status_async(&key)
            .await
            .map_err(AppError::from_file)?;
        if status.state == TransferState::Saved {
            let final_digest = status.final_digest.ok_or_else(|| {
                AppError::internal("CORRUPT_FILES", "saved transfer missing final digest")
            })?;
            let manifest = manager
                .manifest_async(&key)
                .await
                .map_err(AppError::from_file)?;
            return Ok(Some(Message::Saved(Commit {
                transfer_id: transfer_id.to_vec(),
                manifest_id: manifest.manifest_id.to_vec(),
                final_digest: final_digest.to_vec(),
                route_epoch: status.epoch,
            })));
        }
        Ok(Some(Message::State(State {
            transfer_id: transfer_id.to_vec(),
            state: status.state.as_str().to_string(),
            route_epoch: status.epoch,
            reason: None,
            failed_file_id: None,
        })))
    }

    pub fn recover_operations(&self) -> AppResult<()> {
        let store = self.operation_load()?;
        for record in store.operations.values().cloned() {
            if record.state == OperationState::Saved {
                continue;
            }
            if record.kind == "file_send" || record.kind == "file_resume_send" {
                self.recover_file_send_operation(record)?;
                continue;
            }
            if record.state == OperationState::Prepared || record.state == OperationState::Running {
                let message = if matches!(record.kind.as_str(), "file_pause" | "file_resume") {
                    "interrupted before local commit"
                } else {
                    "interrupted before result was recorded"
                };
                let now_ms = self.now_ms();
                self.update_record(&record, move |record| {
                    record.state = OperationState::Unknown;
                    record.error = Some(message.to_string());
                    record.updated_ms = now_ms;
                })?;
            }
        }
        Ok(())
    }

    pub fn sanitized_transfers(&self) -> AppResult<Vec<TransferSummary>> {
        self.transfer_store()?
            .sanitized_transfers()
            .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))
    }

    pub fn file_events(&self, limit: usize) -> AppResult<Vec<FileEvent>> {
        self.transfer_store()?
            .list_file_events(limit)
            .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))
    }

    pub fn recoverable_file_sends(&self) -> AppResult<Vec<FileSendRecovery>> {
        let store = self.operation_load()?;
        let mut best: BTreeMap<[u8; 16], (u64, u64, FileSendRecovery)> = BTreeMap::new();
        for record in store.operations.values() {
            if !matches!(record.kind.as_str(), "file_send" | "file_resume_send")
                || record.state == OperationState::Saved
            {
                continue;
            }
            let Some(transfer_id) = decode_hex_16(&record.stable_id) else {
                continue;
            };
            let target = &record.target;
            let Some(local_domain) = target_hex::<16>(target, "local_domain").ok() else {
                continue;
            };
            let Some(local_peer) = target_hex::<16>(target, "local_peer").ok() else {
                continue;
            };
            let Some(target_domain) = target_hex::<16>(target, "target_domain").ok() else {
                continue;
            };
            let Some(target_peer) = target_hex::<16>(target, "target_peer").ok() else {
                continue;
            };
            let Some(endpoint_id) = target_hex::<32>(target, "target_endpoint").ok() else {
                continue;
            };
            let Some(path) = target.get("path").and_then(Value::as_str) else {
                continue;
            };
            let Some(addr) = target.get("addr").and_then(Value::as_str) else {
                continue;
            };
            let Some(data_addr) = target.get("data_addr").and_then(Value::as_str) else {
                continue;
            };
            let Some(file_name) = target.get("file_name").and_then(Value::as_str) else {
                continue;
            };
            let Some(last_epoch) = target
                .get("last_epoch")
                .and_then(Value::as_u64)
                .filter(|epoch| *epoch >= 1)
            else {
                continue;
            };
            if path.is_empty() || addr.is_empty() || data_addr.is_empty() || file_name.is_empty() {
                continue;
            }
            let candidate = FileSendRecovery {
                transfer_id,
                local: Subject::new(local_domain, local_peer),
                target: Subject::new(target_domain, target_peer),
                endpoint_id,
                path: path.to_string(),
                addr: addr.to_string(),
                data_addr: data_addr.to_string(),
                last_epoch,
                file_name: file_name.to_string(),
            };
            let replace = match best.get(&transfer_id) {
                Some((epoch, updated_ms, _)) => {
                    (last_epoch, record.updated_ms) > (*epoch, *updated_ms)
                }
                None => true,
            };
            if replace {
                best.insert(transfer_id, (last_epoch, record.updated_ms, candidate));
            }
        }
        Ok(best
            .into_values()
            .map(|(_, _, recovery)| recovery)
            .collect())
    }

    pub fn bind_file_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: Option<[u8; 16]>,
    ) -> AppResult<()> {
        if transfer_id.iter().all(|byte| *byte == 0) {
            return Err(AppError::invalid(
                "INVALID_FILE_CONVERSATION",
                "zero transfer_id",
            ));
        }
        if conversation_id.is_some_and(|id| id.iter().all(|byte| *byte == 0)) {
            return Err(AppError::invalid(
                "INVALID_FILE_CONVERSATION",
                "zero conversation_id",
            ));
        }
        if let Some(conversation_id) = conversation_id {
            if self.conversation(conversation_id)?.is_none() {
                return Err(AppError::not_found(
                    "CONVERSATION_NOT_FOUND",
                    "conversation not found",
                ));
            }
        }
        let store = self.transfer_store()?;
        let changed = store
            .bind_conversation_by_transfer_id(transfer_id, conversation_id)
            .map_err(|error| AppError::invalid("INVALID_FILE_CONVERSATION", error.to_string()))?;
        if changed == 0 {
            return Err(AppError::not_found("FILE_NOT_FOUND", "transfer not found"));
        }
        Ok(())
    }

    pub fn associate_file_conversation(
        &self,
        transfer_id: [u8; 16],
        conversation_id: [u8; 16],
    ) -> AppResult<()> {
        if transfer_id.iter().all(|byte| *byte == 0)
            || conversation_id.iter().all(|byte| *byte == 0)
        {
            return Err(AppError::invalid(
                "INVALID_FILE_CONVERSATION",
                "zero transfer or conversation_id",
            ));
        }
        self.transfer_store()?
            .associate_conversation(transfer_id, conversation_id)
            .map(|_| ())
            .map_err(|error| AppError::invalid("INVALID_FILE_CONVERSATION", error.to_string()))
    }

    pub async fn receive_file(
        &self,
        identity: &EndpointIdentity,
        connection: &mut BusinessConnection,
        context: &RuntimeContext,
        request: &ReceiveFileRequest,
    ) -> AppResult<asend_kernel::CommitEcho> {
        validate_receive_request(identity, request)?;
        let manager = self.transfer_operations()?;
        let service = FileTransferService::new(context.clone());
        service
            .receive(
                connection,
                request.endpoint_key,
                request.target,
                identity,
                request.expected_sender_pin,
                manager.as_ref(),
                request.local_subject,
                request.now_ms,
                TransferOptions::default(),
            )
            .await
            .map_err(|error| AppError::failed("FILE_RECEIVE_FAILED", error.to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive_file_from_offer(
        &self,
        identity: &EndpointIdentity,
        connection: &mut BusinessConnection,
        offer: Offer,
        context: &RuntimeContext,
        request: &ReceiveFileRequest,
    ) -> AppResult<asend_kernel::CommitEcho> {
        validate_receive_request(identity, request)?;
        let manager = self.transfer_operations()?;
        let service = FileTransferService::new(context.clone());
        service
            .receive_from_offer(
                connection,
                offer,
                request.endpoint_key,
                request.target,
                identity,
                request.expected_sender_pin,
                manager.as_ref(),
                request.local_subject,
                request.now_ms,
                TransferOptions::default(),
            )
            .await
            .map_err(|error| AppError::failed("FILE_RECEIVE_FAILED", error.to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive_file_from_resume(
        &self,
        identity: &EndpointIdentity,
        connection: &mut BusinessConnection,
        resume: Resume,
        context: &RuntimeContext,
        request: &ReceiveFileRequest,
    ) -> AppResult<asend_kernel::CommitEcho> {
        validate_receive_request(identity, request)?;
        let manager = self.transfer_operations()?;
        let service = FileTransferService::new(context.clone());
        service
            .resume_existing(
                connection,
                resume,
                request.endpoint_key,
                request.target,
                identity,
                request.expected_sender_pin,
                manager.as_ref(),
                request.local_subject,
                request.now_ms,
                TransferOptions::default(),
            )
            .await
            .map_err(|error| AppError::failed("FILE_RECEIVE_FAILED", error.to_string()))
    }

    fn find_transfer(
        &self,
        transfer_id: [u8; 16],
    ) -> AppResult<(Arc<dyn TransferOperations>, TransferKey, String, u64)> {
        let transfers = self
            .transfer_store()?
            .sanitized_transfers()
            .map_err(|error| AppError::internal("CORRUPT_FILES", error.to_string()))?;
        let matches: Vec<_> = transfers
            .into_iter()
            .filter(|transfer| transfer.transfer_id == transfer_id)
            .collect();
        if matches.is_empty() {
            return Err(AppError::not_found(
                "TRANSFER_NOT_FOUND",
                "transfer not found",
            ));
        }
        if matches.len() > 1 {
            return Err(AppError::conflict(
                "AMBIGUOUS_TRANSFER",
                "multiple transfers share this id; endpoint-specific action unsupported",
            ));
        }
        let summary = &matches[0];
        let manager = self.transfer_operations()?;
        let key = TransferKey::new(
            summary.local,
            summary.origin,
            summary.endpoint_id,
            summary.transfer_id,
        );
        Ok((
            manager,
            key,
            summary.state.as_str().to_string(),
            summary.epoch,
        ))
    }

    fn reconcile_file_send_record(
        &self,
        record: OperationRecord,
    ) -> AppResult<Classified<FileSendOutcome>> {
        let summary = self.sanitized_transfers().ok().and_then(|transfers| {
            transfers.into_iter().find(|transfer| {
                transfer.saved_evidence && hex(&transfer.transfer_id) == record.stable_id
            })
        });
        if let Some(summary) = summary {
            if let Some(digest) = summary.final_digest {
                let digest_hex = hex(&digest);
                let result = file_send_result(
                    &record.operation_id,
                    &record.stable_id,
                    &record.target,
                    &digest_hex,
                    summary.epoch,
                );
                let evidence = serde_json::json!({
                    "saved": true,
                    "digest": digest_hex,
                    "epoch": summary.epoch,
                    "local_evidence": true,
                });
                let saved = self.finish_saved(&record, result, evidence)?;
                return Ok(Classified::replayed(parse_file_send_result(&saved)?));
            }
        }
        if record.remote_evidence["saved"] == true {
            if let (Some(digest), Some(epoch)) = (
                record.remote_evidence["digest"].as_str(),
                record.remote_evidence["epoch"].as_u64(),
            ) {
                let local_commit = record.target["record_local_commit"]
                    .as_bool()
                    .unwrap_or(true);
                if local_commit {
                    match commit_file_send_local(self.transfers.as_ref(), &record, digest) {
                        Ok(()) => {
                            let result = file_send_result(
                                &record.operation_id,
                                &record.stable_id,
                                &record.target,
                                digest,
                                epoch,
                            );
                            let saved =
                                self.finish_saved(&record, result, record.remote_evidence.clone())?;
                            return Ok(Classified::replayed(parse_file_send_result(&saved)?));
                        }
                        Err(error) => {
                            return Err(AppError::unknown(
                                "FILE_COMMIT_UNKNOWN",
                                format!("remote file saved but local commit failed: {error}"),
                            ))
                        }
                    }
                } else {
                    let result = file_send_result(
                        &record.operation_id,
                        &record.stable_id,
                        &record.target,
                        digest,
                        epoch,
                    );
                    let saved =
                        self.finish_saved(&record, result, record.remote_evidence.clone())?;
                    return Ok(Classified::replayed(parse_file_send_result(&saved)?));
                }
            }
            return Err(AppError::unknown(
                "FILE_COMMIT_UNKNOWN",
                "remote file saved but local commit evidence is incomplete",
            ));
        }
        Err(AppError::in_progress(
            "OPERATION_IN_PROGRESS",
            format!("operation {} is already running", record.operation_id),
        ))
    }

    fn recover_file_send_operation(&self, record: OperationRecord) -> AppResult<()> {
        let summary = self.sanitized_transfers().ok().and_then(|transfers| {
            transfers.into_iter().find(|transfer| {
                transfer.saved_evidence && hex(&transfer.transfer_id) == record.stable_id
            })
        });
        if let Some(summary) = summary {
            if let Some(digest) = summary.final_digest {
                let digest_hex = hex(&digest);
                let result = file_send_result(
                    &record.operation_id,
                    &record.stable_id,
                    &record.target,
                    &digest_hex,
                    summary.epoch,
                );
                let evidence = serde_json::json!({
                    "saved": true,
                    "digest": digest_hex,
                    "epoch": summary.epoch,
                    "local_evidence": true,
                });
                self.finish_saved(&record, result, evidence)?;
                return Ok(());
            }
        }
        if record.remote_evidence["saved"] == true {
            if let (Some(digest), Some(epoch)) = (
                record.remote_evidence["digest"].as_str(),
                record.remote_evidence["epoch"].as_u64(),
            ) {
                let local_commit = record.target["record_local_commit"]
                    .as_bool()
                    .unwrap_or(true);
                let committed = if local_commit {
                    commit_file_send_local(self.transfers.as_ref(), &record, digest).is_ok()
                } else {
                    true
                };
                if committed {
                    let result = file_send_result(
                        &record.operation_id,
                        &record.stable_id,
                        &record.target,
                        digest,
                        epoch,
                    );
                    self.finish_saved(&record, result, record.remote_evidence.clone())?;
                    return Ok(());
                }
            }
        }
        if record.state != OperationState::Failed {
            self.finish_state(
                &record,
                OperationState::Unknown,
                "awaiting reconciliation with files.sqlite",
                None,
            )?;
        }
        Ok(())
    }

    fn mark_file_send_failed(
        &self,
        record: &OperationRecord,
        error: String,
        epoch: Option<u64>,
    ) -> AppResult<OperationRecord> {
        let now_ms = self.now_ms();
        self.operations
            .update(
                &record.operation_id,
                record.version,
                OperationMutation::new(move |record| {
                    record.state = OperationState::Unknown;
                    record.error = Some(error);
                    if let Some(epoch) = epoch {
                        if !record.target.is_object() {
                            record.target = serde_json::json!({});
                        }
                        if let Some(target) = record.target.as_object_mut() {
                            target.insert("last_epoch".to_string(), serde_json::json!(epoch));
                        }
                    }
                    record.updated_ms = now_ms;
                }),
            )
            .map_err(AppError::from_operation)
    }

    fn update_record<F>(&self, record: &OperationRecord, mutate: F) -> AppResult<OperationRecord>
    where
        F: FnOnce(&mut OperationRecord) + Send + 'static,
    {
        self.operations
            .update(
                &record.operation_id,
                record.version,
                OperationMutation::new(mutate),
            )
            .map_err(AppError::from_operation)
    }
}

fn validate_file_send_request(request: &FileSendRequest) -> AppResult<()> {
    if !valid_operation_id(&request.operation_id) {
        return Err(AppError::invalid(
            "INVALID_FILE_SEND",
            "invalid operation_id",
        ));
    }
    if !valid_subject(request.caller.subject)
        || request.caller.endpoint_id.iter().all(|byte| *byte == 0)
    {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    match request.target_selector {
        TargetSelector::Explicit {
            domain,
            peer,
            endpoint,
        } => {
            if !valid_subject(Subject::new(domain, peer)) || endpoint.iter().all(|byte| *byte == 0)
            {
                return Err(AppError::invalid(
                    "INVALID_FILE_SEND",
                    "target subject or endpoint is invalid",
                ));
            }
        }
        TargetSelector::Saved { domain, peer } => {
            if !valid_subject(Subject::new(domain, peer)) {
                return Err(AppError::invalid(
                    "INVALID_FILE_SEND",
                    "target subject is invalid",
                ));
            }
        }
        TargetSelector::UniqueSaved => {}
    }
    if request
        .conversation_id
        .is_some_and(|id| id.iter().all(|byte| *byte == 0))
    {
        return Err(AppError::invalid(
            "INVALID_FILE_SEND",
            "zero conversation_id",
        ));
    }
    if request.require_conversation && request.conversation_id.is_none() {
        return Err(AppError::invalid(
            "INVALID_FILE_SEND",
            "conversation_id required",
        ));
    }
    if request.path.as_os_str().is_empty()
        || request.path.to_string_lossy().len() > 4096
        || request.path.to_string_lossy().contains('\0')
    {
        return Err(AppError::invalid("INVALID_FILE_SEND", "invalid path"));
    }
    Ok(())
}

fn validate_file_action(operation_id: &str, transfer_id: [u8; 16]) -> AppResult<()> {
    if !valid_operation_id(operation_id) {
        return Err(AppError::invalid(
            "INVALID_FILE_ACTION",
            "invalid operation_id",
        ));
    }
    if transfer_id.iter().all(|byte| *byte == 0) {
        return Err(AppError::invalid(
            "INVALID_FILE_ACTION",
            "invalid transfer_id",
        ));
    }
    Ok(())
}

fn validate_receive_request(
    identity: &EndpointIdentity,
    request: &ReceiveFileRequest,
) -> AppResult<()> {
    if !valid_subject(request.caller.subject)
        || request.caller.endpoint_id.iter().all(|byte| *byte == 0)
    {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    if request.caller.endpoint_id != identity.endpoint_id() {
        return Err(AppError::forbidden(
            "INVALID_CALLER",
            "caller endpoint does not match local identity",
        ));
    }
    if request.caller.subject != request.local_subject {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller subject does not match local subject",
        ));
    }
    Ok(())
}

fn decode_hex_16(value: &str) -> Option<[u8; 16]> {
    if value.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn decode_hex_32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn file_send_result(
    operation_id: &str,
    stable_id: &str,
    target: &Value,
    digest: &str,
    epoch: u64,
) -> Value {
    let conversation_id = target
        .get("conversation_id")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    serde_json::json!({
        "api_version": 1,
        "operation_id": operation_id,
        "status": "applied",
        "kind": "send",
        "transfer_id": stable_id,
        "conversation_id": conversation_id,
        "state": "SAVED",
        "final_digest": digest,
        "epoch": epoch,
    })
}

fn parse_file_send_result(record: &OperationRecord) -> AppResult<FileSendOutcome> {
    let result = &record.result;
    let transfer_id = result["transfer_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file result invalid"))?;
    let final_digest = result["final_digest"]
        .as_str()
        .and_then(decode_hex_32)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file result invalid"))?;
    let route_epoch = result["epoch"]
        .as_u64()
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file result invalid"))?;
    let conversation_id = result["conversation_id"]
        .as_str()
        .and_then(decode_hex_16)
        .filter(|id| id.iter().any(|byte| *byte != 0));
    let manifest_id = record
        .result
        .get("manifest_id")
        .and_then(|value| value.as_str())
        .and_then(decode_hex_32)
        .unwrap_or([0u8; 32]);
    Ok(FileSendOutcome {
        operation_id: record.operation_id.clone(),
        transfer_id,
        manifest_id,
        final_digest,
        route_epoch,
        conversation_id,
    })
}

fn parse_file_action_result(record: &OperationRecord) -> AppResult<FileActionOutcome> {
    let result = &record.result;
    let transfer_id = result["transfer_id"]
        .as_str()
        .and_then(decode_hex_16)
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file action result invalid"))?;
    let state = result["state"]
        .as_str()
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file action result invalid"))?
        .to_string();
    let epoch = result["epoch"]
        .as_u64()
        .ok_or_else(|| AppError::internal("CORRUPT_OPERATIONS", "file action result invalid"))?;
    let kind = if record.kind == "file_resume" {
        "resume"
    } else {
        "pause"
    };
    let mut ranges = Vec::new();
    if let Some(items) = result["ranges"].as_array() {
        for item in items {
            let triple = item
                .as_array()
                .filter(|values| values.len() == 3)
                .ok_or_else(|| {
                    AppError::internal("CORRUPT_OPERATIONS", "file action ranges invalid")
                })?;
            let file_id = triple[0]
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| {
                    AppError::internal("CORRUPT_OPERATIONS", "file action ranges invalid")
                })?;
            let start = triple[1].as_u64().ok_or_else(|| {
                AppError::internal("CORRUPT_OPERATIONS", "file action ranges invalid")
            })?;
            let end = triple[2].as_u64().ok_or_else(|| {
                AppError::internal("CORRUPT_OPERATIONS", "file action ranges invalid")
            })?;
            ranges.push((file_id, start, end));
        }
    }
    Ok(FileActionOutcome {
        operation_id: record.operation_id.clone(),
        transfer_id,
        kind,
        state,
        epoch,
        ranges,
    })
}

fn source_manifest_digest(
    manifest: &FileManifest,
    source_dir: &Path,
) -> Result<[u8; 32], FileError> {
    let mut digests = Vec::new();
    for entry in manifest.entries.iter().filter(|entry| entry.kind == 1) {
        let (size, digest) = crate::hashing::blake3_file(&source_dir.join(&entry.path))?;
        if size != entry.size {
            return Err(FileError::SourceChanged);
        }
        digests.push(digest);
    }
    Ok(asend_kernel::compute_final_digest(
        &manifest.manifest_id,
        &digests,
    ))
}

fn record_file_send_failure_local(
    transfers: &dyn TransferFactory,
    record: &OperationRecord,
    manifest: &FileManifest,
    epoch: u64,
) -> Result<(), String> {
    let transfer_id: [u8; 16] = decode_hex_16(&record.stable_id)
        .ok_or_else(|| "operation stable_id invalid".to_string())?;
    if transfer_id != manifest.transfer_id {
        return Err("operation transfer_id mismatch".to_string());
    }
    let local = Subject::new(
        target_hex::<16>(&record.target, "local_domain")?,
        target_hex::<16>(&record.target, "local_peer")?,
    );
    let target = Subject::new(
        target_hex::<16>(&record.target, "target_domain")?,
        target_hex::<16>(&record.target, "target_peer")?,
    );
    let endpoint = target_hex::<32>(&record.target, "target_endpoint")?;
    let conversation_id = match record.target.get("conversation_id").and_then(Value::as_str) {
        Some(text) if !text.is_empty() => {
            Some(target_hex::<16>(&record.target, "conversation_id")?)
        }
        _ => None,
    };
    let store = transfers.open_store().map_err(|error| error.to_string())?;
    let key = TransferKey::new(local, target, endpoint, transfer_id);
    store
        .record_outgoing_failed(&key, manifest, epoch, now_ms(), conversation_id)
        .map_err(|error| error.to_string())
}

fn commit_file_send_local(
    transfers: &dyn TransferFactory,
    record: &OperationRecord,
    digest_hex: &str,
) -> Result<(), String> {
    let transfer_id: [u8; 16] = decode_hex_16(&record.stable_id)
        .ok_or_else(|| "operation stable_id invalid".to_string())?;
    let local = Subject::new(
        target_hex::<16>(&record.target, "local_domain")?,
        target_hex::<16>(&record.target, "local_peer")?,
    );
    let target = Subject::new(
        target_hex::<16>(&record.target, "target_domain")?,
        target_hex::<16>(&record.target, "target_peer")?,
    );
    let endpoint = target_hex::<32>(&record.target, "target_endpoint")?;
    let conversation_id = target_hex::<16>(&record.target, "conversation_id")?;
    let digest = decode_hex_32(digest_hex)
        .ok_or_else(|| "operation remote evidence digest invalid".to_string())?;
    let file_name = record
        .target
        .get("file_name")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "operation target missing file_name".to_string())?;
    let file_size = record
        .target
        .get("file_size")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| "operation target missing file_size".to_string())?;
    let manifest = FileManifest::build(
        transfer_id,
        DEFAULT_FILE_BLOCK_BYTES,
        vec![ManifestEntry::new(1, file_name, file_size, 1).map_err(|error| error.to_string())?],
    )
    .map_err(|error| error.to_string())?;
    let store = transfers.open_store().map_err(|error| error.to_string())?;
    let key = TransferKey::new(local, target, endpoint, transfer_id);
    store
        .record_outgoing_saved(&key, &manifest, digest, now_ms(), Some(conversation_id))
        .map_err(|error| error.to_string())
}

fn target_hex<const N: usize>(target: &Value, key: &str) -> Result<[u8; N], String> {
    let text = target
        .get(key)
        .and_then(|value| value.as_str())
        .ok_or_else(|| format!("operation target missing {key}"))?;
    if text.len() != N * 2 {
        return Err(format!("operation target {key} invalid"));
    }
    let mut out = [0u8; N];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(text.get(index * 2..index * 2 + 2).unwrap_or(""), 16)
            .map_err(|_| format!("operation target {key} invalid"))?;
    }
    Ok(out)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
