use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::duplex::BusinessDuplex;
use asend_core::identity::generate_identity_at;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Envelope, Message, Ping, Receipt};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0xb1;
    p[0] = tag;
    p[15] = 0xb2;
    Subject::new(d, p)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn business_duplex_concurrent_read_write_timer_pump_and_shutdown() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1501).unwrap();
    let receiver_id = generate_identity_at(t, 1502).unwrap();
    let sender_pin = sender_id.endpoint_id();
    let receiver_pin = receiver_id.endpoint_id();
    let policy = ProviderPolicy::default();
    let mut sender_bindings = BindingStore::new();
    sender_bindings
        .register_pending(
            receiver_subj.domain_id,
            receiver_subj.peer_id,
            receiver_pin,
            t,
            deadline,
        )
        .unwrap();
    let mut receiver_bindings = BindingStore::new();
    receiver_bindings
        .register_pending(
            sender_subj.domain_id,
            sender_subj.peer_id,
            sender_pin,
            t,
            deadline,
        )
        .unwrap();
    let sender_cfg = BusinessConfig::new(
        sender_subj.domain_id,
        sender_subj.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let receiver_cfg = BusinessConfig::new(
        receiver_subj.domain_id,
        receiver_subj.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut conn = accept_business(
            &listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut receiver_bindings,
            t,
        )
        .await
        .unwrap();
        conn.send(&Message::Ping(Ping { nonce: 77 })).await.unwrap();
        let mut got_pong = false;
        let mut got_envelope = false;
        let mut got_ping = false;
        while !(got_pong && got_envelope && got_ping) {
            match conn.receive().await.unwrap() {
                Message::Pong(p) => {
                    assert_eq!(p.nonce, 77);
                    got_pong = true;
                }
                Message::Envelope(env) => {
                    got_envelope = true;
                    conn.send(&Message::Receipt(Receipt {
                        message_id: env.message_id,
                        result: 2,
                        endpoint_id: receiver_pin.to_vec(),
                    }))
                    .await
                    .unwrap();
                }
                Message::Ping(p) if p.nonce == 88 => got_ping = true,
                other => panic!("unexpected {other:?}"),
            }
        }
        (got_pong, got_envelope, got_ping)
    });
    let conn = connect_business(
        addr,
        &policy,
        &sender_id,
        &sender_cfg,
        receiver_pin,
        &[],
        &mut sender_bindings,
        t,
    )
    .await
    .unwrap();
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let mut duplex = BusinessDuplex::start(
        conn,
        scheduler.clone(),
        [1; 16],
        receiver_subj,
        Duration::from_millis(10),
    )
    .unwrap();
    // External work queued directly in the shared scheduler is pumped by writer ticks.
    scheduler
        .submit_control_message(
            [1; 16],
            receiver_subj,
            16,
            Some(Message::Ping(Ping { nonce: 88 })),
            SystemTime::now(),
        )
        .unwrap();
    let envelope = Message::Envelope(Envelope {
        message_id: vec![9; 16],
        conversation_id: vec![8; 16],
        target: receiver_subj.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"duplex".to_vec(),
        created_ms: now_ms(),
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    });
    duplex.send(envelope).await.unwrap();
    let mut got_ping = false;
    let mut got_receipt = false;
    let mut got_pong88 = false;
    while !(got_ping && got_receipt && got_pong88) {
        match duplex.receive().await.unwrap() {
            Message::Ping(p) => {
                assert_eq!(p.nonce, 77);
                got_ping = true;
            }
            Message::Receipt(r) => {
                assert_eq!(r.message_id, vec![9; 16]);
                assert_eq!(r.result, 2);
                got_receipt = true;
            }
            Message::Pong(p) => {
                assert_eq!(p.nonce, 88);
                got_pong88 = true;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let (pong, envelope, ping) = server.await.unwrap();
    assert!(pong && envelope && ping);
    let stats = scheduler.stats();
    assert_eq!(stats.control_items, 0);
    assert_eq!(stats.app_items, 0);
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.in_flight, 0);
    let budget = load.budget.snapshot();
    assert_eq!(budget.control_items, 0);
    assert_eq!(budget.app_items, 0);
    assert_eq!(budget.tx_slots, 0);
    assert!(load.budget.peak_snapshot().control_items >= 1);
    assert!(load.budget.peak_snapshot().app_items >= 1);
    duplex.shutdown().await;
}
