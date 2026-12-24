use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::data::DataChannel;
use asend_core::files::{
    blake3_32, FileError, FileManager, FileManifest, ManifestConfirmation, ManifestEntry,
    TransferKey, TransferState,
};
use asend_core::identity::generate_identity_at;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Entry as WireEntry, Manifest, Message, Offer, State};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::Subject;
use asend_core::transfer::{
    receive_file_transfer_scheduled, receive_file_transfer_scheduled_with_confirmation,
    receive_file_transfer_scheduled_with_policy, receive_file_transfer_scheduled_with_timeouts,
    send_file_transfer_scheduled_with_timeouts, TransferTimeouts,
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
    d[15] = 0x31;
    p[0] = tag;
    p[15] = 0x32;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m04s-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Pair {
    policy: ProviderPolicy,
    sender_subj: Subject,
    receiver_subj: Subject,
    sender_id: asend_core::identity::EndpointIdentity,
    receiver_id: asend_core::identity::EndpointIdentity,
    sender_pin: [u8; 32],
    receiver_pin: [u8; 32],
    sender_cfg: BusinessConfig,
    receiver_cfg: BusinessConfig,
    biz_addr: std::net::SocketAddr,
    biz_listener: tokio::net::TcpListener,
    receiver_bindings: BindingStore,
    sender_bindings: BindingStore,
    t: SystemTime,
}

async fn setup(_tag: &str, seed: u64) -> Pair {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, seed).unwrap();
    let receiver_id = generate_identity_at(t, seed + 1).unwrap();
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
    let biz_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let biz_addr = biz_listener.local_addr().unwrap();
    Pair {
        policy,
        sender_subj,
        receiver_subj,
        sender_id,
        receiver_id,
        sender_pin,
        receiver_pin,
        sender_cfg,
        receiver_cfg,
        biz_addr,
        biz_listener,
        receiver_bindings,
        sender_bindings,
        t,
    }
}

fn manifest(tid: [u8; 16], size: u64) -> FileManifest {
    FileManifest::build(
        tid,
        4096,
        vec![ManifestEntry::new(1, "a.bin", size, 1).unwrap()],
    )
    .unwrap()
}

async fn send_offer(
    conn: &mut asend_core::business::BusinessConnection,
    tid: [u8; 16],
    m: &FileManifest,
) {
    conn.send(&Message::Offer(Offer {
        transfer_id: tid.to_vec(),
        manifest_id: m.manifest_id.to_vec(),
        count: m.entries.len() as u32,
        total_bytes: m.total_bytes,
        block_bytes: m.block_bytes,
    }))
    .await
    .unwrap();
}

async fn send_manifest(
    conn: &mut asend_core::business::BusinessConnection,
    tid: [u8; 16],
    m: &FileManifest,
) {
    let entries: Vec<WireEntry> = m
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
}

