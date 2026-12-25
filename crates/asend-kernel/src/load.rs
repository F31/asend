use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use crate::config::{MAX_CONNECTIONS, MAX_DISK_JOBS};
use crate::domain::Subject;

pub const CONTROL_MAX_ITEMS: usize = 256;
pub const CONTROL_MAX_BYTES: usize = 256 * 1024;
pub const APP_MAX_ITEMS: usize = 512;
pub const APP_MAX_BYTES: usize = 2 * 1024 * 1024;
pub const PER_ENDPOINT_MAX_ITEMS: usize = 64;
pub const PER_ENDPOINT_MAX_BYTES: usize = 256 * 1024;
pub const FILE_SLOT_BYTES: usize = 4 * 1024 * 1024;
pub const FILE_SLOTS_PER_DIRECTION: usize = 4;
pub const MANIFEST_MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    Busy,
    Revoked,
    TooManyItems,
    TooManyBytes,
    PerEndpointLimit,
    FileSlotsExhausted,
    ManifestBudgetExceeded,
    InvalidSize,
    InvalidState,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("BUSY"),
            Self::Revoked => f.write_str("REVOKED"),
            Self::TooManyItems => f.write_str("TooManyItems"),
            Self::TooManyBytes => f.write_str("TooManyBytes"),
            Self::PerEndpointLimit => f.write_str("PerEndpointLimit"),
            Self::FileSlotsExhausted => f.write_str("FileSlotsExhausted"),
            Self::ManifestBudgetExceeded => f.write_str("ManifestBudgetExceeded"),
            Self::InvalidSize => f.write_str("InvalidSize"),
            Self::InvalidState => f.write_str("InvalidState"),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CongestionLevel {
    L0,
    L1,
    L2,
    L3,
    L4,
}

impl CongestionLevel {
    pub fn lower_bound(self) -> u8 {
        match self {
            Self::L0 => 0,
            Self::L1 => 40,
            Self::L2 => 60,
            Self::L3 => 80,
            Self::L4 => 95,
        }
    }

    pub fn from_pressure(u: u8) -> Self {
        let u = u.min(100);
        if u >= 95 {
            Self::L4
        } else if u >= 80 {
            Self::L3
        } else if u >= 60 {
            Self::L2
        } else if u >= 40 {
            Self::L1
        } else {
            Self::L0
        }
    }

    fn down(self) -> Self {
        match self {
            Self::L0 => Self::L0,
            Self::L1 => Self::L0,
            Self::L2 => Self::L1,
            Self::L3 => Self::L2,
            Self::L4 => Self::L3,
        }
    }
}

pub fn pressure_value(
    queue_ratio: f64,
    bytes_ratio: f64,
    slot_ratio: f64,
    oldest_wait_ms: u64,
) -> u8 {
    let wait_ratio = (oldest_wait_ms as f64) / 2000.0;
    let max = queue_ratio
        .max(bytes_ratio)
        .max(slot_ratio)
        .max(wait_ratio)
        .clamp(0.0, 1.0);
    (max * 100.0).round() as u8
}

pub struct CongestionController {
    level: CongestionLevel,
    original_concurrency: usize,
    concurrency: usize,
    recent: Vec<CongestionLevel>,
    below_count: u8,
}

impl CongestionController {
    pub fn new(original_concurrency: usize) -> Self {
        let original_concurrency = original_concurrency.max(1);
        Self {
            level: CongestionLevel::L0,
            original_concurrency,
            concurrency: original_concurrency,
            recent: Vec::new(),
            below_count: 0,
        }
    }

    pub fn level(&self) -> CongestionLevel {
        self.level
    }

    pub fn concurrency(&self) -> usize {
        self.concurrency
    }

    pub fn original_concurrency(&self) -> usize {
        self.original_concurrency
    }

    fn enter_level(&mut self, target: CongestionLevel) {
        let old = self.level;
        self.level = target;
        if target >= CongestionLevel::L2 && old < CongestionLevel::L2 {
            self.concurrency = (self.original_concurrency / 2).max(1);
        }
    }

    pub fn force_l4(&mut self) {
        self.enter_level(CongestionLevel::L4);
        self.recent.clear();
        self.below_count = 0;
    }

