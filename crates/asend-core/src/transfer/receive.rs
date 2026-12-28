use std::sync::Arc;

use crate::connection_io::ConnectionIo;
use crate::data::{DataOutcome, DataRoute, DataRouter};
use crate::files::disk::staged_final_digest_cancellable;
use crate::transfer::common::{
    current_ms, receive_control, status_state_message, to16, to32, TransferTimeouts,
};
use asend_kernel::EndpointIdentity;
use asend_kernel::LoadControl;
use asend_kernel::Subject;
use asend_kernel::{
    CommitEcho, FileError, FileManifest, ManifestConfirmation, ManifestEntry, ManifestPolicy,
    ResumeInfo, TransferKey, TransferOperations, TransferState,
};
use asend_protocol::{
    message_frame_len, Accept, Commit, DataMark, Entry as WireEntry, Message, Offer, Reject,
    Resume, ResumeState, State,
};

async fn reply_status(
    control: &mut ConnectionIo<'_>,
    mgr: &dyn TransferOperations,
    key: &TransferKey,
    manifest_id: [u8; 32],
) -> Result<(), FileError> {
    let st = mgr.status_async(key).await?;
    if st.state == TransferState::Saved {
        let fd = st.final_digest.ok_or(FileError::InvalidState)?;
        control
            .send(&Message::Saved(Commit {
                transfer_id: key.transfer_id.to_vec(),
                manifest_id: manifest_id.to_vec(),
                final_digest: fd.to_vec(),
                route_epoch: st.epoch,
            }))
            .await?;
    } else {
        control
            .send(&status_state_message(key.transfer_id, &st))
            .await?;
    }
    Ok(())
}

async fn send_resume_state(
    control: &mut ConnectionIo<'_>,
    transfer_id: &[u8; 16],
    info: &ResumeInfo,
) -> Result<(), FileError> {
    for (file_id, start, end) in &info.ranges {
        control
            .send(&Message::ResumeState(ResumeState {
                transfer_id: transfer_id.to_vec(),
                new_epoch: info.new_epoch,
                file_id: *file_id,
                start: *start,
                end: *end,
                last: 0,
                resume_id: info.resume_id.to_vec(),
            }))
            .await?;
    }
    control
        .send(&Message::ResumeState(ResumeState {
            transfer_id: transfer_id.to_vec(),
            new_epoch: info.new_epoch,
            file_id: 0,
            start: 0,
            end: 0,
            last: 1,
            resume_id: info.resume_id.to_vec(),
        }))
        .await?;
    Ok(())
}

