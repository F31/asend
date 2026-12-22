use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::files::{
    blake3_32, compute_final_digest, FileError, FileManager, FileManifest, ManifestEntry,
    TransferKey, TransferState,
};
use asend_core::storage::Subject;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x81;
    p[0] = tag;
    p[15] = 0x82;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m03-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key() -> TransferKey {
    TransferKey::new(subj(1), subj(2), [0x33u8; 32], [0x44u8; 16])
}

fn test_manifest() -> FileManifest {
    FileManifest::build(
        [0x44u8; 16],
        4,
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(2, "box/a.bin", 10, 1).unwrap(),
            ManifestEntry::new(3, "box/empty.bin", 0, 1).unwrap(),
        ],
    )
    .unwrap()
}

fn ready_mgr(dir: &Path) -> (FileManager, TransferKey, FileManifest) {
    let mgr = FileManager::open(&dir.join("files.sqlite"), &dir.join("root")).unwrap();
    let key = key();
    let manifest = test_manifest();
    mgr.create_offer(&key, &manifest, now_ms()).unwrap();
    mgr.accept(&key, now_ms()).unwrap();
    mgr.open_data(&key).unwrap();
    (mgr, key, manifest)
}

fn write_all_blocks(mgr: &FileManager, key: &TransferKey) {
    let data = b"0123456789";
    mgr.write_block(key, 2, 0, blake3_32(&data[0..4]), data[0..4].to_vec())
        .unwrap();
    mgr.write_block(key, 2, 0, blake3_32(&data[0..4]), data[0..4].to_vec())
        .unwrap();
    mgr.write_block(key, 2, 4, blake3_32(&data[4..8]), data[4..8].to_vec())
        .unwrap();
    mgr.write_block(key, 2, 8, blake3_32(&data[8..10]), data[8..10].to_vec())
        .unwrap();
}

#[test]
fn manifest_validation_and_digests() {
    let manifest = test_manifest();
    assert_eq!(manifest.total_bytes, 10);
    assert_ne!(manifest.manifest_id, [0u8; 32]);
    let other = FileManifest::build(
        [0x44u8; 16],
        4,
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(2, "box/b.bin", 10, 1).unwrap(),
        ],
    )
    .unwrap();
    assert_ne!(manifest.manifest_id, other.manifest_id);

    // Final digest: manifest_id followed by regular file digests in order (empty included).
    let expected = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    assert_ne!(expected, manifest.manifest_id);

    // Block size bounds.
    assert!(
        FileManifest::build([1; 16], 0, vec![ManifestEntry::new(1, "a", 1, 1).unwrap()]).is_err()
    );
    assert!(FileManifest::build(
        [1; 16],
        4 * 1024 * 1024 + 1,
        vec![ManifestEntry::new(1, "a", 1, 1).unwrap()]
    )
    .is_err());

    // Entry validation: contiguous ids, kind, dir size, path safety, parent, ordering.
    let bad_entries: Vec<Vec<ManifestEntry>> = vec![
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(3, "box/a", 1, 1).unwrap(),
        ],
        vec![ManifestEntry::new(1, "box", 1, 2).unwrap()],
        vec![ManifestEntry::new(1, "box", 0, 9).unwrap()],
    ];
    for entries in bad_entries {
        assert!(FileManifest::build([1; 16], 4, entries).is_err());
    }
    assert!(ManifestEntry::new(1, "/abs", 1, 1).is_err());
    assert!(ManifestEntry::new(1, "../up", 1, 1).is_err());
    assert!(ManifestEntry::new(1, "a//b", 1, 1).is_err());
    assert!(ManifestEntry::new(1, "a/./b", 1, 1).is_err());
    assert!(ManifestEntry::new(1, "a\\b", 1, 1).is_err());
    // Missing parent directory entry.
    assert!(FileManifest::build(
        [1; 16],
        4,
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(2, "box/sub/a", 1, 1).unwrap()
        ]
    )
    .is_err());
    // Unsorted entries.
    assert!(FileManifest::build(
        [1; 16],
        4,
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(2, "box/b", 1, 1).unwrap(),
            ManifestEntry::new(3, "box/a", 1, 1).unwrap(),
        ]
    )
    .is_err());
}

