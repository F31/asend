use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::{ConversationCursor, ConversationFilter, StorageError, Subject};
use asend_protocol::Envelope;
use asend_store_sqlite::{FileManager, MessageStore, SqliteQueueError, SqliteWriter};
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

fn subject(tag: u8) -> Subject {
    Subject::new([tag; 16], [tag + 1; 16])
}

fn envelope(message_tag: u8, conv: [u8; 16], to: Subject, created_ms: u64) -> Envelope {
    Envelope {
        message_id: vec![message_tag; 16],
        conversation_id: conv.to_vec(),
        target: to.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: format!("message-{message_tag}").into_bytes(),
        created_ms,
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
fn bounded_sqlite_writer_rejects_full_queue_and_rolls_back_failure() {
    let dir = temp_dir("sqlite-writer");
    let conn = Connection::open(dir.join("writer.sqlite")).unwrap();
    conn.execute_batch(
        "CREATE TABLE items (id INTEGER PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO items (id, value) VALUES (1, 'original');",
    )
    .unwrap();
    let writer = SqliteWriter::spawn(conn, 1).unwrap();

    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let first = {
        let writer = writer.clone();
        std::thread::spawn(move || {
            writer.execute(move |conn| -> Result<(), String> {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                conn.execute("INSERT INTO items (id, value) VALUES (2, 'second')", [])
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
        })
    };
    started_rx.recv().unwrap();
    let second = {
        let writer = writer.clone();
        let (queued_tx, queued_rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            queued_tx.send(()).unwrap();
            writer.execute(|conn| -> Result<(), String> {
                conn.execute("INSERT INTO items (id, value) VALUES (4, 'queued')", [])
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
        });
        queued_rx.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        handle
    };
    assert!(matches!(
        writer.execute(|_| Ok::<(), String>(())),
        Err(SqliteQueueError::Busy)
    ));
    release_tx.send(()).unwrap();
    first.join().unwrap().unwrap();
    second.join().unwrap().unwrap();

    let failed = writer.execute(|conn| -> Result<(), String> {
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        tx.execute(
            "INSERT INTO items (id, value) VALUES (3, 'rolled-back')",
            [],
        )
        .map_err(|error| error.to_string())?;
        Err("injected failure".to_string())
    });
    assert!(matches!(
        failed,
        Err(SqliteQueueError::Operation(message)) if message == "injected failure"
    ));
    let rows: Vec<(i64, String)> = writer
        .execute(|conn| -> Result<Vec<(i64, String)>, String> {
            let mut stmt = conn
                .prepare("SELECT id, value FROM items ORDER BY id")
                .map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(|error| error.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.to_string())
        })
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (1, "original".to_string()),
            (2, "second".to_string()),
            (4, "queued".to_string())
        ]
    );
    drop(writer);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn read_only_store_has_no_side_effects_and_concurrent_read_write_is_safe() {
    let dir = temp_dir("store-read-write");
    let path = dir.join("messages.db");
    let missing = dir.join("missing.db");
    assert!(matches!(
        MessageStore::open_read_only(&missing),
        Err(StorageError::Storage(_))
    ));
    assert!(!missing.exists());

    let writer = MessageStore::open(&path).unwrap();
    let reader = MessageStore::open_read_only(&path).unwrap();
    let local = subject(1);
    let remote = subject(2);
    let conv = writer
        .create_direct_conversation(local, remote, "op-read-write", 1_000)
        .unwrap();
    assert!(matches!(
        reader.create_direct_conversation(local, remote, "op-read-only", 1_001),
        Err(StorageError::ReadOnly)
    ));
    assert!(matches!(
        reader.set_conversation_draft(conv.conversation_id, "no", 1_002),
        Err(StorageError::ReadOnly)
    ));
    let visible = reader.list_conversations(false).unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].conversation_id, conv.conversation_id);

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_reader = std::sync::Arc::clone(&stop);
    let reader_thread = std::thread::spawn(move || {
        while !stop_reader.load(std::sync::atomic::Ordering::SeqCst) {
            reader
                .list_conversations_page(ConversationFilter::All, None, 20)
                .unwrap();
            reader.list_conversation_drafts().unwrap();
            reader.counts().unwrap();
        }
    });
    let writer_thread = std::thread::spawn(move || {
        for index in 0..30u8 {
            let created_ms = 2_000 + u64::from(index);
            let message = envelope(index + 1, conv.conversation_id, remote, created_ms);
            writer
                .prepare_outbound(local, remote, [0x55; 32], &message, created_ms)
                .unwrap();
        }
    });
    writer_thread.join().unwrap();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    reader_thread.join().unwrap();
    let snapshot_reader = MessageStore::open_read_only(&path).unwrap();
    assert_eq!(snapshot_reader.counts().unwrap().messages, 0);
    assert_eq!(snapshot_reader.counts().unwrap().deliveries, 30);
    drop(snapshot_reader);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conversation_pages_are_stable_and_counts_filter_and_deduplicate_deliveries() {
    let dir = temp_dir("store-pages");
    let path = dir.join("messages.db");
    let store = MessageStore::open(&path).unwrap();
    let local = subject(0x10);
    let same_created_ms = 5_000;
    let mut expected = Vec::new();
    for index in 0..5u8 {
        let remote = subject(0x20 + index * 2);
        let conv = store
            .create_direct_conversation(local, remote, &format!("op-{index}"), 1_000)
            .unwrap();
        let message = envelope(0x40 + index, conv.conversation_id, remote, same_created_ms);
        store
            .prepare_outbound(local, remote, [0x55; 32], &message, same_created_ms)
            .unwrap();
        expected.push(conv.conversation_id);
    }
    // A group message with two deliveries must count once in message_count.
    let group_conv = [0x99u8; 16];
    let mut group_template = envelope(0x90, group_conv, local, same_created_ms);
    group_template.group_epoch = Some(1);
    let targets = [(subject(0x31), [0x61; 32]), (subject(0x33), [0x62; 32])];
    store
        .prepare_group_outbound(local, &targets, &group_template, 100)
        .unwrap();
    expected.push(group_conv);

    let before = store.read_query_count();
    let first = store
        .list_conversations_page(ConversationFilter::All, None, 2)
        .unwrap();
    assert_eq!(store.read_query_count() - before, 3);
    assert_eq!(first.conversations.len(), 2);
    assert!(first.has_more);
    let first_cursor = first.next_cursor.unwrap();
    let second_before = store.read_query_count();
    let second = store
        .list_conversations_page(ConversationFilter::All, Some(first_cursor), 2)
        .unwrap();
    assert_eq!(store.read_query_count() - second_before, 3);
    assert_eq!(second.conversations.len(), 2);
    assert!(second.has_more);
    let second_cursor = second.next_cursor.unwrap();
    let third = store
        .list_conversations_page(ConversationFilter::All, Some(second_cursor), 2)
        .unwrap();
    assert_eq!(third.conversations.len(), 2);
    assert!(!third.has_more);
    assert!(third.next_cursor.is_none());

    let mut seen: Vec<[u8; 16]> = first
        .conversations
        .iter()
        .chain(second.conversations.iter())
        .chain(third.conversations.iter())
        .map(|summary| summary.conversation_id)
        .collect();
    assert_eq!(seen.len(), expected.len());
    seen.sort();
    expected.sort();
    assert_eq!(seen, expected);
    let group_summary = first
        .conversations
        .iter()
        .chain(second.conversations.iter())
        .chain(third.conversations.iter())
        .find(|summary| summary.conversation_id == group_conv)
        .unwrap();
    assert_eq!(group_summary.message_count, 1);

    // Unread filter happens in SQL before pagination.
    let receiver_domain = subject(0x71);
    let sender = subject(0x72);
    let unread_path = dir.join("receivers.db");
    let receiver = MessageStore::open(&unread_path).unwrap();
    let first_conv = receiver
        .create_direct_conversation(receiver_domain, sender, "recv-1", 1_000)
        .unwrap();
    let second_conv = receiver
        .create_direct_conversation(receiver_domain, subject(0x74), "recv-2", 1_001)
        .unwrap();
    let incoming = envelope(0x81, first_conv.conversation_id, receiver_domain, 2_000);
    receiver
        .receive_envelope(receiver_domain, sender, [0x77; 32], &incoming, 2_000)
        .unwrap();
    let unread_page = receiver
        .list_conversations_page(ConversationFilter::Unread, None, 10)
        .unwrap();
    assert_eq!(unread_page.conversations.len(), 1);
    assert_eq!(
        unread_page.conversations[0].conversation_id,
        first_conv.conversation_id
    );
    let direct_page = receiver
        .list_conversations_page(ConversationFilter::Direct, None, 10)
        .unwrap();
    assert_eq!(direct_page.conversations.len(), 2);
    assert_ne!(first_conv.conversation_id, second_conv.conversation_id);
    let totals = receiver
        .conversation_totals(ConversationFilter::Unread)
        .unwrap();
    assert_eq!(totals.conversations, 1);
    assert_eq!(totals.total_messages, 1);
    assert_eq!(totals.unread_messages, 1);
    let cursor = ConversationCursor::new(
        unread_page.conversations[0].last_created_ms,
        unread_page.conversations[0].conversation_id,
    );
    let after_cursor = receiver
        .list_conversations_page(ConversationFilter::All, Some(cursor), 10)
        .unwrap();
    assert_eq!(after_cursor.conversations.len(), 1);
    assert_eq!(
        after_cursor.conversations[0].conversation_id,
        second_conv.conversation_id
    );
    drop(receiver);
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conversation_messages_stable_same_timestamp_pagination() {
    let dir = temp_dir("store-message-pages");
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let local = subject(1);
    let remote = subject(2);
    let conv = store
        .create_direct_conversation(local, remote, "op-history", 1_000)
        .unwrap();
    let timestamp = 9_000;
    for index in 0..5u8 {
        let message = envelope(0x20 + index, conv.conversation_id, remote, timestamp);
        store
            .prepare_outbound(local, remote, [0x55; 32], &message, timestamp)
            .unwrap();
    }
    let mut seen = Vec::new();
    let mut before_ms = None;
    let mut before_id = None;
    loop {
        let page = store
            .conversation_messages(conv.conversation_id, before_ms, before_id, 2)
            .unwrap();
        let count = page.messages.len();
        for message in &page.messages {
            seen.push(message.message_id);
        }
        if !page.has_more {
            break;
        }
        let oldest = page.messages.first().unwrap();
        before_ms = Some(oldest.created_ms);
        before_id = Some(oldest.message_id);
        assert!(count <= 2);
    }
    seen.sort();
    let mut expected: Vec<[u8; 16]> = (0..5).map(|index| [0x20 + index as u8; 16]).collect();
    expected.sort();
    assert_eq!(seen, expected);
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn file_summary_read_paths_have_no_side_effects() {
    let dir = temp_dir("file-readonly");
    let db = dir.join("files.sqlite");
    assert!(FileManager::sanitized_transfers(&db).unwrap().is_empty());
    assert!(FileManager::list_file_events(&db, 10).unwrap().is_empty());
    assert!(!db.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
