use std::fs;
use std::net::SocketAddr;
use std::path::Path;

use tokio::net::TcpListener;

use crate::business::BusinessConnection;
use crate::data::{DataChannel, DataOutcome};
use crate::files::{
    blake3_32, compute_final_digest, CommitEcho, FileError, FileManager, FileManifest,
    ManifestEntry, TransferKey, TransferState,
};
use crate::identity::EndpointIdentity;
use crate::protocol::{
    Accept, Commit, DataMark, Entry as WireEntry, Manifest, Message, Offer, Resume, ResumeState,
    State,
};
use crate::storage::Subject;

const MANIFEST_PAGE_ENTRIES: usize = 50;

fn to16(bytes: &[u8]) -> Result<[u8; 16], FileError> {
    bytes
        .try_into()
        .map_err(|_| FileError::InvalidManifest("expected 16 bytes"))
}

fn to32(bytes: &[u8]) -> Result<[u8; 32], FileError> {
    bytes
        .try_into()
        .map_err(|_| FileError::InvalidManifest("expected 32 bytes"))
}

fn map_control(err: impl std::fmt::Display) -> FileError {
    FileError::Io(err.to_string())
}

fn wire_entries(manifest: &FileManifest) -> Vec<WireEntry> {
    manifest
        .entries
        .iter()
        .map(|e| WireEntry {
            file_id: e.file_id,
            path: e.path.clone(),
            size: e.size,
            kind: e.kind,
        })
        .collect()
}

async fn receive_control(control: &mut BusinessConnection) -> Result<Message, FileError> {
    control.receive().await.map_err(map_control)
}

fn source_final_digest(manifest: &FileManifest, source_dir: &Path) -> Result<[u8; 32], FileError> {
    let mut digests = Vec::new();
    for entry in manifest.entries.iter().filter(|e| e.kind == 1) {
        let bytes =
            fs::read(source_dir.join(&entry.path)).map_err(|e| FileError::Io(e.to_string()))?;
        if bytes.len() as u64 != entry.size {
            return Err(FileError::InvalidManifest("source size changed"));
        }
        digests.push(blake3_32(&bytes));
    }
    Ok(compute_final_digest(&manifest.manifest_id, &digests))
}

async fn send_source_range(
    data: &mut DataChannel,
    manifest: &FileManifest,
    source_dir: &Path,
    entry: &ManifestEntry,
    start: u64,
    end: u64,
) -> Result<(), FileError> {
    let bytes = fs::read(source_dir.join(&entry.path)).map_err(|e| FileError::Io(e.to_string()))?;
    if bytes.len() as u64 != entry.size
        || !start.is_multiple_of(u64::from(manifest.block_bytes))
        || end > entry.size
    {
        return Err(FileError::BadBlock("resume range invalid"));
    }
    let block = u64::from(manifest.block_bytes);
    let mut offset = start;
    while offset < end {
        let len = block.min(end - offset) as usize;
        let chunk = &bytes[offset as usize..offset as usize + len];
        data.send_block(entry.file_id, offset, blake3_32(chunk), chunk.to_vec())
            .await?;
        offset += len as u64;
    }
    Ok(())
}

fn validate_accept(accept: &Accept, manifest: &FileManifest) -> Result<(u64, [u8; 32]), FileError> {
    if accept.transfer_id.as_slice() != manifest.transfer_id.as_slice()
        || accept.manifest_id.as_slice() != manifest.manifest_id.as_slice()
    {
        return Err(FileError::InvalidState);
    }
    let ticket: [u8; 32] = accept
        .ticket
        .as_slice()
        .try_into()
        .map_err(|_| FileError::TicketInvalid)?;
    if accept.route_epoch == 0 {
        return Err(FileError::StaleEpoch);
    }
    Ok((accept.route_epoch, ticket))
}

