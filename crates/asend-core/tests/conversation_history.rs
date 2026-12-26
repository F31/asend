use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::{StorageError, Subject};
use asend_protocol::Envelope;
use asend_store_sqlite::MessageStore;

fn unique_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-conv-{name}-{}-{}",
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

fn envelope(message_tag: u8, conv: [u8; 16], to: Subject, text: &str, created_ms: u64) -> Envelope {
    Envelope {
        message_id: vec![message_tag; 16],
        conversation_id: conv.to_vec(),
        target: to.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: text.as_bytes().to_vec(),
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
fn stable_conversation_history_and_read_state() {
    let dir_a = unique_dir("a");
    let dir_b = unique_dir("b");
    let a = MessageStore::open(&dir_a.join("messages.db")).unwrap();
    let b = MessageStore::open(&dir_b.join("messages.db")).unwrap();
    let local = subject(1);
    let remote = subject(2);
    let pin_b = [0xbb; 32];

    let conv = a
        .create_direct_conversation(local, remote, "op-create", 1_000)
        .unwrap();
    let again = a
        .create_direct_conversation(local, remote, "op-create", 1_000)
        .unwrap();
    assert_eq!(conv.conversation_id, again.conversation_id);
    let other = a
        .create_direct_conversation(local, remote, "op-create-2", 1_001)
        .unwrap();
    assert_ne!(conv.conversation_id, other.conversation_id);

    let first = envelope(1, conv.conversation_id, remote, "hello one", 1_010);
    a.prepare_outbound(local, remote, pin_b, &first, 1_010)
        .unwrap();
    b.receive_envelope(remote, local, pin_b, &first, 1_010)
        .unwrap();
    let second = envelope(2, conv.conversation_id, remote, "hello two", 1_020);
    a.prepare_outbound(local, remote, pin_b, &second, 1_020)
        .unwrap();
    b.receive_envelope(remote, local, pin_b, &second, 1_020)
        .unwrap();

    let convs_a = a.list_conversations(false).unwrap();
    assert_eq!(convs_a.len(), 2);
    let conv_a = convs_a
        .iter()
        .find(|item| item.conversation_id == conv.conversation_id)
        .unwrap();
    assert_eq!(conv_a.kind, "direct");
    assert_eq!(conv_a.message_count, 2);
    assert_eq!(conv_a.unread_count, 0);
    assert_eq!(conv_a.last_preview.as_deref(), Some("hello two"));
    assert_eq!(conv_a.last_direction.as_deref(), Some("outgoing"));
    assert_eq!(conv_a.participants.len(), 2);

    let convs_b = b.list_conversations(false).unwrap();
    assert_eq!(convs_b.len(), 1);
    assert_eq!(convs_b[0].unread_count, 2);
    assert_eq!(convs_b[0].last_direction.as_deref(), Some("incoming"));
    let page = b
        .conversation_messages(conv.conversation_id, None, None, 10)
        .unwrap();
    assert_eq!(page.messages.len(), 2);
    assert_eq!(page.messages[0].content, b"hello one");
    assert_eq!(page.messages[1].content, b"hello two");
    assert!(page.messages[0].unread);
    assert_eq!(page.messages[0].deliveries[0].state, "DELIVERED");

    let limited = b
        .conversation_messages(conv.conversation_id, None, None, 1)
        .unwrap();
    assert!(limited.has_more);
    assert_eq!(limited.messages.len(), 1);
    assert_eq!(limited.messages[0].content, b"hello two");
    let oldest_ms = limited.messages[0].created_ms;
    let before = b
        .conversation_messages(conv.conversation_id, Some(oldest_ms), Some([2u8; 16]), 10)
        .unwrap();
    assert_eq!(before.messages.len(), 1);
    assert_eq!(before.messages[0].content, b"hello one");

    b.mark_conversation_read(conv.conversation_id, &[[1u8; 16], [2u8; 16]], 2_000)
        .unwrap();
    let convs_b = b.list_conversations(false).unwrap();
    assert_eq!(convs_b[0].unread_count, 0);
    let unread = b.list_conversations(true).unwrap();
    assert!(unread.is_empty());

    assert!(matches!(
        a.validate_direct_conversation(conv.conversation_id, local, subject(9)),
        Err(StorageError::ConversationConflict)
    ));
    let _ = std::fs::remove_dir_all(dir_a);
    let _ = std::fs::remove_dir_all(dir_b);
}

#[test]
fn conversation_drafts_are_isolated_persisted_and_cleared() {
    let dir = unique_dir("drafts");
    let local = subject(1);
    let remote = subject(2);
    let first = {
        let store = MessageStore::open(&dir.join("messages.db")).unwrap();
        let first = store
            .create_direct_conversation(local, remote, "op-draft-a", 100)
            .unwrap();
        let second = store
            .create_direct_conversation(local, subject(3), "op-draft-b", 101)
            .unwrap();
        assert!(matches!(
            store.set_conversation_draft([0xee; 16], "orphan", 200),
            Err(StorageError::ConversationNotFound)
        ));
        assert_eq!(
            store
                .set_conversation_draft(first.conversation_id, "draft one", 201)
                .unwrap()
                .unwrap()
                .text,
            "draft one"
        );
        store
            .set_conversation_draft(second.conversation_id, "draft two", 202)
            .unwrap();
        assert!(matches!(
            store.set_conversation_draft(first.conversation_id, &"x".repeat(4097), 203),
            Err(StorageError::QuotaExceeded)
        ));
        first.conversation_id
    };
    let second = {
        let store = MessageStore::open(&dir.join("messages.db")).unwrap();
        let drafts = store.list_conversation_drafts().unwrap();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].text, "draft two");
        assert_eq!(drafts[1].conversation_id, first);
        assert_eq!(
            drafts[1].draft_id,
            format!(
                "draft-{}",
                first
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            )
        );
        let second_id = drafts[0].conversation_id;
        assert!(store
            .set_conversation_draft(first, "", 300)
            .unwrap()
            .is_none());
        let remaining = store.list_conversation_drafts().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].conversation_id, second_id);
        second_id
    };
    assert_ne!(first, second);
    let _ = std::fs::remove_dir_all(dir);
}
