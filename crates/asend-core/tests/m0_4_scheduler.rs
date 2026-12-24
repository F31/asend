use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::load::{CongestionLevel, LoadControl, LoadError};
use asend_core::protocol::{Block, Message};
use asend_core::scheduler::{Priority, TrafficScheduler};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x31;
    p[0] = tag;
    p[15] = 0x32;
    Subject::new(d, p)
}

#[test]
fn p0_burst_limit_control_first_and_peak_budget() {
    let load = Arc::new(LoadControl::new(64));
    let sched = TrafficScheduler::new(load.clone());
    let target_app = subj(1);
    let target_ctrl = subj(2);
    for _ in 0..20 {
        sched
            .submit_app([1; 16], target_app, Priority::P1, 100)
            .unwrap();
    }
    for _ in 0..20 {
        sched.submit_control([2; 16], target_ctrl, 64).unwrap();
    }
    let peak = sched.peak_budget();
    assert_eq!(peak.control_items, 20);
    assert_eq!(peak.app_items, 20);

    let batch = sched.drain_batch(40);
    assert_eq!(batch.len(), 40);
    assert!(batch[..16].iter().all(|w| w.priority == Priority::P0));
    assert_eq!(
        batch[16].priority,
        Priority::P1,
        "after 16 P0 items one normal item must be served"
    );
    let p0_after = batch[17..]
        .iter()
        .filter(|w| w.priority == Priority::P0)
        .count();
    assert_eq!(p0_after, 4);
    for w in &batch {
        sched.complete(w);
    }
    let stats = sched.stats();
    assert_eq!(stats.control_items, 0);
    assert_eq!(stats.app_items, 0);
    assert_eq!(stats.in_flight, 0);
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 0);
}

#[test]
fn drr_weights_8_4_2_1_and_per_endpoint_round_robin() {
    let load = Arc::new(LoadControl::new(200));
    let sched = TrafficScheduler::new(load.clone());
    let target = subj(3);
    let ep = [3; 16];
    for _ in 0..32 {
        sched.submit_app(ep, target, Priority::P1, 4096).unwrap();
    }
    for _ in 0..16 {
        sched.submit_app(ep, target, Priority::P2, 4096).unwrap();
    }
    for _ in 0..8 {
        sched.submit_app(ep, target, Priority::P3, 4096).unwrap();
    }
    for _ in 0..4 {
        sched.submit_app(ep, target, Priority::P4, 4096).unwrap();
    }
    let all = sched.drain_batch(60);
    assert_eq!(all.len(), 60);
    let first = &all[..15];
    assert_eq!(
        first.iter().filter(|w| w.priority == Priority::P1).count(),
        8
    );
    assert_eq!(
        first.iter().filter(|w| w.priority == Priority::P2).count(),
        4
    );
    assert_eq!(
        first.iter().filter(|w| w.priority == Priority::P3).count(),
        2
    );
    assert_eq!(
        first.iter().filter(|w| w.priority == Priority::P4).count(),
        1
    );
    assert!(first[..8].iter().all(|w| w.priority == Priority::P1));
    assert!(first[8..12].iter().all(|w| w.priority == Priority::P2));
    assert!(first[12..14].iter().all(|w| w.priority == Priority::P3));
    assert_eq!(first[14].priority, Priority::P4);
    for w in &all {
        sched.complete(w);
    }

    // Per-endpoint round robin within a priority.
    let load = Arc::new(LoadControl::new(10));
    let sched = TrafficScheduler::new(load);
    let a = [0xaa; 16];
    let b = [0xbb; 16];
    for (ep, target) in [(a, subj(4)), (a, subj(4)), (b, subj(5)), (b, subj(5))] {
        sched.submit_app(ep, target, Priority::P1, 4096).unwrap();
    }
    let batch = sched.drain_batch(4);
    let endpoints: Vec<[u8; 16]> = batch.iter().map(|w| w.endpoint).collect();
    assert_eq!(endpoints, vec![a, b, a, b]);
}

