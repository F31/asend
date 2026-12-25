use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_protocol::Envelope;
use asend_store_sqlite::MessageStore;

#[test]
fn read_only_store_snapshots_metadata_and_rejects_writes_without_creating_missing_db() {
    let dir = std::env::temp_dir().join(format!(
        "asend-readonly-store-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let missing = dir.join("missing.db");
    assert!(MessageStore::open_read_only(&missing).is_err());
    assert!(!missing.exists());
    let db = dir.join("messages.db");
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let envelope = |id: u8| Envelope {
        message_id: vec![id; 16],
        conversation_id: vec![0x40; 16],
        target: Subject::new([0x30; 16], [0x31; 16]).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"read-only-secret".to_vec(),
        created_ms: now_ms,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    {
        let store = MessageStore::open(&db).unwrap();
        store
            .prepare_outbound(
                Subject::new([0x10; 16], [0x11; 16]),
                Subject::new([0x30; 16], [0x31; 16]),
                [0x50; 32],
                &envelope(0x60),
                now_ms,
            )
            .unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    let store = MessageStore::open_read_only(&db).unwrap();
    assert_eq!(store.counts().unwrap().deliveries, 1);
    assert_eq!(store.sanitized_snapshot().unwrap().len(), 1);
    assert!(store
        .prepare_outbound(
            Subject::new([0x10; 16], [0x11; 16]),
            Subject::new([0x30; 16], [0x31; 16]),
            [0x50; 32],
            &envelope(0x61),
            now_ms,
        )
        .is_err());
    drop(store);
    assert_eq!(std::fs::read(&db).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}
