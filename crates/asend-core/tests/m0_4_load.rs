use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, BusinessError,
    ProviderPolicy,
};
use asend_core::data::DataChannel;
use asend_core::identity::generate_identity_at;
use asend_kernel::BindingStore;
use asend_kernel::Subject;
use asend_kernel::{blake3_32, FileError, FileManifest, ManifestEntry, TransferKey, TransferState};
use asend_kernel::{
    pressure_value, BudgetSnapshot, CongestionController, CongestionLevel, Direction, Lifecycle,
    LoadControl, LoadError, NodeBudget, RevocationGate, ShutdownController,
};
use asend_protocol::{Envelope, Message, Ping};
use asend_store_sqlite::FileManager;
use asend_store_sqlite::MessageStore;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x41;
    p[0] = tag;
    p[15] = 0x42;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn congestion_levels_hysteresis_example_and_st15_recovery() {
    let mut c = CongestionController::new(8);
    assert_eq!(c.level(), CongestionLevel::L0);
    assert_eq!(c.concurrency(), 8);
    c.observe(62);
    c.observe(67);
    assert_eq!(c.observe(83), Some(CongestionLevel::L2));
    assert_eq!(c.level(), CongestionLevel::L2);
    assert_eq!(c.concurrency(), 4, "entering L2 halves concurrency");
    // 50 is not strictly below 60-10, so it does not count toward recovery.
    assert_eq!(c.observe(50), None);
    for _ in 0..9 {
        assert_eq!(c.observe(49), None);
    }
    assert_eq!(c.observe(49), Some(CongestionLevel::L1));
    // Recover to L0 after 10 windows below 40-10.
    for _ in 0..9 {
        assert_eq!(c.observe(29), None);
    }
    assert_eq!(c.observe(29), Some(CongestionLevel::L0));
    // Concurrency recovers one slot per 10s stable step at L0.
    assert_eq!(c.concurrency(), 4);
    for _ in 0..4 {
        c.stable_step();
    }
    assert_eq!(c.concurrency(), 8);

    // ST15: forced L4 with pressure 20 drops one level per 10 windows, 40 windows to L0.
    let mut c = CongestionController::new(8);
    c.force_l4();
    assert_eq!(c.level(), CongestionLevel::L4);
    assert_eq!(c.concurrency(), 4);
    let mut transitions = Vec::new();
    for _ in 0..40 {
        if let Some(level) = c.observe(20) {
            transitions.push(level);
        }
    }
    assert_eq!(
        transitions,
        vec![
            CongestionLevel::L3,
            CongestionLevel::L2,
            CongestionLevel::L1,
            CongestionLevel::L0
        ]
    );
    assert_eq!(pressure_value(0.5, 0.0, 0.0, 0), 50);
    assert_eq!(pressure_value(0.0, 0.0, 0.0, 1000), 50);
    assert_eq!(pressure_value(0.0, 0.0, 0.0, 4000), 100);
}

