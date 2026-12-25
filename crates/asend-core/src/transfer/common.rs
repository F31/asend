use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::connection_io::ConnectionIo;
use crate::hashing::blake3_file;
use asend_kernel::config::{
    DEFAULT_CHECK_TIMEOUT, DEFAULT_COMMITTING_TIMEOUT, DEFAULT_CONFIRM_TIMEOUT,
    DEFAULT_MANIFEST_PAGE_TIMEOUT, DEFAULT_PROGRESS_TIMEOUT, DEFAULT_READY_TIMEOUT,
    MANIFEST_PAGE_ENTRIES,
};
use asend_kernel::{compute_final_digest, FileError, FileManifest};
use asend_protocol::{
    encode_message_with_limit, Accept, Entry as WireEntry, Manifest, Message, State,
    MAX_CONTROL_FRAME,
};

pub(super) fn current_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy)]
pub struct TransferTimeouts {
    pub manifest_page: Duration,
    pub progress: Duration,
    pub ready: Duration,
    pub check: Duration,
    pub committing: Duration,
    pub confirm: Duration,
}

impl Default for TransferTimeouts {
    fn default() -> Self {
        Self {
            manifest_page: DEFAULT_MANIFEST_PAGE_TIMEOUT,
            progress: DEFAULT_PROGRESS_TIMEOUT,
            ready: DEFAULT_READY_TIMEOUT,
            check: DEFAULT_CHECK_TIMEOUT,
            committing: DEFAULT_COMMITTING_TIMEOUT,
            confirm: DEFAULT_CONFIRM_TIMEOUT,
        }
    }
}

pub(super) fn to16(bytes: &[u8]) -> Result<[u8; 16], FileError> {
    bytes
        .try_into()
        .map_err(|_| FileError::InvalidManifest("expected 16 bytes"))
}

pub(super) fn to32(bytes: &[u8]) -> Result<[u8; 32], FileError> {
    bytes
        .try_into()
        .map_err(|_| FileError::InvalidManifest("expected 32 bytes"))
}

fn manifest_page_len(transfer_id: &[u8; 16], entries: &[WireEntry]) -> Result<usize, FileError> {
    let message = Message::Manifest(Manifest {
        transfer_id: transfer_id.to_vec(),
        page: 0,
        entries: entries.to_vec(),
        last: 0,
    });
    encode_message_with_limit(&message, u32::MAX)
        .map(|frame| frame.len())
        .map_err(|_| FileError::InvalidManifest("manifest page encode"))
}

pub(super) fn manifest_pages(manifest: &FileManifest) -> Result<Vec<Vec<WireEntry>>, FileError> {
    let limit = MAX_CONTROL_FRAME as usize;
    let mut pages = Vec::new();
    let mut current = Vec::new();
    for entry in wire_entries(manifest) {
        current.push(entry);
        if current.len() > MANIFEST_PAGE_ENTRIES
            || manifest_page_len(&manifest.transfer_id, &current)? > limit
        {
            if current.len() == 1 {
                return Err(FileError::InvalidManifest("manifest entry too large"));
            }
            let last = current.pop().expect("page has trailing entry");
            pages.push(std::mem::replace(&mut current, vec![last]));
        }
    }
    if !current.is_empty() {
        pages.push(current);
    }
    Ok(pages)
}

pub(super) fn wire_entries(manifest: &FileManifest) -> Vec<WireEntry> {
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

pub(super) async fn receive_control(control: &mut ConnectionIo<'_>) -> Result<Message, FileError> {
    control.receive().await
}

pub(super) fn source_final_digest(
    manifest: &FileManifest,
    source_dir: &Path,
) -> Result<[u8; 32], FileError> {
    let mut digests = Vec::new();
    for entry in manifest.entries.iter().filter(|e| e.kind == 1) {
        let (size, digest) = blake3_file(&source_dir.join(&entry.path))?;
        if size != entry.size {
            return Err(FileError::SourceChanged);
        }
        digests.push(digest);
    }
    Ok(compute_final_digest(&manifest.manifest_id, &digests))
}

pub(super) fn validate_accept(
    accept: &Accept,
    manifest: &FileManifest,
) -> Result<(u64, [u8; 32]), FileError> {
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

pub(super) fn status_state_message(
    transfer_id: [u8; 16],
    status: &asend_kernel::TransferStatus,
) -> Message {
    Message::State(State {
        transfer_id: transfer_id.to_vec(),
        state: status.state.as_str().to_string(),
        route_epoch: status.epoch,
        reason: None,
        failed_file_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use asend_kernel::{FileManifest, ManifestEntry};
    use asend_protocol::{encode_message_with_limit, Manifest, MAX_CONTROL_FRAME};

    #[test]
    fn manifest_pages_respect_byte_budget_and_flatten() {
        let root = "r".repeat(2000);
        let mut entries = vec![ManifestEntry::new(1, &root, 0, 2).unwrap()];
        for i in 0..40u32 {
            entries.push(ManifestEntry::new(2 + i, &format!("{root}/dir{i:02}"), 0, 2).unwrap());
        }
        let manifest = FileManifest::build([0x11; 16], 4096, entries).unwrap();
        let pages = manifest_pages(&manifest).unwrap();
        assert!(pages.len() > 1);
        let flat: Vec<_> = pages.iter().flatten().cloned().collect();
        assert_eq!(flat, wire_entries(&manifest));
        for page in &pages {
            assert!(!page.is_empty());
            assert!(page.len() <= MANIFEST_PAGE_ENTRIES);
            let frame = encode_message_with_limit(
                &Message::Manifest(Manifest {
                    transfer_id: [0x11; 16].to_vec(),
                    page: 0,
                    entries: page.clone(),
                    last: 0,
                }),
                u32::MAX,
            )
            .unwrap();
            assert!(frame.len() <= MAX_CONTROL_FRAME as usize);
        }
    }
}