    pub fn observe(&mut self, pressure: u8) -> Option<CongestionLevel> {
        let u = pressure.min(100);
        let mapped = CongestionLevel::from_pressure(u);
        if mapped > self.level {
            self.recent.push(mapped);
            if self.recent.len() > 3 {
                self.recent.remove(0);
            }
            if self.recent.len() == 3 {
                let target = *self.recent.iter().min().expect("three windows");
                self.recent.clear();
                self.below_count = 0;
                if target > self.level {
                    self.enter_level(target);
                    return Some(self.level);
                }
            }
        } else {
            self.recent.clear();
        }

        if self.level != CongestionLevel::L0
            && i32::from(u) < i32::from(self.level.lower_bound()) - 10
        {
            self.below_count += 1;
            if self.below_count >= 10 {
                self.below_count = 0;
                self.enter_level(self.level.down());
                return Some(self.level);
            }
        } else {
            self.below_count = 0;
        }
        None
    }

    pub fn stable_step(&mut self) {
        if self.level == CongestionLevel::L0 && self.concurrency < self.original_concurrency {
            self.concurrency += 1;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Tx,
    Rx,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetKind {
    Control,
    Application { endpoint: [u8; 16] },
    FileSlot { direction: Direction },
    Manifest,
}

struct BudgetState {
    control_items: usize,
    control_bytes: usize,
    app_items: usize,
    app_bytes: usize,
    per_endpoint: HashMap<[u8; 16], (usize, usize)>,
    tx_slots: usize,
    rx_slots: usize,
    manifest_bytes: usize,
    connections: usize,
    disk_jobs: usize,
    peak_control_items: usize,
    peak_control_bytes: usize,
    peak_app_items: usize,
    peak_app_bytes: usize,
    peak_tx_slots: usize,
    peak_rx_slots: usize,
    peak_manifest_bytes: usize,
    peak_connections: usize,
    peak_disk_jobs: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetSnapshot {
    pub control_items: usize,
    pub control_bytes: usize,
    pub app_items: usize,
    pub app_bytes: usize,
    pub tx_slots: usize,
    pub rx_slots: usize,
    pub manifest_bytes: usize,
    pub connections: usize,
    pub disk_jobs: usize,
}

pub struct NodeBudget {
    state: Mutex<BudgetState>,
}

pub struct BudgetGuard<'a> {
    budget: &'a NodeBudget,
    kind: BudgetKind,
    bytes: usize,
}

impl Drop for BudgetGuard<'_> {
    fn drop(&mut self) {
        self.budget.release(&self.kind, self.bytes);
    }
}

impl NodeBudget {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(BudgetState {
                control_items: 0,
                control_bytes: 0,
                app_items: 0,
                app_bytes: 0,
                per_endpoint: HashMap::new(),
                tx_slots: 0,
                rx_slots: 0,
                manifest_bytes: 0,
                connections: 0,
                disk_jobs: 0,
                peak_control_items: 0,
                peak_control_bytes: 0,
                peak_app_items: 0,
                peak_app_bytes: 0,
                peak_tx_slots: 0,
                peak_rx_slots: 0,
                peak_manifest_bytes: 0,
                peak_connections: 0,
                peak_disk_jobs: 0,
            }),
        }
    }