#[tokio::test]
async fn manifest_page_timeout_rejects_unaccepted_invite_without_persisting() {
    let mut pair = setup("manifest", 2101).await;
    let dir = uniq("manifest");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x73u8; 16];
    let m = manifest(tid, 100);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let timeouts = TransferTimeouts {
            manifest_page: Duration::from_millis(50),
            progress: Duration::from_secs(1),
            ready: Duration::from_secs(1),
            check: Duration::from_secs(1),
            committing: Duration::from_secs(1),
            confirm: Duration::from_secs(1),
        };
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_timeouts(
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
            timeouts,
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Io(msg)) if msg.contains("manifest timeout")));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ready_timeout_pauses_transfer() {
    let mut pair = setup("ready", 2201).await;
    let dir = uniq("ready");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x74u8; 16];
    let m = manifest(tid, 8192);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let timeouts = TransferTimeouts {
            manifest_page: Duration::from_secs(1),
            progress: Duration::from_secs(1),
            ready: Duration::from_millis(80),
            check: Duration::from_secs(1),
            committing: Duration::from_secs(1),
            confirm: Duration::from_secs(1),
        };
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_timeouts(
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
            timeouts,
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    let accept = match conn.receive().await.unwrap() {
        Message::Accept(a) => a,
        other => panic!("unexpected {other:?}"),
    };
    let epoch = accept.route_epoch;
    let ticket: [u8; 32] = accept.ticket.as_slice().try_into().unwrap();
    let mut data = DataChannel::connect(data_addr, &pair.sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    data.send_open_id(tid, epoch, &ticket).await.unwrap();
    let first = vec![1u8; 4096];
    let second = vec![2u8; 4096];
    data.send_block(1, 0, blake3_32(&first), first)
        .await
        .unwrap();
    data.send_block(1, 4096, blake3_32(&second), second)
        .await
        .unwrap();
    data.send_data_end_id(tid, epoch).await.unwrap();
    drop(data);
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Io(msg)) if msg.contains("ready timeout")));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Paused);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn sender_accept_timeout_when_receiver_never_answers() {
    use std::time::Instant;

    let mut pair = setup("send-accept", 2301).await;
    let dir = uniq("send-accept");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let tid = [0x75u8; 16];
    let m = manifest(tid, 10);
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        assert!(matches!(conn.receive().await.unwrap(), Message::Offer(_)));
        assert!(matches!(
            conn.receive().await.unwrap(),
            Message::Manifest(_)
        ));
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let timeouts = TransferTimeouts {
        manifest_page: Duration::from_millis(50),
        progress: Duration::from_secs(1),
        ready: Duration::from_secs(1),
        check: Duration::from_secs(1),
        committing: Duration::from_secs(1),
        confirm: Duration::from_millis(50),
    };
    let started = Instant::now();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let result = send_file_transfer_scheduled_with_timeouts(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        "127.0.0.1:9".parse().unwrap(),
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        &[],
        timeouts,
    )
    .await;
    assert!(matches!(result, Err(FileError::Io(msg)) if msg.contains("accept timeout")));
    assert!(started.elapsed() < Duration::from_secs(1));
    recv_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn open_d_wait_timeout_pauses_armed_transfer() {
    let mut pair = setup("open-d", 2401).await;
    let dir = uniq("open-d");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x76u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let timeouts = TransferTimeouts {
            manifest_page: Duration::from_secs(1),
            progress: Duration::from_secs(1),
            ready: Duration::from_millis(80),
            check: Duration::from_secs(1),
            committing: Duration::from_secs(1),
            confirm: Duration::from_secs(1),
        };
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_timeouts(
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
            timeouts,
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    assert!(matches!(conn.receive().await.unwrap(), Message::Accept(_)));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Io(msg)) if msg.contains("open timeout")));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Paused);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn sender_returns_rejected_code_from_receiver() {
    use asend_core::protocol::Reject;

    let mut pair = setup("send-reject", 2501).await;
    let dir = uniq("send-reject");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let tid = [0x77u8; 16];
    let m = manifest(tid, 10);
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        assert!(matches!(conn.receive().await.unwrap(), Message::Offer(_)));
        assert!(matches!(
            conn.receive().await.unwrap(),
            Message::Manifest(_)
        ));
        conn.send(&Message::Reject(Reject {
            transfer_id: tid.to_vec(),
            code: "POLICY".into(),
        }))
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let result = asend_core::transfer::send_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        "127.0.0.1:9".parse().unwrap(),
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        &[],
    )
    .await;
    assert!(matches!(result, Err(FileError::Rejected(code)) if code == "POLICY"));
    recv_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn source_changed_after_ready_cancels_and_errors() {
    use asend_core::protocol::{Accept, Cancel, DataMark, Open};

    let mut pair = setup("source-change", 2601).await;
    let dir = uniq("source-change");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let source_file = source_dir.join("a.bin");
    std::fs::write(&source_file, b"0123456789").unwrap();
    let tid = [0x78u8; 16];
    let m = manifest(tid, 10);
    let manifest_id = m.manifest_id;
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let source_file_task = source_file.clone();
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        assert!(matches!(conn.receive().await.unwrap(), Message::Offer(_)));
        assert!(matches!(
            conn.receive().await.unwrap(),
            Message::Manifest(_)
        ));
        conn.send(&Message::Accept(Accept {
            transfer_id: tid.to_vec(),
            manifest_id: manifest_id.to_vec(),
            route_epoch: 1,
            ticket: vec![0xab; 32],
        }))
        .await
        .unwrap();
        let mut data =
            DataChannel::accept(&data_listener, &receiver_id, Some(pair.sender_pin), &[])
                .await
                .unwrap();
        assert!(matches!(
            data.receive().await.unwrap(),
            Message::Open(Open { .. })
        ));
        assert!(matches!(data.receive().await.unwrap(), Message::Block(_)));
        std::fs::write(&source_file_task, b"ABCDEFGHIJ").unwrap();
        conn.send(&Message::DataReady(DataMark {
            transfer_id: tid.to_vec(),
            route_epoch: 1,
        }))
        .await
        .unwrap();
        match conn.receive().await.unwrap() {
            Message::Cancel(Cancel {
                transfer_id,
                route_epoch,
            }) => {
                assert_eq!(transfer_id, tid);
                assert_eq!(route_epoch, 1);
            }
            other => panic!("unexpected {other:?}"),
        }
        data
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let result = asend_core::transfer::send_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        data_addr,
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        &[],
    )
    .await;
    assert!(matches!(result, Err(FileError::SourceChanged)));
    let _data = recv_task.await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn resume_report_uses_single_total_timeout() {
    use asend_core::protocol::{Resume, ResumeState};
    use std::time::Instant;

    let mut pair = setup("resume-report", 2701).await;
    let dir = uniq("resume-report");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let tid = [0x7au8; 16];
    let m = manifest(tid, 10);
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let resume_id = match conn.receive().await.unwrap() {
            Message::Resume(Resume { resume_id, .. }) => resume_id,
            other => panic!("unexpected {other:?}"),
        };
        for last in [0u32, 0, 1] {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let _ = conn
                .send(&Message::ResumeState(ResumeState {
                    transfer_id: tid.to_vec(),
                    new_epoch: 2,
                    file_id: if last == 1 { 0 } else { 1 },
                    start: 0,
                    end: if last == 1 { 0 } else { 10 },
                    last,
                    resume_id: resume_id.clone(),
                }))
                .await;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let timeouts = TransferTimeouts {
        manifest_page: Duration::from_millis(150),
        progress: Duration::from_secs(1),
        ready: Duration::from_secs(1),
        check: Duration::from_secs(1),
        committing: Duration::from_secs(1),
        confirm: Duration::from_secs(1),
    };
    let started = Instant::now();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let result = asend_core::transfer::resume_file_transfer_scheduled_with_timeouts(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        "127.0.0.1:9".parse().unwrap(),
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        1,
        &[],
        timeouts,
    )
    .await;
    assert!(matches!(result, Err(FileError::Io(msg)) if msg.contains("resume state timeout")));
    assert!(started.elapsed() < Duration::from_millis(500));
    recv_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn receive_with_load_uses_rx_slot_and_releases() {
    let mut pair = setup("rx-load", 2801).await;
    let dir = uniq("rx-load");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    std::fs::write(source_dir.join("a.bin"), b"0123456789").unwrap();
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x7bu8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let load = Arc::new(LoadControl::new(8));
    let receiver_load = load.clone();
    let recv_root_task = recv_root.clone();
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db, &recv_root_task).unwrap();
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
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
            receiver_load,
            receiver_subj,
        )
        .await
        .unwrap();
        (echo, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let echo = asend_core::transfer::send_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        data_addr,
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        &[],
    )
    .await
    .unwrap();
    assert_eq!(echo.route_epoch, 1);
    drop(conn);
    let (recv_echo, _mgr) = recv_task.await.unwrap();
    assert_eq!(recv_echo.final_digest, echo.final_digest);
    let snap = load.budget.snapshot();
    assert_eq!(snap.rx_slots, 0);
    assert_eq!(snap.manifest_bytes, 0);
    assert_eq!(load.budget.peak_snapshot().rx_slots, 1);
    assert_eq!(
        std::fs::read(recv_root.join("output").join("a.bin")).unwrap(),
        b"0123456789"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn receiver_rejects_manifest_digest_mismatch_with_reject_frame() {
    use asend_core::protocol::Reject;

    let mut pair = setup("reject-manifest", 2901).await;
    let dir = uniq("reject-manifest");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let tid = [0x7cu8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_timeouts(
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
            TransferTimeouts::default(),
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    conn.send(&Message::Offer(Offer {
        transfer_id: tid.to_vec(),
        manifest_id: vec![0xee; 32],
        count: m.entries.len() as u32,
        total_bytes: m.total_bytes,
        block_bytes: m.block_bytes,
    }))
    .await
    .unwrap();
    let entries: Vec<WireEntry> = m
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
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::InvalidManifest(_))));
    match conn.receive().await.unwrap() {
        Message::Reject(Reject { transfer_id, code }) => {
            assert_eq!(transfer_id, tid);
            assert_eq!(code, "MANIFEST_MISMATCH");
        }
        other => panic!("unexpected {other:?}"),
    }
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn receiver_policy_reject_sends_code_without_persisting() {
    use asend_core::files::ManifestPolicy;
    use asend_core::protocol::Reject;

    struct Decline;
    impl ManifestPolicy for Decline {
        fn review(&self, _manifest: &FileManifest) -> Result<(), &'static str> {
            Err("POLICY")
        }
    }

    let mut pair = setup("policy-reject", 3001).await;
    let dir = uniq("policy-reject");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let tid = [0x7eu8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_policy(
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
            &Decline,
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    match conn.receive().await.unwrap() {
        Message::Reject(Reject { transfer_id, code }) => {
            assert_eq!(transfer_id, tid);
            assert_eq!(code, "POLICY");
        }
        other => panic!("unexpected {other:?}"),
    }
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Rejected(code)) if code == "POLICY"));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn expired_ticket_sends_state_and_keeps_control() {
    let mut pair = setup("ticket-expired", 3101).await;
    let dir = uniq("ticket-expired");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x7fu8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
        let old_now = now_ms().saturating_sub(120_000);
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        receive_file_transfer_scheduled_with_timeouts(
            &mut conn,
            &scheduler,
            [2; 16],
            sender_subj,
            &data_listener,
            &receiver_id,
            Some(sender_pin),
            &mgr,
            receiver_subj,
            old_now,
            &[],
            TransferTimeouts::default(),
            Arc::new(LoadControl::new(8)),
            receiver_subj,
        )
        .await
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    conn.set_read_timeout(Duration::from_millis(300));
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    let accept = match conn.receive().await.unwrap() {
        Message::Accept(a) => a,
        other => panic!("unexpected {other:?}"),
    };
    let ticket: [u8; 32] = accept.ticket.as_slice().try_into().unwrap();
    let mut data = DataChannel::connect(data_addr, &pair.sender_id, Some(pair.receiver_pin), &[])
        .await
        .unwrap();
    data.send_open_id(tid, accept.route_epoch, &ticket)
        .await
        .unwrap();
    match conn.receive().await.unwrap() {
        Message::State(State { state, reason, .. }) => {
            assert_eq!(state, "ARMED");
            assert_eq!(reason.as_deref(), Some("TICKET_EXPIRED"));
        }
        other => panic!("unexpected {other:?}"),
    }
    recv_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn receive_manifest_respects_global_budget_and_rejects() {
    use asend_core::load::{LoadError, MANIFEST_MAX_BYTES};

    let mut pair = setup("manifest-budget", 3201).await;
    let dir = uniq("manifest-budget");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    std::fs::write(source_dir.join("a.bin"), b"0123456789").unwrap();
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let recv_root_task = recv_root.clone();
    let tid = [0x80u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data_addr = data_listener.local_addr().unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let load = Arc::new(LoadControl::new(8));
    let receiver_load = load.clone();
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db, &recv_root_task).unwrap();
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_timeouts(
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
            TransferTimeouts::default(),
            receiver_load,
            receiver_subj,
        )
        .await;
        (result, mgr)
    });
    let _held = load.budget.reserve_manifest(MANIFEST_MAX_BYTES).unwrap();
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let sent = asend_core::transfer::send_file_transfer_scheduled(
        &mut conn,
        &scheduler,
        [1; 16],
        pair.receiver_subj,
        data_addr,
        &pair.sender_id,
        pair.receiver_pin,
        &m,
        &source_dir,
        &[],
    )
    .await;
    assert!(matches!(sent, Err(FileError::Rejected(code)) if code == "MANIFEST_BUDGET"));
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(
        result,
        Err(FileError::Load(LoadError::ManifestBudgetExceeded))
    ));
    let key = TransferKey::new(receiver_subj, sender_subj, pair.receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    drop(_held);
    let _ = std::fs::remove_dir_all(&dir);
}

