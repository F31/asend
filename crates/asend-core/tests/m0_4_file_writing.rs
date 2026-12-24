use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::data::DataChannel;
use asend_core::files::{
    blake3_32, FileError, FileManager, FileManifest, ManifestEntry, TransferKey, TransferState,
};
use asend_core::identity::generate_identity_at;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Cancel, Entry as WireEntry, Manifest, Message, Offer, State, Status};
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
    d[15] = 0xf1;
    p[0] = tag;
    p[15] = 0xf2;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04r-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn status_then_cancel_while_writing_data() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1901).unwrap();
    let receiver_id = generate_identity_at(t, 1902).unwrap();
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
    let dir = uniq("writing");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x72u8; 16];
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
    data.send_block(1, 0, blake3_32(&block_data), block_data)
        .await
        .unwrap();
    conn.set_read_timeout(Duration::from_millis(500));
    let deadline = Instant::now() + Duration::from_secs(2);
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
                if state == "WRITING" || Instant::now() >= deadline {
                    break (state, route_epoch);
                }
            }
            other => panic!("unexpected {other:?}"),
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(state, "WRITING");
    assert_eq!(route_epoch, epoch);
    conn.send(&Message::Cancel(Cancel {
        transfer_id: tid.to_vec(),
        route_epoch: epoch,
    }))
    .await
    .unwrap();
    match conn.receive().await.unwrap() {
        Message::State(State {
            state, route_epoch, ..
        }) => {
            assert_eq!(state, "CANCELLED");
            assert_eq!(route_epoch, epoch);
        }
        other => panic!("unexpected {other:?}"),
    }
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::InvalidState)));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Cancelled);
    drop(data);
    let _ = std::fs::remove_dir_all(&dir);
}
