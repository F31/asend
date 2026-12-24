use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::protocol::Envelope;
use asend_core::storage::{MessageStore, Subject};
use asend_mobile::{MobileError, MobileInstance};

#[test]
fn mobile_instance_explicit_open_snapshot_close_and_missing_db() {
    let dir = std::env::temp_dir().join(format!(
        "asend-mobile-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        MobileInstance::open(&dir).err(),
        Some(MobileError::NotFound)
    );
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let envelope = Envelope {
        message_id: vec![0xcd; 16],
        conversation_id: vec![0xce; 16],
        target: Subject::new([0x0a; 16], [0x0b; 16]).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"mobile-secret".to_vec(),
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
    store
        .prepare_outbound(
            Subject::new([0x0c; 16], [0x0d; 16]),
            Subject::new([0x0a; 16], [0x0b; 16]),
            [0x0e; 32],
            &envelope,
            now_ms,
        )
        .unwrap();
    drop(store);
    let mut instance = MobileInstance::open(&dir).unwrap();
    assert!(instance.is_open());
    assert_eq!(instance.data_dir(), dir.as_path());
    let snapshot = instance.snapshot().unwrap();
    assert_eq!(snapshot.counts.deliveries, 1);
    assert_eq!(snapshot.deliveries[0].message_id, [0xcd; 16]);
    assert_eq!(snapshot.deliveries[0].target.peer_id, [0x0b; 16]);
    instance.close();
    assert!(!instance.is_open());
    assert_eq!(instance.snapshot().err(), Some(MobileError::Closed));
    instance.close();
    let reopened = MobileInstance::open(&dir).unwrap();
    assert_eq!(reopened.snapshot().unwrap().counts.messages, 0);
    let missing = dir.join("missing");
    assert_eq!(
        MobileInstance::open(&missing).err(),
        Some(MobileError::NotFound)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
