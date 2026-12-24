use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::files::{blake3_32, FileError};
use asend_core::hashing::blake3_file;

fn temp_file(tag: &str, data: &[u8]) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04n-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("data.bin");
    std::fs::write(&path, data).unwrap();
    path
}

#[test]
fn streaming_digest_matches_memory_for_multi_chunk_and_empty_files() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let path = temp_file("digest", &data);
    let (size, digest) = blake3_file(&path).unwrap();
    assert_eq!(size, data.len() as u64);
    assert_eq!(digest, blake3_32(&data));

    let empty = temp_file("empty", &[]);
    let (size, digest) = blake3_file(&empty).unwrap();
    assert_eq!(size, 0);
    assert_eq!(digest, blake3_32(&[]));

    let missing = std::env::temp_dir().join(format!(
        "asend-m04n-missing-{}.bin",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(matches!(blake3_file(&missing), Err(FileError::Io(_))));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let _ = std::fs::remove_dir_all(empty.parent().unwrap());
}
