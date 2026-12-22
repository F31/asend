use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::identity::generate_identity_at;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Envelope, Message, Receipt};
use asend_core::storage::{DeliveryState, MessageStore, StorageError, Subject};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn unique_dir(tag: &str) -> PathBuf {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).unwrap();
    let suffix: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-a05-{tag}-{suffix}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn subject(tag: u8) -> Subject {
    let mut domain = [0u8; 16];
    let mut peer = [0u8; 16];
    domain[0] = tag;
    domain[15] = 0x55;
    peer[0] = tag;
    peer[15] = 0x66;
    Subject::new(domain, peer)
}

fn envelope(_from: Subject, to: Subject, content: &[u8]) -> Envelope {
    let mut id = [0u8; 16];
    id[0] = 0xaa;
    id[15] = 0x77;
    let mut conversation = [0u8; 16];
    conversation[0] = 0xcc;
    Envelope {
        message_id: id.to_vec(),
        conversation_id: conversation.to_vec(),
        target: to.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: content.to_vec(),
        created_ms: now_ms(),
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

fn open_store(dir: &Path, name: &str) -> MessageStore {
    MessageStore::open(&dir.join(format!("{name}.sqlite"))).unwrap()
}

#[test]
fn two_independent_directories_dedup_conflict_and_receipt_binding() {
    let t = SystemTime::now();
    let dir_a = unique_dir("a");
    let dir_b = unique_dir("b");
    let sender = subject(1);
    let receiver = subject(2);
    let sender_pin = [0x11u8; 32];
    let receiver_pin = [0x22u8; 32];

    let store_a = open_store(&dir_a, "asend");
    let store_b = open_store(&dir_b, "asend");
    let env = envelope(sender, receiver, b"hello durable");
    let now = env.created_ms;

    // Sender persists fixed target snapshot before any send.
    let prepared = store_a
        .prepare_outbound(sender, receiver, receiver_pin, &env, now)
        .unwrap();
    assert_eq!(prepared.state, DeliveryState::Queued);
    assert_eq!(prepared.endpoint_id, receiver_pin);
    assert_eq!(store_a.counts().unwrap().deliveries, 1);
    assert_eq!(store_a.counts().unwrap().messages, 0);
    assert_eq!(store_b.counts().unwrap().messages, 0);

    // Independent receiver directory commits message + delivery atomically and returns receipt.
    let res = store_b
        .receive_envelope(receiver, sender, receiver_pin, &env, now)
        .unwrap();
    assert!(!res.duplicate);
    assert_eq!(res.message_count, 1);
    let receipt = res.receipt.expect("level3 receipt");
    assert_eq!(receipt.message_id, env.message_id);
    assert_eq!(receipt.result, 2);
    assert_eq!(receipt.endpoint_id, receiver_pin);
    assert_eq!(store_b.counts().unwrap().messages, 1);
    assert_eq!(store_b.counts().unwrap().deliveries, 1);
    assert_eq!(store_a.counts().unwrap().messages, 0);

    // Same ID + same content is idempotent: one row, same receipt.
    let dup = store_b
        .receive_envelope(receiver, sender, receiver_pin, &env, now + 1)
        .unwrap();
    assert!(dup.duplicate);
    assert_eq!(dup.message_count, 1);
    assert_eq!(dup.receipt.unwrap(), receipt);
    assert_eq!(store_b.counts().unwrap().messages, 1);
    assert_eq!(store_b.counts().unwrap().deliveries, 1);

    // Same key + different content conflicts and does not overwrite.
    let mut changed = env.clone();
    changed.content = b"different".to_vec();
    assert!(matches!(
        store_b.receive_envelope(receiver, sender, receiver_pin, &changed, now + 2),
        Err(StorageError::IdConflict)
    ));
    assert_eq!(store_b.counts().unwrap().messages, 1);

    // Sender receipt must match subject + target endpoint + actual peer cert endpoint.
    let wrong_endpoint_receipt = Receipt {
        message_id: env.message_id.clone(),
        result: 2,
        endpoint_id: [0x99; 32].to_vec(),
    };
    assert!(matches!(
        store_a.apply_receipt(
            sender,
            receiver,
            receiver_pin,
            receiver_pin,
            &wrong_endpoint_receipt
        ),
        Err(StorageError::ReceiptEndpointMismatch)
    ));
    assert_eq!(
        store_a
            .delivery(sender, receiver, receiver_pin, &env.message_id)
            .unwrap()
            .state,
        DeliveryState::Queued
    );
    let wrong_actual = Receipt {
        endpoint_id: receiver_pin.to_vec(),
        ..receipt.clone()
    };
    assert!(matches!(
        store_a.apply_receipt(sender, receiver, receiver_pin, sender_pin, &wrong_actual),
        Err(StorageError::ReceiptEndpointMismatch)
    ));
    assert!(matches!(
        store_a.apply_receipt(subject(9), receiver, receiver_pin, receiver_pin, &receipt),
        Err(StorageError::ReceiptUnknownDelivery)
    ));

    // Correct receipt advances exactly one delivery to DELIVERED and records evidence.
    let delivered = store_a
        .apply_receipt(sender, receiver, receiver_pin, receiver_pin, &receipt)
        .unwrap();
    assert_eq!(delivered.state, DeliveryState::Delivered);
    assert_eq!(delivered.receipt_result, Some(2));
    assert_eq!(store_a.counts().unwrap().receipt_evidence, 1);
    let delivered_again = store_a
        .apply_receipt(sender, receiver, receiver_pin, receiver_pin, &receipt)
        .unwrap();
    assert_eq!(delivered_again.state, DeliveryState::Delivered);
    assert_eq!(store_a.counts().unwrap().receipt_evidence, 1);

    // Sender cannot retarget or rewrite the same message key.
    let mut changed_send = env.clone();
    changed_send.content = b"changed".to_vec();
    assert!(matches!(
        store_a.prepare_outbound(sender, receiver, receiver_pin, &changed_send, now),
        Err(StorageError::IdConflict)
    ));
    let other_target = subject(3);
    let mut retarget = env.clone();
    retarget.target = other_target.target_bytes().to_vec();
    assert!(matches!(
        store_a.prepare_outbound(sender, other_target, [0x33; 32], &retarget, now),
        Err(StorageError::ImmutableTargetViolation)
    ));

    // Sanitized snapshot contains counts and states, never message content.
    let snap = store_a.sanitized_snapshot().unwrap();
    let rendered = format!("{snap:?}");
    assert!(rendered.contains("Delivered"));
    assert!(!rendered.contains("hello durable"));

    let _ = std::fs::remove_dir_all(&dir_a);
    let _ = std::fs::remove_dir_all(&dir_b);
    let _ = t;
}

#[test]
fn receive_fails_without_receipt_when_commit_cannot_happen() {
    let dir = unique_dir("lock");
    let db_path = dir.join("asend.sqlite");
    let store = MessageStore::open(&db_path).unwrap();
    let sender = subject(11);
    let receiver = subject(12);
    let pin = [0x44u8; 32];
    let env = envelope(sender, receiver, b"commit gate");
    let now = env.created_ms;

    // Hold an exclusive write lock from another connection so commit cannot occur.
    let blocker = rusqlite::Connection::open(&db_path).unwrap();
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

    // Once commit is possible, the receipt is produced only after commit.
    let ok = store
        .receive_envelope(receiver, sender, pin, &env, now)
        .unwrap();
    assert!(ok.receipt.is_some());
    assert_eq!(store.counts().unwrap().messages, 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn envelope_time_and_target_validation_rejects_without_rows_or_receipt() {
    let dir = unique_dir("valid");
    let store = MessageStore::open(&dir.join("asend.sqlite")).unwrap();
    let sender = subject(21);
    let receiver = subject(22);
    let pin = [0x55u8; 32];
    let base = envelope(sender, receiver, b"ok");
    let now = base.created_ms;

    // Expired exactly at deadline.
    let mut expired = base.clone();
    expired.created_ms = 1000;
    expired.ttl_seconds = 1;
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &expired, 2000),
        Err(StorageError::Expired)
    ));
    // Remaining 1 ms at 1999 is accepted.
    assert!(store
        .receive_envelope(receiver, sender, pin, &expired, 1999)
        .is_ok());
    assert_eq!(store.counts().unwrap().messages, 1);

    let mut future = base.clone();
    future.created_ms = now + 300_000;
    future.message_id = vec![0x01; 16];
    assert!(store
        .receive_envelope(receiver, sender, pin, &future, now)
        .is_ok());
    let mut too_future = base.clone();
    too_future.created_ms = now + 300_001;
    too_future.message_id = vec![0x02; 16];
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &too_future, now),
        Err(StorageError::ClockUntrusted)
    ));

    // TTL bounds, overflow, content size, target mismatch.
    let mut bad_ttl = base.clone();
    bad_ttl.message_id = vec![0x03; 16];
    bad_ttl.ttl_seconds = 0;
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &bad_ttl, now),
        Err(StorageError::BadFrame)
    ));
    let mut overflow = base.clone();
    overflow.message_id = vec![0x04; 16];
    overflow.created_ms = u64::MAX - 10;
    overflow.ttl_seconds = 10;
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &overflow, now),
        Err(StorageError::BadFrame)
    ));
    let mut big = base.clone();
    big.message_id = vec![0x05; 16];
    big.content = vec![0u8; 32769];
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &big, now),
        Err(StorageError::BadFrame)
    ));
    let mut wrong_target = base.clone();
    wrong_target.message_id = vec![0x06; 16];
    wrong_target.target = subject(99).target_bytes().to_vec();
    assert!(matches!(
        store.receive_envelope(receiver, sender, pin, &wrong_target, now),
        Err(StorageError::InvalidTarget)
    ));
    assert_eq!(store.counts().unwrap().messages, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn loopback_business_send_deliver_receipt_and_lost_receipt_retry() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 601).unwrap();
    let client_id = generate_identity_at(t, 602).unwrap();
    let sender = subject(31);
    let receiver = subject(32);
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(
            sender.domain_id,
            sender.peer_id,
            client_id.endpoint_id(),
            t,
            deadline,
        )
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(
            receiver.domain_id,
            receiver.peer_id,
            server_id.endpoint_id(),
            t,
            deadline,
        )
        .unwrap();

    let server_cfg = BusinessConfig::new(
        receiver.domain_id,
        receiver.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let client_cfg = BusinessConfig::new(
        sender.domain_id,
        sender.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pin = server_id.endpoint_id();

    let dir_send = unique_dir("send");
    let dir_recv = unique_dir("recv");
    let recv_db = dir_recv.join("recv.sqlite");
    let sender_store_path = dir_send.join("send.sqlite");
    let env = envelope(sender, receiver, b"loopback durable");
    let created = env.created_ms;

    let server_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_store,
            t,
        )
        .await
        .unwrap();
        let db = MessageStore::open(&recv_db).unwrap();
        let mut receipts = Vec::new();
        for _ in 0..2 {
            let msg = conn.receive().await.unwrap();
            let envelope = match msg {
                Message::Envelope(e) => e,
                other => panic!("unexpected {other:?}"),
            };
            let res = db
                .receive_envelope(receiver, sender, server_pin, &envelope, envelope.created_ms)
                .unwrap();
            let receipt = res.receipt.expect("durable receipt");
            conn.send(&Message::Receipt(receipt.clone())).await.unwrap();
            receipts.push((res.duplicate, res.message_count, receipt));
        }
        let counts = db.counts().unwrap();
        (counts, receipts)
    });

    let mut conn = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        t,
    )
    .await
    .unwrap();
    let sender_db = MessageStore::open(&sender_store_path).unwrap();
    let prepared = sender_db
        .prepare_outbound(sender, receiver, server_pin, &env, created)
        .unwrap();
    assert_eq!(prepared.state, DeliveryState::Queued);
    // Network send happens after durable snapshot.
    conn.send(&Message::Envelope(env.clone())).await.unwrap();
    let first_receipt = match conn.receive().await.unwrap() {
        Message::Receipt(r) => r,
        other => panic!("unexpected {other:?}"),
    };
    let snap = sender_db
        .apply_receipt(sender, receiver, server_pin, server_pin, &first_receipt)
        .unwrap();
    assert_eq!(snap.state, DeliveryState::Delivered);

    // Simulate lost receipt/client retry: same ID and content is resent and deduplicated.
    conn.send(&Message::Envelope(env.clone())).await.unwrap();
    let second_receipt = match conn.receive().await.unwrap() {
        Message::Receipt(r) => r,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(second_receipt, first_receipt);
    let snap2 = sender_db
        .apply_receipt(sender, receiver, server_pin, server_pin, &second_receipt)
        .unwrap();
    assert_eq!(snap2.state, DeliveryState::Delivered);
    assert_eq!(sender_db.counts().unwrap().receipt_evidence, 1);

    let (recv_counts, receipts) = server_task.await.unwrap();
    assert_eq!(recv_counts.messages, 1);
    assert_eq!(recv_counts.deliveries, 1);
    assert_eq!(receipts.len(), 2);
    assert!(!receipts[0].0);
    assert!(receipts[1].0);
    assert_eq!(receipts[1].1, 1);

    let _ = std::fs::remove_dir_all(&dir_send);
    let _ = std::fs::remove_dir_all(&dir_recv);
}
