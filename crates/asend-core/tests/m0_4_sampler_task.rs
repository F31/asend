use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::load::{CongestionLevel, LoadControl, LoadError};
use asend_core::sampler::PressureSamplerTask;
use asend_core::scheduler::{Priority, TrafficScheduler};
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0xa1;
    p[0] = tag;
    p[15] = 0xa2;
    Subject::new(d, p)
}

#[tokio::test]
async fn background_sampler_escalates_after_three_windows_and_stops() {
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let clone = scheduler.clone();
    let target = subj(1);
    let ep = [1; 16];
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(700);
    for _ in 0..64 {
        scheduler
            .submit_app_message(ep, target, Priority::P1, 4096, None, now)
            .unwrap();
    }
    assert_eq!(clone.stats().app_items, 64);
    assert!(matches!(
        PressureSamplerTask::spawn(scheduler.clone(), Duration::ZERO),
        Err(LoadError::InvalidSize)
    ));
    let task = PressureSamplerTask::spawn(scheduler, Duration::from_millis(20)).unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while load.level() != CongestionLevel::L4 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "sampler task did not escalate to L4"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(load.concurrency(), 4);
    assert_eq!(clone.stats().app_items, 64);
    task.shutdown().await;
    let level = load.level();
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(load.level(), level);
}