#[test]
fn node_budget_limits_no_partial_reservations_and_raii_release() {
    let budget = NodeBudget::new();
    // Control reserve is separate and bounded to 256 items / 256 KiB.
    {
        let c = budget.reserve_control(256 * 1024).unwrap();
        assert_eq!(budget.snapshot().control_items, 1);
        assert!(matches!(
            budget.reserve_control(1),
            Err(LoadError::TooManyBytes)
        ));
        drop(c);
    }
    assert_eq!(budget.snapshot().control_items, 0);
    let mut controls = Vec::new();
    for _ in 0..256 {
        controls.push(budget.reserve_control(1).unwrap());
    }
    assert!(matches!(
        budget.reserve_control(1),
        Err(LoadError::TooManyItems)
    ));
    drop(controls);

    // Application limits: global 512 items/2 MiB and per-endpoint 64/256 KiB.
    let ep = [7u8; 16];
    let other = [8u8; 16];
    let mut app = Vec::new();
    for _ in 0..64 {
        app.push(budget.reserve_application(ep, 4096).unwrap());
    }
    assert!(matches!(
        budget.reserve_application(ep, 1),
        Err(LoadError::PerEndpointLimit)
    ));
    let other_ok = budget.reserve_application(other, 4096).unwrap();
    drop(app);
    assert_eq!(budget.snapshot().app_items, 1);
    drop(other_ok);
    let mut bigs = Vec::new();
    for i in 0..8u8 {
        let ep_i = [20 + i; 16];
        bigs.push(budget.reserve_application(ep_i, 256 * 1024).unwrap());
    }
    assert!(matches!(
        budget.reserve_application(other, 1),
        Err(LoadError::TooManyBytes)
    ));
    drop(bigs);
    assert_eq!(budget.snapshot().app_items, 0);

    // File slots: 4 tx + 4 rx independently, max 4 MiB per slot.
    let mut tx = Vec::new();
    for _ in 0..4 {
        tx.push(
            budget
                .reserve_file_slot(Direction::Tx, 4 * 1024 * 1024)
                .unwrap(),
        );
    }
    assert!(matches!(
        budget.reserve_file_slot(Direction::Tx, 1),
        Err(LoadError::FileSlotsExhausted)
    ));
    let rx = budget.reserve_file_slot(Direction::Rx, 4096).unwrap();
    assert!(matches!(
        budget.reserve_file_slot(Direction::Rx, 4 * 1024 * 1024 + 1),
        Err(LoadError::InvalidSize)
    ));
    drop(tx);
    drop(rx);

    // Manifest buffer 2 MiB global.
    let _m1 = budget.reserve_manifest(2 * 1024 * 1024).unwrap();
    assert!(matches!(
        budget.reserve_manifest(1),
        Err(LoadError::ManifestBudgetExceeded)
    ));
    let snap = budget.snapshot();
    assert_eq!(snap.manifest_bytes, 2 * 1024 * 1024);
}

#[test]
fn revocation_stops_new_writes_and_shutdown_marks_unfinished_paused() {
    let target = subj(1);
    let other = subj(2);
    let mut gate = RevocationGate::new();
    let mut writes_before = 0;
    let mut writes_after = 0;
    let mut revoked = false;
    for i in 0..10 {
        if gate.check_write(&target).is_ok() {
            if revoked {
                writes_after += 1;
            } else {
                writes_before += 1;
            }
        } else {
            assert!(gate.is_revoked(&target));
        }
        if i == 4 {
            gate.revoke(target);
            revoked = true;
            assert_eq!(gate.revoked_count(), 1);
            assert!(gate.check_write(&other).is_ok());
        }
    }
    assert_eq!(writes_before, 5);
    assert_eq!(writes_after, 0, "no new authorized writes after revocation");

    let mut shutdown = ShutdownController::new();
    assert_eq!(shutdown.state(), Lifecycle::Running);
    shutdown.enqueue().unwrap();
    shutdown.enqueue().unwrap();
    shutdown.enqueue().unwrap();
    shutdown.begin_shutdown().unwrap();
    assert!(shutdown.permits_revoked());
    assert!(matches!(shutdown.enqueue(), Err(LoadError::Busy)));
    assert!(matches!(
        shutdown.finish_shutdown(),
        Err(LoadError::InvalidState)
    ));
    assert_eq!(shutdown.drain_unfinished_to_paused(), 3);
    shutdown.save_checkpoint().unwrap();
    let report = shutdown.finish_shutdown().unwrap();
    assert_eq!(report.paused_unfinished, 3);
    assert_eq!(report.queued, 0);
    assert!(report.checkpoint_saved);
    assert_eq!(shutdown.state(), Lifecycle::Stopped);
    assert!(matches!(shutdown.enqueue(), Err(LoadError::Busy)));
}

