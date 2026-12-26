use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::Path;

use crate::connection_io::ConnectionIo;
use crate::data::DataChannel;
use crate::transfer::common::{
    manifest_pages, receive_control, source_final_digest, validate_accept, TransferTimeouts,
};
use asend_kernel::EndpointIdentity;
use asend_kernel::{blake3_32, CommitEcho, FileError, FileManifest, ManifestEntry};
use asend_protocol::{Cancel, Commit, DataMark, Manifest, Message, Offer, Resume};

async fn receive_control_timeout(
    control: &mut ConnectionIo<'_>,
    timeout: std::time::Duration,
    label: &str,
) -> Result<Message, FileError> {
    match tokio::time::timeout(timeout, receive_control(control)).await {
        Ok(result) => result,
        Err(_) => Err(FileError::Io(format!("{label} timeout"))),
    }
}

async fn send_source_range(
    control: &mut ConnectionIo<'_>,
    data: &mut DataChannel,
    manifest: &FileManifest,
    source_dir: &Path,
    entry: &ManifestEntry,
    start: u64,
    end: u64,
) -> Result<(), FileError> {
    let mut file =
        File::open(source_dir.join(&entry.path)).map_err(|e| FileError::Io(e.to_string()))?;
    let file_size = file
        .metadata()
        .map_err(|e| FileError::Io(e.to_string()))?
        .len();
    if file_size != entry.size
        || !start.is_multiple_of(u64::from(manifest.block_bytes))
        || end > entry.size
    {
        return Err(FileError::BadBlock("resume range invalid"));
    }
    let block = u64::from(manifest.block_bytes);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| FileError::Io(e.to_string()))?;
    let mut offset = start;
    while offset < end {
        let len = block.min(end - offset) as usize;
        let mut chunk = vec![0u8; len];
        file.read_exact(&mut chunk)
            .map_err(|e| FileError::Io(e.to_string()))?;
        control
            .send_data(
                data,
                Message::Block(asend_protocol::Block {
                    file_id: entry.file_id,
                    offset,
                    digest: blake3_32(&chunk).to_vec(),
                    data: chunk,
                }),
            )
            .await?;
        offset += len as u64;
    }
    Ok(())
}

async fn cancel_source_changed(
    control: &mut ConnectionIo<'_>,
    manifest: &FileManifest,
    epoch: u64,
) -> Result<CommitEcho, FileError> {
    let _ = control
        .send(&Message::Cancel(Cancel {
            transfer_id: manifest.transfer_id.to_vec(),
            route_epoch: epoch,
        }))
        .await;
    Err(FileError::SourceChanged)
}

