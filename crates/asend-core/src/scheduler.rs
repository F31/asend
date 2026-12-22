use std::collections::VecDeque;
use std::sync::Arc;
use std::time::SystemTime;

use crate::load::{
    pressure_value, BudgetSnapshot, CongestionLevel, Lifecycle, LoadControl, LoadError,
    ShutdownReport, APP_MAX_BYTES, APP_MAX_ITEMS, CONTROL_MAX_BYTES, CONTROL_MAX_ITEMS,
    PER_ENDPOINT_MAX_BYTES, PER_ENDPOINT_MAX_ITEMS,
};
use crate::protocol::Message;
use crate::storage::Subject;

const BASE_QUANTUM: usize = 4096;
const P0_MAX_BURST: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    P0,
    P1,
    P2,
    P3,
    P4,
}

impl Priority {
    pub fn weight(self) -> usize {
        match self {
            Self::P0 => 0,
            Self::P1 => 8,
            Self::P2 => 4,
            Self::P3 => 2,
            Self::P4 => 1,
        }
    }

    fn app_index(self) -> Option<usize> {
        match self {
            Self::P1 => Some(0),
            Self::P2 => Some(1),
            Self::P3 => Some(2),
            Self::P4 => Some(3),
            Self::P0 => None,
        }
    }
}

