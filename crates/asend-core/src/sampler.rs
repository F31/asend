use std::time::{Duration, SystemTime};

use tokio::sync::watch;

use crate::scheduler::TrafficScheduler;
use asend_kernel::{CongestionLevel, LoadError};

pub struct PressureSampler {
    interval: Duration,
    last_sample: Option<SystemTime>,
}

impl PressureSampler {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_sample: None,
        }
    }

    pub fn poll(
        &mut self,
        scheduler: &TrafficScheduler,
        now: SystemTime,
    ) -> Option<CongestionLevel> {
        if let Some(last) = self.last_sample {
            match now.duration_since(last) {
                Ok(elapsed) if elapsed >= self.interval => {}
                _ => return None,
            }
        }
        self.last_sample = Some(now);
        scheduler.sample_pressure(now)
    }
}

pub struct PressureSamplerTask {
    stop: watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
}

impl PressureSamplerTask {
    pub fn spawn(scheduler: TrafficScheduler, interval: Duration) -> Result<Self, LoadError> {
        if interval.is_zero() {
            return Err(LoadError::InvalidSize);
        }
        let (stop, mut receiver) = watch::channel(false);
        let handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        scheduler.sample_pressure(SystemTime::now());
                    }
                    changed = receiver.changed() => {
                        if changed.is_err() || *receiver.borrow() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Self { stop, handle })
    }

    pub async fn shutdown(self) {
        let _ = self.stop.send(true);
        let _ = self.handle.await;
    }
}
