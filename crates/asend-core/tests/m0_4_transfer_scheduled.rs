use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::data::DataChannel;
use asend_core::files::{
    blake3_32, FileManager, FileManifest, ManifestEntry, TransferKey, TransferState,
};
use asend_core::identity::generate_identity_at;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Entry as WireEntry, Manifest, Message, Offer, Ping, State, Status};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::Subject;
use asend_core::transfer::{
    receive_file_transfer_scheduled, resume_file_transfer_scheduled, send_file_transfer_scheduled,
};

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
    d[15] = 0x81;
    p[0] = tag;
    p[15] = 0x82;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04f-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn scheduled_file_transfer_routes_control_and_data_through_scheduler() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1401).unwrap();
    let receiver_id = generate_identity_at(t, 1402).unwrap();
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
    let caps = ["durable_receipt", "envelope", "file_v1", "route_epoch"];
    let sender_cfg = BusinessConfig::new(
        sender_subj.domain_id,
        sender_subj.peer_id,
        &caps,
        &["file_v1"],
        16_384,
    )
    .unwrap();
    let receiver_cfg = BusinessConfig::new(
        receiver_subj.domain_id,
        receiver_subj.peer_id,
        &caps,
        &["file_v1"],
        16_384,
    )
    .unwrap();
    let dir = uniq("scheduled");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(source_dir.join("box")).unwrap();
    let content: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(source_dir.join("box").join("a.bin"), &content).unwrap();
    let tid = [0x54u8; 16];
    let manifest = FileManifest::build(
        tid,
        16_384,
        vec![
            ManifestEntry::new(1, "box", 0, 2).unwrap(),
            ManifestEntry::new(2, "box/a.bin", content.len() as u64, 1).unwrap(),
        ],
    )
    .unwrap();

    let biz_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let biz_addr = biz_listener.local_addr().unwrap();
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let recv_root = dir.join("recv-root");
    let recv_db = dir.join("recv.sqlite");
    let recv_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &biz_listener,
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
        let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
        let load = Arc::new(LoadControl::new(8));
        let scheduler = TrafficScheduler::new(load.clone());
        let echo = receive_file_transfer_scheduled(
            &mut conn,
            &scheduler,
            [2; 16],
            sender_subj,
            &data_listener,
            &receiver_id,
            Some(sender_pin),
            &mgr,
            receiver_subj,
            now_ms(),
            &[],
            scheduler.load().clone(),
            receiver_subj,
        )
        .await
        .unwrap();
        let stats = scheduler.stats();
        let budget = load.budget.snapshot();
        (echo, stats, budget, recv_db, recv_root)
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
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let other_target = subj(9);
    let other_endpoint = [9u8; 16];
    scheduler
        .submit_control_message(
            other_endpoint,
            other_target,
            16,
            Some(Message::Ping(Ping { nonce: 99 })),
            SystemTime::now(),
        )
        .unwrap();
    let sent_echo = send_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        receiver_subj,
        data_addr,
        &sender_id,
        receiver_pin,
        &manifest,
        &source_dir,
        &[],
    )
    .await
    .unwrap();
    let stats = scheduler.stats();
    assert_eq!(stats.control_items, 1);
    assert_eq!(stats.app_items, 0);
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.in_flight, 0);
    let budget = load.budget.snapshot();
    assert_eq!(budget.control_items, 1);
    assert_eq!(budget.app_items, 0);
    assert_eq!(budget.tx_slots, 0);
    let peak = load.budget.peak_snapshot();
    assert_eq!(peak.control_items, 1);
    assert!(peak.app_items >= 1);
    assert!(peak.tx_slots >= 1);
    assert_eq!(scheduler.revoke(other_target), 1);
    assert_eq!(load.budget.snapshot().control_items, 0);
    drop(conn);

    let (recv_echo, recv_stats, recv_budget, recv_db, recv_root) = recv_task.await.unwrap();
    assert_eq!(sent_echo, recv_echo);
    assert_eq!(recv_stats.control_items, 0);
    assert_eq!(recv_stats.app_items, 0);
    assert_eq!(recv_stats.data_items, 0);
    assert_eq!(recv_stats.in_flight, 0);
    assert_eq!(recv_budget.control_items, 0);
    assert_eq!(recv_budget.app_items, 0);
    let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Saved);
    assert_eq!(
        std::fs::read(recv_root.join("output").join("box").join("a.bin")).unwrap(),
        content
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn scheduled_resume_uses_scheduler_and_completes_saved() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1451).unwrap();
    let receiver_id = generate_identity_at(t, 1452).unwrap();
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
    let caps = ["durable_receipt", "envelope", "file_v1", "route_epoch"];
    let sender_cfg = BusinessConfig::new(
        sender_subj.domain_id,
        sender_subj.peer_id,
        &caps,
        &["file_v1"],
        65_536,
    )
    .unwrap();
    let receiver_cfg = BusinessConfig::new(
        receiver_subj.domain_id,
        receiver_subj.peer_id,
        &caps,
        &["file_v1"],
        65_536,
    )
    .unwrap();
    let dir = uniq("scheduled-resume");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let content: Vec<u8> = (0..10_000u32).map(|i| (i % 197) as u8).collect();
    std::fs::write(source_dir.join("a.bin"), &content).unwrap();
    let tid = [0x57u8; 16];
    let manifest = FileManifest::build(
        tid,
        4096,
        vec![ManifestEntry::new(1, "a.bin", content.len() as u64, 1).unwrap()],
    )
    .unwrap();
    let biz_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let biz_addr = biz_listener.local_addr().unwrap();
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let recv_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &biz_listener,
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
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let load = Arc::new(LoadControl::new(8));
        let scheduler = TrafficScheduler::new(load);
        let echo = receive_file_transfer_scheduled(
            &mut conn,
            &scheduler,
            [2; 16],
            sender_subj,
            &data_listener,
            &receiver_id,
            Some(sender_pin),
            &mgr,
            receiver_subj,
            now_ms(),
            &[],
            scheduler.load().clone(),
            receiver_subj,
        )
        .await
        .unwrap();
        (echo, scheduler.stats())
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
    conn.send(&Message::Offer(Offer {
        transfer_id: tid.to_vec(),
        manifest_id: manifest.manifest_id.to_vec(),
        count: manifest.entries.len() as u32,
        total_bytes: manifest.total_bytes,
        block_bytes: manifest.block_bytes,
    }))
    .await
    .unwrap();
    let entries: Vec<WireEntry> = manifest
        .entries
        .iter()
        .map(|e| WireEntry {
            file_id: e.file_id,
            path: e.path.clone(),
            size: e.size,
            kind: e.kind,
        })
        .collect();
    conn.send(&Message::Manifest(Manifest {
        transfer_id: tid.to_vec(),
        page: 0,
        entries,
        last: 1,
    }))
    .await
    .unwrap();
    let accept = match conn.receive().await.unwrap() {
        Message::Accept(a) => a,
        other => panic!("unexpected {other:?}"),
    };
    let epoch = accept.route_epoch;
    let ticket: [u8; 32] = accept.ticket.as_slice().try_into().unwrap();
    let mut data = DataChannel::connect(data_addr, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    data.send_open_id(tid, epoch, &ticket).await.unwrap();
    data.send_block(1, 0, blake3_32(&content[..4096]), content[..4096].to_vec())
        .await
        .unwrap();
    drop(data);
    let pause_deadline = Instant::now() + Duration::from_secs(2);
    let (state, route_epoch) = loop {
        conn.send(&Message::Status(Status {
            transfer_id: tid.to_vec(),
        }))
        .await
        .unwrap();
        match conn.receive().await.unwrap() {
            Message::State(State {
                state, route_epoch, ..
            }) => {
                if state == "PAUSED" || Instant::now() >= pause_deadline {
                    break (state, route_epoch);
                }
            }
            other => panic!("unexpected {other:?}"),
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(state, "PAUSED");
    assert_eq!(route_epoch, epoch);
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let echo = resume_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        receiver_subj,
        data_addr,
        &sender_id,
        receiver_pin,
        &manifest,
        &source_dir,
        epoch,
        &[],
    )
    .await
    .unwrap();
    assert_eq!(scheduler.stats().in_flight, 0);
    assert_eq!(load.budget.snapshot().tx_slots, 0);
    drop(conn);
    let (recv_echo, recv_stats) = recv_task.await.unwrap();
    assert_eq!(echo, recv_echo);
    assert_eq!(recv_stats.in_flight, 0);
    assert_eq!(recv_stats.control_items, 0);
    assert_eq!(recv_stats.app_items, 0);
    assert_eq!(recv_stats.data_items, 0);
    let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Saved);
    assert_eq!(
        std::fs::read(recv_root.join("output").join("a.bin")).unwrap(),
        content
    );
    let _ = std::fs::remove_dir_all(&dir);
}