#[test]
fn congestion_halves_drain_capacity_and_pressure_is_observed() {
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let target = subj(6);
    for _ in 0..20 {
        sched
            .submit_app([6; 16], target, Priority::P1, 100)
            .unwrap();
    }
    assert_eq!(sched.observe_pressure(62), None);
    assert_eq!(sched.observe_pressure(67), None);
    assert_eq!(sched.observe_pressure(83), Some(CongestionLevel::L2));
    assert_eq!(load.level(), CongestionLevel::L2);
    assert_eq!(load.concurrency(), 4);
    let first = sched.drain_batch(10);
    assert_eq!(first.len(), 4, "concurrency limit caps in-flight work");
    for w in &first {
        sched.complete(w);
    }
    let second = sched.drain_batch(10);
    assert_eq!(second.len(), 4);
}

#[test]
fn limits_no_partial_revocation_drops_only_target_and_shutdown_pauses_queue() {
    let load = Arc::new(LoadControl::new(100));
    let sched = TrafficScheduler::new(load.clone());
    let ep = [7; 16];
    let target = subj(7);
    for _ in 0..64 {
        sched.submit_app(ep, target, Priority::P1, 4096).unwrap();
    }
    assert!(matches!(
        sched.submit_app(ep, target, Priority::P1, 4096),
        Err(LoadError::PerEndpointLimit)
    ));
    assert_eq!(sched.stats().app_items, 64);
    assert_eq!(sched.revoke(target), 64);
    assert_eq!(sched.stats().app_items, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().app_bytes, 0);

    let t1 = subj(8);
    let t2 = subj(9);
    sched.submit_app([8; 16], t1, Priority::P1, 100).unwrap();
    sched.submit_app([9; 16], t2, Priority::P1, 100).unwrap();
    sched.submit_control([8; 16], t1, 16).unwrap();
    assert_eq!(sched.revoke(t1), 2);
    let work = sched.drain_batch(10);
    assert_eq!(work.len(), 1);
    assert_eq!(work[0].target, t2);
    sched.complete(&work[0]);

    sched.submit_app([9; 16], t2, Priority::P2, 100).unwrap();
    sched.submit_app([9; 16], t2, Priority::P2, 100).unwrap();
    sched.submit_control([9; 16], t2, 16).unwrap();
    sched.begin_shutdown().unwrap();
    assert!(matches!(
        sched.submit_app([9; 16], t2, Priority::P2, 10),
        Err(LoadError::Busy)
    ));
    assert_eq!(sched.pause_queued_on_shutdown(), 3);
    assert_eq!(sched.stats().paused_on_shutdown, 3);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().control_items, 0);
    sched.save_checkpoint().unwrap();
    let report = sched.finish_shutdown().unwrap();
    assert!(report.checkpoint_saved);
    assert!(matches!(
        sched.submit_control([9; 16], t2, 16),
        Err(LoadError::Busy)
    ));
}

#[test]
fn automatic_pressure_sampling_escalates_and_recovers() {
    use std::time::{Duration, SystemTime};
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let target = subj(10);
    let ep = [10; 16];
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
    for _ in 0..64 {
        sched
            .submit_app_message(ep, target, Priority::P1, 4096, None, now)
            .unwrap();
    }
    assert_eq!(sched.sample_pressure(now), None);
    assert_eq!(sched.sample_pressure(now), None);
    assert_eq!(sched.sample_pressure(now), Some(CongestionLevel::L4));
    assert_eq!(load.concurrency(), 4);
    assert_eq!(sched.revoke(target), 64);
    for _ in 0..9 {
        assert_eq!(sched.sample_pressure(now), None);
    }
    assert_eq!(sched.sample_pressure(now), Some(CongestionLevel::L3));
    for _ in 0..10 {
        let _ = sched.sample_pressure(now);
    }
    assert_eq!(load.level(), CongestionLevel::L2);

    // Oldest interactive wait relative to 2s budget also drives pressure.
    let load2 = Arc::new(LoadControl::new(8));
    let sched2 = TrafficScheduler::new(load2.clone());
    let target2 = subj(11);
    sched2
        .submit_control_message([11; 16], target2, 16, None, now)
        .unwrap();
    let late = now + Duration::from_millis(4000);
    assert_eq!(sched2.sample_pressure(late), None);
    assert_eq!(sched2.sample_pressure(late), None);
    assert_eq!(sched2.sample_pressure(late), Some(CongestionLevel::L4));
}