    fn release(&self, kind: &BudgetKind, bytes: usize) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        match kind {
            BudgetKind::Control => {
                st.control_items = st.control_items.saturating_sub(1);
                st.control_bytes = st.control_bytes.saturating_sub(bytes);
            }
            BudgetKind::Application { endpoint } => {
                st.app_items = st.app_items.saturating_sub(1);
                st.app_bytes = st.app_bytes.saturating_sub(bytes);
                if let Some(e) = st.per_endpoint.get_mut(endpoint) {
                    e.0 = e.0.saturating_sub(1);
                    e.1 = e.1.saturating_sub(bytes);
                    if e.0 == 0 && e.1 == 0 {
                        st.per_endpoint.remove(endpoint);
                    }
                }
            }
            BudgetKind::FileSlot { direction } => match direction {
                Direction::Tx => st.tx_slots = st.tx_slots.saturating_sub(1),
                Direction::Rx => st.rx_slots = st.rx_slots.saturating_sub(1),
            },
            BudgetKind::Manifest => {
                st.manifest_bytes = st.manifest_bytes.saturating_sub(bytes);
            }
        }
    }

    pub fn reserve_control(&self, bytes: usize) -> Result<BudgetGuard<'_>, LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.control_items + 1 > CONTROL_MAX_ITEMS {
            return Err(LoadError::TooManyItems);
        }
        if st.control_bytes + bytes > CONTROL_MAX_BYTES {
            return Err(LoadError::TooManyBytes);
        }
        st.control_items += 1;
        st.control_bytes += bytes;
        st.peak_control_items = st.peak_control_items.max(st.control_items);
        st.peak_control_bytes = st.peak_control_bytes.max(st.control_bytes);
        Ok(BudgetGuard {
            budget: self,
            kind: BudgetKind::Control,
            bytes,
        })
    }

    pub fn reserve_application(
        &self,
        endpoint: [u8; 16],
        bytes: usize,
    ) -> Result<BudgetGuard<'_>, LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.app_items + 1 > APP_MAX_ITEMS || st.app_bytes + bytes > APP_MAX_BYTES {
            return Err(LoadError::TooManyBytes);
        }
        let (e_items, e_bytes) = st.per_endpoint.get(&endpoint).copied().unwrap_or((0, 0));
        if e_items + 1 > PER_ENDPOINT_MAX_ITEMS || e_bytes + bytes > PER_ENDPOINT_MAX_BYTES {
            return Err(LoadError::PerEndpointLimit);
        }
        st.app_items += 1;
        st.app_bytes += bytes;
        st.peak_app_items = st.peak_app_items.max(st.app_items);
        st.peak_app_bytes = st.peak_app_bytes.max(st.app_bytes);
        st.per_endpoint
            .insert(endpoint, (e_items + 1, e_bytes + bytes));
        Ok(BudgetGuard {
            budget: self,
            kind: BudgetKind::Application { endpoint },
            bytes,
        })
    }

    pub fn reserve_file_slot(
        &self,
        direction: Direction,
        bytes: usize,
    ) -> Result<BudgetGuard<'_>, LoadError> {
        self.try_acquire_file_slot(direction, bytes)?;
        Ok(BudgetGuard {
            budget: self,
            kind: BudgetKind::FileSlot { direction },
            bytes,
        })
    }

    pub fn reserve_manifest(&self, bytes: usize) -> Result<BudgetGuard<'_>, LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.manifest_bytes + bytes > MANIFEST_MAX_BYTES {
            return Err(LoadError::ManifestBudgetExceeded);
        }
        st.manifest_bytes += bytes;
        st.peak_manifest_bytes = st.peak_manifest_bytes.max(st.manifest_bytes);
        Ok(BudgetGuard {
            budget: self,
            kind: BudgetKind::Manifest,
            bytes,
        })
    }

    pub fn try_acquire_file_slot(
        &self,
        direction: Direction,
        bytes: usize,
    ) -> Result<(), LoadError> {
        if bytes == 0 || bytes > FILE_SLOT_BYTES {
            return Err(LoadError::InvalidSize);
        }
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        match direction {
            Direction::Tx => {
                if st.tx_slots >= FILE_SLOTS_PER_DIRECTION {
                    return Err(LoadError::FileSlotsExhausted);
                }
                st.tx_slots += 1;
                st.peak_tx_slots = st.peak_tx_slots.max(st.tx_slots);
            }
            Direction::Rx => {
                if st.rx_slots >= FILE_SLOTS_PER_DIRECTION {
                    return Err(LoadError::FileSlotsExhausted);
                }
                st.rx_slots += 1;
                st.peak_rx_slots = st.peak_rx_slots.max(st.rx_slots);
            }
        }
        Ok(())
    }

    pub fn release_file_slot(&self, direction: Direction) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        match direction {
            Direction::Tx => st.tx_slots = st.tx_slots.saturating_sub(1),
            Direction::Rx => st.rx_slots = st.rx_slots.saturating_sub(1),
        }
    }

    pub fn try_acquire_control(&self, bytes: usize) -> Result<(), LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.control_items + 1 > CONTROL_MAX_ITEMS {
            return Err(LoadError::TooManyItems);
        }
        if st.control_bytes + bytes > CONTROL_MAX_BYTES {
            return Err(LoadError::TooManyBytes);
        }
        st.control_items += 1;
        st.control_bytes += bytes;
        st.peak_control_items = st.peak_control_items.max(st.control_items);
        st.peak_control_bytes = st.peak_control_bytes.max(st.control_bytes);
        Ok(())
    }

    pub fn release_control(&self, bytes: usize) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        st.control_items = st.control_items.saturating_sub(1);
        st.control_bytes = st.control_bytes.saturating_sub(bytes);
    }

    pub fn try_acquire_application(
        &self,
        endpoint: [u8; 16],
        bytes: usize,
    ) -> Result<(), LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.app_items + 1 > APP_MAX_ITEMS || st.app_bytes + bytes > APP_MAX_BYTES {
            return Err(LoadError::TooManyBytes);
        }
        let (e_items, e_bytes) = st.per_endpoint.get(&endpoint).copied().unwrap_or((0, 0));
        if e_items + 1 > PER_ENDPOINT_MAX_ITEMS || e_bytes + bytes > PER_ENDPOINT_MAX_BYTES {
            return Err(LoadError::PerEndpointLimit);
        }
        st.app_items += 1;
        st.app_bytes += bytes;
        st.peak_app_items = st.peak_app_items.max(st.app_items);
        st.peak_app_bytes = st.peak_app_bytes.max(st.app_bytes);
        st.per_endpoint
            .insert(endpoint, (e_items + 1, e_bytes + bytes));
        Ok(())
    }

    pub fn release_application(&self, endpoint: [u8; 16], bytes: usize) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        st.app_items = st.app_items.saturating_sub(1);
        st.app_bytes = st.app_bytes.saturating_sub(bytes);
        if let Some(e) = st.per_endpoint.get_mut(&endpoint) {
            e.0 = e.0.saturating_sub(1);
            e.1 = e.1.saturating_sub(bytes);
            if e.0 == 0 && e.1 == 0 {
                st.per_endpoint.remove(&endpoint);
            }
        }
    }

    pub fn try_acquire_connection(&self) -> Result<(), LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.connections >= MAX_CONNECTIONS {
            return Err(LoadError::TooManyItems);
        }
        st.connections += 1;
        st.peak_connections = st.peak_connections.max(st.connections);
        Ok(())
    }

    pub fn release_connection(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.connections = st.connections.saturating_sub(1);
        }
    }

    pub fn try_acquire_disk_job(&self) -> Result<(), LoadError> {
        let mut st = self.state.lock().map_err(|_| LoadError::InvalidState)?;
        if st.disk_jobs >= MAX_DISK_JOBS {
            return Err(LoadError::Busy);
        }
        st.disk_jobs += 1;
        st.peak_disk_jobs = st.peak_disk_jobs.max(st.disk_jobs);
        Ok(())
    }

    pub fn release_disk_job(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.disk_jobs = st.disk_jobs.saturating_sub(1);
        }
    }

    pub fn snapshot(&self) -> BudgetSnapshot {
        let st = self.state.lock().expect("budget lock");
        BudgetSnapshot {
            control_items: st.control_items,
            control_bytes: st.control_bytes,
            app_items: st.app_items,
            app_bytes: st.app_bytes,
            tx_slots: st.tx_slots,
            rx_slots: st.rx_slots,
            manifest_bytes: st.manifest_bytes,
            connections: st.connections,
            disk_jobs: st.disk_jobs,
        }
    }

    pub fn max_endpoint_usage(&self) -> (usize, usize) {
        let st = self.state.lock().expect("budget lock");
        st.per_endpoint
            .values()
            .copied()
            .max_by_key(|(items, bytes)| (*items, *bytes))
            .unwrap_or((0, 0))
    }

    pub fn peak_snapshot(&self) -> BudgetSnapshot {
        let st = self.state.lock().expect("budget lock");
        BudgetSnapshot {
            control_items: st.peak_control_items,
            control_bytes: st.peak_control_bytes,
            app_items: st.peak_app_items,
            app_bytes: st.peak_app_bytes,
            tx_slots: st.peak_tx_slots,
            rx_slots: st.peak_rx_slots,
            manifest_bytes: st.peak_manifest_bytes,
            connections: st.peak_connections,
            disk_jobs: st.peak_disk_jobs,
        }
    }
}