#[derive(Debug, Clone)]
struct WorkItem {
    id: u64,
    priority: Priority,
    endpoint: [u8; 16],
    target: Subject,
    bytes: usize,
    queued_at: SystemTime,
    message: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledWork {
    pub id: u64,
    pub priority: Priority,
    pub endpoint: [u8; 16],
    pub target: Subject,
    pub bytes: usize,
    pub message: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueStats {
    pub control_items: usize,
    pub app_items: usize,
    pub in_flight: usize,
    pub dropped_revoked: u64,
    pub paused_on_shutdown: u64,
}

pub struct TrafficScheduler {
    load: Arc<LoadControl>,
    next_id: u64,
    control: VecDeque<WorkItem>,
    app: [VecDeque<WorkItem>; 4],
    deficits: [i64; 4],
    last_endpoint: [Option<[u8; 16]>; 4],
    in_flight: usize,
    p0_burst: usize,
    dropped_revoked: u64,
    paused_on_shutdown: u64,
    control_bytes: usize,
    app_bytes: usize,
}

impl TrafficScheduler {
    pub fn new(load: Arc<LoadControl>) -> Self {
        Self {
            load,
            next_id: 1,
            control: VecDeque::new(),
            app: [
                VecDeque::new(),
                VecDeque::new(),
                VecDeque::new(),
                VecDeque::new(),
            ],
            deficits: [0; 4],
            last_endpoint: [None; 4],
            in_flight: 0,
            p0_burst: 0,
            dropped_revoked: 0,
            paused_on_shutdown: 0,
            control_bytes: 0,
            app_bytes: 0,
        }
    }

    pub fn load(&self) -> &Arc<LoadControl> {
        &self.load
    }

    pub fn submit_control(
        &mut self,
        endpoint: [u8; 16],
        target: Subject,
        bytes: usize,
    ) -> Result<u64, LoadError> {
        self.submit_control_message(endpoint, target, bytes, None, SystemTime::now())
    }

    pub fn submit_control_message(
        &mut self,
        endpoint: [u8; 16],
        target: Subject,
        bytes: usize,
        message: Option<Message>,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        if self.load.lifecycle() == Lifecycle::Stopped {
            return Err(LoadError::Busy);
        }
        self.load.check_write(&target)?;
        self.load.budget.try_acquire_control(bytes)?;
        self.control_bytes += bytes;
        let id = self.next_id;
        self.next_id += 1;
        self.control.push_back(WorkItem {
            id,
            priority: Priority::P0,
            endpoint,
            target,
            bytes,
            queued_at: now,
            message,
        });
        Ok(id)
    }

    pub fn submit_app(
        &mut self,
        endpoint: [u8; 16],
        target: Subject,
        priority: Priority,
        bytes: usize,
    ) -> Result<u64, LoadError> {
        self.submit_app_message(endpoint, target, priority, bytes, None, SystemTime::now())
    }

    pub fn submit_app_message(
        &mut self,
        endpoint: [u8; 16],
        target: Subject,
        priority: Priority,
        bytes: usize,
        message: Option<Message>,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        if self.load.lifecycle() != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        let pi = priority.app_index().ok_or(LoadError::InvalidState)?;
        self.load.check_write(&target)?;
        self.load.budget.try_acquire_application(endpoint, bytes)?;
        self.app_bytes += bytes;
        let id = self.next_id;
        self.next_id += 1;
        self.app[pi].push_back(WorkItem {
            id,
            priority,
            endpoint,
            target,
            bytes,
            queued_at: now,
            message,
        });
        Ok(id)
    }

    fn pick_control(&mut self) -> Option<WorkItem> {
        let item = self.control.pop_front()?;
        self.control_bytes = self.control_bytes.saturating_sub(item.bytes);
        Some(item)
    }

    fn pick_from_priority(&mut self, pi: usize) -> Option<WorkItem> {
        let last = self.last_endpoint[pi];
        let pos = self.app[pi]
            .iter()
            .position(|item| Some(item.endpoint) != last)
            .or_else(|| {
                if self.app[pi].is_empty() {
                    None
                } else {
                    Some(0)
                }
            })?;
        let item = self.app[pi].remove(pos)?;
        self.app_bytes = self.app_bytes.saturating_sub(item.bytes);
        self.last_endpoint[pi] = Some(item.endpoint);
        Some(item)
    }

    fn app_empty(&self) -> bool {
        self.app.iter().all(|q| q.is_empty())
    }

    fn pick_app(&mut self) -> Option<WorkItem> {
        if self.app_empty() {
            return None;
        }
        loop {
            if self.deficits.iter().all(|d| *d <= 0) {
                for pi in 0..4 {
                    if !self.app[pi].is_empty() {
                        let weight = match pi {
                            0 => Priority::P1,
                            1 => Priority::P2,
                            2 => Priority::P3,
                            _ => Priority::P4,
                        }
                        .weight();
                        self.deficits[pi] += (weight * BASE_QUANTUM) as i64;
                    }
                }
            }
            let mut runnable = false;
            for pi in 0..4 {
                if let Some(front) = self.app[pi].front() {
                    if self.deficits[pi] >= front.bytes as i64 {
                        self.deficits[pi] -= front.bytes as i64;
                        runnable = true;
                        if let Some(item) = self.pick_from_priority(pi) {
                            return Some(item);
                        }
                    }
                }
            }
            if !runnable {
                for pi in 0..4 {
                    if !self.app[pi].is_empty() {
                        let weight = match pi {
                            0 => Priority::P1,
                            1 => Priority::P2,
                            2 => Priority::P3,
                            _ => Priority::P4,
                        }
                        .weight();
                        self.deficits[pi] += (weight * BASE_QUANTUM) as i64;
                    }
                }
            }
            if self.app_empty() {
                return None;
            }
        }
    }

    pub fn drain_batch(&mut self, limit: usize) -> Vec<ScheduledWork> {
        let mut out = Vec::new();
        while out.len() < limit && self.in_flight < self.load.concurrency() {
            let item =
                if !self.control.is_empty() && (self.p0_burst < P0_MAX_BURST || self.app_empty()) {
                    self.p0_burst += 1;
                    self.pick_control()
                } else if let Some(app) = self.pick_app() {
                    self.p0_burst = 0;
                    Some(app)
                } else if !self.control.is_empty() {
                    self.p0_burst = 0;
                    self.pick_control()
                } else {
                    None
                };
            let Some(item) = item else { break };
            self.in_flight += 1;
            out.push(ScheduledWork {
                id: item.id,
                priority: item.priority,
                endpoint: item.endpoint,
                target: item.target,
                bytes: item.bytes,
                message: item.message,
            });
        }
        out
    }

    pub fn complete(&mut self, work: &ScheduledWork) {
        self.in_flight = self.in_flight.saturating_sub(1);
        if work.priority == Priority::P0 {
            self.load.budget.release_control(work.bytes);
        } else {
            self.load
                .budget
                .release_application(work.endpoint, work.bytes);
        }
    }

    pub fn observe_pressure(&mut self, pressure: u8) -> Option<CongestionLevel> {
        self.load.observe_pressure(pressure)
    }

    pub fn revoke(&mut self, target: Subject) -> u64 {
        self.load.revoke(target);
        let mut dropped = 0u64;
        let mut keep_control = VecDeque::new();
        while let Some(item) = self.control.pop_front() {
            if item.target == target {
                self.control_bytes = self.control_bytes.saturating_sub(item.bytes);
                self.load.budget.release_control(item.bytes);
                dropped += 1;
            } else {
                keep_control.push_back(item);
            }
        }
        self.control = keep_control;
        for pi in 0..4 {
            let mut keep = VecDeque::new();
            while let Some(item) = self.app[pi].pop_front() {
                if item.target == target {
                    self.app_bytes = self.app_bytes.saturating_sub(item.bytes);
                    self.load
                        .budget
                        .release_application(item.endpoint, item.bytes);
                    dropped += 1;
                } else {
                    keep.push_back(item);
                }
            }
            self.app[pi] = keep;
        }
        self.dropped_revoked += dropped;
        dropped
    }

    pub fn pause_queued_on_shutdown(&mut self) -> usize {
        let mut paused = 0usize;
        while let Some(item) = self.control.pop_front() {
            self.control_bytes = self.control_bytes.saturating_sub(item.bytes);
            self.load.budget.release_control(item.bytes);
            paused += 1;
        }
        for pi in 0..4 {
            while let Some(item) = self.app[pi].pop_front() {
                self.app_bytes = self.app_bytes.saturating_sub(item.bytes);
                self.load
                    .budget
                    .release_application(item.endpoint, item.bytes);
                paused += 1;
            }
        }
        self.paused_on_shutdown += paused as u64;
        paused
    }

    pub fn begin_shutdown(&self) -> Result<(), LoadError> {
        self.load.begin_shutdown()
    }

    pub fn save_checkpoint(&self) -> Result<(), LoadError> {
        self.load.save_checkpoint()
    }

    pub fn finish_shutdown(&self) -> Result<ShutdownReport, LoadError> {
        self.load.finish_shutdown()
    }

    pub fn sample_pressure(&mut self, now: SystemTime) -> Option<CongestionLevel> {
        let control_items = self.control.len();
        let app_items: usize = self.app.iter().map(|q| q.len()).sum();
        let (ep_items, ep_bytes) = self.load.budget.max_endpoint_usage();
        let queue_ratio = (control_items as f64 / CONTROL_MAX_ITEMS as f64)
            .max(app_items as f64 / APP_MAX_ITEMS as f64)
            .max(ep_items as f64 / PER_ENDPOINT_MAX_ITEMS as f64);
        let bytes_ratio = (self.control_bytes as f64 / CONTROL_MAX_BYTES as f64)
            .max(self.app_bytes as f64 / APP_MAX_BYTES as f64)
            .max(ep_bytes as f64 / PER_ENDPOINT_MAX_BYTES as f64);
        let concurrency = self.load.concurrency().max(1);
        let slot_ratio = self.in_flight as f64 / concurrency as f64;
        let oldest_wait = self
            .control
            .iter()
            .chain(self.app.iter().flatten())
            .map(|item| {
                now.duration_since(item.queued_at)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0)
            })
            .max()
            .unwrap_or(0);
        let u = pressure_value(queue_ratio, bytes_ratio, slot_ratio, oldest_wait);
        self.load.observe_pressure(u)
    }

    pub fn stats(&self) -> QueueStats {
        QueueStats {
            control_items: self.control.len(),
            app_items: self.app.iter().map(|q| q.len()).sum(),
            in_flight: self.in_flight,
            dropped_revoked: self.dropped_revoked,
            paused_on_shutdown: self.paused_on_shutdown,
        }
    }

    pub fn peak_budget(&self) -> BudgetSnapshot {
        self.load.budget.peak_snapshot()
    }
}