#[test]
fn drr_borrows_unused_shares_for_active_priorities() {
    let load = Arc::new(LoadControl::new(20));
    let sched = TrafficScheduler::new(load);
    let ep = [0x44; 16];
    let target = subj(14);
    for _ in 0..5 {
        sched.submit_app(ep, target, Priority::P2, 4096).unwrap();
    }
    sched.submit_app(ep, target, Priority::P4, 4096).unwrap();
    let batch = sched.drain_batch(6);
    assert_eq!(batch.len(), 6);
    assert!(batch[..5].iter().all(|w| w.priority == Priority::P2));
    assert_eq!(batch[5].priority, Priority::P4);
    for work in &batch {
        sched.complete(work);
    }
}

#[test]
fn expired_queued_items_are_reclaimed_and_budgets_released() {
    let load = Arc::new(LoadControl::new(8));
    let sched = TrafficScheduler::new(load.clone());
    let ep = [0x55; 16];
    let target = subj(15);
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let fresh = SystemTime::UNIX_EPOCH + Duration::from_secs(115);
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(120);
    sched
        .submit_app_message(ep, target, Priority::P2, 100, None, old)
        .unwrap();
    sched
        .submit_app_message(ep, target, Priority::P2, 100, None, fresh)
        .unwrap();
    sched
        .submit_control_message(ep, target, 64, None, old)
        .unwrap();
    sched
        .submit_classified_message(
            ep,
            target,
            Message::Block(Block {
                file_id: 1,
                offset: 0,
                digest: vec![1; 32],
                data: vec![7; 4],
            }),
            old,
        )
        .unwrap();
    assert_eq!(sched.stats().data_items, 1);
    assert_eq!(load.budget.snapshot().tx_slots, 1);
    let reclaimed = sched.reclaim_expired(now, Duration::from_secs(10));
    assert_eq!(reclaimed, 3);
    let stats = sched.stats();
    assert_eq!(stats.control_items, 0);
    assert_eq!(stats.app_items, 1);
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.expired_reclaimed, 3);
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 1);
    assert_eq!(snap.tx_slots, 0);
    let batch = sched.drain_batch(1);
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].priority, Priority::P2);
    sched.complete(&batch[0]);
    assert_eq!(sched.stats().app_items, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
}

#[test]
fn endpoint_drr_deficits_are_isolated() {
    let load = Arc::new(LoadControl::new(20));
    let sched = TrafficScheduler::new(load);
    let a = [0x61; 16];
    let b = [0x62; 16];
    let target = subj(16);
    for _ in 0..10 {
        sched.submit_app(a, target, Priority::P2, 4096).unwrap();
    }
    sched.submit_app(a, target, Priority::P3, 4096).unwrap();
    let drained_a = sched.drain_batch_for(a, 11);
    assert_eq!(drained_a.len(), 11);
    for work in &drained_a {
        assert_eq!(work.endpoint, a);
        sched.complete(work);
    }
    sched.submit_app(b, target, Priority::P2, 4096).unwrap();
    sched.submit_app(b, target, Priority::P3, 4096).unwrap();
    let drained_b = sched.drain_batch_for(b, 2);
    assert_eq!(drained_b.len(), 2);
    assert_eq!(drained_b[0].priority, Priority::P2);
    assert_eq!(drained_b[1].priority, Priority::P3);
    for work in &drained_b {
        sched.complete(work);
    }
}

#[test]
fn pressure_sampling_reclaims_expired_when_max_age_configured() {
    let load = Arc::new(LoadControl::new(4));
    let sched = TrafficScheduler::new(load.clone()).with_queue_max_age(Duration::from_secs(10));
    let ep = [0x66; 16];
    let target = subj(17);
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let fresh = SystemTime::UNIX_EPOCH + Duration::from_secs(115);
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(120);
    sched
        .submit_app_message(ep, target, Priority::P2, 100, None, old)
        .unwrap();
    sched
        .submit_app_message(ep, target, Priority::P2, 100, None, fresh)
        .unwrap();
    sched
        .submit_control_message(ep, target, 32, None, old)
        .unwrap();
    sched.sample_pressure(now);
    let stats = sched.stats();
    assert_eq!(stats.expired_reclaimed, 2);
    assert_eq!(stats.app_items, 1);
    assert_eq!(stats.control_items, 0);
    assert_eq!(load.budget.snapshot().app_items, 1);
    assert_eq!(load.budget.snapshot().control_items, 0);
}