impl Default for NodeBudget {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Default)]
pub struct RevocationGate {
    revoked: HashSet<Subject>,
}

impl RevocationGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn revoke(&mut self, target: Subject) -> bool {
        self.revoked.insert(target)
    }

    pub fn is_revoked(&self, target: &Subject) -> bool {
        self.revoked.contains(target)
    }

    pub fn check_write(&self, target: &Subject) -> Result<(), LoadError> {
        if self.revoked.contains(target) {
            Err(LoadError::Revoked)
        } else {
            Ok(())
        }
    }

    pub fn revoked_count(&self) -> usize {
        self.revoked.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Running,
    Stopping,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownReport {
    pub paused_unfinished: usize,
    pub queued: usize,
    pub checkpoint_saved: bool,
    pub timed_out: bool,
}

pub struct ShutdownController {
    state: Lifecycle,
    queued: usize,
    paused_unfinished: usize,
    permits_revoked: bool,
    checkpoint_saved: bool,
    handles: usize,
    timers: usize,
    deadline: Option<SystemTime>,
}

impl ShutdownController {
    pub fn new() -> Self {
        Self {
            state: Lifecycle::Running,
            queued: 0,
            paused_unfinished: 0,
            permits_revoked: false,
            checkpoint_saved: false,
            handles: 0,
            timers: 0,
            deadline: None,
        }
    }

    pub fn state(&self) -> Lifecycle {
        self.state
    }

    pub fn permits_revoked(&self) -> bool {
        self.permits_revoked
    }

    pub fn handles(&self) -> usize {
        self.handles
    }

    pub fn timers(&self) -> usize {
        self.timers
    }

    pub fn acquire_handle(&mut self) -> Result<(), LoadError> {
        if self.state != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        self.handles += 1;
        Ok(())
    }

    pub fn release_handle(&mut self) -> Result<(), LoadError> {
        if self.handles == 0 {
            return Err(LoadError::InvalidState);
        }
        self.handles -= 1;
        Ok(())
    }

    pub fn acquire_timer(&mut self) -> Result<(), LoadError> {
        if self.state != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        self.timers += 1;
        Ok(())
    }

    pub fn release_timer(&mut self) -> Result<(), LoadError> {
        if self.timers == 0 {
            return Err(LoadError::InvalidState);
        }
        self.timers -= 1;
        Ok(())
    }

    pub fn enqueue(&mut self) -> Result<(), LoadError> {
        if self.state != Lifecycle::Running {
            return Err(LoadError::Busy);
        }
        self.queued += 1;
        Ok(())
    }

    pub fn begin_shutdown(&mut self) -> Result<(), LoadError> {
        if self.state == Lifecycle::Stopped {
            return Err(LoadError::InvalidState);
        }
        self.state = Lifecycle::Stopping;
        self.permits_revoked = true;
        self.deadline = None;
        Ok(())
    }

    pub fn begin_shutdown_at(
        &mut self,
        now: SystemTime,
        timeout: Duration,
    ) -> Result<(), LoadError> {
        if self.state == Lifecycle::Stopped {
            return Err(LoadError::InvalidState);
        }
        self.state = Lifecycle::Stopping;
        self.permits_revoked = true;
        self.deadline = Some(now.checked_add(timeout).unwrap_or(now));
        Ok(())
    }

    pub fn drain_unfinished_to_paused(&mut self) -> usize {
        let n = self.queued;
        self.queued = 0;
        self.paused_unfinished += n;
        n
    }

    pub fn save_checkpoint(&mut self) -> Result<(), LoadError> {
        if self.state != Lifecycle::Stopping {
            return Err(LoadError::InvalidState);
        }
        self.checkpoint_saved = true;
        Ok(())
    }

    pub fn finish_shutdown(&mut self) -> Result<ShutdownReport, LoadError> {
        self.finish_shutdown_inner(None)
    }

    pub fn finish_shutdown_at(&mut self, now: SystemTime) -> Result<ShutdownReport, LoadError> {
        self.finish_shutdown_inner(Some(now))
    }

    fn finish_shutdown_inner(
        &mut self,
        now: Option<SystemTime>,
    ) -> Result<ShutdownReport, LoadError> {
        if self.state != Lifecycle::Stopping {
            return Err(LoadError::InvalidState);
        }
        let timed_out = now.is_some_and(|now| self.deadline.is_some_and(|deadline| now > deadline));
        if timed_out {
            self.handles = 0;
            self.timers = 0;
            self.state = Lifecycle::Stopped;
            return Ok(ShutdownReport {
                paused_unfinished: self.paused_unfinished,
                queued: self.queued,
                checkpoint_saved: self.checkpoint_saved,
                timed_out: true,
            });
        }
        if !self.checkpoint_saved {
            return Err(LoadError::InvalidState);
        }
        if self.handles != 0 || self.timers != 0 {
            return Err(LoadError::Busy);
        }
        self.state = Lifecycle::Stopped;
        Ok(ShutdownReport {
            paused_unfinished: self.paused_unfinished,
            queued: self.queued,
            checkpoint_saved: self.checkpoint_saved,
            timed_out: false,
        })
    }
}

impl Default for ShutdownController {
    fn default() -> Self {
        Self::new()
    }
}

pub struct ConnectionPermit {
    load: Arc<LoadControl>,
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        self.load.budget.release_connection();
    }
}

