use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_kernel::{FileManifest, ManifestEntry, TransferKey, TransferState};
use asend_protocol::Envelope;
use asend_store_sqlite::{FileManager, MessageStore};
use rusqlite::Connection;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-durability-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn subject(tag: u8) -> Subject {
    Subject::new([tag; 16], [tag + 1; 16])
}

fn envelope(_sender: Subject, receiver: Subject, content: &[u8]) -> Envelope {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    Envelope {
        message_id: vec![0x61; 16],
        conversation_id: vec![0x60; 16],
        target: receiver.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: content.to_vec(),
        created_ms: now_ms,
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    }
}

#[test]
fn sanitized_transfer_summary_omits_paths_and_requires_saved_digest_evidence() {
    let dir = temp_dir("files-summary");
    let db = dir.join("files.sqlite");
    assert!(FileManager::sanitized_transfers(&db).unwrap().is_empty());
    let mgr = FileManager::open(&db, &dir.join("root")).unwrap();
    let manifest = FileManifest::build(
        [0x51; 16],
        4096,
        vec![ManifestEntry::new(1, "secret-file.txt", 12, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x52; 16], [0x53; 16]),
        Subject::new([0x54; 16], [0x55; 16]),
        [0x56; 32],
        [0x51; 16],
    );
    mgr.create_offer(&key, &manifest, 1).unwrap();
    mgr.set_transfer_conversation(&key, Some([0x91; 16]))
        .unwrap();
    assert!(mgr.set_transfer_conversation(&key, Some([0; 16])).is_err());
    drop(mgr);
    let summaries = FileManager::sanitized_transfers(&db).unwrap();
    assert_eq!(summaries.len(), 1);
    let summary = &summaries[0];
    assert_eq!(summary.state, TransferState::List);
    assert_eq!(summary.file_count, 1);
    assert_eq!(summary.total_bytes, 12);
    assert!(!summary.final_digest_present);
    assert!(!summary.saved_evidence);
    assert!(!summary.checkpoint_present);
    assert_eq!(summary.conversation_id, Some([0x91; 16]));
    let serialized = format!("{:?}", summaries);
    assert!(!serialized.contains("secret-file.txt"));
    let conn = Connection::open(&db).unwrap();
    conn.execute(
        "UPDATE transfers SET state='SAVED', final_digest=?1",
        [vec![0x77u8; 32]],
    )
    .unwrap();
    drop(conn);
    let saved = FileManager::sanitized_transfers(&db).unwrap();
    assert_eq!(saved[0].state, TransferState::Saved);
    assert!(saved[0].final_digest_present);
    assert!(saved[0].saved_evidence);
    let conn = Connection::open(&db).unwrap();
    conn.execute("UPDATE transfers SET final_digest=NULL", [])
        .unwrap();
    drop(conn);
    let unproven = FileManager::sanitized_transfers(&db).unwrap();
    assert!(!unproven[0].final_digest_present);
    assert!(!unproven[0].saved_evidence);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn receive_fails_without_receipt_when_commit_cannot_happen() {
    let dir = temp_dir("lock");
    let db_path = dir.join("asend.sqlite");
    let store = MessageStore::open(&db_path).unwrap();
    let sender = subject(11);
    let receiver = subject(12);
    let pin = [0x44u8; 32];
    let env = envelope(sender, receiver, b"commit gate");
    let now = env.created_ms;

    let blocker = Connection::open(&db_path).unwrap();
    blocker.execute_batch("BEGIN EXCLUSIVE;").unwrap();
    let blocked = store.receive_envelope(receiver, sender, pin, &env, now);
    assert!(
        blocked.is_err(),
        "commit must fail while DB is exclusively locked"
    );
    assert!(store.counts().unwrap().messages == 0);
    assert!(store.counts().unwrap().deliveries == 0);

    blocker.execute_batch("ROLLBACK;").unwrap();
    drop(blocker);

    let ok = store
        .receive_envelope(receiver, sender, pin, &env, now)
        .unwrap();
    assert!(ok.receipt.is_some());
    assert_eq!(store.counts().unwrap().messages, 1);

    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}
