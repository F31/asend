use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::FileError;
use asend_kernel::StorageError;
use asend_store_sqlite::{FileManager, MessageStore};
use rusqlite::Connection;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn create_legacy_messages(path: &std::path::Path) {
    let conn = Connection::open(path).unwrap();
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
}

fn pragma_user_version(path: &std::path::Path) -> u32 {
    let conn = Connection::open(path).unwrap();
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn fresh_message_store_initializes_versioned_schema() {
    let dir = temp_dir("message-schema-version");
    let path = dir.join("messages.db");
    drop(MessageStore::open(&path).unwrap());
    assert_eq!(pragma_user_version(&path), 1);
    let reopened = MessageStore::open(&path).unwrap();
    assert_eq!(reopened.counts().unwrap().messages, 0);
    assert_eq!(reopened.counts().unwrap().deliveries, 0);
    drop(reopened);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn legacy_message_schema_without_version_is_rejected_and_unchanged() {
    let dir = temp_dir("message-schema-legacy");
    let path = dir.join("messages.db");
    create_legacy_messages(&path);
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        MessageStore::open(&path),
        Err(StorageError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn partial_unversioned_message_schema_is_rejected_without_fill_in() {
    let dir = temp_dir("message-schema-partial");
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
             );",
        )
        .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        MessageStore::open(&path),
        Err(StorageError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unknown_message_schema_version_is_rejected_by_read_and_read_only() {
    let dir = temp_dir("message-schema-unknown");
    let path = dir.join("messages.db");
    drop(MessageStore::open(&path).unwrap());
    {
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    assert!(matches!(
        MessageStore::open(&path),
        Err(StorageError::SchemaUnsupported {
            found: 99,
            expected: 1
        })
    ));
    assert!(matches!(
        MessageStore::open_read_only(&path),
        Err(StorageError::SchemaUnsupported {
            found: 99,
            expected: 1
        })
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn read_only_legacy_database_is_rejected_without_modification() {
    let dir = temp_dir("message-schema-readonly-legacy");
    let path = dir.join("messages.db");
    create_legacy_messages(&path);
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        MessageStore::open_read_only(&path),
        Err(StorageError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn concurrent_message_store_initialization_produces_valid_versioned_db() {
    let dir = temp_dir("message-schema-concurrent");
    let path = dir.join("messages.db");
    let barrier = Arc::new(Barrier::new(4));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let path = path.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                MessageStore::open(&path).map(|store| {
                    store.counts().unwrap();
                })
            })
        })
        .collect();
    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    assert!(results.iter().any(Result::is_ok));
    assert_eq!(pragma_user_version(&path), 1);
    drop(MessageStore::open(&path).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fresh_file_store_initializes_versioned_schema() {
    let dir = temp_dir("file-schema-version");
    let db = dir.join("files.sqlite");
    drop(FileManager::open(&db, &dir.join("root")).unwrap());
    assert_eq!(pragma_user_version(&db), 1);
    assert!(FileManager::sanitized_transfers(&db).unwrap().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn legacy_file_schema_without_version_is_rejected_and_unchanged() {
    let dir = temp_dir("file-schema-legacy");
    let db = dir.join("files.sqlite");
    {
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE transfers (id INTEGER);")
            .unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    assert!(matches!(
        FileManager::open(&db, &dir.join("root")),
        Err(FileError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert!(!dir.join("root").exists());
    assert!(matches!(
        FileManager::sanitized_transfers(&db),
        Err(FileError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    assert!(matches!(
        FileManager::list_file_events(&db, 10),
        Err(FileError::SchemaUnsupported {
            found: 0,
            expected: 1
        })
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unknown_file_schema_version_is_rejected_by_open_and_summary() {
    let dir = temp_dir("file-schema-unknown");
    let db = dir.join("files.sqlite");
    drop(FileManager::open(&db, &dir.join("root")).unwrap());
    {
        let conn = Connection::open(&db).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    assert!(matches!(
        FileManager::open(&db, &dir.join("root")),
        Err(FileError::SchemaUnsupported {
            found: 99,
            expected: 1
        })
    ));
    assert!(matches!(
        FileManager::sanitized_transfers(&db),
        Err(FileError::SchemaUnsupported {
            found: 99,
            expected: 1
        })
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}