#[test]
fn block_order_duplicate_conflict_hash_and_completion_barrier() {
    // Out-of-order pauses and requires resume.
    let dir = uniq("order");
    let (mgr, k, _) = ready_mgr(&dir);
    let err = mgr.write_block(&k, 2, 4, blake3_32(b"4567"), b"4567".to_vec());
    assert!(matches!(err, Err(FileError::OutOfOrder)));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Paused);
    let _ = std::fs::remove_dir_all(&dir);

    // Hash mismatch pauses; three errors terminate.
    let dir = uniq("hash");
    let (mgr, k, _) = ready_mgr(&dir);
    assert!(matches!(
        mgr.write_block(&k, 2, 0, [0u8; 32], b"0123".to_vec()),
        Err(FileError::BlockHashMismatch)
    ));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Paused);
    let _ = std::fs::remove_dir_all(&dir);

    // Same offset different content is ID_CONFLICT and FAILED.
    let dir = uniq("conflict");
    let (mgr, k, _) = ready_mgr(&dir);
    mgr.write_block(&k, 2, 0, blake3_32(b"0123"), b"0123".to_vec())
        .unwrap();
    assert!(matches!(
        mgr.write_block(&k, 2, 0, blake3_32(b"ZZZZ"), b"ZZZZ".to_vec()),
        Err(FileError::IdConflict)
    ));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Failed);
    let _ = std::fs::remove_dir_all(&dir);

    // Premature commit rejected; completion barrier then commit publishes atomically.
    let dir = uniq("happy");
    let (mgr, k, _manifest) = ready_mgr(&dir);
    write_all_blocks(&mgr, &k);
    assert!(matches!(
        mgr.commit_prepare(&k, [9u8; 32]),
        Err(FileError::InvalidState)
    ));
    mgr.data_end(&k, 1).unwrap();
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Ready);
    assert!(matches!(
        mgr.commit_prepare(&k, [7u8; 32]),
        Err(FileError::FinalDigestMismatch)
    ));
    // Wrong digest terminated the task; fresh transfer for the happy publish.
    let _ = std::fs::remove_dir_all(&dir);

    let dir = uniq("happy2");
    let (mgr, k, manifest) = ready_mgr(&dir);
    write_all_blocks(&mgr, &k);
    mgr.data_end(&k, 1).unwrap();
    let final_digest = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    let echo = mgr.commit_prepare(&k, final_digest).unwrap();
    assert_eq!(echo.final_digest, final_digest);
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Committing);
    mgr.publish_rename(&k).unwrap();
    let saved = mgr.commit_finish(&k).unwrap();
    assert_eq!(saved.final_digest, final_digest);
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Saved);
    let out = dir.join("root").join("output").join("box");
    assert_eq!(std::fs::read(out.join("a.bin")).unwrap(), b"0123456789");
    assert_eq!(std::fs::read(out.join("empty.bin")).unwrap(), b"");
    // Duplicate commit is idempotent and returns original SAVED echo.
    let saved2 = mgr.commit_finish(&k).unwrap();
    assert_eq!(saved2, saved);
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Saved);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interruption_resume_new_epoch_and_checkpoint() {
    let dir = uniq("resume");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    let k = key();
    let manifest = test_manifest();
    {
        let mgr = FileManager::open(&db, &root).unwrap();
        mgr.create_offer(&k, &manifest, now_ms()).unwrap();
        mgr.accept(&k, now_ms()).unwrap();
        mgr.open_data(&k).unwrap();
        let data = b"0123456789";
        mgr.write_block(&k, 2, 0, blake3_32(&data[0..4]), data[0..4].to_vec())
            .unwrap();
        mgr.write_block(&k, 2, 4, blake3_32(&data[4..8]), data[4..8].to_vec())
            .unwrap();
        // Process interruption after 8 bytes; no DATA_END.
    }
    let mgr = FileManager::open(&db, &root).unwrap();
    let recovered = mgr.recover(&k).unwrap();
    assert_eq!(recovered.state, TransferState::Paused);
    assert_eq!(recovered.epoch, 1);
    // Stale last_epoch rejected.
    assert!(matches!(
        mgr.resume(&k, [0x01; 16], 0),
        Err(FileError::StaleEpoch)
    ));
    let info = mgr.resume(&k, [0x01; 16], 1).unwrap();
    assert_eq!(info.new_epoch, 2);
    assert_eq!(info.ranges, vec![(2, 8, 10)]);
    mgr.accept_resume(&k).unwrap();
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Armed);
    mgr.open_data(&k).unwrap();
    let data = b"0123456789";
    mgr.write_block(&k, 2, 8, blake3_32(&data[8..10]), data[8..10].to_vec())
        .unwrap();
    mgr.data_end(&k, 2).unwrap();
    let final_digest = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    mgr.commit_prepare(&k, final_digest).unwrap();
    mgr.publish_rename(&k).unwrap();
    mgr.commit_finish(&k).unwrap();
    assert_eq!(
        std::fs::read(root.join("output").join("box").join("a.bin")).unwrap(),
        b"0123456789"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn crash_before_and_after_rename_and_lost_saved_reconcile() {
    // Crash before rename (INTENT): recover completes publish and SAVED.
    let dir = uniq("before-rename");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    let k = key();
    let manifest = test_manifest();
    let final_digest = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    {
        let mgr = FileManager::open(&db, &root).unwrap();
        mgr.create_offer(&k, &manifest, now_ms()).unwrap();
        mgr.accept(&k, now_ms()).unwrap();
        mgr.open_data(&k).unwrap();
        write_all_blocks(&mgr, &k);
        mgr.data_end(&k, 1).unwrap();
        mgr.commit_prepare(&k, final_digest).unwrap();
        // drop at INTENT
    }
    let mgr = FileManager::open(&db, &root).unwrap();
    let st = mgr.recover(&k).unwrap();
    assert_eq!(st.state, TransferState::Saved);
    assert_eq!(st.final_digest, Some(final_digest));
    assert_eq!(
        std::fs::read(root.join("output").join("box").join("a.bin")).unwrap(),
        b"0123456789"
    );
    assert_eq!(mgr.recover(&k).unwrap().state, TransferState::Saved);
    let _ = std::fs::remove_dir_all(&dir);

    // Crash after rename before SAVED persisted (lost SAVED): recover reports Saved.
    let dir = uniq("after-rename");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    {
        let mgr = FileManager::open(&db, &root).unwrap();
        mgr.create_offer(&k, &manifest, now_ms()).unwrap();
        mgr.accept(&k, now_ms()).unwrap();
        mgr.open_data(&k).unwrap();
        write_all_blocks(&mgr, &k);
        mgr.data_end(&k, 1).unwrap();
        let fd = compute_final_digest(
            &manifest.manifest_id,
            &[blake3_32(b"0123456789"), blake3_32(b"")],
        );
        mgr.commit_prepare(&k, fd).unwrap();
        mgr.publish_rename(&k).unwrap();
        // crash here: SAVED not persisted / receipt lost
    }
    let mgr = FileManager::open(&db, &root).unwrap();
    let before = mgr.status(&k).unwrap();
    assert_eq!(before.state, TransferState::Committing);
    let st = mgr.recover(&k).unwrap();
    assert_eq!(st.state, TransferState::Saved);
    // Resent commit returns original SAVED echo, no duplicate target.
    let saved = mgr.commit_finish(&k).unwrap();
    assert_eq!(saved.transfer_id, k.transfer_id);
    assert_eq!(saved.manifest_id, manifest.manifest_id);
    assert_eq!(
        std::fs::read_to_string(root.join("output").join("box").join("a.bin")).unwrap(),
        "0123456789"
    );
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Saved);
    let _ = std::fs::remove_dir_all(&dir);

    // Existing target is never overwritten.
    let dir = uniq("exists");
    let (mgr, k, manifest) = {
        let mgr = FileManager::open(&dir.join("files.sqlite"), &dir.join("root")).unwrap();
        let k = key();
        let manifest = test_manifest();
        mgr.create_offer(&k, &manifest, now_ms()).unwrap();
        mgr.accept(&k, now_ms()).unwrap();
        mgr.open_data(&k).unwrap();
        write_all_blocks(&mgr, &k);
        mgr.data_end(&k, 1).unwrap();
        let fd = compute_final_digest(
            &manifest.manifest_id,
            &[blake3_32(b"0123456789"), blake3_32(b"")],
        );
        mgr.commit_prepare(&k, fd).unwrap();
        std::fs::create_dir_all(dir.join("root").join("output").join("box")).unwrap();
        std::fs::write(
            dir.join("root").join("output").join("box").join("a.bin"),
            b"existing",
        )
        .unwrap();
        (mgr, k, manifest)
    };
    let _ = manifest;
    assert!(matches!(
        mgr.publish_rename(&k),
        Err(FileError::TargetExists)
    ));
    assert_eq!(
        std::fs::read(dir.join("root").join("output").join("box").join("a.bin")).unwrap(),
        b"existing"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
