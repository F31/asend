use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::storage::MessageStore;
use rusqlite::Connection;

#[test]
fn opens_legacy_database_without_conversation_columns_and_preserves_rows() {
    let dir = std::env::temp_dir().join(format!(
        "asend-migration-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("messages.db");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE messages (
                 local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL, canonical BLOB NOT NULL,
                 delivery INTEGER NOT NULL,
                 PRIMARY KEY (local_domain, local_peer, origin_domain, origin_peer, message_id)
             );
             CREATE TABLE deliveries (
                 local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL, target_domain BLOB NOT NULL,
                 target_peer BLOB NOT NULL, endpoint_id BLOB NOT NULL,
                 state TEXT NOT NULL, receipt_result INTEGER,
                 canonical BLOB NOT NULL, delivery INTEGER NOT NULL,
                 created_ms INTEGER NOT NULL, ttl_seconds INTEGER NOT NULL,
                 PRIMARY KEY (local_domain, local_peer, origin_domain, origin_peer,
                              message_id, target_domain, target_peer, endpoint_id)
             );
             CREATE TABLE receipt_evidence (
                 local_domain BLOB NOT NULL, local_peer BLOB NOT NULL,
                 origin_domain BLOB NOT NULL, origin_peer BLOB NOT NULL,
                 message_id BLOB NOT NULL, target_domain BLOB NOT NULL,
                 target_peer BLOB NOT NULL, endpoint_id BLOB NOT NULL,
                 evidence_id TEXT NOT NULL, result INTEGER NOT NULL,
                 evidence_endpoint BLOB NOT NULL,
                 PRIMARY KEY (local_domain, local_peer, origin_domain, origin_peer,
                              message_id, target_domain, target_peer, endpoint_id, evidence_id)
             );",
        )
        .unwrap();
        let message_id = vec![0xabu8; 16];
        conn.execute(
            "INSERT INTO messages VALUES (?1,?2,?3,?4,?5,?6,1)",
            rusqlite::params![
                vec![0x01u8; 16],
                vec![0x02u8; 16],
                vec![0x01u8; 16],
                vec![0x02u8; 16],
                message_id,
                vec![0x99u8]
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO deliveries VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'Queued',NULL,?9,1,1,60)",
            rusqlite::params![
                vec![0x01u8; 16],
                vec![0x02u8; 16],
                vec![0x01u8; 16],
                vec![0x02u8; 16],
                message_id,
                vec![0x03u8; 16],
                vec![0x04u8; 16],
                vec![0x05u8; 32],
                vec![0x99u8]
            ],
        )
        .unwrap();
    }
    {
        let store = MessageStore::open(&path).unwrap();
        let counts = store.counts().unwrap();
        assert_eq!(counts.messages, 1);
        assert_eq!(counts.deliveries, 1);
    }
    let conn = Connection::open(&path).unwrap();
    for table in ["messages", "deliveries"] {
        let saved: Vec<u8> = conn
            .query_row(&format!("SELECT conversation_id FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(saved, vec![0xabu8; 16]);
    }
    let _ = std::fs::remove_dir_all(dir);
}
