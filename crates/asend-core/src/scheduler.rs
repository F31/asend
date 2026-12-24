use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::load::{
    pressure_value, BudgetSnapshot, CongestionLevel, Direction, Lifecycle, LoadControl, LoadError,
    ShutdownReport, APP_MAX_BYTES, APP_MAX_ITEMS, CONTROL_MAX_BYTES, CONTROL_MAX_ITEMS,
    FILE_SLOTS_PER_DIRECTION, FILE_SLOT_BYTES, PER_ENDPOINT_MAX_BYTES, PER_ENDPOINT_MAX_ITEMS,
};
use crate::protocol::{message_frame_len, Message, MAX_CONTROL_FRAME};
use crate::storage::Subject;

const BASE_QUANTUM: usize = 4096;
const P0_MAX_BURST: usize = 16;
const TOTAL_WEIGHT: usize = 15;

pub fn priority_for_message(message: &Message) -> Priority {
    match message {
        Message::Credit(_) | Message::Receipt(_) | Message::Cancel(_) => Priority::P0,
        Message::Manifest(_) | Message::Open(_) | Message::Block(_) | Message::DataEnd(_) => {
            Priority::P4
        }
        _ => Priority::P2,
    }
}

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

enum AcquiredBudget {
    Control(usize),
    Application { endpoint: [u8; 16], bytes: usize },
    Data,
}