pub struct DiskJobPermit {
    load: Arc<LoadControl>,
}

impl Drop for DiskJobPermit {
    fn drop(&mut self) {
        self.load.budget.release_disk_job();
    }
}

pub struct LoadControl {
    pub budget: NodeBudget,
    congestion: Mutex<CongestionController>,
    revocation: RwLock<RevocationGate>,
    shutdown: Mutex<ShutdownController>,
}

impl LoadControl {
    pub fn new(concurrency: usize) -> Self {
        Self {
            budget: NodeBudget::new(),
            congestion: Mutex::new(CongestionController::new(concurrency)),
            revocation: RwLock::new(RevocationGate::new()),
            shutdown: Mutex::new(ShutdownController::new()),
        }
    }

    pub fn reset_for_start(&self) -> Result<(), LoadError> {
        let mut shutdown = self.shutdown.lock().map_err(|_| LoadError::InvalidState)?;
        if shutdown.state() == Lifecycle::Stopped {
            *shutdown = ShutdownController::new();
        }
        Ok(())
    }

    pub fn revoke(&self, target: Subject) -> bool {
        self.revocation
            .write()
            .expect("revocation lock")
            .revoke(target)
    }

    pub fn try_acquire_connection(self: &Arc<Self>) -> Result<ConnectionPermit, LoadError> {
        if self.lifecycle() == Lifecycle::Stopped {
            return Err(LoadError::Busy);
        }
        self.budget.try_acquire_connection()?;
        Ok(ConnectionPermit { load: self.clone() })
    }

