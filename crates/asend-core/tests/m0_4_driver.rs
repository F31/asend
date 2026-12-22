use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::driver::pump_business_once;
use asend_core::identity::generate_identity_at;
use asend_core::load::{Lifecycle, LoadControl, LoadError};
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Envelope, Message, Ping, Receipt};
use asend_core::scheduler::{Priority, TrafficScheduler};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x21;
    p[0] = tag;
    p[15] = 0x22;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04d-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn scheduler_driver_pumps_real_business_connection_with_revocation_and_shutdown() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1201).unwrap();
    let receiver_id = generate_identity_at(t, 1202).unwrap();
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
    let dir = uniq("driver");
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
        let mut envelopes = 0usize;
        let mut pings = 0usize;
        loop {
            match conn.receive().await {
                Ok(Message::Envelope(env)) => {
                    envelopes += 1;
                    conn.send(&Message::Receipt(Receipt {
                        message_id: env.message_id,
                        result: 2,
                        endpoint_id: receiver_pin.to_vec(),
                    }))
                    .await
                    .unwrap();
                }
                Ok(Message::Ping(_)) => pings += 1,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        (envelopes, pings)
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
    let load = Arc::new(LoadControl::new(8));
    let mut sched = TrafficScheduler::new(load.clone());
    let now = SystemTime::now();
    let created_ms = now.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let make_env = |id_byte: u8| {
        Message::Envelope(Envelope {
            message_id: vec![id_byte; 16],
            conversation_id: vec![0x55; 16],
            target: receiver_subj.target_bytes().to_vec(),
            kind: 1,
            content_type: "text/plain".into(),
            content: b"driver".to_vec(),
            created_ms,
            ttl_seconds: 3600,
            delivery: 3,
            correlation_id: None,
            group_epoch: None,
            required: Vec::new(),
            hops_left: None,
            operation: None,
            reply_mode: None,
        })
    };
    let revoked_target = subj(9);
    sched
        .submit_app_message(
            [1; 16],
            receiver_subj,
            Priority::P1,
            128,
            Some(make_env(1)),
            now,
        )
        .unwrap();
    sched
        .submit_app_message(
            [1; 16],
            revoked_target,
            Priority::P1,
            128,
            Some(make_env(2)),
            now,
        )
        .unwrap();
    sched
        .submit_control_message(
            [2; 16],
            receiver_subj,
            32,
            Some(Message::Ping(Ping { nonce: 7 })),
            now,
        )
        .unwrap();
    assert_eq!(sched.revoke(revoked_target), 1);
    assert_eq!(sched.stats().app_items, 1);
    assert_eq!(sched.stats().control_items, 1);

    let sent = pump_business_once(&mut conn, &mut sched, 10).await.unwrap();
    assert_eq!(sent, 2);
    assert!(matches!(conn.receive().await.unwrap(), Message::Pong(_)));
    assert!(matches!(conn.receive().await.unwrap(), Message::Receipt(_)));
    let stats = sched.stats();
    assert_eq!(stats.app_items, 0);
    assert_eq!(stats.control_items, 0);
    assert_eq!(stats.in_flight, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().control_items, 0);
    assert!(sched.peak_budget().app_items >= 1);
    assert!(sched.peak_budget().control_items >= 1);

    // Shutdown: queued work is paused (not sent), new work rejected; stopped after checkpoint.
    sched
        .submit_app_message(
            [1; 16],
            receiver_subj,
            Priority::P1,
            128,
            Some(make_env(3)),
            now,
        )
        .unwrap();
    sched.begin_shutdown().unwrap();
    assert!(matches!(
        sched.submit_app_message([1; 16], receiver_subj, Priority::P1, 10, None, now),
        Err(LoadError::Busy)
    ));
    assert_eq!(sched.pause_queued_on_shutdown(), 1);
    assert_eq!(
        pump_business_once(&mut conn, &mut sched, 10).await.unwrap(),
        0
    );
    sched.save_checkpoint().unwrap();
    let report = sched.finish_shutdown().unwrap();
    assert!(report.checkpoint_saved);
    assert_eq!(load.lifecycle(), Lifecycle::Stopped);
    assert!(matches!(
        sched.submit_control_message([2; 16], receiver_subj, 10, None, now),
        Err(LoadError::Busy)
    ));
    drop(conn);
    let (envelopes, pings) = server.await.unwrap();
    assert_eq!(envelopes, 1);
    assert_eq!(pings, 1);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = Duration::from_secs(1);
}