#[derive(Clone, Copy)]
struct InFlightWork {
    priority: Priority,
    endpoint: [u8; 16],
    bytes: usize,
    is_data: bool,
    started_at: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledWork {
    pub id: u64,
    pub priority: Priority,
    pub endpoint: [u8; 16],
    pub target: Subject,
    pub bytes: usize,
    pub message: Option<Message>,
    pub started_at: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueStats {
    pub control_items: usize,
    pub app_items: usize,
    pub data_items: usize,
    pub in_flight: usize,
    pub dropped_revoked: u64,
    pub paused_on_shutdown: u64,
    pub paused_items: usize,
    pub expired_reclaimed: u64,
    pub cancelled_in_flight: u64,
}

struct EndpointDrr {
    queues: [VecDeque<WorkItem>; 4],
    deficits: [i64; 4],
}

impl EndpointDrr {
    fn new() -> Self {
        Self {
            queues: [
                VecDeque::new(),
                VecDeque::new(),
                VecDeque::new(),
                VecDeque::new(),
            ],
            deficits: [0; 4],
        }
    }

    fn is_empty(&self) -> bool {
        self.queues.iter().all(VecDeque::is_empty)
    }

    fn refill(&mut self) {
        let priorities = [Priority::P1, Priority::P2, Priority::P3, Priority::P4];
        let active: Vec<(usize, usize)> = priorities
            .iter()
            .enumerate()
            .filter(|(pi, _)| !self.queues[*pi].is_empty())
            .map(|(pi, priority)| (pi, priority.weight()))
            .collect();
        let total_active: usize = active.iter().map(|(_, weight)| weight).sum();
        if total_active == 0 {
            return;
        }
        let mut units: Vec<(usize, usize)> = active
            .iter()
            .map(|(pi, weight)| (*pi, TOTAL_WEIGHT * weight / total_active))
            .collect();
        let assigned: usize = units.iter().map(|(_, u)| u).sum();
        for unit in units.iter_mut().take(TOTAL_WEIGHT - assigned) {
            unit.1 += 1;
        }
        let cap = i64::from(MAX_CONTROL_FRAME);
        for (pi, unit) in units {
            self.deficits[pi] = (self.deficits[pi] + (unit * BASE_QUANTUM) as i64).min(cap);
        }
    }

    fn pick(&mut self) -> Option<WorkItem> {
        if self.is_empty() {
            return None;
        }
        loop {
            if self.deficits.iter().all(|d| *d <= 0) {
                self.refill();
            }
            let mut runnable = false;
            for pi in 0..4 {
                if let Some(front) = self.queues[pi].front() {
                    if self.deficits[pi] >= front.bytes as i64 {
                        self.deficits[pi] -= front.bytes as i64;
                        runnable = true;
                        if let Some(item) = self.queues[pi].pop_front() {
                            return Some(item);
                        }
                    }
                }
            }
            if !runnable {
                self.refill();
            }
            if self.is_empty() {
                return None;
            }
        }
    }
}

struct SchedulerInner {
    next_id: u64,
    control: VecDeque<WorkItem>,
    endpoint_apps: HashMap<[u8; 16], EndpointDrr>,
    endpoint_order: VecDeque<[u8; 16]>,
    last_app_endpoint: Option<[u8; 16]>,
    data: VecDeque<WorkItem>,
    last_data_endpoint: Option<[u8; 16]>,
    paused: Vec<WorkItem>,
    in_flight_work: HashMap<u64, InFlightWork>,
    p0_burst: usize,
    dropped_revoked: u64,
    paused_on_shutdown: u64,
    expired_reclaimed: u64,
    cancelled_in_flight: u64,
    control_bytes: usize,
    app_bytes: usize,
    data_bytes: usize,
}

impl SchedulerInner {
    fn new() -> Self {
        Self {
            next_id: 1,
            control: VecDeque::new(),
            endpoint_apps: HashMap::new(),
            endpoint_order: VecDeque::new(),
            last_app_endpoint: None,
            data: VecDeque::new(),
            last_data_endpoint: None,
            paused: Vec::new(),
            in_flight_work: HashMap::new(),
            p0_burst: 0,
            dropped_revoked: 0,
            paused_on_shutdown: 0,
            expired_reclaimed: 0,
            cancelled_in_flight: 0,
            control_bytes: 0,
            app_bytes: 0,
            data_bytes: 0,
        }
    }

    fn pick_control(&mut self, endpoint: Option<[u8; 16]>) -> Option<WorkItem> {
        let item = match endpoint {
            None => self.control.pop_front()?,
            Some(ep) => {
                let pos = self.control.iter().position(|item| item.endpoint == ep)?;
                self.control.remove(pos)?
            }
        };
        self.control_bytes = self.control_bytes.saturating_sub(item.bytes);
        Some(item)
    }

    fn app_has(&self, endpoint: Option<[u8; 16]>) -> bool {
        match endpoint {
            Some(ep) => self
                .endpoint_apps
                .get(&ep)
                .is_some_and(|drr| !drr.is_empty()),
            None => self.endpoint_apps.values().any(|drr| !drr.is_empty()),
        }
    }

    fn take_endpoint_item(&mut self, ep: [u8; 16]) -> Option<WorkItem> {
        let item = self.endpoint_apps.get_mut(&ep)?.pick()?;
        self.app_bytes = self.app_bytes.saturating_sub(item.bytes);
        Some(item)
    }

    fn cleanup_endpoint_if_empty(&mut self, ep: [u8; 16]) {
        if self
            .endpoint_apps
            .get(&ep)
            .is_some_and(|drr| drr.is_empty())
        {
            self.endpoint_apps.remove(&ep);
            self.endpoint_order.retain(|item| *item != ep);
        }
    }

    fn pick_endpoint_app(&mut self, ep: [u8; 16]) -> Option<WorkItem> {
        let item = self.take_endpoint_item(ep)?;
        self.cleanup_endpoint_if_empty(ep);
        Some(item)
    }

    fn pick_global_app(&mut self) -> Option<WorkItem> {
        let len = self.endpoint_order.len();
        if len == 0 {
            return None;
        }
        let start = self
            .last_app_endpoint
            .and_then(|last| {
                self.endpoint_order
                    .iter()
                    .position(|item| *item == last)
                    .map(|pos| (pos + 1) % len)
            })
            .unwrap_or(0);
        for offset in 0..len {
            let ep = self.endpoint_order[(start + offset) % len];
            if let Some(item) = self.take_endpoint_item(ep) {
                self.last_app_endpoint = Some(ep);
                self.cleanup_endpoint_if_empty(ep);
                return Some(item);
            }
        }
        None
    }

    fn pick_app(&mut self, endpoint: Option<[u8; 16]>) -> Option<WorkItem> {
        match endpoint {
            Some(ep) => self.pick_endpoint_app(ep),
            None => self.pick_global_app(),
        }
    }

    fn control_has(&self, endpoint: Option<[u8; 16]>) -> bool {
        self.control
            .iter()
            .any(|item| endpoint.is_none_or(|ep| item.endpoint == ep))
    }

    fn drain_business_batch(
        &mut self,
        limit: usize,
        endpoint: Option<[u8; 16]>,
        concurrency: usize,
    ) -> Vec<ScheduledWork> {
        let mut out = Vec::new();
        while out.len() < limit && self.in_flight_work.len() < concurrency {
            let item = if self.control_has(endpoint)
                && (self.p0_burst < P0_MAX_BURST || !self.app_has(endpoint))
            {
                self.p0_burst += 1;
                self.pick_control(endpoint)
            } else if let Some(app) = self.pick_app(endpoint) {
                self.p0_burst = 0;
                Some(app)
            } else if self.control_has(endpoint) {
                self.p0_burst = 0;
                self.pick_control(endpoint)
            } else {
                None
            };
            let Some(item) = item else { break };
            let started_at = SystemTime::now();
            self.in_flight_work.insert(
                item.id,
                InFlightWork {
                    priority: item.priority,
                    endpoint: item.endpoint,
                    bytes: item.bytes,
                    is_data: false,
                    started_at,
                },
            );
            out.push(ScheduledWork {
                id: item.id,
                priority: item.priority,
                endpoint: item.endpoint,
                target: item.target,
                bytes: item.bytes,
                message: item.message,
                started_at,
            });
        }
        out
    }

    fn pick_data(&mut self, endpoint: Option<[u8; 16]>) -> Option<WorkItem> {
        let last = self.last_data_endpoint;
        let pos = self
            .data
            .iter()
            .enumerate()
            .filter(|(_, item)| endpoint.is_none_or(|ep| item.endpoint == ep))
            .find(|(_, item)| Some(item.endpoint) != last)
            .map(|(i, _)| i)
            .or_else(|| {
                self.data
                    .iter()
                    .position(|item| endpoint.is_none_or(|ep| item.endpoint == ep))
            })?;
        let item = self.data.remove(pos)?;
        self.data_bytes = self.data_bytes.saturating_sub(item.bytes);
        if endpoint.is_none() {
            self.last_data_endpoint = Some(item.endpoint);
        }
        Some(item)
    }

    fn drain_data_batch(
        &mut self,
        limit: usize,
        endpoint: Option<[u8; 16]>,
        concurrency: usize,
    ) -> Vec<ScheduledWork> {
        let mut out = Vec::new();
        while out.len() < limit && self.in_flight_work.len() < concurrency {
            let Some(item) = self.pick_data(endpoint) else {
                break;
            };
            let started_at = SystemTime::now();
            self.in_flight_work.insert(
                item.id,
                InFlightWork {
                    priority: item.priority,
                    endpoint: item.endpoint,
                    bytes: item.bytes,
                    is_data: true,
                    started_at,
                },
            );
            out.push(ScheduledWork {
                id: item.id,
                priority: item.priority,
                endpoint: item.endpoint,
                target: item.target,
                bytes: item.bytes,
                message: item.message,
                started_at,
            });
        }
        out
    }
}

#[derive(Clone)]
pub struct TrafficScheduler {
    load: Arc<LoadControl>,
    inner: Arc<Mutex<SchedulerInner>>,
    queue_max_age: Option<Duration>,
    in_flight_timeout: Option<Duration>,
}

impl TrafficScheduler {
    pub fn new(load: Arc<LoadControl>) -> Self {
        Self {
            load,
            inner: Arc::new(Mutex::new(SchedulerInner::new())),
            queue_max_age: None,
            in_flight_timeout: None,
        }
    }

    pub fn with_queue_max_age(mut self, max_age: Duration) -> Self {
        self.queue_max_age = Some(max_age);
        self
    }

    pub fn with_in_flight_timeout(mut self, max_age: Duration) -> Self {
        self.in_flight_timeout = Some(max_age);
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SchedulerInner> {
        self.inner.lock().expect("scheduler lock")
    }

    pub fn load(&self) -> &Arc<LoadControl> {
        &self.load
    }

    pub fn submit_control(
        &self,
        endpoint: [u8; 16],
        target: Subject,
        bytes: usize,
    ) -> Result<u64, LoadError> {
        self.submit_control_message(endpoint, target, bytes, None, SystemTime::now())
    }

    pub fn submit_control_message(
        &self,
        endpoint: [u8; 16],
        target: Subject,
        bytes: usize,
        message: Option<Message>,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        if message.as_ref().is_some_and(Message::is_data_channel) {
            return Err(LoadError::InvalidState);
        }
        if self.load.lifecycle() == Lifecycle::Stopped {
            return Err(LoadError::Busy);
        }
        self.load.check_write(&target)?;
        self.load.budget.try_acquire_control(bytes)?;
        let mut state = self.lock();
        state.control_bytes += bytes;
        let id = state.next_id;
        state.next_id += 1;
        state.control.push_back(WorkItem {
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
        &self,
        endpoint: [u8; 16],
        target: Subject,
        priority: Priority,
        bytes: usize,
    ) -> Result<u64, LoadError> {
        self.submit_app_message(endpoint, target, priority, bytes, None, SystemTime::now())
    }

    pub fn submit_app_message(
        &self,
        endpoint: [u8; 16],
        target: Subject,
        priority: Priority,
        bytes: usize,
        message: Option<Message>,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        if message.as_ref().is_some_and(Message::is_data_channel) {
            return Err(LoadError::InvalidState);
        }
        if self.load.lifecycle() != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        let pi = priority.app_index().ok_or(LoadError::InvalidState)?;
        self.load.check_write(&target)?;
        self.load.budget.try_acquire_application(endpoint, bytes)?;
        let mut state = self.lock();
        if !state.endpoint_apps.contains_key(&endpoint) {
            state.endpoint_order.push_back(endpoint);
            state.endpoint_apps.insert(endpoint, EndpointDrr::new());
        }
        state.app_bytes += bytes;
        let id = state.next_id;
        state.next_id += 1;
        state
            .endpoint_apps
            .get_mut(&endpoint)
            .expect("endpoint drr inserted")
            .queues[pi]
            .push_back(WorkItem {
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

    pub fn submit_classified_message(
        &self,
        endpoint: [u8; 16],
        target: Subject,
        message: Message,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        let bytes = message_frame_len(&message).map_err(|_| LoadError::InvalidSize)?;
        if message.is_data_channel() {
            return self.submit_data_message(endpoint, target, bytes, message, now);
        }
        let priority = priority_for_message(&message);
        match priority {
            Priority::P0 => {
                self.submit_control_message(endpoint, target, bytes, Some(message), now)
            }
            _ => self.submit_app_message(endpoint, target, priority, bytes, Some(message), now),
        }
    }

    fn submit_data_message(
        &self,
        endpoint: [u8; 16],
        target: Subject,
        bytes: usize,
        message: Message,
        now: SystemTime,
    ) -> Result<u64, LoadError> {
        let lifecycle = self.load.lifecycle();
        if lifecycle == Lifecycle::Stopped
            || (matches!(message, Message::Block(_)) && lifecycle != Lifecycle::Running)
        {
            return Err(LoadError::Busy);
        }
        self.load.check_write(&target)?;
        let slot_bytes = match &message {
            Message::Block(block) => block.data.len(),
            _ => bytes,
        };
        self.load
            .budget
            .try_acquire_file_slot(Direction::Tx, slot_bytes)?;
        let mut state = self.lock();
        state.data_bytes += bytes;
        let id = state.next_id;
        state.next_id += 1;
        state.data.push_back(WorkItem {
            id,
            priority: Priority::P4,
            endpoint,
            target,
            bytes,
            queued_at: now,
            message: Some(message),
        });
        Ok(id)
    }

    pub fn drain_batch(&self, limit: usize) -> Vec<ScheduledWork> {
        let concurrency = self.load.concurrency();
        self.lock().drain_business_batch(limit, None, concurrency)
    }

    pub fn drain_batch_for(&self, endpoint: [u8; 16], limit: usize) -> Vec<ScheduledWork> {
        let concurrency = self.load.concurrency();
        self.lock()
            .drain_business_batch(limit, Some(endpoint), concurrency)
    }

    pub fn drain_data_batch(&self, limit: usize) -> Vec<ScheduledWork> {
        let concurrency = self.load.concurrency();
        self.lock().drain_data_batch(limit, None, concurrency)
    }

    pub fn drain_data_batch_for(&self, endpoint: [u8; 16], limit: usize) -> Vec<ScheduledWork> {
        let concurrency = self.load.concurrency();
        self.lock()
            .drain_data_batch(limit, Some(endpoint), concurrency)
    }

    fn release_work_budget(&self, work: &InFlightWork) {
        if work.is_data {
            self.load.budget.release_file_slot(Direction::Tx);
        } else if work.priority == Priority::P0 {
            self.load.budget.release_control(work.bytes);
        } else {
            self.load
                .budget
                .release_application(work.endpoint, work.bytes);
        }
    }

    pub fn complete(&self, work: &ScheduledWork) {
        let removed = {
            let mut state = self.lock();
            state.in_flight_work.remove(&work.id)
        };
        if let Some(info) = removed {
            self.release_work_budget(&info);
        }
    }

    pub fn cancel_in_flight(&self, id: u64) -> bool {
        let removed = {
            let mut state = self.lock();
            let removed = state.in_flight_work.remove(&id);
            if removed.is_some() {
                state.cancelled_in_flight += 1;
            }
            removed
        };
        if let Some(info) = removed {
            self.release_work_budget(&info);
            true
        } else {
            false
        }
    }

    pub fn expire_in_flight_at(&self, now: SystemTime, max_age: Duration) -> usize {
        let expired = {
            let mut state = self.lock();
            let ids: Vec<u64> = state
                .in_flight_work
                .iter()
                .filter(|(_, work)| {
                    now.duration_since(work.started_at)
                        .is_ok_and(|age| age >= max_age)
                })
                .map(|(id, _)| *id)
                .collect();
            let expired: Vec<InFlightWork> = ids
                .into_iter()
                .filter_map(|id| state.in_flight_work.remove(&id))
                .collect();
            state.cancelled_in_flight += expired.len() as u64;
            expired
        };
        for work in &expired {
            self.release_work_budget(work);
        }
        expired.len()
    }

    pub fn observe_pressure(&self, pressure: u8) -> Option<CongestionLevel> {
        self.load.observe_pressure(pressure)
    }

    pub fn revoke(&self, target: Subject) -> u64 {
        self.load.revoke(target);
        let mut dropped = 0u64;
        let mut control_removed = Vec::new();
        let mut app_removed = Vec::new();
        let mut data_removed = 0usize;
        {
            let mut state = self.lock();
            let mut keep_control = VecDeque::new();
            while let Some(item) = state.control.pop_front() {
                if item.target == target {
                    state.control_bytes = state.control_bytes.saturating_sub(item.bytes);
                    control_removed.push(item.bytes);
                    dropped += 1;
                } else {
                    keep_control.push_back(item);
                }
            }
            state.control = keep_control;
            let SchedulerInner {
                endpoint_apps,
                endpoint_order,
                app_bytes,
                ..
            } = &mut *state;
            for drr in endpoint_apps.values_mut() {
                for pi in 0..4 {
                    let mut keep = VecDeque::new();
                    while let Some(item) = drr.queues[pi].pop_front() {
                        if item.target == target {
                            *app_bytes = app_bytes.saturating_sub(item.bytes);
                            app_removed.push((item.endpoint, item.bytes));
                            dropped += 1;
                        } else {
                            keep.push_back(item);
                        }
                    }
                    drr.queues[pi] = keep;
                }
            }
            endpoint_apps.retain(|_, drr| !drr.is_empty());
            endpoint_order.retain(|ep| endpoint_apps.contains_key(ep));
            let mut keep_data = VecDeque::new();
            while let Some(item) = state.data.pop_front() {
                if item.target == target {
                    state.data_bytes = state.data_bytes.saturating_sub(item.bytes);
                    data_removed += 1;
                    dropped += 1;
                } else {
                    keep_data.push_back(item);
                }
            }
            state.data = keep_data;
            let paused = std::mem::take(&mut state.paused);
            for item in paused {
                if item.target == target {
                    dropped += 1;
                } else {
                    state.paused.push(item);
                }
            }
            state.dropped_revoked += dropped;
        }
        for bytes in control_removed {
            self.load.budget.release_control(bytes);
        }
        for (endpoint, bytes) in app_removed {
            self.load.budget.release_application(endpoint, bytes);
        }
        for _ in 0..data_removed {
            self.load.budget.release_file_slot(Direction::Tx);
        }
        dropped
    }

    pub fn pause_queued_on_shutdown(&self) -> usize {
        let mut paused = 0usize;
        let mut control_removed = Vec::new();
        let mut app_removed = Vec::new();
        let mut data_removed = 0usize;
        {
            let mut state = self.lock();
            paused += state.paused.len();
            state.paused.clear();
            while let Some(item) = state.control.pop_front() {
                state.control_bytes = state.control_bytes.saturating_sub(item.bytes);
                control_removed.push(item.bytes);
                paused += 1;
            }
            let SchedulerInner {
                endpoint_apps,
                endpoint_order,
                last_app_endpoint,
                app_bytes,
                ..
            } = &mut *state;
            for drr in endpoint_apps.values_mut() {
                for pi in 0..4 {
                    while let Some(item) = drr.queues[pi].pop_front() {
                        *app_bytes = app_bytes.saturating_sub(item.bytes);
                        app_removed.push((item.endpoint, item.bytes));
                        paused += 1;
                    }
                }
            }
            endpoint_apps.clear();
            endpoint_order.clear();
            *last_app_endpoint = None;
            while let Some(item) = state.data.pop_front() {
                state.data_bytes = state.data_bytes.saturating_sub(item.bytes);
                data_removed += 1;
                paused += 1;
            }
            state.paused_on_shutdown += paused as u64;
        }
        for bytes in control_removed {
            self.load.budget.release_control(bytes);
        }
        for (endpoint, bytes) in app_removed {
            self.load.budget.release_application(endpoint, bytes);
        }
        for _ in 0..data_removed {
            self.load.budget.release_file_slot(Direction::Tx);
        }
        paused
    }

    pub fn reclaim_expired(&self, now: SystemTime, max_age: Duration) -> usize {
        let cutoff = now.checked_sub(max_age).unwrap_or(SystemTime::UNIX_EPOCH);
        let mut reclaimed = 0usize;
        let mut control_removed = Vec::new();
        let mut app_removed = Vec::new();
        let mut data_removed = 0usize;
        {
            let mut state = self.lock();
            let mut keep_control = VecDeque::new();
            while let Some(item) = state.control.pop_front() {
                if item.queued_at <= cutoff {
                    state.control_bytes = state.control_bytes.saturating_sub(item.bytes);
                    control_removed.push(item.bytes);
                    reclaimed += 1;
                } else {
                    keep_control.push_back(item);
                }
            }
            state.control = keep_control;
            let SchedulerInner {
                endpoint_apps,
                endpoint_order,
                app_bytes,
                ..
            } = &mut *state;
            for drr in endpoint_apps.values_mut() {
                for pi in 0..4 {
                    let mut keep = VecDeque::new();
                    while let Some(item) = drr.queues[pi].pop_front() {
                        if item.queued_at <= cutoff {
                            *app_bytes = app_bytes.saturating_sub(item.bytes);
                            app_removed.push((item.endpoint, item.bytes));
                            reclaimed += 1;
                        } else {
                            keep.push_back(item);
                        }
                    }
                    drr.queues[pi] = keep;
                }
            }
            endpoint_apps.retain(|_, drr| !drr.is_empty());
            endpoint_order.retain(|ep| endpoint_apps.contains_key(ep));
            let mut keep_data = VecDeque::new();
            while let Some(item) = state.data.pop_front() {
                if item.queued_at <= cutoff {
                    state.data_bytes = state.data_bytes.saturating_sub(item.bytes);
                    data_removed += 1;
                    reclaimed += 1;
                } else {
                    keep_data.push_back(item);
                }
            }
            state.data = keep_data;
            state.expired_reclaimed += reclaimed as u64;
        }
        for bytes in control_removed {
            self.load.budget.release_control(bytes);
        }
        for (endpoint, bytes) in app_removed {
            self.load.budget.release_application(endpoint, bytes);
        }
        for _ in 0..data_removed {
            self.load.budget.release_file_slot(Direction::Tx);
        }
        reclaimed
    }

    pub fn pause_queued(&self) -> usize {
        let mut paused = Vec::new();
        let mut control_removed = Vec::new();
        let mut app_removed = Vec::new();
        let mut data_removed = 0usize;
        {
            let mut state = self.lock();
            while let Some(item) = state.control.pop_front() {
                state.control_bytes = state.control_bytes.saturating_sub(item.bytes);
                control_removed.push(item.bytes);
                paused.push(item);
            }
            let SchedulerInner {
                endpoint_apps,
                endpoint_order,
                last_app_endpoint,
                app_bytes,
                ..
            } = &mut *state;
            for ep in endpoint_order.iter() {
                let Some(drr) = endpoint_apps.get_mut(ep) else {
                    continue;
                };
                for pi in 0..4 {
                    while let Some(item) = drr.queues[pi].pop_front() {
                        *app_bytes = app_bytes.saturating_sub(item.bytes);
                        app_removed.push((item.endpoint, item.bytes));
                        paused.push(item);
                    }
                }
            }
            endpoint_apps.clear();
            endpoint_order.clear();
            *last_app_endpoint = None;
            while let Some(item) = state.data.pop_front() {
                state.data_bytes = state.data_bytes.saturating_sub(item.bytes);
                data_removed += 1;
                paused.push(item);
            }
            state.last_data_endpoint = None;
            state.paused.extend(paused);
        }
        for bytes in &control_removed {
            self.load.budget.release_control(*bytes);
        }
        for (endpoint, bytes) in &app_removed {
            self.load.budget.release_application(*endpoint, *bytes);
        }
        for _ in 0..data_removed {
            self.load.budget.release_file_slot(Direction::Tx);
        }
        control_removed.len() + app_removed.len() + data_removed
    }

    fn release_acquired(&self, acquired: &[AcquiredBudget]) {
        for budget in acquired {
            match budget {
                AcquiredBudget::Control(bytes) => self.load.budget.release_control(*bytes),
                AcquiredBudget::Application { endpoint, bytes } => {
                    self.load.budget.release_application(*endpoint, *bytes)
                }
                AcquiredBudget::Data => self.load.budget.release_file_slot(Direction::Tx),
            }
        }
    }

    pub fn resume_paused(&self) -> Result<usize, LoadError> {
        if self.load.lifecycle() != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        let mut remaining: VecDeque<WorkItem> = {
            let mut state = self.lock();
            std::mem::take(&mut state.paused).into()
        };
        let mut acquired = Vec::new();
        let mut kept = Vec::new();
        let mut dropped = 0u64;
        while let Some(item) = remaining.pop_front() {
            if self.load.check_write(&item.target).is_err() {
                dropped += 1;
                continue;
            }
            let budget = if item.message.as_ref().is_some_and(Message::is_data_channel) {
                let slot_bytes = match item.message.as_ref() {
                    Some(Message::Block(block)) => block.data.len(),
                    _ => item.bytes,
                };
                self.load
                    .budget
                    .try_acquire_file_slot(Direction::Tx, slot_bytes)
                    .map(|()| AcquiredBudget::Data)
            } else if item.priority == Priority::P0 {
                self.load
                    .budget
                    .try_acquire_control(item.bytes)
                    .map(|()| AcquiredBudget::Control(item.bytes))
            } else {
                self.load
                    .budget
                    .try_acquire_application(item.endpoint, item.bytes)
                    .map(|()| AcquiredBudget::Application {
                        endpoint: item.endpoint,
                        bytes: item.bytes,
                    })
            };
            match budget {
                Ok(budget) => {
                    acquired.push(budget);
                    kept.push(item);
                }
                Err(error) => {
                    self.release_acquired(&acquired);
                    let mut state = self.lock();
                    let mut restored = Vec::with_capacity(kept.len() + remaining.len() + 1);
                    restored.extend(kept);
                    restored.push(item);
                    restored.extend(remaining);
                    state.paused = restored
                        .into_iter()
                        .chain(std::mem::take(&mut state.paused))
                        .collect();
                    state.dropped_revoked += dropped;
                    return Err(error);
                }
            }
        }
        let resumed = kept.len();
        {
            let mut state = self.lock();
            state.dropped_revoked += dropped;
            for item in kept {
                let is_data = item.message.as_ref().is_some_and(Message::is_data_channel);
                if is_data {
                    state.data_bytes += item.bytes;
                    state.data.push_back(item);
                } else if item.priority == Priority::P0 {
                    state.control_bytes += item.bytes;
                    state.control.push_back(item);
                } else {
                    let endpoint = item.endpoint;
                    let pi = item.priority.app_index().ok_or(LoadError::InvalidState)?;
                    if !state.endpoint_apps.contains_key(&endpoint) {
                        state.endpoint_order.push_back(endpoint);
                        state.endpoint_apps.insert(endpoint, EndpointDrr::new());
                    }
                    state.app_bytes += item.bytes;
                    state
                        .endpoint_apps
                        .get_mut(&endpoint)
                        .expect("endpoint drr inserted")
                        .queues[pi]
                        .push_back(item);
                }
            }
        }
        Ok(resumed)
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

    pub fn sample_pressure(&self, now: SystemTime) -> Option<CongestionLevel> {
        if let Some(max_age) = self.queue_max_age {
            self.reclaim_expired(now, max_age);
        }
        if let Some(max_age) = self.in_flight_timeout {
            self.expire_in_flight_at(now, max_age);
        }
        let (
            control_items,
            app_items,
            data_items,
            control_bytes,
            app_bytes,
            data_bytes,
            oldest_wait,
        ) = {
            let state = self.lock();
            let control_items = state.control.len();
            let app_items: usize = state
                .endpoint_apps
                .values()
                .flat_map(|drr| drr.queues.iter())
                .map(VecDeque::len)
                .sum();
            let data_items = state.data.len();
            let oldest_wait = state
                .control
                .iter()
                .chain(
                    state
                        .endpoint_apps
                        .values()
                        .flat_map(|drr| drr.queues.iter().flatten()),
                )
                .chain(state.data.iter())
                .map(|item| {
                    now.duration_since(item.queued_at)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0)
                })
                .max()
                .unwrap_or(0);
            (
                control_items,
                app_items,
                data_items,
                state.control_bytes,
                state.app_bytes,
                state.data_bytes,
                oldest_wait,
            )
        };
        let (ep_items, ep_bytes) = self.load.budget.max_endpoint_usage();
        let queue_ratio = (control_items as f64 / CONTROL_MAX_ITEMS as f64)
            .max(app_items as f64 / APP_MAX_ITEMS as f64)
            .max(data_items as f64 / FILE_SLOTS_PER_DIRECTION as f64)
            .max(ep_items as f64 / PER_ENDPOINT_MAX_ITEMS as f64);
        let bytes_ratio = (control_bytes as f64 / CONTROL_MAX_BYTES as f64)
            .max(app_bytes as f64 / APP_MAX_BYTES as f64)
            .max(data_bytes as f64 / (FILE_SLOTS_PER_DIRECTION * FILE_SLOT_BYTES) as f64)
            .max(ep_bytes as f64 / PER_ENDPOINT_MAX_BYTES as f64);
        let concurrency = self.load.concurrency().max(1);
        let in_flight = self.lock().in_flight_work.len();
        let slot_ratio = in_flight as f64 / concurrency as f64;
        let u = pressure_value(queue_ratio, bytes_ratio, slot_ratio, oldest_wait);
        self.load.observe_pressure(u)
    }

    pub fn stats(&self) -> QueueStats {
        let state = self.lock();
        QueueStats {
            control_items: state.control.len(),
            app_items: state
                .endpoint_apps
                .values()
                .flat_map(|drr| drr.queues.iter())
                .map(VecDeque::len)
                .sum(),
            data_items: state.data.len(),
            in_flight: state.in_flight_work.len(),
            dropped_revoked: state.dropped_revoked,
            paused_on_shutdown: state.paused_on_shutdown,
            paused_items: state.paused.len(),
            expired_reclaimed: state.expired_reclaimed,
            cancelled_in_flight: state.cancelled_in_flight,
        }
    }

    pub fn peak_budget(&self) -> BudgetSnapshot {
        self.load.budget.peak_snapshot()
    }
}
