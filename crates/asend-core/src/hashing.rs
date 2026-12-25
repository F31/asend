use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use asend_kernel::FileError;

const HASH_CHUNK: usize = 64 * 1024;

pub fn blake3_file(path: &Path) -> Result<(u64, [u8; 32]), FileError> {
    let cancel = AtomicBool::new(false);
    blake3_file_cancellable(path, &cancel)
}

pub fn blake3_file_cancellable(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<(u64, [u8; 32]), FileError> {
    let mut file = File::open(path).map_err(|e| FileError::Io(e.to_string()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; HASH_CHUNK];
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(FileError::CheckCancelled);
        }
        let read = file
            .read(&mut buffer)
            .map_err(|e| FileError::Io(e.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(FileError::CheckCancelled);
    }
    Ok((total, *hasher.finalize().as_bytes()))
}