struct ConfirmDecision(Result<(), &'static str>);

impl ManifestConfirmation for ConfirmDecision {
    fn confirm<'a>(
        &'a self,
        _manifest: &'a FileManifest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), &'static str>> + Send + 'a>>
    {
        let decision = self.0;
        Box::pin(async move { decision })
    }
}

struct PendingConfirm;

impl ManifestConfirmation for PendingConfirm {
    fn confirm<'a>(
        &'a self,
        _manifest: &'a FileManifest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), &'static str>> + Send + 'a>>
    {
        Box::pin(std::future::pending())
    }
}

#[tokio::test]
async fn manual_confirmation_deny_rejects_without_persisting() {
    let mut pair = setup("confirm-deny", 3301).await;
    let dir = uniq("confirm-deny");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x91u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let gate = ConfirmDecision(Err("USER_DENIED"));
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_confirmation(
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
            Arc::new(LoadControl::new(8)),
            receiver_subj,
            &gate,
            TransferTimeouts::default(),
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    match conn.receive().await.unwrap() {
        Message::Reject(r) => assert_eq!(r.code, "USER_DENIED"),
        other => panic!("unexpected {other:?}"),
    }
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Rejected(code)) if code == "USER_DENIED"));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn manual_confirmation_timeout_rejects_without_persisting() {
    assert_eq!(
        TransferTimeouts::default().confirm,
        Duration::from_secs(300)
    );
    let mut pair = setup("confirm-timeout", 3302).await;
    let dir = uniq("confirm-timeout");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x92u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let gate = PendingConfirm;
        let timeouts = TransferTimeouts {
            confirm: Duration::from_millis(80),
            ..Default::default()
        };
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_confirmation(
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
            Arc::new(LoadControl::new(8)),
            receiver_subj,
            &gate,
            timeouts,
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    match conn.receive().await.unwrap() {
        Message::Reject(r) => assert_eq!(r.code, "CONFIRM_TIMEOUT"),
        other => panic!("unexpected {other:?}"),
    }
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::ConfirmTimeout)));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn manual_confirmation_allow_sends_accept() {
    let mut pair = setup("confirm-allow", 3303).await;
    let dir = uniq("confirm-allow");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x93u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
        let gate = ConfirmDecision(Ok(()));
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        receive_file_transfer_scheduled_with_confirmation(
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
            Arc::new(LoadControl::new(8)),
            receiver_subj,
            &gate,
            TransferTimeouts::default(),
        )
        .await
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    match conn.receive().await.unwrap() {
        Message::Accept(a) => assert_eq!(a.transfer_id, tid.to_vec()),
        other => panic!("unexpected {other:?}"),
    }
    recv_task.abort();
    let _ = recv_task.await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn manual_confirmation_control_disconnect_discards_pending() {
    let mut pair = setup("confirm-drop", 3304).await;
    let dir = uniq("confirm-drop");
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
    let tid = [0x94u8; 16];
    let m = manifest(tid, 10);
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let recv_db_task = recv_db.clone();
    let recv_root_task = recv_root.clone();
    let t = pair.t;
    let policy = pair.policy;
    let receiver_id = pair.receiver_id.clone();
    let receiver_cfg = pair.receiver_cfg.clone();
    let receiver_subj = pair.receiver_subj;
    let sender_subj = pair.sender_subj;
    let sender_pin = pair.sender_pin;
    let receiver_pin = pair.receiver_pin;
    let receiver_bindings = pair.receiver_bindings;
    let biz_listener = pair.biz_listener;
    let recv_task = tokio::spawn(async move {
        let mut bindings = receiver_bindings;
        let mut conn = accept_business(
            &biz_listener,
            &policy,
            &receiver_id,
            &receiver_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .unwrap();
        let mgr = FileManager::open(&recv_db_task, &recv_root_task).unwrap();
        let gate = PendingConfirm;
        let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
        let result = receive_file_transfer_scheduled_with_confirmation(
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
            Arc::new(LoadControl::new(8)),
            receiver_subj,
            &gate,
            TransferTimeouts::default(),
        )
        .await;
        (result, mgr)
    });
    let mut conn = connect_business(
        pair.biz_addr,
        &pair.policy,
        &pair.sender_id,
        &pair.sender_cfg,
        pair.receiver_pin,
        &[],
        &mut pair.sender_bindings,
        pair.t,
    )
    .await
    .unwrap();
    send_offer(&mut conn, tid, &m).await;
    send_manifest(&mut conn, tid, &m).await;
    drop(conn);
    let (result, mgr) = recv_task.await.unwrap();
    assert!(matches!(result, Err(FileError::Io(_))));
    let key = TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}
