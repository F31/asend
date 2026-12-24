use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::load::LoadControl;
use asend_core::protocol::{Block, Message, Ping};
use asend_core::scheduler::{Priority, TrafficScheduler};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x91;
    p[0] = tag;
    p[15] = 0x92;
    Subject::new(d, p)
}

fn block() -> Message {
    Message::Block(Block {
        file_id: 1,
        offset: 0,
        digest: vec![1; 32],
        data: vec![2; 8],
    })
}

#[test]
fn scheduler_drains_only_requested_endpoint_and_keeps_other_work() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(500);
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let ep_a = [1u8; 16];
    let ep_b = [2u8; 16];
    let target_a = subj(1);
    let target_b = subj(2);
    sched
        .submit_control_message(
            ep_a,
            target_a,
            16,
            Some(Message::Ping(Ping { nonce: 1 })),
            now,
        )
        .unwrap();
    sched
        .submit_app_message(ep_a, target_a, Priority::P1, 64, None, now)
        .unwrap();
    sched
        .submit_classified_message(ep_a, target_a, block(), now)
        .unwrap();
    sched
        .submit_control_message(
            ep_b,
            target_b,
            16,
            Some(Message::Ping(Ping { nonce: 2 })),
            now,
        )
        .unwrap();
    sched
        .submit_app_message(ep_b, target_b, Priority::P2, 64, None, now)
        .unwrap();
    sched
        .submit_classified_message(ep_b, target_b, block(), now)
        .unwrap();

    let a_batch = sched.drain_batch_for(ep_a, 10);
    assert_eq!(a_batch.len(), 2);
    assert!(a_batch.iter().all(|w| w.endpoint == ep_a));
    for work in &a_batch {
        sched.complete(work);
    }
    let stats = sched.stats();
    assert_eq!(stats.control_items, 1);
    assert_eq!(stats.app_items, 1);
    assert_eq!(stats.data_items, 2);
    assert_eq!(load.budget.snapshot().control_items, 1);
    assert_eq!(load.budget.snapshot().app_items, 1);
    assert_eq!(load.budget.snapshot().tx_slots, 2);

    let b_data = sched.drain_data_batch_for(ep_b, 10);
    assert_eq!(b_data.len(), 1);
    assert_eq!(b_data[0].endpoint, ep_b);
    for work in &b_data {
        sched.complete(work);
    }
    assert_eq!(sched.stats().data_items, 1);
    assert_eq!(load.budget.snapshot().tx_slots, 1);

    assert!(sched.drain_batch_for([9u8; 16], 10).is_empty());
    assert!(sched.drain_data_batch_for([9u8; 16], 10).is_empty());
    let b_batch = sched.drain_batch_for(ep_b, 10);
    assert_eq!(b_batch.len(), 2);
    assert!(b_batch.iter().all(|w| w.endpoint == ep_b));
    for work in &b_batch {
        sched.complete(work);
    }
    let a_data = sched.drain_data_batch_for(ep_a, 10);
    assert_eq!(a_data.len(), 1);
    assert_eq!(a_data[0].endpoint, ep_a);
    for work in &a_data {
        sched.complete(work);
    }
    assert_eq!(load.budget.snapshot().control_items, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().tx_slots, 0);
}

#[test]
fn global_data_batch_rotates_endpoints_round_robin() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(600);
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let ep_a = [3u8; 16];
    let ep_b = [4u8; 16];
    let target_a = subj(3);
    let target_b = subj(4);
    for _ in 0..2 {
        sched
            .submit_classified_message(ep_a, target_a, block(), now)
            .unwrap();
    }
    sched
        .submit_classified_message(ep_b, target_b, block(), now)
        .unwrap();
    let batch = sched.drain_data_batch(3);
    let endpoints: Vec<[u8; 16]> = batch.iter().map(|w| w.endpoint).collect();
    assert_eq!(endpoints, vec![ep_a, ep_b, ep_a]);
    for work in &batch {
        sched.complete(work);
    }
}
