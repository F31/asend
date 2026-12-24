use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::data::DataChannel;
use asend_core::driver::pump_data_once;
use asend_core::identity::generate_identity_at;
use asend_core::load::{CongestionLevel, LoadControl};
use asend_core::protocol::{
    encode_message, encode_message_with_limit, message_frame_len, Block, Cancel, Credit, DataMark,
    Envelope, Manifest, Message, Offer, Open, Ping, Receipt, MAX_DATA_FRAME,
};
use asend_core::sampler::PressureSampler;
use asend_core::scheduler::{priority_for_message, Priority, TrafficScheduler};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x71;
    p[0] = tag;
    p[15] = 0x72;
    Subject::new(d, p)
}

fn msg_offer() -> Message {
    Message::Offer(Offer {
        transfer_id: vec![1; 16],
        manifest_id: vec![2; 32],
        count: 1,
        total_bytes: 16,
        block_bytes: 4096,
    })
}

fn msg_manifest() -> Message {
    Message::Manifest(Manifest {
        transfer_id: vec![1; 16],
        page: 0,
        entries: Vec::new(),
        last: 1,
    })
}

fn msg_open() -> Message {
    Message::Open(Open {
        transfer_id: vec![1; 16],
        route_epoch: 1,
        ticket: vec![3; 32],
    })
}

fn msg_block(data: Vec<u8>) -> Message {
    Message::Block(Block {
        file_id: 2,
        offset: 0,
        digest: vec![4; 32],
        data,
    })
}

fn msg_end() -> Message {
    Message::DataEnd(DataMark {
        transfer_id: vec![1; 16],
        route_epoch: 1,
    })
}

#[test]
fn message_classification_frame_length_and_file_slot_accounting() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let receipt = Message::Receipt(Receipt {
        message_id: vec![1; 16],
        result: 2,
        endpoint_id: vec![5; 32],
    });
    let cancel = Message::Cancel(Cancel {
        transfer_id: vec![1; 16],
        route_epoch: 1,
    });
    assert_eq!(priority_for_message(&receipt), Priority::P0);
    assert_eq!(priority_for_message(&cancel), Priority::P0);
    let credit = Message::Credit(Credit {
        stream_id: vec![1; 16],
        limit: 1024,
    });
    assert_eq!(priority_for_message(&credit), Priority::P0);
    assert_eq!(priority_for_message(&msg_offer()), Priority::P2);
    assert_eq!(
        priority_for_message(&Message::Ping(Ping { nonce: 1 })),
        Priority::P2
    );
    assert_eq!(priority_for_message(&msg_manifest()), Priority::P4);
    assert_eq!(priority_for_message(&msg_open()), Priority::P4);
    assert_eq!(priority_for_message(&msg_block(vec![0; 3])), Priority::P4);
    assert_eq!(priority_for_message(&msg_end()), Priority::P4);
    let envelope = Message::Envelope(Envelope {
        message_id: vec![1; 16],
        conversation_id: vec![2; 16],
        target: subj(1).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"x".to_vec(),
        created_ms: 1,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    });
    assert_eq!(priority_for_message(&envelope), Priority::P2);

    for msg in [&receipt, &cancel, &msg_offer(), &msg_manifest(), &envelope] {
        assert_eq!(
            message_frame_len(msg).unwrap(),
            encode_message(msg).unwrap().len()
        );
    }
    let big = msg_block(vec![7; 70_000]);
    assert_eq!(
        message_frame_len(&big).unwrap(),
        encode_message_with_limit(&big, MAX_DATA_FRAME)
            .unwrap()
            .len()
    );

    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let data_target = subj(10);
    let control_target = subj(11);
    let app_target = subj(12);
    let ep = [10; 16];
    sched
        .submit_classified_message(ep, data_target, msg_open(), now)
        .unwrap();
    sched
        .submit_classified_message(ep, data_target, msg_block(vec![9; 16]), now)
        .unwrap();
    sched
        .submit_classified_message(ep, data_target, msg_end(), now)
        .unwrap();
    sched
        .submit_classified_message(ep, control_target, cancel, now)
        .unwrap();
    sched
        .submit_classified_message(ep, app_target, msg_offer(), now)
        .unwrap();
    let stats = sched.stats();
    assert_eq!(stats.data_items, 3);
    assert_eq!(stats.control_items, 1);
    assert_eq!(stats.app_items, 1);
    assert_eq!(load.budget.snapshot().tx_slots, 3);

    let dropped = sched.revoke(data_target);
    assert_eq!(dropped, 3);
    assert_eq!(sched.stats().data_items, 0);
    assert_eq!(load.budget.snapshot().tx_slots, 0);
    sched
        .submit_classified_message(ep, subj(13), msg_block(vec![1; 8]), now)
        .unwrap();
    assert_eq!(load.budget.snapshot().tx_slots, 1);
    assert_eq!(sched.pause_queued_on_shutdown(), 3);
    assert_eq!(sched.stats().data_items, 0);
    assert_eq!(load.budget.snapshot().tx_slots, 0);
    assert_eq!(load.budget.snapshot().control_items, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
}