async fn send_state_reason(
    control: &mut ConnectionIo<'_>,
    mgr: &dyn TransferOperations,
    key: &TransferKey,
    error: &FileError,
) -> Result<(), FileError> {
    let st = mgr.status_async(key).await?;
    control
        .send(&Message::State(State {
            transfer_id: key.transfer_id.to_vec(),
            state: st.state.as_str().to_string(),
            route_epoch: st.epoch,
            reason: Some(error.to_string()),
            failed_file_id: None,
        }))
        .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn receive_file_transfer_io(
    control: &mut ConnectionIo<'_>,
    data_router: &DataRouter,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &dyn TransferOperations,
    local: Subject,
    now_ms: u64,
    timeouts: TransferTimeouts,
    load: (Arc<LoadControl>, Subject),
    policy: Option<&dyn ManifestPolicy>,
    confirmation: Option<&dyn ManifestConfirmation>,
) -> Result<CommitEcho, FileError> {
    loop {
        match receive_control(control).await? {
            Message::Offer(offer) => {
                return receive_file_transfer_from_offer_io(
                    control,
                    offer,
                    data_router,
                    receiver_identity,
                    expected_sender_pin,
                    mgr,
                    local,
                    now_ms,
                    timeouts,
                    load,
                    policy,
                    confirmation,
                )
                .await
            }
            Message::Resume(resume) => {
                return resume_file_transfer_from_io(
                    control,
                    resume,
                    data_router,
                    receiver_identity,
                    expected_sender_pin,
                    mgr,
                    local,
                    now_ms,
                    timeouts,
                    load,
                )
                .await
            }
            Message::Status(status) => {
                let transfer_id = to16(&status.transfer_id)?;
                let origin = {
                    let hello = control.peer_hello();
                    Subject::new(to16(&hello.domain_id)?, to16(&hello.peer_id)?)
                };
                let key =
                    TransferKey::new(local, origin, receiver_identity.endpoint_id(), transfer_id);
                let manifest = mgr.manifest_async(&key).await?;
                reply_status(control, mgr, &key, manifest.manifest_id).await?;
            }
            _ => return Err(FileError::InvalidState),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn receive_file_transfer_from_offer_io(
    control: &mut ConnectionIo<'_>,
    offer: Offer,
    data_router: &DataRouter,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &dyn TransferOperations,
    local: Subject,
    now_ms: u64,
    timeouts: TransferTimeouts,
    load: (Arc<LoadControl>, Subject),
    policy: Option<&dyn ManifestPolicy>,
    confirmation: Option<&dyn ManifestConfirmation>,
) -> Result<CommitEcho, FileError> {
    let control_id = control.connection_id();
    let transfer_id = to16(&offer.transfer_id)?;
    let data_route = data_router.register(transfer_id, expected_sender_pin);
    let offered_manifest_id = to32(&offer.manifest_id)?;
    if offer.block_bytes == 0 {
        return Err(FileError::InvalidManifest("zero block size"));
    }
    let mut wire: Vec<WireEntry> = Vec::new();
    let mut manifest_guards = Vec::new();
    let mut expected_page = 0u32;
    loop {
        let manifest =
            match tokio::time::timeout(timeouts.manifest_page, receive_control(control)).await {
                Ok(result) => result?,
                Err(_) => return Err(FileError::Io("manifest timeout".into())),
            };
        let manifest = match manifest {
            Message::Manifest(m) => m,
            _ => return Err(FileError::InvalidState),
        };
        if manifest.transfer_id.as_slice() != transfer_id.as_slice()
            || manifest.page != expected_page
            || manifest.entries.is_empty()
        {
            return Err(FileError::InvalidState);
        }
        let page_len = message_frame_len(&Message::Manifest(manifest.clone()))
            .map_err(|_| FileError::InvalidState)?;
        {
            match load.0.budget.reserve_manifest(page_len) {
                Ok(guard) => manifest_guards.push(guard),
                Err(error) => {
                    control
                        .send(&Message::Reject(Reject {
                            transfer_id: offer.transfer_id.clone(),
                            code: "MANIFEST_BUDGET".into(),
                        }))
                        .await?;
                    return Err(FileError::Load(error));
                }
            }
        }
        wire.extend(manifest.entries);
        expected_page += 1;
        if manifest.last == 1 {
            break;
        }
    }
    if wire.len() as u32 != offer.count {
        control
            .send(&Message::Reject(Reject {
                transfer_id: offer.transfer_id.clone(),
                code: "INVALID_MANIFEST".into(),
            }))
            .await?;
        return Err(FileError::InvalidManifest("manifest count mismatch"));
    }
    let mut entries: Vec<ManifestEntry> = Vec::with_capacity(wire.len());
    for entry in wire {
        entries.push(ManifestEntry::new(
            entry.file_id,
            &entry.path,
            entry.size,
            entry.kind,
        )?);
    }
    let manifest = FileManifest::build(transfer_id, offer.block_bytes, entries)?;
    if manifest.manifest_id != offered_manifest_id || manifest.total_bytes != offer.total_bytes {
        control
            .send(&Message::Reject(Reject {
                transfer_id: offer.transfer_id.clone(),
                code: "MANIFEST_MISMATCH".into(),
            }))
            .await?;
        return Err(FileError::InvalidManifest("manifest digest mismatch"));
    }
    if let Some(policy) = policy {
        if let Err(code) = policy.review(&manifest) {
            control
                .send(&Message::Reject(Reject {
                    transfer_id: offer.transfer_id.clone(),
                    code: code.to_string(),
                }))
                .await?;
            return Err(FileError::Rejected(code.to_string()));
        }
    }
    if let Some(confirmation) = confirmation {
        let decision = {
            let confirm = confirmation.confirm(&manifest);
            tokio::pin!(confirm);
            let deadline = tokio::time::sleep(timeouts.confirm);
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    biased;
                    result = &mut confirm => break result,
                    _ = &mut deadline => {
                        control
                            .send(&Message::Reject(Reject {
                                transfer_id: offer.transfer_id.clone(),
                                code: "CONFIRM_TIMEOUT".into(),
                            }))
                            .await?;
                        return Err(FileError::ConfirmTimeout);
                    }
                    message = receive_control(control) => {
                        match message? {
                            Message::Status(s)
                                if s.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                control
                                    .send(&Message::State(State {
                                        transfer_id: transfer_id.to_vec(),
                                        state: TransferState::List.as_str().to_string(),
                                        route_epoch: 0,
                                        reason: None,
                                        failed_file_id: None,
                                    }))
                                    .await?;
                            }
                            _ => return Err(FileError::InvalidState),
                        }
                    }
                }
            }
        };
        if let Err(code) = decision {
            control
                .send(&Message::Reject(Reject {
                    transfer_id: offer.transfer_id.clone(),
                    code: code.to_string(),
                }))
                .await?;
            return Err(FileError::Rejected(code.to_string()));
        }
    }
    let origin = {
        let hello = control.peer_hello();
        Subject::new(to16(&hello.domain_id)?, to16(&hello.peer_id)?)
    };
    let key = TransferKey::new(local, origin, receiver_identity.endpoint_id(), transfer_id);
    mgr.create_offer_async(&key, &manifest, now_ms).await?;
    mgr.accept_on_async(&key, now_ms, control_id).await?;
    drop(manifest_guards);
    let epoch = mgr.status_async(&key).await?.epoch;
    let ticket = mgr.ticket_async(&key).await?;
    control
        .send(&Message::Accept(Accept {
            transfer_id: transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            route_epoch: epoch,
            ticket: ticket.to_vec(),
        }))
        .await?;

    receive_after_accept(
        control,
        manifest,
        data_route,
        mgr,
        timeouts,
        load,
        key,
        transfer_id,
        epoch,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn receive_after_accept(
    control: &mut ConnectionIo<'_>,
    manifest: FileManifest,
    mut data_route: DataRoute,
    mgr: &dyn TransferOperations,
    timeouts: TransferTimeouts,
    load: (Arc<LoadControl>, Subject),
    key: TransferKey,
    transfer_id: [u8; 16],
    mut epoch: u64,
) -> Result<CommitEcho, FileError> {
    let control_id = control.connection_id();
    let saved: CommitEcho = 'outer: loop {
        let mut data = {
            let accept = data_route.next();
            tokio::pin!(accept);
            let open_timeout = tokio::time::sleep(timeouts.ready);
            tokio::pin!(open_timeout);
            loop {
                tokio::select! {
                    biased;
                    result = &mut accept => {
                        let Some(result) = result else {
                            return Err(FileError::Io("data acceptor closed".into()));
                        };
                        let mut data = result?;
                        data.attach_load(load.0.clone(), load.1);
                        break data;
                    }
                    _ = &mut open_timeout => {
                        let _ = mgr.pause_on_disconnect_async(&key).await;
                        return Err(FileError::Io("open timeout".into()));
                    }
                    message = receive_control(control) => {
                        match message? {
                            Message::Status(s)
                                if s.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                reply_status(control, mgr, &key, manifest.manifest_id).await?;
                            }
                            Message::Cancel(c)
                                if c.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                let st = mgr.cancel_async(&key).await?;
                                control
                                    .send(&status_state_message(transfer_id, &st))
                                    .await?;
                                return Err(FileError::InvalidState);
                            }
                            Message::Resume(r)
                                if r.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                if r.manifest_id.as_slice() != manifest.manifest_id.as_slice() {
                                    return Err(FileError::InvalidState);
                                }
                                let resume_id = to16(&r.resume_id)?;
                                match mgr.resume_at_on_async(&key, resume_id, r.last_epoch, current_ms(), control_id).await {
                                    Ok(info) => {
                                        send_resume_state(control, &transfer_id, &info).await?;
                                        let ticket = mgr.ticket_async(&key).await?;
                                        control
                                            .send(&Message::Accept(Accept {
                                                transfer_id: transfer_id.to_vec(),
                                                manifest_id: manifest.manifest_id.to_vec(),
                                                route_epoch: info.new_epoch,
                                                ticket: ticket.to_vec(),
                                            }))
                                            .await?;
                                    }
                                    Err(error) => {
                                        send_state_reason(control, mgr, &key, &error).await?;
                                    }
                                }
                            }
                            _ => return Err(FileError::InvalidState),
                        }
                    }
                }
            }
        };
        if let Err(error) = data
            .receive_open_on(mgr, &key, current_ms(), control_id)
            .await
        {
            match error {
                FileError::TicketExpired => {
                    let st = mgr.status_async(&key).await?;
                    control
                        .send(&Message::State(State {
                            transfer_id: transfer_id.to_vec(),
                            state: st.state.as_str().to_string(),
                            route_epoch: st.epoch,
                            reason: Some("TICKET_EXPIRED".into()),
                            failed_file_id: None,
                        }))
                        .await?;
                    continue 'outer;
                }
                FileError::TicketInvalid => continue 'outer,
                other => return Err(other),
            }
        }
        data.set_read_timeout(timeouts.progress);
        let mut completed = false;
        let mut pending_resume = None;
        'writing: loop {
            let outcome = tokio::select! {
                biased;
                result = data.receive_and_apply_deferred_end(mgr, &key, epoch) => Some(result),
                message = receive_control(control) => {
                    match message? {
                        Message::Status(s)
                            if s.transfer_id.as_slice() == transfer_id.as_slice() =>
                        {
                            reply_status(control, mgr, &key, manifest.manifest_id).await?;
                            None
                        }
                        Message::Cancel(c)
                            if c.transfer_id.as_slice() == transfer_id.as_slice() =>
                        {
                            let st = mgr.cancel_async(&key).await?;
                            control
                                .send(&status_state_message(transfer_id, &st))
                                .await?;
                            return Err(FileError::InvalidState);
                        }
                        Message::Resume(r)
                            if r.transfer_id.as_slice() == transfer_id.as_slice()
                                && r.manifest_id.as_slice() == manifest.manifest_id.as_slice() =>
                        {
                            let _ = mgr.pause_on_disconnect_async(&key).await;
                            pending_resume = Some(r);
                            break 'writing;
                        }
                        _ => return Err(FileError::InvalidState),
                    }
                }
            };
            let Some(outcome) = outcome else {
                continue;
            };
            match outcome {
                Ok(DataOutcome::Block) => {}
                Ok(DataOutcome::End) => {
                    completed = true;
                    break;
                }
                Err(error) => {
                    let _ = mgr.pause_on_disconnect_async(&key).await;
                    if matches!(
                        error,
                        FileError::BadBlock(_)
                            | FileError::OutOfOrder
                            | FileError::BlockHashMismatch
                            | FileError::IdConflict
                            | FileError::MissingBlock
                    ) {
                        let st = mgr.status_async(&key).await?;
                        control
                            .send(&Message::State(State {
                                transfer_id: transfer_id.to_vec(),
                                state: st.state.as_str().to_string(),
                                route_epoch: epoch,
                                reason: Some(error.to_string()),
                                failed_file_id: None,
                            }))
                            .await?;
                    }
                    break;
                }
            }
        }
        drop(data);

        if completed {
            let check_now = current_ms();
            if let Err(error) = mgr.begin_check_async(&key, epoch, check_now).await {
                let _ = send_state_reason(control, mgr, &key, &error).await;
                return Err(error);
            }
            let disk_permit = match load.0.try_acquire_disk_job() {
                Ok(permit) => permit,
                Err(error) => {
                    let error = FileError::Load(error);
                    let _ = send_state_reason(control, mgr, &key, &error).await;
                    return Err(error);
                }
            };
            let root = mgr.root().to_path_buf();
            let check_manifest = manifest.clone();
            let cancel_check = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let cancel_worker = cancel_check.clone();
            let compute = tokio::task::spawn_blocking(move || {
                let _disk_permit = disk_permit;
                staged_final_digest_cancellable(&root, &check_manifest, &cancel_worker)
            });
            tokio::pin!(compute);
            let deadline = tokio::time::sleep(timeouts.check);
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    biased;
                    result = &mut compute => {
                        let digest = match result {
                            Ok(Ok(digest)) => digest,
                            Ok(Err(error)) => {
                                let _ = send_state_reason(control, mgr, &key, &error).await;
                                return Err(error);
                            }
                            Err(error) => {
                                let error = FileError::Io(format!("check task: {error}"));
                                let _ = send_state_reason(control, mgr, &key, &error).await;
                                return Err(error);
                            }
                        };
                        if let Err(error) = mgr.complete_check_with_digest_async(
                            &key,
                            current_ms(),
                            timeouts.check,
                            digest,
                        ).await {
                            let _ = send_state_reason(control, mgr, &key, &error).await;
                            return Err(error);
                        }
                        break;
                    }
                    _ = &mut deadline => {
                        cancel_check.store(true, std::sync::atomic::Ordering::Relaxed);
                        let error = FileError::CheckTimeout;
                        let _ = mgr.timeout_check_async(&key).await;
                        let _ = send_state_reason(control, mgr, &key, &error).await;
                        return Err(error);
                    }
                    message = receive_control(control) => {
                        match message? {
                            Message::Status(s)
                                if s.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                reply_status(control, mgr, &key, manifest.manifest_id).await?;
                            }
                            Message::Cancel(c)
                                if c.transfer_id.as_slice() == transfer_id.as_slice() =>
                            {
                                cancel_check.store(true, std::sync::atomic::Ordering::Relaxed);
                                let st = mgr.cancel_async(&key).await?;
                                control
                                    .send(&status_state_message(transfer_id, &st))
                                    .await?;
                                return Err(FileError::InvalidState);
                            }
                            _ => return Err(FileError::InvalidState),
                        }
                    }
                }
            }
            control
                .send(&Message::DataReady(DataMark {
                    transfer_id: transfer_id.to_vec(),
                    route_epoch: epoch,
                }))
                .await?;
            loop {
                let message =
                    match tokio::time::timeout(timeouts.ready, receive_control(control)).await {
                        Ok(result) => result?,
                        Err(_) => {
                            let _ = mgr.pause_on_disconnect_async(&key).await;
                            return Err(FileError::Io("ready timeout".into()));
                        }
                    };
                match message {
                    Message::Commit(c) => {
                        if c.transfer_id.as_slice() != transfer_id.as_slice()
                            || c.manifest_id.as_slice() != manifest.manifest_id.as_slice()
                            || c.route_epoch != epoch
                        {
                            return Err(FileError::InvalidState);
                        }
                        let final_digest = to32(&c.final_digest)?;
                        if let Err(error) = mgr
                            .commit_prepare_at_async(&key, final_digest, current_ms())
                            .await
                        {
                            let _ = send_state_reason(control, mgr, &key, &error).await;
                            return Err(error);
                        }
                        if let Err(error) = mgr
                            .publish_rename_at_async(&key, current_ms(), timeouts.committing)
                            .await
                        {
                            let _ = send_state_reason(control, mgr, &key, &error).await;
                            return Err(error);
                        }
                        let saved = match mgr
                            .commit_finish_at_async(&key, current_ms(), timeouts.committing)
                            .await
                        {
                            Ok(saved) => saved,
                            Err(error) => {
                                let _ = send_state_reason(control, mgr, &key, &error).await;
                                return Err(error);
                            }
                        };
                        control
                            .send(&Message::Saved(Commit {
                                transfer_id: saved.transfer_id.to_vec(),
                                manifest_id: saved.manifest_id.to_vec(),
                                final_digest: saved.final_digest.to_vec(),
                                route_epoch: saved.route_epoch,
                            }))
                            .await?;
                        break 'outer saved;
                    }
                    Message::Status(s) if s.transfer_id.as_slice() == transfer_id.as_slice() => {
                        reply_status(control, mgr, &key, manifest.manifest_id).await?;
                    }
                    Message::Cancel(c) if c.transfer_id.as_slice() == transfer_id.as_slice() => {
                        let st = mgr.cancel_async(&key).await?;
                        control
                            .send(&status_state_message(transfer_id, &st))
                            .await?;
                        return Err(FileError::InvalidState);
                    }
                    _ => return Err(FileError::InvalidState),
                }
            }
        }

        // Paused after data disconnect: wait for RESUME / STATUS / CANCEL.
        loop {
            let message = match pending_resume.take() {
                Some(r) => Message::Resume(r),
                None => receive_control(control).await?,
            };
            match message {
                Message::Resume(r) => {
                    if r.transfer_id.as_slice() != transfer_id.as_slice()
                        || r.manifest_id.as_slice() != manifest.manifest_id.as_slice()
                    {
                        return Err(FileError::InvalidState);
                    }
                    let resume_id = to16(&r.resume_id)?;
                    match mgr
                        .resume_at_on_async(&key, resume_id, r.last_epoch, current_ms(), control_id)
                        .await
                    {
                        Ok(info) => {
                            send_resume_state(control, &transfer_id, &info).await?;
                            mgr.accept_resume_on_async(&key, current_ms(), control_id)
                                .await?;
                            epoch = mgr.status_async(&key).await?.epoch;
                            let ticket = mgr.ticket_async(&key).await?;
                            control
                                .send(&Message::Accept(Accept {
                                    transfer_id: transfer_id.to_vec(),
                                    manifest_id: manifest.manifest_id.to_vec(),
                                    route_epoch: epoch,
                                    ticket: ticket.to_vec(),
                                }))
                                .await?;
                            continue 'outer;
                        }
                        Err(e) => {
                            send_state_reason(control, mgr, &key, &e).await?;
                        }
                    }
                }
                Message::Status(s) if s.transfer_id.as_slice() == transfer_id.as_slice() => {
                    reply_status(control, mgr, &key, manifest.manifest_id).await?;
                }
                Message::Cancel(c) if c.transfer_id.as_slice() == transfer_id.as_slice() => {
                    let st = mgr.cancel_async(&key).await?;
                    control
                        .send(&status_state_message(transfer_id, &st))
                        .await?;
                    return Err(FileError::InvalidState);
                }
                _ => return Err(FileError::InvalidState),
            }
        }
    };

    loop {
        match receive_control(control).await {
            Ok(Message::Status(s)) if s.transfer_id.as_slice() == transfer_id.as_slice() => {
                reply_status(control, mgr, &key, manifest.manifest_id).await?;
            }
            Ok(Message::Cancel(c)) if c.transfer_id.as_slice() == transfer_id.as_slice() => {
                // Terminal saved state cannot regress.
                reply_status(control, mgr, &key, manifest.manifest_id).await?;
            }
            Ok(Message::Resume(r)) if r.transfer_id.as_slice() == transfer_id.as_slice() => {
                reply_status(control, mgr, &key, manifest.manifest_id).await?;
            }
            Ok(_) => {
                let st = mgr.status_async(&key).await?;
                control
                    .send(&status_state_message(transfer_id, &st))
                    .await?;
            }
            Err(_) => return Ok(saved),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn resume_file_transfer_from_io(
    control: &mut ConnectionIo<'_>,
    resume: Resume,
    data_router: &DataRouter,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &dyn TransferOperations,
    local: Subject,
    now_ms: u64,
    timeouts: TransferTimeouts,
    load: (Arc<LoadControl>, Subject),
) -> Result<CommitEcho, FileError> {
    let control_id = control.connection_id();
    let transfer_id = to16(&resume.transfer_id)?;
    let origin = {
        let hello = control.peer_hello();
        Subject::new(to16(&hello.domain_id)?, to16(&hello.peer_id)?)
    };
    let key = TransferKey::new(local, origin, receiver_identity.endpoint_id(), transfer_id);
    let manifest = mgr.manifest_async(&key).await?;
    if manifest.transfer_id != transfer_id
        || resume.manifest_id.as_slice() != manifest.manifest_id.as_slice()
    {
        return Err(FileError::InvalidState);
    }
    let resume_id = to16(&resume.resume_id)?;
    let info = match mgr
        .resume_at_on_async(&key, resume_id, resume.last_epoch, now_ms, control_id)
        .await
    {
        Ok(info) => info,
        Err(error) => {
            let _ = send_state_reason(control, mgr, &key, &error).await;
            return Err(error);
        }
    };
    send_resume_state(control, &transfer_id, &info).await?;
    mgr.accept_resume_on_async(&key, now_ms, control_id).await?;
    let epoch = mgr.status_async(&key).await?.epoch;
    let ticket = mgr.ticket_async(&key).await?;
    let data_route = data_router.register(transfer_id, expected_sender_pin);
    control
        .send(&Message::Accept(Accept {
            transfer_id: transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            route_epoch: epoch,
            ticket: ticket.to_vec(),
        }))
        .await?;
    receive_after_accept(
        control,
        manifest,
        data_route,
        mgr,
        timeouts,
        load,
        key,
        transfer_id,
        epoch,
    )
    .await
}