async fn finish_commit(
    control: &mut BusinessConnection,
    manifest: &FileManifest,
    epoch: u64,
    final_digest: [u8; 32],
) -> Result<CommitEcho, FileError> {
    control
        .send(&Message::Commit(Commit {
            transfer_id: manifest.transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            final_digest: final_digest.to_vec(),
            route_epoch: epoch,
        }))
        .await
        .map_err(map_control)?;
    match receive_control(control).await? {
        Message::Saved(c) => {
            if c.transfer_id.as_slice() != manifest.transfer_id.as_slice()
                || c.manifest_id.as_slice() != manifest.manifest_id.as_slice()
                || c.final_digest.as_slice() != final_digest.as_slice()
                || c.route_epoch != epoch
            {
                return Err(FileError::InvalidState);
            }
            Ok(CommitEcho {
                transfer_id: manifest.transfer_id,
                manifest_id: manifest.manifest_id,
                final_digest,
                route_epoch: epoch,
            })
        }
        _ => Err(FileError::InvalidState),
    }
}

pub async fn send_file_transfer(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    control
        .send(&Message::Offer(Offer {
            transfer_id: manifest.transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            count: manifest.entries.len() as u32,
            total_bytes: manifest.total_bytes,
            block_bytes: manifest.block_bytes,
        }))
        .await
        .map_err(map_control)?;

    let entries = wire_entries(manifest);
    let chunks: Vec<&[WireEntry]> = entries.chunks(MANIFEST_PAGE_ENTRIES).collect();
    let page_count = chunks.len();
    for (i, chunk) in chunks.iter().enumerate() {
        control
            .send(&Message::Manifest(Manifest {
                transfer_id: manifest.transfer_id.to_vec(),
                page: i as u32,
                entries: chunk.to_vec(),
                last: u32::from(i + 1 == page_count),
            }))
            .await
            .map_err(map_control)?;
    }
    let accept = match receive_control(control).await? {
        Message::Accept(a) => a,
        _ => return Err(FileError::InvalidState),
    };
    let (epoch, ticket) = validate_accept(&accept, manifest)?;

    let mut data = DataChannel::connect(
        data_addr,
        sender_identity,
        Some(expected_receiver_pin),
        revoked,
    )
    .await?;
    data.send_open_id(manifest.transfer_id, epoch, &ticket)
        .await?;
    let final_digest = source_final_digest(manifest, source_dir)?;
    for entry in manifest.entries.iter().filter(|e| e.kind == 1) {
        send_source_range(&mut data, manifest, source_dir, entry, 0, entry.size).await?;
    }
    data.send_data_end_id(manifest.transfer_id, epoch).await?;
    drop(data);

    let ready = match receive_control(control).await? {
        Message::DataReady(m) => m,
        _ => return Err(FileError::InvalidState),
    };
    if ready.transfer_id.as_slice() != manifest.transfer_id.as_slice() || ready.route_epoch != epoch
    {
        return Err(FileError::StaleEpoch);
    }
    finish_commit(control, manifest, epoch, final_digest).await
}

#[allow(clippy::too_many_arguments)]
pub async fn resume_file_transfer(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let mut resume_id = [0u8; 16];
    getrandom::fill(&mut resume_id).map_err(|e| FileError::Io(e.to_string()))?;
    if resume_id.iter().all(|b| *b == 0) {
        resume_id[0] = 1;
    }
    control
        .send(&Message::Resume(Resume {
            transfer_id: manifest.transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            last_epoch,
            resume_id: resume_id.to_vec(),
        }))
        .await
        .map_err(map_control)?;

    let mut ranges: Vec<(u32, u64, u64)> = Vec::new();
    loop {
        let state = match receive_control(control).await? {
            Message::ResumeState(s) => s,
            _ => return Err(FileError::InvalidState),
        };
        if state.transfer_id.as_slice() != manifest.transfer_id.as_slice()
            || state.resume_id.as_slice() != resume_id.as_slice()
        {
            return Err(FileError::InvalidState);
        }
        if state.last == 1 {
            if state.file_id == 0 && state.start == 0 && state.end == 0 {
                break;
            }
            return Err(FileError::InvalidState);
        }
        ranges.push((state.file_id, state.start, state.end));
    }
    let accept = match receive_control(control).await? {
        Message::Accept(a) => a,
        _ => return Err(FileError::InvalidState),
    };
    let (epoch, ticket) = validate_accept(&accept, manifest)?;
    let mut data = DataChannel::connect(
        data_addr,
        sender_identity,
        Some(expected_receiver_pin),
        revoked,
    )
    .await?;
    data.send_open_id(manifest.transfer_id, epoch, &ticket)
        .await?;
    for (file_id, start, end) in ranges {
        let entry = manifest
            .entries
            .iter()
            .find(|e| e.file_id == file_id && e.kind == 1)
            .ok_or(FileError::BadBlock("unknown resume file"))?;
        send_source_range(&mut data, manifest, source_dir, entry, start, end).await?;
    }
    data.send_data_end_id(manifest.transfer_id, epoch).await?;
    drop(data);

    let ready = match receive_control(control).await? {
        Message::DataReady(m) => m,
        _ => return Err(FileError::InvalidState),
    };
    if ready.transfer_id.as_slice() != manifest.transfer_id.as_slice() || ready.route_epoch != epoch
    {
        return Err(FileError::StaleEpoch);
    }
    let final_digest = source_final_digest(manifest, source_dir)?;
    finish_commit(control, manifest, epoch, final_digest).await
}