#[test]
fn paused_queues_requeue_on_resume_with_budgets_and_revocation() {
    let load = Arc::new(LoadControl::new(100));
    let sched = TrafficScheduler::new(load.clone());
    let ep = [0x71; 16];
    let target = subj(71);
    let other = subj(72);
    sched.submit_control(ep, target, 16).unwrap();
    sched.submit_app(ep, target, Priority::P2, 128).unwrap();
    let block = Message::Block(Block {
        file_id: 1,
        offset: 0,
        digest: vec![0u8; 32],
        data: vec![7u8; 64],
    });
    sched
        .submit_classified_message(ep, target, block, SystemTime::now())
        .unwrap();
    sched.submit_control(ep, other, 32).unwrap();

    assert_eq!(sched.pause_queued(), 4);
    assert_eq!(sched.stats().paused_items, 4);
    assert_eq!(sched.stats().control_items, 0);
    assert_eq!(sched.stats().app_items, 0);
    assert_eq!(sched.stats().data_items, 0);
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.tx_slots, 0);
    assert!(sched.drain_batch(10).is_empty());
    assert!(sched.drain_data_batch(10).is_empty());

    sched.revoke(target);
    assert_eq!(sched.stats().paused_items, 1);
    assert_eq!(sched.stats().dropped_revoked, 3);
    assert_eq!(sched.resume_paused().unwrap(), 1);
    assert_eq!(sched.stats().paused_items, 0);
    let work = sched.drain_batch(10);
    assert_eq!(work.len(), 1);
    assert_eq!(work[0].target, other);
    sched.complete(&work[0]);
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.control_bytes, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.tx_slots, 0);
}

#[test]
fn paused_queues_requeue_all_classes_and_rollback_on_budget_failure() {
    let load = Arc::new(LoadControl::new(100));
    let sched = TrafficScheduler::new(load.clone());
    let ep = [0x81; 16];
    let target = subj(81);
    sched.submit_control(ep, target, 16).unwrap();
    sched.submit_app(ep, target, Priority::P2, 128).unwrap();
    sched
        .submit_classified_message(
            ep,
            target,
            Message::Block(Block {
                file_id: 1,
                offset: 0,
                digest: vec![0u8; 32],
                data: vec![9u8; 32],
            }),
            SystemTime::now(),
        )
        .unwrap();
    assert_eq!(sched.pause_queued(), 3);
    assert_eq!(sched.resume_paused().unwrap(), 3);
    let batch = sched.drain_batch(10);
    let data = sched.drain_data_batch(10);
    assert_eq!(batch.len(), 2);
    assert_eq!(data.len(), 1);
    for work in batch.iter().chain(data.iter()) {
        sched.complete(work);
    }
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.tx_slots, 0);

    let load = Arc::new(LoadControl::new(1000));
    let sched = TrafficScheduler::new(load.clone());
    sched.submit_control(ep, target, 16).unwrap();
    assert_eq!(sched.pause_queued(), 1);
    for _ in 0..256 {
        sched.submit_control([0x82; 16], subj(82), 16).unwrap();
    }
    assert!(matches!(
        sched.resume_paused(),
        Err(LoadError::TooManyItems)
    ));
    assert_eq!(sched.stats().paused_items, 1);
    assert_eq!(sched.stats().control_items, 256);
    let filler = sched.drain_batch(300);
    assert_eq!(filler.len(), 256);
    for work in &filler {
        sched.complete(work);
    }
    assert_eq!(sched.resume_paused().unwrap(), 1);
    let requeued = sched.drain_batch(10);
    assert_eq!(requeued.len(), 1);
    sched.complete(&requeued[0]);
    assert_eq!(load.budget.snapshot().control_items, 0);
}