async fn finish_commit(
    control: &mut ConnectionIo<'_>,
    manifest: &FileManifest,
    epoch: u64,
    final_digest: [u8; 32],
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    control
        .send(&Message::Commit(Commit {
            transfer_id: manifest.transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            final_digest: final_digest.to_vec(),
            route_epoch: epoch,
        }))
        .await?;
    match receive_control_timeout(control, timeouts.ready, "saved").await? {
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
#[allow(clippy::too_many_arguments)]
pub(super) async fn send_file_transfer_io(
    control: &mut ConnectionIo<'_>,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
    accepted_epoch: &mut Option<u64>,
) -> Result<CommitEcho, FileError> {
    control
        .send(&Message::Offer(Offer {
            transfer_id: manifest.transfer_id.to_vec(),
            manifest_id: manifest.manifest_id.to_vec(),
            count: manifest.entries.len() as u32,
            total_bytes: manifest.total_bytes,
            block_bytes: manifest.block_bytes,
        }))
        .await?;

    let pages = manifest_pages(manifest)?;
    let page_count = pages.len();
    for (i, entries) in pages.into_iter().enumerate() {
        control
            .send(&Message::Manifest(Manifest {
                transfer_id: manifest.transfer_id.to_vec(),
                page: i as u32,
                entries,
                last: u32::from(i + 1 == page_count),
            }))
            .await?;
    }
    let accept = match receive_control_timeout(control, timeouts.confirm, "accept").await? {
        Message::Accept(a) => a,
        Message::Reject(r) if r.transfer_id.as_slice() == manifest.transfer_id.as_slice() => {
            return Err(FileError::Rejected(r.code));
        }
        _ => return Err(FileError::InvalidState),
    };
    let (epoch, ticket) = validate_accept(&accept, manifest)?;
    *accepted_epoch = Some(epoch);

    let mut data = DataChannel::connect(
        data_addr,
        sender_identity,
        Some(expected_receiver_pin),
        revoked,
    )
    .await?;
    control
        .send_data(
            &mut data,
            Message::Open(asend_protocol::Open {
                transfer_id: manifest.transfer_id.to_vec(),
                route_epoch: epoch,
                ticket: ticket.to_vec(),
            }),
        )
        .await?;
    let final_digest = match source_final_digest(manifest, source_dir) {
        Ok(digest) => digest,
        Err(FileError::SourceChanged) => {
            return cancel_source_changed(control, manifest, epoch).await;
        }
        Err(error) => return Err(error),
    };
    for entry in manifest.entries.iter().filter(|e| e.kind == 1) {
        send_source_range(
            control, &mut data, manifest, source_dir, entry, 0, entry.size,
        )
        .await?;
    }
    control
        .send_data(
            &mut data,
            Message::DataEnd(DataMark {
                transfer_id: manifest.transfer_id.to_vec(),
                route_epoch: epoch,
            }),
        )
        .await?;
    drop(data);

    let ready = match receive_control_timeout(control, timeouts.ready, "ready").await? {
        Message::DataReady(m) => m,
        _ => return Err(FileError::InvalidState),
    };
    if ready.transfer_id.as_slice() != manifest.transfer_id.as_slice() || ready.route_epoch != epoch
    {
        return Err(FileError::StaleEpoch);
    }
    match source_final_digest(manifest, source_dir) {
        Ok(digest) if digest == final_digest => {}
        Ok(_) | Err(FileError::SourceChanged) => {
            return cancel_source_changed(control, manifest, epoch).await;
        }
        Err(error) => return Err(error),
    }
    finish_commit(control, manifest, epoch, final_digest, timeouts).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn resume_file_transfer_io(
    control: &mut ConnectionIo<'_>,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
    accepted_epoch: &mut Option<u64>,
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
        .await?;

    let mut ranges: Vec<(u32, u64, u64)> = Vec::new();
    let report_deadline = tokio::time::Instant::now() + timeouts.manifest_page;
    loop {
        let remaining = report_deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(FileError::Io("resume state timeout".into()));
        }
        let state = match receive_control_timeout(control, remaining, "resume state").await? {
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
    let accept =
        match receive_control_timeout(control, timeouts.manifest_page, "resume accept").await? {
            Message::Accept(a) => a,
            Message::Reject(r) if r.transfer_id.as_slice() == manifest.transfer_id.as_slice() => {
                return Err(FileError::Rejected(r.code));
            }
            _ => return Err(FileError::InvalidState),
        };
    let (epoch, ticket) = validate_accept(&accept, manifest)?;
    *accepted_epoch = Some(epoch);
    let final_digest = match source_final_digest(manifest, source_dir) {
        Ok(digest) => digest,
        Err(FileError::SourceChanged) => {
            return cancel_source_changed(control, manifest, epoch).await;
        }
        Err(error) => return Err(error),
    };
    let mut data = DataChannel::connect(
        data_addr,
        sender_identity,
        Some(expected_receiver_pin),
        revoked,
    )
    .await?;
    control
        .send_data(
            &mut data,
            Message::Open(asend_protocol::Open {
                transfer_id: manifest.transfer_id.to_vec(),
                route_epoch: epoch,
                ticket: ticket.to_vec(),
            }),
        )
        .await?;
    for (file_id, start, end) in ranges {
        let entry = manifest
            .entries
            .iter()
            .find(|e| e.file_id == file_id && e.kind == 1)
            .ok_or(FileError::BadBlock("unknown resume file"))?;
        send_source_range(control, &mut data, manifest, source_dir, entry, start, end).await?;
    }
    control
        .send_data(
            &mut data,
            Message::DataEnd(DataMark {
                transfer_id: manifest.transfer_id.to_vec(),
                route_epoch: epoch,
            }),
        )
        .await?;
    drop(data);

    let ready = match receive_control_timeout(control, timeouts.ready, "ready").await? {
        Message::DataReady(m) => m,
        _ => return Err(FileError::InvalidState),
    };
    if ready.transfer_id.as_slice() != manifest.transfer_id.as_slice() || ready.route_epoch != epoch
    {
        return Err(FileError::StaleEpoch);
    }
    match source_final_digest(manifest, source_dir) {
        Ok(digest) if digest == final_digest => {}
        Ok(_) | Err(FileError::SourceChanged) => {
            return cancel_source_changed(control, manifest, epoch).await;
        }
        Err(error) => return Err(error),
    }
    finish_commit(control, manifest, epoch, final_digest, timeouts).await
}
