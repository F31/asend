use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::{ConversationFilter, Subject};
use asend_protocol::Envelope;
use asend_store_sqlite::MessageStore;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-baseline-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn subject(domain: [u8; 16], peer: [u8; 16]) -> Subject {
    Subject::new(domain, peer)
}

fn envelope(
    message_id: [u8; 16],
    conversation_id: [u8; 16],
    target: Subject,
    created_ms: u64,
) -> Envelope {
    Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"baseline-page".to_vec(),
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
fn pagination_baseline_records_fixed_query_count_and_bounded_memory() {
    const CONVERSATIONS: usize = 120;
    const PAGE_SIZE: usize = 20;
    let dir = temp_dir("pagination");
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let local = subject([0x10; 16], [0x11; 16]);
    for index in 1..=CONVERSATIONS {
        let tag = index as u8;
        let remote = subject([0x20; 16], [tag; 16]);
        let created_ms = 1_000 + index as u64;
        let conversation = store
            .create_direct_conversation(
                local,
                remote,
                &format!("baseline-conv-{index}"),
                created_ms,
            )
            .unwrap();
        let message = envelope([tag; 16], conversation.conversation_id, remote, created_ms);
        store
            .prepare_outbound(local, remote, [0x55; 32], &message, created_ms)
            .unwrap();
    }
    let rss_before = rss_kb();
    let mut pages = 0usize;
    let mut seen = 0usize;
    let mut total_queries = 0u64;
    let mut cursor = None;
    loop {
        let before = store.read_query_count();
        let page = store
            .list_conversations_page(ConversationFilter::All, cursor, PAGE_SIZE)
            .unwrap();
        let page_queries = store.read_query_count() - before;
        assert_eq!(
            page_queries, 3,
            "pagination read batch count must stay fixed"
        );
        total_queries += page_queries;
        pages += 1;
        seen += page.conversations.len();
        assert!(page.conversations.len() <= PAGE_SIZE);
        if !page.has_more {
            break;
        }
        cursor = page.next_cursor;
        assert!(cursor.is_some(), "has_more page must carry a cursor");
    }
    let rss_after = rss_kb();
    assert_eq!(seen, CONVERSATIONS);
    assert_eq!(pages, CONVERSATIONS.div_ceil(PAGE_SIZE));
    assert_eq!(total_queries, (pages * 3) as u64);
    let rss_delta = match (rss_before, rss_after) {
        (Some(before), Some(after)) => after.saturating_sub(before),
        _ => 0,
    };
    if rss_before.is_some() && rss_after.is_some() {
        assert!(
            rss_delta < 64 * 1024,
            "pagination baseline RSS grew too much: delta={rss_delta}KB"
        );
    }
    println!(
        "BASELINE pagination conversations={CONVERSATIONS} page_size={PAGE_SIZE} pages={pages} queries_per_page=3 total_queries={total_queries} rss_before_kb={} rss_after_kb={} rss_delta_kb={rss_delta}",
        rss_before.unwrap_or(0),
        rss_after.unwrap_or(0)
    );
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}