    pub fn try_acquire_disk_job(self: &Arc<Self>) -> Result<DiskJobPermit, LoadError> {
        if self.lifecycle() == Lifecycle::Stopped {
            return Err(LoadError::Busy);
        }
        self.budget.try_acquire_disk_job()?;
        Ok(DiskJobPermit { load: self.clone() })
    }

    pub fn is_revoked(&self, target: &Subject) -> bool {
        self.revocation
            .read()
            .expect("revocation lock")
            .is_revoked(target)
    }

    pub fn check_write(&self, target: &Subject) -> Result<(), LoadError> {
        self.revocation
            .read()
            .expect("revocation lock")
            .check_write(target)
    }

    pub fn observe_pressure(&self, pressure: u8) -> Option<CongestionLevel> {
        self.congestion
            .lock()
            .expect("congestion lock")
            .observe(pressure)
    }

    pub fn force_l4(&self) {
        self.congestion.lock().expect("congestion lock").force_l4();
    }

    pub fn concurrency(&self) -> usize {
        self.congestion
            .lock()
            .expect("congestion lock")
            .concurrency()
    }

    pub fn level(&self) -> CongestionLevel {
        self.congestion.lock().expect("congestion lock").level()
    }

    pub fn begin_shutdown(&self) -> Result<(), LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .begin_shutdown()
    }

    pub fn lifecycle(&self) -> Lifecycle {
        self.shutdown.lock().expect("shutdown lock").state()
    }

    pub fn save_checkpoint(&self) -> Result<(), LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .save_checkpoint()
    }

    pub fn finish_shutdown(&self) -> Result<ShutdownReport, LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .finish_shutdown()
    }

    pub fn begin_shutdown_at(&self, now: SystemTime, timeout: Duration) -> Result<(), LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .begin_shutdown_at(now, timeout)
    }

    pub fn finish_shutdown_at(&self, now: SystemTime) -> Result<ShutdownReport, LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .finish_shutdown_at(now)
    }

    pub fn acquire_handle(&self) -> Result<(), LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .acquire_handle()
    }

    pub fn release_handle(&self) -> Result<(), LoadError> {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .release_handle()
    }

    pub fn handles(&self) -> usize {
        self.shutdown.lock().expect("shutdown lock").handles()
    }

    pub fn timers(&self) -> usize {
        self.shutdown.lock().expect("shutdown lock").timers()
    }

    pub fn acquire_timer(&self) -> Result<(), LoadError> {
        self.shutdown.lock().expect("shutdown lock").acquire_timer()
    }

    pub fn release_timer(&self) -> Result<(), LoadError> {
        self.shutdown.lock().expect("shutdown lock").release_timer()
    }

    pub fn drain_unfinished_to_paused(&self) -> usize {
        self.shutdown
            .lock()
            .expect("shutdown lock")
            .drain_unfinished_to_paused()
    }
}
