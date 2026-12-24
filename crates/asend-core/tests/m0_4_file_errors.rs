use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::data::DataChannel;
use asend_core::files::{FileManager, FileManifest, ManifestEntry, TransferKey, TransferState};
use asend_core::identity::generate_identity_at;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Entry as WireEntry, Manifest, Message, Offer};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::Subject;
use asend_core::transfer::receive_file_transfer_scheduled;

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
    d[15] = 0x61;
    p[0] = tag;
    p[15] = 0x62;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04t-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn block_hash_mismatch_reports_paused_state_reason() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 2301).unwrap();
    let receiver_id = generate_identity_at(t, 2302).unwrap();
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
    let dir = uniq("errors");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x75u8; 16];
    let manifest = FileManifest::build(
        tid,
        4096,
        vec![ManifestEntry::new(1, "a.bin", 8192, 1).unwrap()],
    )
    .unwrap();
    let biz_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let biz_addr = biz_listener.local_addr().unwrap();
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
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
        let result = receive_file_transfer_scheduled(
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
        .await;
        (result, mgr)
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
    let block_data = vec![5u8; 4096];
    data.send_block(1, 0, [0xabu8; 32], block_data)
        .await
        .unwrap();
    conn.set_read_timeout(Duration::from_millis(500));
    let state = match conn.receive().await.unwrap() {
        Message::State(s) => s,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(state.state, "PAUSED");
    assert_eq!(state.route_epoch, epoch);
    assert!(
        state
            .reason
            .unwrap_or_default()
            .contains("BLOCK_HASH_MISMATCH"),
        "reason missing BLOCK_HASH_MISMATCH"
    );
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    // Receiver keeps waiting for a new D after the error; drop control to end it.
    drop(data);
    drop(conn);
    let (result, mgr) = recv_task.await.unwrap();
    assert!(result.is_err());
    let _ = mgr;
    // Status is persisted as PAUSED; reopen the database to check after receiver task ends.
    let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Paused);
    let _ = std::fs::remove_dir_all(&dir);
}