#[test]
fn in_flight_timeout_cancel_releases_budget_and_late_complete_is_idempotent() {
    let load = Arc::new(LoadControl::new(100));
    let sched = TrafficScheduler::new(load.clone());
    let ep = [0x91; 16];
    let target = subj(91);
    sched.submit_control(ep, target, 32).unwrap();
    sched.submit_app(ep, target, Priority::P2, 128).unwrap();
    sched
        .submit_classified_message(
            ep,
            target,
            Message::Block(Block {
                file_id: 1,
                offset: 0,
                digest: vec![0u8; 32],
                data: vec![5u8; 64],
            }),
            SystemTime::now(),
        )
        .unwrap();
    let batch = sched.drain_batch(10);
    let data = sched.drain_data_batch(10);
    assert_eq!(batch.len(), 2);
    assert_eq!(data.len(), 1);
    assert_eq!(sched.stats().in_flight, 3);
    let latest = batch
        .iter()
        .chain(data.iter())
        .map(|w| w.started_at)
        .max()
        .unwrap();
    assert_eq!(
        sched.expire_in_flight_at(latest + Duration::from_secs(6), Duration::from_secs(5)),
        3
    );
    let stats = sched.stats();
    assert_eq!(stats.in_flight, 0);
    assert_eq!(stats.cancelled_in_flight, 3);
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.tx_slots, 0);
    for work in batch.iter().chain(data.iter()) {
        sched.complete(work);
    }
    let snap = load.budget.snapshot();
    assert_eq!(snap.control_items, 0);
    assert_eq!(snap.app_items, 0);
    assert_eq!(snap.tx_slots, 0);
    assert_eq!(sched.stats().in_flight, 0);

    sched.submit_app(ep, target, Priority::P2, 100).unwrap();
    let work = sched.drain_batch(10).remove(0);
    assert!(sched.cancel_in_flight(work.id));
    assert!(!sched.cancel_in_flight(work.id));
    assert_eq!(sched.stats().cancelled_in_flight, 4);
    assert_eq!(load.budget.snapshot().app_items, 0);
    sched.complete(&work);
    assert_eq!(load.budget.snapshot().app_items, 0);
}

#[test]
fn automatic_in_flight_timeout_expires_via_sample_and_mixed_fairness_holds() {
    let load = Arc::new(LoadControl::new(100));
    let sched =
        TrafficScheduler::new(load.clone()).with_in_flight_timeout(Duration::from_millis(10));
    let ep = [0x92; 16];
    let target = subj(92);
    sched.submit_app(ep, target, Priority::P2, 128).unwrap();
    let work = sched.drain_batch(10).remove(0);
    let later = work.started_at + Duration::from_millis(11);
    let _ = sched.sample_pressure(later);
    assert_eq!(sched.stats().in_flight, 0);
    assert_eq!(sched.stats().cancelled_in_flight, 1);
    assert_eq!(load.budget.snapshot().app_items, 0);
    sched.complete(&work);
    assert_eq!(load.budget.snapshot().app_items, 0);

    let a = [0xa1; 16];
    let b = [0xb1; 16];
    for _ in 0..4 {
        sched.submit_app(a, target, Priority::P2, 100).unwrap();
        sched.submit_app(b, target, Priority::P2, 100).unwrap();
    }
    for _ in 0..2 {
        sched.submit_control(a, target, 16).unwrap();
        sched.submit_control(b, target, 16).unwrap();
    }
    let batch = sched.drain_batch(100);
    assert_eq!(batch.len(), 12);
    assert_eq!(
        batch[..4]
            .iter()
            .filter(|w| w.priority == Priority::P0)
            .count(),
        4
    );
    let app_endpoints: Vec<[u8; 16]> = batch
        .iter()
        .filter(|w| w.priority == Priority::P2)
        .map(|w| w.endpoint)
        .collect();
    assert_eq!(
        app_endpoints,
        vec![a, b, a, b, a, b, a, b],
        "single connection app tasks keep per-endpoint fairness"
    );
    for w in &batch {
        sched.complete(w);
    }
    assert_eq!(sched.stats().in_flight, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().control_items, 0);
}