fn percentile(samples: &[u128], p: f64) -> u128 {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let idx = ((p * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted[idx.min(sorted.len() - 1)]
}

#[tokio::test]
async fn mixed_text_control_and_file_blocks_with_budget_peaks_and_revocation() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(11);
    let receiver_subj = subj(12);
    let sender_id = generate_identity_at(t, 1101).unwrap();
    let receiver_id = generate_identity_at(t, 1102).unwrap();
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
    let dir = uniq("mixed");
    let load = Arc::new(LoadControl::new(8));
    let file_target = subj(13);
    let biz_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let biz_addr = biz_listener.local_addr().unwrap();
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();

    // File transfer setup for a 20-block file; sender stops after revocation.
    let file_tid = [0x66u8; 16];
    let file_manifest = FileManifest::build(
        file_tid,
        4096,
        vec![
            ManifestEntry::new(1, "mix", 0, 2).unwrap(),
            ManifestEntry::new(2, "mix/f.bin", 20 * 4096, 1).unwrap(),
        ],
    )
    .unwrap();
    let file_mgr = FileManager::open(&dir.join("file.sqlite"), &dir.join("file-root")).unwrap();
    let file_key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, file_tid);
    file_mgr
        .create_offer(&file_key, &file_manifest, now_ms())
        .unwrap();
    file_mgr.accept(&file_key, now_ms()).unwrap();
    let file_ticket = file_mgr.ticket(&file_key).unwrap();

    let business_receiver_id = receiver_id.clone();
    let business_dir = dir.clone();
    let business_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &business_receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut receiver_bindings,
            t,
        )
        .await
        .unwrap();
        let store = MessageStore::open(&business_dir.join("recv.sqlite")).unwrap();
        let mut received = 0usize;
        loop {
            match conn.receive().await {
                Ok(Message::Envelope(env)) => {
                    let res = store
                        .receive_envelope(
                            receiver_subj,
                            sender_subj,
                            receiver_pin,
                            &env,
                            env.created_ms,
                        )
                        .unwrap();
                    conn.send(&Message::Receipt(res.receipt.unwrap()))
                        .await
                        .unwrap();
                    received += 1;
                }
                Ok(Message::Ping(_)) => {}
                Ok(_) => {}
                Err(_) => break,
            }
        }
        received
    });

    let receiver_file_id = receiver_id.clone();
    let file_server = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&data_listener, &receiver_file_id, Some(sender_pin), &[])
            .await
            .unwrap();
        ch.receive_open(&file_mgr, &file_key, now_ms())
            .await
            .unwrap();
        let mut blocks = 0usize;
        loop {
            match ch.receive_and_apply(&file_mgr, &file_key, 1).await {
                Ok(asend_core::data::DataOutcome::Block) => blocks += 1,
                Ok(asend_core::data::DataOutcome::End) => break,
                Err(_) => {
                    let _ = file_mgr.pause_on_disconnect(&file_key);
                    break;
                }
            }
        }
        let status = file_mgr.status(&file_key).unwrap();
        (blocks, status.state)
    });

    let sender_file_id = sender_id.clone();
    let file_load = load.clone();
    let file_sender = tokio::spawn(async move {
        let mut ch = DataChannel::connect(data_addr, &sender_file_id, Some(receiver_pin), &[])
            .await
            .unwrap();
        ch.attach_load(file_load.clone(), file_target);
        ch.send_open_id(file_tid, 1, &file_ticket).await.unwrap();
        let mut writes = 0usize;
        let mut writes_after_revoke = 0usize;
        let mut revoked = false;
        let mut stop_start = Instant::now();
        for i in 0..20u32 {
            if i == 5 {
                file_load.revoke(file_target);
                revoked = true;
                stop_start = Instant::now();
            }
            let data = vec![i as u8; 4096];
            let res = ch
                .send_block(2, u64::from(i) * 4096, blake3_32(&data), data)
                .await;
            match res {
                Ok(()) => {
                    if revoked {
                        writes_after_revoke += 1;
                    } else {
                        writes += 1;
                    }
                }
                Err(FileError::Load(LoadError::Revoked)) => break,
                Err(other) => panic!("unexpected file send error {other:?}"),
            }
        }
        let stop = stop_start.elapsed();
        drop(ch);
        (writes, writes_after_revoke, stop)
    });

    let mut conn = connect_business(
        biz_addr,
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
    conn.attach_load(load.clone());
    let mut message_latencies = Vec::new();
    let mut control_latencies = Vec::new();
    let mut failures = 0usize;
    let make_env = |i: u32| Envelope {
        message_id: {
            let mut id = [0u8; 16];
            id[0] = i as u8;
            id[15] = 0x99;
            id.to_vec()
        },
        conversation_id: vec![0x55; 16],
        target: receiver_subj.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"mixed".to_vec(),
        created_ms: now_ms(),
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    for i in 0..20u32 {
        let start = Instant::now();
        conn.send(&Message::Envelope(make_env(i))).await.unwrap();
        match conn.receive().await {
            Ok(Message::Receipt(_)) => message_latencies.push(start.elapsed().as_micros()),
            _ => failures += 1,
        }
        if i % 4 == 0 {
            let cstart = Instant::now();
            conn.send(&Message::Ping(Ping { nonce: i })).await.unwrap();
            match conn.receive().await {
                Ok(Message::Pong(_)) => control_latencies.push(cstart.elapsed().as_micros()),
                _ => failures += 1,
            }
        }
    }
    let peak: BudgetSnapshot = load.budget.peak_snapshot();
    load.revoke(receiver_subj);
    assert!(matches!(
        conn.send(&Message::Envelope(make_env(99))).await,
        Err(BusinessError::Load(LoadError::Revoked))
    ));
    load.begin_shutdown().unwrap();
    assert!(matches!(
        conn.send(&Message::Envelope(make_env(100))).await,
        Err(BusinessError::Load(LoadError::Busy))
    ));
    load.save_checkpoint().unwrap();
    let shutdown_report = load.finish_shutdown().unwrap();
    assert!(shutdown_report.checkpoint_saved);
    assert_eq!(load.lifecycle(), Lifecycle::Stopped);
    assert!(matches!(
        conn.send(&Message::Envelope(make_env(101))).await,
        Err(BusinessError::Load(LoadError::Busy))
    ));
    drop(conn);
    let received = business_task.await.unwrap();
    let (blocks, file_state) = file_server.await.unwrap();
    let (writes, writes_after_revoke, stop) = file_sender.await.unwrap();

    assert_eq!(received, 20);
    assert_eq!(failures, 0);
    assert_eq!(writes, 5);
    assert_eq!(writes_after_revoke, 0, "no file block written after revoke");
    assert_eq!(blocks, 5);
    assert_eq!(file_state, TransferState::Paused);
    assert_eq!(peak.tx_slots, 1);
    assert!(peak.app_items >= 1);
    assert!(peak.control_items >= 1);
    assert!(!message_latencies.is_empty());
    assert!(!control_latencies.is_empty());
    let p50 = percentile(&message_latencies, 0.50);
    let p95 = percentile(&message_latencies, 0.95);
    let p99 = percentile(&message_latencies, 0.99);
    let cp99 = percentile(&control_latencies, 0.99);
    println!(
        "M04_TIMELINE messages=20 controls=5 failures={failures} p50_us={p50} p95_us={p95} p99_us={p99} control_p99_us={cp99} peak_app_items={} peak_app_bytes={} peak_control_items={} file_blocks_written={blocks} writes_after_revoke={writes_after_revoke} revoke_stop_us={} peak_file_slots={}",
        peak.app_items,
        peak.app_bytes,
        peak.control_items,
        stop.as_micros(),
        peak.tx_slots
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn data_receiver_rx_slot_backpressure_and_release() {
    let t = SystemTime::now();
    let sender_id = generate_identity_at(t, 1401).unwrap();
    let receiver_id = generate_identity_at(t, 1402).unwrap();
    let sender_pin = sender_id.endpoint_id();
    let receiver_pin = receiver_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let dir = uniq("rxslot");
    let mgr = FileManager::open(&dir.join("f.sqlite"), &dir.join("root")).unwrap();
    let tid = [0x79u8; 16];
    let key = TransferKey::new(subj(41), subj(42), receiver_pin, tid);
    let manifest = FileManifest::build(
        tid,
        4096,
        vec![ManifestEntry::new(1, "a.bin", 4, 1).unwrap()],
    )
    .unwrap();
    mgr.create_offer(&key, &manifest, now_ms()).unwrap();
    mgr.accept(&key, now_ms()).unwrap();
    let ticket = mgr.ticket(&key).unwrap();
    let load = Arc::new(LoadControl::new(8));
    let target = subj(43);

    let mut guards = Vec::new();
    for _ in 0..4 {
        guards.push(load.budget.reserve_file_slot(Direction::Rx, 1).unwrap());
    }
    let receiver_load = load.clone();
    let sender = tokio::spawn({
        let sender_id = sender_id.clone();
        async move {
            let mut ch = DataChannel::connect(addr, &sender_id, Some(receiver_pin), &[])
                .await
                .unwrap();
            ch.send_open_id(tid, 1, &ticket).await.unwrap();
            ch
        }
    });
    let mut recv_ch = DataChannel::accept(&listener, &receiver_id, Some(sender_pin), &[])
        .await
        .unwrap();
    recv_ch.attach_load(receiver_load, target);
    let result = recv_ch.receive_open(&mgr, &key, now_ms()).await;
    assert!(matches!(
        result,
        Err(FileError::Load(LoadError::FileSlotsExhausted))
    ));
    let _sender = sender.await.unwrap();
    drop(recv_ch);
    drop(guards);
    assert_eq!(load.budget.snapshot().rx_slots, 0);
    assert_eq!(mgr.status(&key).unwrap().epoch, 1);

    let receiver_load = load.clone();
    let sender = tokio::spawn({
        let sender_id = sender_id.clone();
        async move {
            let mut ch = DataChannel::connect(addr, &sender_id, Some(receiver_pin), &[])
                .await
                .unwrap();
            ch.send_open_id(tid, 1, &ticket).await.unwrap();
            ch
        }
    });
    let mut recv_ch = DataChannel::accept(&listener, &receiver_id, Some(sender_pin), &[])
        .await
        .unwrap();
    recv_ch.attach_load(receiver_load, target);
    recv_ch.receive_open(&mgr, &key, now_ms()).await.unwrap();
    assert_eq!(load.budget.snapshot().rx_slots, 1);
    let _sender = sender.await.unwrap();
    drop(recv_ch);
    assert_eq!(load.budget.snapshot().rx_slots, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shutdown_reclaims_resources_and_enforces_timeout() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let mut shutdown = ShutdownController::new();
    shutdown.acquire_handle().unwrap();
    shutdown.acquire_timer().unwrap();
    shutdown.enqueue().unwrap();
    assert_eq!(shutdown.handles(), 1);
    assert_eq!(shutdown.timers(), 1);
    shutdown
        .begin_shutdown_at(t0, Duration::from_millis(100))
        .unwrap();
    assert_eq!(shutdown.drain_unfinished_to_paused(), 1);
    shutdown.save_checkpoint().unwrap();
    assert!(matches!(
        shutdown.finish_shutdown_at(t0 + Duration::from_millis(50)),
        Err(LoadError::Busy)
    ));
    shutdown.release_handle().unwrap();
    shutdown.release_timer().unwrap();
    let report = shutdown
        .finish_shutdown_at(t0 + Duration::from_millis(60))
        .unwrap();
    assert!(!report.timed_out);
    assert_eq!(shutdown.handles(), 0);
    assert_eq!(shutdown.timers(), 0);
    assert_eq!(shutdown.state(), Lifecycle::Stopped);

    let mut timed_out = ShutdownController::new();
    timed_out.acquire_handle().unwrap();
    timed_out.acquire_timer().unwrap();
    timed_out
        .begin_shutdown_at(t0, Duration::from_millis(100))
        .unwrap();
    timed_out.save_checkpoint().unwrap();
    let report = timed_out
        .finish_shutdown_at(t0 + Duration::from_millis(101))
        .unwrap();
    assert!(report.timed_out);
    assert_eq!(timed_out.handles(), 0);
    assert_eq!(timed_out.timers(), 0);
    assert_eq!(timed_out.state(), Lifecycle::Stopped);

    let mut missing = ShutdownController::new();
    assert!(matches!(
        missing.release_handle(),
        Err(LoadError::InvalidState)
    ));
    assert!(matches!(
        missing.release_timer(),
        Err(LoadError::InvalidState)
    ));
    assert!(matches!(
        missing.finish_shutdown_at(t0),
        Err(LoadError::InvalidState)
    ));
}
