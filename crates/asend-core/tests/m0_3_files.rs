use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_kernel::{
    blake3_32, compute_final_digest, FileError, FileManifest, ManifestEntry, TransferKey,
    TransferState,
};
use asend_store_sqlite::FileManager;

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

#[test]
fn concurrent_resume_busy_and_same_id_replay() {
    let dir = uniq("resume-busy");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    let k = key();
    let manifest = test_manifest();
    let now = now_ms();
    {
        let mgr = FileManager::open(&db, &root).unwrap();
        mgr.create_offer(&k, &manifest, now).unwrap();
        mgr.accept(&k, now).unwrap();
        mgr.open_data(&k).unwrap();
        let data = b"0123456789";
        mgr.write_block(&k, 2, 0, blake3_32(&data[0..4]), data[0..4].to_vec())
            .unwrap();
        mgr.write_block(&k, 2, 4, blake3_32(&data[4..8]), data[4..8].to_vec())
            .unwrap();
    }
    let mgr = FileManager::open(&db, &root).unwrap();
    let recovered = mgr.recover(&k).unwrap();
    assert_eq!(recovered.state, TransferState::Paused);
    let id = [0x02; 16];
    let first = mgr.resume_at(&k, id, 1, now).unwrap();
    assert_eq!(first.new_epoch, 2);
    assert_eq!(first.ranges, vec![(2, 8, 10)]);
    assert!(matches!(
        mgr.resume_at(&k, [0x03; 16], 1, now),
        Err(FileError::Busy)
    ));
    assert!(matches!(
        mgr.resume_at(&k, id, 1, now),
        Err(FileError::Busy)
    ));
    mgr.accept_resume(&k).unwrap();
    let ticket = mgr.ticket(&k).unwrap();
    let replay = mgr.resume_at(&k, id, 1, now).unwrap();
    assert_eq!(replay, first);
    assert_eq!(mgr.ticket(&k).unwrap(), ticket);
    assert!(matches!(
        mgr.resume_at(&k, [0x03; 16], 1, now),
        Err(FileError::StaleEpoch)
    ));
    mgr.consume_ticket(&k, &ticket, 2, now).unwrap();
    assert!(matches!(
        mgr.resume_at(&k, id, 1, now),
        Err(FileError::InvalidState)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_stage_timeout_pauses_and_valid_check_computes_digest() {
    let dir = uniq("check-timeout");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    let tid = [0x48u8; 16];
    let key = TransferKey::new(subj(1), subj(2), [0x11; 32], tid);
    let content = b"0123";
    let manifest = FileManifest::build(
        tid,
        4,
        vec![ManifestEntry::new(1, "f.bin", content.len() as u64, 1).unwrap()],
    )
    .unwrap();
    {
        let mgr = FileManager::open(&db, &root).unwrap();
        mgr.create_offer(&key, &manifest, 1000).unwrap();
        mgr.accept(&key, 1000).unwrap();
        mgr.open_data(&key).unwrap();
        mgr.write_block(&key, 1, 0, blake3_32(content), content.to_vec())
            .unwrap();
        mgr.begin_check(&key, 1, 2000).unwrap();
        assert_eq!(mgr.status(&key).unwrap().state, TransferState::Check);
        assert!(matches!(
            mgr.complete_check(&key, 2000 + 60_001, std::time::Duration::from_secs(60)),
            Err(FileError::CheckTimeout)
        ));
        assert_eq!(mgr.status(&key).unwrap().state, TransferState::Paused);
    }

    let tid2 = [0x49u8; 16];
    let key2 = TransferKey::new(subj(1), subj(2), [0x11; 32], tid2);
    let manifest2 = FileManifest::build(
        tid2,
        4,
        vec![ManifestEntry::new(1, "f.bin", content.len() as u64, 1).unwrap()],
    )
    .unwrap();
    let mgr = FileManager::open(&dir.join("files2.sqlite"), &dir.join("root2")).unwrap();
    mgr.create_offer(&key2, &manifest2, 1000).unwrap();
    mgr.accept(&key2, 1000).unwrap();
    mgr.open_data(&key2).unwrap();
    mgr.write_block(&key2, 1, 0, blake3_32(content), content.to_vec())
        .unwrap();
    mgr.begin_check(&key2, 1, 2000).unwrap();
    let digest = mgr
        .complete_check(&key2, 3000, std::time::Duration::from_secs(60))
        .unwrap();
    assert_eq!(
        digest,
        compute_final_digest(&manifest2.manifest_id, &[blake3_32(content)])
    );
    assert_eq!(mgr.status(&key2).unwrap().state, TransferState::Ready);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn committing_local_phase_guards_skip_and_idempotent_finish() {
    let dir = uniq("commit-guard");
    let (mgr, k, manifest) = ready_mgr(&dir);
    write_all_blocks(&mgr, &k);
    mgr.data_end(&k, 1).unwrap();
    let final_digest = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    let prepared = mgr.commit_prepare(&k, final_digest).unwrap();
    assert_eq!(prepared.final_digest, final_digest);
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Committing);
    assert!(matches!(
        mgr.commit_finish(&k),
        Err(FileError::InvalidState)
    ));
    mgr.publish_rename(&k).unwrap();
    assert!(matches!(
        mgr.publish_rename(&k),
        Err(FileError::InvalidState)
    ));
    let saved = mgr.commit_finish(&k).unwrap();
    assert_eq!(saved.final_digest, final_digest);
    assert_eq!(mgr.commit_finish(&k).unwrap(), saved);
    assert!(matches!(
        mgr.publish_rename(&k),
        Err(FileError::InvalidState)
    ));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Saved);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn committing_timeout_fails_intent_and_keeps_published_recoverable() {
    let dir = uniq("commit-timeout-intent");
    let (mgr, k, manifest) = ready_mgr(&dir);
    write_all_blocks(&mgr, &k);
    mgr.data_end(&k, 1).unwrap();
    let fd = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    mgr.commit_prepare_at(&k, fd, 10_000).unwrap();
    assert!(matches!(
        mgr.publish_rename_at(&k, 10_000 + 60_001, std::time::Duration::from_secs(60)),
        Err(FileError::CommitTimeout)
    ));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Failed);
    let _ = std::fs::remove_dir_all(&dir);

    let dir = uniq("commit-timeout-published");
    let (mgr, k, manifest) = ready_mgr(&dir);
    write_all_blocks(&mgr, &k);
    mgr.data_end(&k, 1).unwrap();
    let fd = compute_final_digest(
        &manifest.manifest_id,
        &[blake3_32(b"0123456789"), blake3_32(b"")],
    );
    mgr.commit_prepare_at(&k, fd, 10_000).unwrap();
    mgr.publish_rename_at(&k, 11_000, std::time::Duration::from_secs(60))
        .unwrap();
    assert!(matches!(
        mgr.commit_finish_at(&k, 10_000 + 60_001, std::time::Duration::from_secs(60)),
        Err(FileError::CommitTimeout)
    ));
    assert_eq!(mgr.status(&k).unwrap().state, TransferState::Committing);
    assert_eq!(mgr.recover(&k).unwrap().state, TransferState::Saved);
    assert_eq!(mgr.commit_finish(&k).unwrap().final_digest, fd);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancellable_file_hash_stops_on_flag() {
    use asend_core::hashing::blake3_file_cancellable;
    use std::sync::atomic::AtomicBool;

    let dir = uniq("cancel-hash");
    let path = dir.join("f.bin");
    let content = vec![0x5au8; 1024 * 1024];
    std::fs::write(&path, &content).unwrap();
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        blake3_file_cancellable(&path, &cancelled),
        Err(FileError::CheckCancelled)
    ));
    let active = AtomicBool::new(false);
    let (size, digest) = blake3_file_cancellable(&path, &active).unwrap();
    assert_eq!(size, content.len() as u64);
    assert_eq!(digest, blake3_32(&content));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resume_replay_and_ticket_bind_original_control_identity() {
    let dir = uniq("control-bind");
    let root = dir.join("root");
    let db = dir.join("files.sqlite");
    let mgr = FileManager::open(&db, &root).unwrap();
    let local = Subject::new([1; 16], [2; 16]);
    let origin = Subject::new([3; 16], [4; 16]);
    let manifest = FileManifest::build(
        [0x51; 16],
        4096,
        vec![ManifestEntry::new(1, "a.bin", 10, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(local, origin, [9; 32], [0x51; 16]);
    let now = now_ms();
    let c1 = [0x11; 32];
    let c2 = [0x22; 32];
    mgr.create_offer(&key, &manifest, now).unwrap();
    mgr.accept_on(&key, now, c1).unwrap();
    mgr.open_data(&key).unwrap();
    let id = [0x44; 16];
    let first = mgr.resume_at_on(&key, id, 1, now, c1).unwrap();
    assert_eq!(first.new_epoch, 2);
    mgr.accept_resume_on(&key, now, c1).unwrap();
    let ticket = mgr.ticket(&key).unwrap();
    assert!(matches!(
        mgr.resume_at_on(&key, id, 1, now, c2),
        Err(FileError::InvalidState)
    ));
    assert_eq!(mgr.resume_at_on(&key, id, 1, now, c1).unwrap(), first);
    assert!(matches!(
        mgr.consume_ticket_on(&key, &ticket, 2, now, c2),
        Err(FileError::TicketInvalid)
    ));
    mgr.consume_ticket_on(&key, &ticket, 2, now, c1).unwrap();

    let key2 = TransferKey::new(local, origin, [9; 32], [0x52; 16]);
    let manifest2 = FileManifest::build(
        [0x52; 16],
        4096,
        vec![ManifestEntry::new(1, "b.bin", 10, 1).unwrap()],
    )
    .unwrap();
    mgr.create_offer(&key2, &manifest2, now).unwrap();
    mgr.accept_on(&key2, now, c1).unwrap();
    mgr.open_data(&key2).unwrap();
    let id2 = [0x55; 16];
    let second = mgr.resume_at_on(&key2, id2, 1, now, c2).unwrap();
    mgr.accept_resume_on(&key2, now, c2).unwrap();
    assert!(matches!(
        mgr.resume_at_on(&key2, id2, 1, now, c1),
        Err(FileError::InvalidState)
    ));
    assert_eq!(mgr.resume_at_on(&key2, id2, 1, now, c2).unwrap(), second);
    let _ = std::fs::remove_dir_all(&dir);
}
