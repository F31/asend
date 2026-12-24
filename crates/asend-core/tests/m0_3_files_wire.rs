use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::data::{DataChannel, DataOutcome};
use asend_core::files::{
    blake3_32, compute_final_digest, FileError, FileManager, FileManifest, ManifestEntry,
    TransferKey, TransferState,
};
use asend_core::identity::generate_identity_at;
use asend_core::protocol::{
    decode_frame, decode_message, encode_frame, encode_message, Message, State,
};
use asend_core::storage::Subject;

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
    let dir = std::env::temp_dir().join(format!("asend-m03w-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn push_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn push_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    push_varint(u64::from(field << 3 | 2), out);
    push_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn push_varint_field(field: u32, v: u64, out: &mut Vec<u8>) {
    push_varint(u64::from(field << 3), out);
    push_varint(v, out);
}

#[test]
fn file_control_frames_roundtrip_and_nested_entry_strict() {
    use asend_core::protocol::{
        Accept, Block, Cancel, Commit, DataMark, Entry, Manifest, Offer, Open, Reject, Resume,
        ResumeState, Status,
    };
    let tid = vec![0x44u8; 16];
    let mid = vec![0x55u8; 32];
    let entries = vec![
        Entry {
            file_id: 1,
            path: "box".into(),
            size: 0,
            kind: 2,
        },
        Entry {
            file_id: 2,
            path: "box/a".into(),
            size: 3,
            kind: 1,
        },
    ];
    let cases: Vec<(u32, Message)> = vec![
        (
            20,
            Message::Offer(Offer {
                transfer_id: tid.clone(),
                manifest_id: mid.clone(),
                count: 2,
                total_bytes: 3,
                block_bytes: 4,
            }),
        ),
        (
            21,
            Message::Manifest(Manifest {
                transfer_id: tid.clone(),
                page: 0,
                entries,
                last: 1,
            }),
        ),
        (
            22,
            Message::Accept(Accept {
                transfer_id: tid.clone(),
                manifest_id: mid.clone(),
                route_epoch: 1,
                ticket: vec![7u8; 32],
            }),
        ),
        (
            23,
            Message::Reject(Reject {
                transfer_id: tid.clone(),
                code: "DECLINED".into(),
            }),
        ),
        (
            24,
            Message::Open(Open {
                transfer_id: tid.clone(),
                route_epoch: 1,
                ticket: vec![7u8; 32],
            }),
        ),
        (
            25,
            Message::Block(Block {
                file_id: 2,
                offset: 0,
                digest: vec![8u8; 32],
                data: b"abc".to_vec(),
            }),
        ),
        (
            26,
            Message::Resume(Resume {
                transfer_id: tid.clone(),
                manifest_id: mid.clone(),
                last_epoch: 1,
                resume_id: vec![9u8; 16],
            }),
        ),
        (
            27,
            Message::ResumeState(ResumeState {
                transfer_id: tid.clone(),
                new_epoch: 2,
                file_id: 2,
                start: 4,
                end: 10,
                last: 1,
                resume_id: vec![9u8; 16],
            }),
        ),
        (
            28,
            Message::Commit(Commit {
                transfer_id: tid.clone(),
                manifest_id: mid.clone(),
                final_digest: vec![3u8; 32],
                route_epoch: 1,
            }),
        ),
        (
            29,
            Message::Saved(Commit {
                transfer_id: tid.clone(),
                manifest_id: mid.clone(),
                final_digest: vec![3u8; 32],
                route_epoch: 1,
            }),
        ),
        (
            30,
            Message::Cancel(Cancel {
                transfer_id: tid.clone(),
                route_epoch: 1,
            }),
        ),
        (
            31,
            Message::Status(Status {
                transfer_id: tid.clone(),
            }),
        ),
        (
            32,
            Message::DataEnd(DataMark {
                transfer_id: tid.clone(),
                route_epoch: 1,
            }),
        ),
        (
            33,
            Message::DataReady(DataMark {
                transfer_id: tid.clone(),
                route_epoch: 1,
            }),
        ),
        (
            34,
            Message::State(State {
                transfer_id: tid.clone(),
                state: "PAUSED".into(),
                route_epoch: 1,
                reason: Some("MISSING_BLOCK".into()),
                failed_file_id: Some(2),
            }),
        ),
    ];
    for (frame_type, msg) in cases {
        let frame = encode_message(&msg).unwrap();
        let decoded_frame = decode_frame(&frame).unwrap();
        assert_eq!(decoded_frame.frame_type, frame_type);
        let decoded = decode_message(&decoded_frame).unwrap();
        assert_eq!(decoded, msg, "frame type {frame_type}");
    }

    // Nested Manifest Entry bytes are strictly decoded: entry missing path/size/kind.
    let mut bad_entry = Vec::new();
    push_varint_field(1, 1, &mut bad_entry);
    let mut body = Vec::new();
    push_bytes_field(1, &[0x44u8; 16], &mut body);
    push_varint_field(2, 0, &mut body);
    push_bytes_field(3, &bad_entry, &mut body);
    push_varint_field(4, 1, &mut body);
    let frame = encode_frame(21, &body).unwrap();
    let decoded_frame = decode_frame(&frame).unwrap();
    assert!(decode_message(&decoded_frame).is_err());
}

#[tokio::test]
async fn data_channel_open_blocks_data_end_ticket_consumption_and_large_block() {
    let t = SystemTime::now();
    let receiver_id = generate_identity_at(t, 901).unwrap();
    let sender_id = generate_identity_at(t, 902).unwrap();
    let receiver_pin = receiver_id.endpoint_id();
    let sender_pin = sender_id.endpoint_id();
    let local = subj(1);
    let origin = subj(2);
    let dir = uniq("data");
    let db = dir.join("files.sqlite");
    let root = dir.join("root");
    let tid = [0x44u8; 16];
    let key = TransferKey::new(local, origin, receiver_pin, tid);
    let content = vec![0x5au8; 70_000];
    let manifest = FileManifest::build(
        tid,
        70_000,
        vec![
            ManifestEntry::new(1, "big", 0, 2).unwrap(),
            ManifestEntry::new(2, "big/f.bin", content.len() as u64, 1).unwrap(),
        ],
    )
    .unwrap();
    let mgr = FileManager::open(&db, &root).unwrap();
    mgr.create_offer(&key, &manifest, now_ms()).unwrap();
    mgr.accept(&key, now_ms()).unwrap();
    let ticket = mgr.ticket(&key).unwrap();
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Armed);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let key_srv = key.clone();
    let receiver_id_1 = receiver_id.clone();
    let srv = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener, &receiver_id_1, Some(sender_pin), &[])
            .await
            .unwrap();
        ch.receive_open(&mgr, &key_srv, now_ms()).await.unwrap();
        let first = ch.receive_and_apply(&mgr, &key_srv, 1).await.unwrap();
        assert_eq!(first, DataOutcome::Block);
        let second = ch.receive_and_apply(&mgr, &key_srv, 1).await.unwrap();
        assert_eq!(second, DataOutcome::End);
    });

    let mut client = DataChannel::connect(addr, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    client.send_open(&key, 1, &ticket).await.unwrap();
    client
        .send_block(2, 0, blake3_32(&content), content.clone())
        .await
        .unwrap();
    client.send_data_end(&key, 1).await.unwrap();
    srv.await.unwrap();

    let mgr = FileManager::open(&db, &root).unwrap();
    assert_eq!(mgr.status(&key).unwrap().state, TransferState::Ready);
    let final_digest = compute_final_digest(&manifest.manifest_id, &[blake3_32(&content)]);
    mgr.commit_prepare(&key, final_digest).unwrap();
    mgr.publish_rename(&key).unwrap();
    mgr.commit_finish(&key).unwrap();
    assert_eq!(
        std::fs::read(root.join("output").join("big").join("f.bin")).unwrap(),
        content
    );

    // Replaying the consumed ticket on a new D connection is rejected.
    let listener2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let key_srv = key.clone();
    let receiver_id_2 = receiver_id.clone();
    let db2 = db.clone();
    let root2 = root.clone();
    let srv2 = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener2, &receiver_id_2, Some(sender_pin), &[])
            .await
            .unwrap();
        let mgr = FileManager::open(&db2, &root2).unwrap();
        ch.receive_open(&mgr, &key_srv, now_ms()).await
    });
    let mut client2 = DataChannel::connect(addr2, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    let _ = client2.send_open(&key, 1, &ticket).await;
    let res = srv2.await.unwrap();
    assert!(res.is_err(), "consumed ticket must be rejected");

    // Expired ticket rejected (60s window).
    let tid2 = [0x45u8; 16];
    let key2 = TransferKey::new(local, origin, receiver_pin, tid2);
    let manifest2 = FileManifest::build(
        tid2,
        4,
        vec![ManifestEntry::new(1, "small.txt", 1, 1).unwrap()],
    )
    .unwrap();
    let mgr = FileManager::open(&db, &root).unwrap();
    mgr.create_offer(&key2, &manifest2, 1000).unwrap();
    mgr.accept(&key2, 1000).unwrap();
    let ticket2 = mgr.ticket(&key2).unwrap();
    assert!(matches!(
        mgr.consume_ticket(&key2, &ticket2, 1, 1000 + 60_001),
        Err(FileError::TicketExpired)
    ));
    // Fresh ticket still valid after one failed attempt (< 3).
    let ticket2 = mgr.ticket(&key2).unwrap();
    mgr.consume_ticket(&key2, &ticket2, 1, 1000 + 1000).unwrap();

    // Three failures invalidate an unused ticket even when the value is correct.
    let tid_fail = [0x47u8; 16];
    let key_fail = TransferKey::new(local, origin, receiver_pin, tid_fail);
    let manifest_fail = FileManifest::build(
        tid_fail,
        4,
        vec![ManifestEntry::new(1, "f.bin", 1, 1).unwrap()],
    )
    .unwrap();
    mgr.create_offer(&key_fail, &manifest_fail, 1000).unwrap();
    mgr.accept(&key_fail, 1000).unwrap();
    let good_ticket = mgr.ticket(&key_fail).unwrap();
    let wrong = [0x99u8; 32];
    for _ in 0..3 {
        assert!(matches!(
            mgr.consume_ticket(&key_fail, &wrong, 1, 1000 + 1000),
            Err(FileError::TicketInvalid)
        ));
    }
    assert!(matches!(
        mgr.consume_ticket(&key_fail, &good_ticket, 1, 1000 + 1000),
        Err(FileError::TicketInvalid)
    ));

    // Non-OPEN first frame on D is rejected.
    let tid3 = [0x46u8; 16];
    let key3 = TransferKey::new(local, origin, receiver_pin, tid3);
    let manifest3 =
        FileManifest::build(tid3, 4, vec![ManifestEntry::new(1, "x.bin", 1, 1).unwrap()]).unwrap();
    let mgr = FileManager::open(&db, &root).unwrap();
    mgr.create_offer(&key3, &manifest3, now_ms()).unwrap();
    mgr.accept(&key3, now_ms()).unwrap();
    let _ticket3 = mgr.ticket(&key3).unwrap();
    let listener3 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr3 = listener3.local_addr().unwrap();
    let key_srv = key3.clone();
    let receiver_id_3 = receiver_id.clone();
    let db3 = db.clone();
    let root3 = root.clone();
    let srv3 = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener3, &receiver_id_3, Some(sender_pin), &[])
            .await
            .unwrap();
        let mgr = FileManager::open(&db3, &root3).unwrap();
        ch.receive_open(&mgr, &key_srv, now_ms()).await
    });
    let mut client3 = DataChannel::connect(addr3, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    let _ = client3
        .send_block(1, 0, blake3_32(b"x"), b"x".to_vec())
        .await;
    let res3 = srv3.await.unwrap();
    assert!(matches!(res3, Err(FileError::InvalidState)));

    let _ = Duration::from_secs(1);
    let _ = std::fs::remove_dir_all(&dir);
}
