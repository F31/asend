use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::files::{FileManager, FileManifest, ManifestEntry, TransferKey, TransferState};
use asend_core::storage::Subject;
use rusqlite::Connection;

#[test]
fn sanitized_transfer_summary_omits_paths_and_requires_saved_digest_evidence() {
    let dir = std::env::temp_dir().join(format!(
        "asend-files-summary-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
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
fn resource_reference_preassociates_conversation_before_offer_and_migrates_old_schema() {
    use asend_core::files::{parse_resource_reference, ResourceReference};
    use asend_core::protocol::Envelope;

    let dir = std::env::temp_dir().join(format!(
        "asend-files-resource-ref-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("files.sqlite");
    drop(FileManager::open(&db, &dir.join("root")).unwrap());
    let old = Connection::open(&db).unwrap();
    old.execute("ALTER TABLE transfers DROP COLUMN conversation_id", [])
        .unwrap();
    drop(old);
    let mgr = FileManager::open(&db, &dir.join("root")).unwrap();
    let transfer_id = [0x62; 16];
    let conversation_id = [0x92; 16];
    assert_eq!(
        mgr.associate_conversation(transfer_id, conversation_id)
            .unwrap(),
        0
    );
    let manifest = FileManifest::build(
        transfer_id,
        4,
        vec![ManifestEntry::new(1, "late.bin", 4, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x52; 16], [0x53; 16]),
        Subject::new([0x54; 16], [0x55; 16]),
        [0x56; 32],
        transfer_id,
    );
    mgr.create_offer(&key, &manifest, 1).unwrap();
    let summaries = FileManager::sanitized_transfers(&db).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].conversation_id, Some(conversation_id));

    let envelope = Envelope {
        message_id: vec![0x61; 16],
        conversation_id: conversation_id.to_vec(),
        target: vec![0x71; 32],
        kind: 5,
        content_type: "application/vnd.asend.resource".into(),
        content: transfer_id.to_vec(),
        created_ms: 1,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: vec!["file_v1".into(), "resource_ref_v1".into()],
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    assert_eq!(
        parse_resource_reference(&envelope),
        Some(ResourceReference {
            transfer_id,
            conversation_id,
        })
    );
    let mut invalid = envelope.clone();
    invalid.delivery = 2;
    assert!(parse_resource_reference(&invalid).is_none());
    let mut missing_capability = envelope.clone();
    missing_capability
        .required
        .retain(|value| value != "file_v1");
    assert!(parse_resource_reference(&missing_capability).is_none());
    let mut zero_transfer = envelope;
    zero_transfer.content = vec![0; 16];
    assert!(parse_resource_reference(&zero_transfer).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn outgoing_saved_record_marks_saved_evidence_and_conversation() {
    let dir = std::env::temp_dir().join(format!(
        "asend-files-outgoing-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("files.sqlite");
    let mgr = FileManager::open(&db, &dir.join("root")).unwrap();
    let transfer_id = [0x66; 16];
    let conversation_id = [0x96; 16];
    let manifest = FileManifest::build(
        transfer_id,
        65_536,
        vec![ManifestEntry::new(1, "outgoing.txt", 8, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x51; 16], [0x52; 16]),
        Subject::new([0x53; 16], [0x54; 16]),
        [0x57; 32],
        transfer_id,
    );
    mgr.record_outgoing_saved(&key, &manifest, [0x77; 32], 1, Some(conversation_id))
        .unwrap();
    let summaries = FileManager::sanitized_transfers(&db).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].state.as_str(), "SAVED");
    assert_eq!(summaries[0].direction, "outgoing");
    assert!(summaries[0].saved_evidence);
    assert!(summaries[0].final_digest_present);
    assert_eq!(summaries[0].conversation_id, Some(conversation_id));
    assert_eq!(summaries[0].total_bytes, 8);
    let events = FileManager::list_file_events(&db, 10).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].state, "SAVED");
    assert_eq!(events[0].direction, "outgoing");
    assert_eq!(events[0].conversation_id, Some(conversation_id));
    assert_eq!(events[1].state, "LIST");
    assert_eq!(events[1].direction, "outgoing");
    std::fs::remove_dir_all(&dir).unwrap();
}