#[tokio::test]
async fn data_driver_sends_ordered_frames_on_real_tls_and_releases_slots() {
    let t = SystemTime::now();
    let sender_id = generate_identity_at(t, 1301).unwrap();
    let receiver_id = generate_identity_at(t, 1302).unwrap();
    let sender_pin = sender_id.endpoint_id();
    let receiver_pin = receiver_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let receiver = tokio::spawn(async move {
        let mut data = DataChannel::accept(&listener, &receiver_id, Some(sender_pin), &[])
            .await
            .unwrap();
        let mut messages = Vec::new();
        for _ in 0..4 {
            messages.push(data.receive().await.unwrap());
        }
        messages
    });
    let mut data = DataChannel::connect(addr, &sender_id, Some(receiver_pin), &[])
        .await
        .unwrap();
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let target = subj(20);
    let ep = [20; 16];
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(200);
    let frames = vec![
        msg_open(),
        msg_block(vec![1; 4096]),
        msg_block(vec![2; 17]),
        msg_end(),
    ];
    for message in frames.clone() {
        sched
            .submit_classified_message(ep, target, message, now)
            .unwrap();
    }
    assert_eq!(sched.stats().data_items, 4);
    assert_eq!(load.budget.snapshot().tx_slots, 4);
    let sent = pump_data_once(&mut data, &sched, 10).await.unwrap();
    assert_eq!(sent, 4);
    let stats = sched.stats();
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.in_flight, 0);
    let snap = load.budget.snapshot();
    assert_eq!(snap.tx_slots, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.control_items, 0);
    assert_eq!(load.budget.peak_snapshot().tx_slots, 4);
    let received = receiver.await.unwrap();
    assert_eq!(received, frames);
}

#[test]
fn periodic_sampler_respects_interval_and_escalates_after_three_windows() {
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let target = subj(30);
    let ep = [30; 16];
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(300);
    for _ in 0..64 {
        sched
            .submit_app_message(ep, target, Priority::P1, 4096, None, t0)
            .unwrap();
    }
    let mut sampler = PressureSampler::new(Duration::from_secs(1));
    assert_eq!(sampler.poll(&sched, t0), None);
    for _ in 0..5 {
        assert_eq!(sampler.poll(&sched, t0 + Duration::from_millis(500)), None);
    }
    assert_eq!(sampler.poll(&sched, t0 + Duration::from_secs(1)), None);
    assert_eq!(
        sampler.poll(&sched, t0 + Duration::from_secs(2)),
        Some(CongestionLevel::L4)
    );
    assert_eq!(load.concurrency(), 4);
    assert_eq!(sampler.poll(&sched, t0), None);
    assert_eq!(sampler.poll(&sched, t0 + Duration::from_millis(2500)), None);
}