fn status_state_message(transfer_id: [u8; 16], status: &crate::files::TransferStatus) -> Message {
    Message::State(State {
        transfer_id: transfer_id.to_vec(),
        state: status.state.as_str().to_string(),
        route_epoch: status.epoch,
        reason: None,
        failed_file_id: None,
    })
}

async fn reply_status(
    control: &mut BusinessConnection,
    mgr: &FileManager,
    key: &TransferKey,
    manifest_id: [u8; 32],
) -> Result<(), FileError> {
    let st = mgr.status(key)?;
    if st.state == TransferState::Saved {
        let fd = st.final_digest.ok_or(FileError::InvalidState)?;
        control
            .send(&Message::Saved(Commit {
                transfer_id: key.transfer_id.to_vec(),
                manifest_id: manifest_id.to_vec(),
                final_digest: fd.to_vec(),
                route_epoch: st.epoch,
            }))
            .await
            .map_err(map_control)?;
    } else {
        control
            .send(&status_state_message(key.transfer_id, &st))
            .await
            .map_err(map_control)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer(
    control: &mut BusinessConnection,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let offer = match receive_control(control).await? {
        Message::Offer(o) => o,
        _ => return Err(FileError::InvalidState),
    };
    let transfer_id = to16(&offer.transfer_id)?;
    let offered_manifest_id = to32(&offer.manifest_id)?;
    if offer.block_bytes == 0 {
        return Err(FileError::InvalidManifest("zero block size"));
    }
    let mut wire: Vec<WireEntry> = Vec::new();
    let mut expected_page = 0u32;
    loop {
        let manifest = match receive_control(control).await? {
            Message::Manifest(m) => m,
            _ => return Err(FileError::InvalidState),
        };
        if manifest.transfer_id.as_slice() != transfer_id.as_slice()
            || manifest.page != expected_page
            || manifest.entries.is_empty()
        {
            return Err(FileError::InvalidState);
        }
        wire.extend(manifest.entries);
        expected_page += 1;
        if manifest.last == 1 {
            break;
        }
    }
    if wire.len() as u32 != offer.count {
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
        return Err(FileError::InvalidManifest("manifest digest mismatch"));
    }
    let origin = {
        let hello = control.peer_hello();
        Subject::new(to16(&hello.domain_id)?, to16(&hello.peer_id)?)
    };
    let key = TransferKey::new(local, origin, receiver_identity.endpoint_id(), transfer_id);
    mgr.create_offer(&key, &manifest, now_ms)?;
    mgr.accept(&key, now_ms)?;
    let mut epoch = mgr.status(&key)?.epoch;
    let ticket = mgr.ticket(&key)?;
    control
        .send(&Message::Accept(Accept {
            transfer_id: transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            route_epoch: epoch,
            ticket: ticket.to_vec(),
        }))
        .await
        .map_err(map_control)?;

    let saved: CommitEcho = 'outer: loop {
        let mut data = DataChannel::accept(
            data_listener,
            receiver_identity,
            expected_sender_pin,
            revoked,
        )
        .await?;
        data.receive_open(mgr, &key, now_ms).await?;
        let mut completed = false;
        loop {
            match data.receive_and_apply(mgr, &key, epoch).await {
                Ok(DataOutcome::Block) => {}
                Ok(DataOutcome::End) => {
                    completed = true;
                    break;
                }
                Err(_) => {
                    let _ = mgr.pause_on_disconnect(&key);
                    break;
                }
            }
        }
        drop(data);

        if completed {
            control
                .send(&Message::DataReady(DataMark {
                    transfer_id: transfer_id.to_vec(),
                    route_epoch: epoch,
                }))
                .await
                .map_err(map_control)?;
            loop {
                match receive_control(control).await? {
                    Message::Commit(c) => {
                        if c.transfer_id.as_slice() != transfer_id.as_slice()
                            || c.manifest_id.as_slice() != manifest.manifest_id.as_slice()
                            || c.route_epoch != epoch
                        {
                            return Err(FileError::InvalidState);
                        }
                        let final_digest = to32(&c.final_digest)?;
                        mgr.commit_prepare(&key, final_digest)?;
                        mgr.publish_rename(&key)?;
                        let saved = mgr.commit_finish(&key)?;
                        control
                            .send(&Message::Saved(Commit {
                                transfer_id: saved.transfer_id.to_vec(),
                                manifest_id: saved.manifest_id.to_vec(),
                                final_digest: saved.final_digest.to_vec(),
                                route_epoch: saved.route_epoch,
                            }))
                            .await
                            .map_err(map_control)?;
                        break 'outer saved;
                    }
                    Message::Status(s) if s.transfer_id.as_slice() == transfer_id.as_slice() => {
                        reply_status(control, mgr, &key, manifest.manifest_id).await?;
                    }
                    Message::Cancel(c) if c.transfer_id.as_slice() == transfer_id.as_slice() => {
                        let st = mgr.cancel(&key)?;
                        control
                            .send(&status_state_message(transfer_id, &st))
                            .await
                            .map_err(map_control)?;
                        return Err(FileError::InvalidState);
                    }
                    _ => return Err(FileError::InvalidState),
                }
            }
        }

        // Paused after data disconnect: wait for RESUME / STATUS / CANCEL.
        loop {
            match receive_control(control).await? {
                Message::Resume(r) => {
                    if r.transfer_id.as_slice() != transfer_id.as_slice()
                        || r.manifest_id.as_slice() != manifest.manifest_id.as_slice()
                    {
                        return Err(FileError::InvalidState);
                    }
                    let resume_id = to16(&r.resume_id)?;
                    match mgr.resume(&key, resume_id, r.last_epoch) {
                        Ok(info) => {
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
                                    .await
                                    .map_err(map_control)?;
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
                                .await
                                .map_err(map_control)?;
                            mgr.accept_resume(&key)?;
                            epoch = mgr.status(&key)?.epoch;
                            let ticket = mgr.ticket(&key)?;
                            control
                                .send(&Message::Accept(Accept {
                                    transfer_id: transfer_id.to_vec(),
                                    manifest_id: manifest.manifest_id.to_vec(),
                                    route_epoch: epoch,
                                    ticket: ticket.to_vec(),
                                }))
                                .await
                                .map_err(map_control)?;
                            continue 'outer;
                        }
                        Err(e) => {
                            let st = mgr.status(&key)?;
                            control
                                .send(&Message::State(State {
                                    transfer_id: transfer_id.to_vec(),
                                    state: st.state.as_str().to_string(),
                                    route_epoch: st.epoch,
                                    reason: Some(e.to_string()),
                                    failed_file_id: None,
                                }))
                                .await
                                .map_err(map_control)?;
                        }
                    }
                }
                Message::Status(s) if s.transfer_id.as_slice() == transfer_id.as_slice() => {
                    reply_status(control, mgr, &key, manifest.manifest_id).await?;
                }
                Message::Cancel(c) if c.transfer_id.as_slice() == transfer_id.as_slice() => {
                    let st = mgr.cancel(&key)?;
                    control
                        .send(&status_state_message(transfer_id, &st))
                        .await
                        .map_err(map_control)?;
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
                let st = mgr.status(&key)?;
                control
                    .send(&status_state_message(transfer_id, &st))
                    .await
                    .map_err(map_control)?;
            }
            Err(_) => return Ok(saved),
        }
    }
}
