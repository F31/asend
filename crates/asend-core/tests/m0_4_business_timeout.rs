use std::time::{Duration, SystemTime};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::identity::generate_identity_at;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Message, Ping};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0xd1;
    p[0] = tag;
    p[15] = 0xd2;
    Subject::new(d, p)
}

#[tokio::test]
async fn business_read_timeout_is_configurable_and_recovers_for_ping_pong() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1701).unwrap();
    let receiver_id = generate_identity_at(t, 1702).unwrap();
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
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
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
        conn.set_read_timeout(Duration::from_millis(60));
        let _ = ready_tx.send(());
        let err = conn.receive().await.unwrap_err();
        assert!(format!("{err:?}").contains("timeout") || format!("{err}").contains("timeout"));
        let msg = conn.receive().await.unwrap();
        assert!(matches!(msg, Message::Ping(Ping { nonce: 9 })));
        msg
    });
    let mut conn = connect_business(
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
    let _ = ready_rx.await;
    tokio::time::sleep(Duration::from_millis(90)).await;
    conn.send(&Message::Ping(Ping { nonce: 9 })).await.unwrap();
    let pong = conn.receive().await.unwrap();
    assert!(matches!(pong, Message::Pong(Ping { nonce: 9 })));
    let received = server.await.unwrap();
    assert!(matches!(received, Message::Ping(Ping { nonce: 9 })));
}
