use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::hashing::blake3_file_cancellable;

use asend_kernel::{blake3_32, compute_final_digest, FileError, FileManifest, ManifestEntry};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn staging_root(root: &Path, transfer_id: &[u8; 16]) -> PathBuf {
    root.join("staging").join(hex(transfer_id))
}

pub fn output_root(root: &Path) -> PathBuf {
    root.join("output")
}

pub fn ensure_root(root: &Path) -> Result<(), FileError> {
    fs::create_dir_all(root.join("staging")).map_err(|e| FileError::Io(e.to_string()))?;
    fs::create_dir_all(root.join("output")).map_err(|e| FileError::Io(e.to_string()))?;
    Ok(())
}

pub fn ensure_parent(path: &Path) -> Result<(), FileError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
        }
    }
    Ok(())
}

pub fn prepare_staging_files(staging: &Path, entries: &[ManifestEntry]) -> Result<(), FileError> {
    for entry in entries {
        let path = staging.join(&entry.path);
        if entry.kind == 2 {
            fs::create_dir_all(&path).map_err(|e| FileError::Io(e.to_string()))?;
        } else if entry.size == 0 {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
            }
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(&path)
                .map_err(|e| FileError::Io(e.to_string()))?;
        }
    }
    Ok(())
}

pub fn read_existing_block(path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, FileError> {
    let mut buf = vec![0u8; len];
    let mut f = fs::File::open(path).map_err(|e| FileError::Io(e.to_string()))?;
    f.seek(SeekFrom::Start(offset))
        .map_err(|e| FileError::Io(e.to_string()))?;
    f.read_exact(&mut buf)
        .map_err(|e| FileError::Io(e.to_string()))?;
    Ok(buf)
}

pub fn write_block_file(
    staging: &Path,
    entry_path: &str,
    offset: u64,
    data: &[u8],
) -> Result<(), FileError> {
    let path = staging.join(entry_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
    }
    let mut f = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| FileError::Io(e.to_string()))?;
    f.seek(SeekFrom::Start(offset))
        .map_err(|e| FileError::Io(e.to_string()))?;
    f.write_all(data)
        .map_err(|e| FileError::Io(e.to_string()))?;
    f.sync_data().map_err(|e| FileError::Io(e.to_string()))?;
    Ok(())
}

pub fn publish_staged(
    root: &Path,
    transfer_id: &[u8; 16],
    manifest: &FileManifest,
) -> Result<(), FileError> {
    let top = manifest.entries.first().ok_or(FileError::InvalidState)?;
    let staging_top = staging_root(root, transfer_id).join(&top.path);
    let output_top = output_root(root).join(&top.path);
    if output_top.exists() {
        return Err(FileError::TargetExists);
    }
    if let Some(parent) = output_top.parent() {
        fs::create_dir_all(parent).map_err(|e| FileError::Io(e.to_string()))?;
    }
    fs::rename(&staging_top, &output_top).map_err(|e| FileError::Io(e.to_string()))?;
    Ok(())
}

pub fn staging_top_exists(root: &Path, transfer_id: &[u8; 16], manifest: &FileManifest) -> bool {
    manifest
        .entries
        .first()
        .is_some_and(|top| staging_root(root, transfer_id).join(&top.path).exists())
}

pub fn output_top_exists(root: &Path, manifest: &FileManifest) -> bool {
    manifest
        .entries
        .first()
        .is_some_and(|top| output_root(root).join(&top.path).exists())
}

pub fn staged_final_digest(root: &Path, manifest: &FileManifest) -> Result<[u8; 32], FileError> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    staged_final_digest_cancellable(root, manifest, &cancel)
}

pub fn staged_final_digest_cancellable(
    root: &Path,
    manifest: &FileManifest,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<[u8; 32], FileError> {
    let staging = root.join("staging").join(hex(&manifest.transfer_id));
    let mut digests = Vec::new();
    for entry in manifest.regular_entries() {
        let path = staging.join(&entry.path);
        let digest = match blake3_file_cancellable(&path, cancel) {
            Ok((size, digest)) if size == entry.size => digest,
            Ok(_) => return Err(FileError::MissingBlock),
            Err(FileError::CheckCancelled) => return Err(FileError::CheckCancelled),
            Err(_) if entry.size == 0 => blake3_32(&[]),
            Err(_) => return Err(FileError::MissingBlock),
        };
        digests.push(digest);
    }
    Ok(compute_final_digest(&manifest.manifest_id, &digests))
}
