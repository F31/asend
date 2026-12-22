use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::files::{FileManager, FileManifest, ManifestEntry, TransferState};
use asend_core::identity::generate_identity_at;
use asend_core::pairing::BindingStore;
use asend_core::storage::Subject;
use asend_core::transfer::{receive_file_transfer, send_file_transfer};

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
    d[15] = 0x51;
    p[0] = tag;
    p[15] = 0x52;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m03c-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn control_offer_manifest_accept_data_ready_commit_saved_end_to_end() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(1);
    let receiver_subj = subj(2);
    let sender_id = generate_identity_at(t, 1001).unwrap();
    let receiver_id = generate_identity_at(t, 1002).unwrap();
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

    let dir = uniq("control");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(source_dir.join("box")).unwrap();
    let content: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(source_dir.join("box").join("a.bin"), &content).unwrap();
    let tid = [0x44u8; 16];
    let manifest = FileManifest::build(
        tid,
        4096,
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
        let echo = receive_file_transfer(
            &mut conn,
            &data_listener,
            &receiver_id,
            Some(sender_pin),
            &mgr,
            receiver_subj,
            now_ms(),
            &[],
        )
        .await
        .unwrap();
        (echo, recv_db, recv_root)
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
    let sent_echo = send_file_transfer(
        &mut conn,
        data_addr,
        &sender_id,
        receiver_pin,
        &manifest,
        &source_dir,
        &[],
    )
    .await
    .unwrap();
    // STATUS after SAVED returns original Saved echo.
    conn.send(&asend_core::protocol::Message::Status(
        asend_core::protocol::Status {
            transfer_id: tid.to_vec(),
        },
    ))
    .await
    .unwrap();
    match conn.receive().await.unwrap() {
        asend_core::protocol::Message::Saved(c) => {
            assert_eq!(c.transfer_id, tid.to_vec());
            assert_eq!(c.final_digest, sent_echo.final_digest.to_vec());
        }
        other => panic!("unexpected {other:?}"),
    }
    // CANCEL after SAVED cannot regress terminal state.
    conn.send(&asend_core::protocol::Message::Cancel(
        asend_core::protocol::Cancel {
            transfer_id: tid.to_vec(),
            route_epoch: 1,
        },
    ))
    .await
    .unwrap();
    match conn.receive().await.unwrap() {
        asend_core::protocol::Message::Saved(_) => {}
        other => panic!("unexpected {other:?}"),
    }
    drop(conn);
    let (recv_echo, recv_db, recv_root) = recv_task.await.unwrap();
    assert_eq!(sent_echo, recv_echo);
    assert_eq!(sent_echo.transfer_id, tid);
    assert_eq!(sent_echo.manifest_id, manifest.manifest_id);

    let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
    let key = asend_core::files::TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Saved);
    assert_eq!(
        std::fs::read(recv_root.join("output").join("box").join("a.bin")).unwrap(),
        content
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn resume_control_after_data_disconnect_status_paused_and_stale_epoch() {
    use asend_core::data::DataChannel;
    use asend_core::files::blake3_32;
    use asend_core::protocol::{
        Entry as WireEntry, Manifest, Message, Offer, Resume, ResumeState, State, Status,
    };
    use asend_core::transfer::resume_file_transfer;

    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender_subj = subj(11);
    let receiver_subj = subj(12);
    let sender_id = generate_identity_at(t, 1011).unwrap();
    let receiver_id = generate_identity_at(t, 1012).unwrap();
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
    let dir = uniq("resume");
    let source_dir = dir.join("source");
    std::fs::create_dir_all(source_dir.join("box")).unwrap();
    let content: Vec<u8> = (0..10_000u32).map(|i| (i % 199) as u8).collect();
    std::fs::write(source_dir.join("box").join("a.bin"), &content).unwrap();
    let tid = [0x47u8; 16];
    let manifest = FileManifest::build(
        tid,
        4096,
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
    let recv_db = dir.join("recv.sqlite");
    let recv_root = dir.join("recv-root");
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
        let echo = receive_file_transfer(
            &mut conn,
            &data_listener,
            &receiver_id,
            Some(sender_pin),
            &mgr,
            receiver_subj,
            now_ms(),
            &[],
        )
        .await
        .unwrap();
        (echo, recv_db, recv_root)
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
    // Partial transfer: OPEN + one block, then D disconnect without DATA_END.
    let mut data = DataChannel::connect(data_addr, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    data.send_open_id(tid, epoch, &ticket).await.unwrap();
    data.send_block(2, 0, blake3_32(&content[..4096]), content[..4096].to_vec())
        .await
        .unwrap();
    drop(data);

    // STATUS while PAUSED returns STATE PAUSED (not SAVED).
    conn.send(&Message::Status(Status {
        transfer_id: tid.to_vec(),
    }))
    .await
    .unwrap();
    match conn.receive().await.unwrap() {
        Message::State(State {
            state, route_epoch, ..
        }) => {
            assert_eq!(state, "PAUSED");
            assert_eq!(route_epoch, epoch);
        }
        other => panic!("unexpected {other:?}"),
    }

    // Stale epoch RESUME gets STATE with STALE_EPOCH reason, epoch unchanged.
    conn.send(&Message::Resume(Resume {
        transfer_id: tid.to_vec(),
        manifest_id: manifest.manifest_id.to_vec(),
        last_epoch: epoch + 99,
        resume_id: vec![9u8; 16],
    }))
    .await
    .unwrap();
    match conn.receive().await.unwrap() {
        Message::State(State { reason, .. }) => {
            assert!(reason.unwrap_or_default().contains("STALE_EPOCH"));
        }
        other => panic!("unexpected {other:?}"),
    }

    let echo = resume_file_transfer(
        &mut conn,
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

    // Verify ResumeState wire shape separately at protocol level.
    let rs = Message::ResumeState(ResumeState {
        transfer_id: tid.to_vec(),
        new_epoch: 2,
        file_id: 2,
        start: 4096,
        end: 10_000,
        last: 0,
        resume_id: vec![1u8; 16],
    });
    let enc = asend_core::protocol::encode_message(&rs).unwrap();
    let dec =
        asend_core::protocol::decode_message(&asend_core::protocol::decode_frame(&enc).unwrap())
            .unwrap();
    assert_eq!(dec, rs);

    drop(conn);
    let (recv_echo, recv_db, recv_root) = recv_task.await.unwrap();
    assert_eq!(echo, recv_echo);
    let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
    let key = asend_core::files::TransferKey::new(receiver_subj, sender_subj, receiver_pin, tid);
    let status = mgr.status(&key).unwrap();
    assert_eq!(status.state, TransferState::Saved);
    assert_eq!(status.epoch, 2);
    assert_eq!(
        std::fs::read(recv_root.join("output").join("box").join("a.bin")).unwrap(),
        content
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancel_reject_and_pause_terminal_guards() {
    use asend_core::files::{FileError, TransferKey};
    let dir = uniq("cancel");
    let mgr = FileManager::open(&dir.join("f.sqlite"), &dir.join("root")).unwrap();
    let key = TransferKey::new(subj(21), subj(22), [0x33; 32], [0x51; 16]);
    let manifest = FileManifest::build(
        [0x51; 16],
        4,
        vec![ManifestEntry::new(1, "a.bin", 1, 1).unwrap()],
    )
    .unwrap();
    mgr.create_offer(&key, &manifest, 1000).unwrap();
    let rejected = mgr.reject(&key).unwrap();
    assert_eq!(rejected.state, TransferState::Rejected);
    assert!(matches!(
        mgr.accept(&key, 1000),
        Err(FileError::InvalidState)
    ));

    let key2 = TransferKey::new(subj(23), subj(24), [0x34; 32], [0x52; 16]);
    let manifest2 = FileManifest::build(
        [0x52; 16],
        4,
        vec![ManifestEntry::new(1, "b.bin", 1, 1).unwrap()],
    )
    .unwrap();
    mgr.create_offer(&key2, &manifest2, 1000).unwrap();
    mgr.accept(&key2, 1000).unwrap();
    mgr.open_data(&key2).unwrap();
    let paused = mgr.pause_on_disconnect(&key2).unwrap();
    assert_eq!(paused.state, TransferState::Paused);
    let cancelled = mgr.cancel(&key2).unwrap();
    assert_eq!(cancelled.state, TransferState::Cancelled);
    assert!(matches!(
        mgr.commit_prepare(&key2, [0u8; 32]),
        Err(FileError::InvalidState)
    ));
    // Cancel is idempotent on terminal CANCELLED.
    assert_eq!(mgr.cancel(&key2).unwrap().state, TransferState::Cancelled);
    let _ = std::fs::remove_dir_all(&dir);
}
