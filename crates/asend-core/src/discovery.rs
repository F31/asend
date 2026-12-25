use std::collections::{HashMap, HashSet};
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::net::UdpSocket;
use tokio::sync::watch;

const MAGIC: &[u8; 4] = b"ASND";
const VERSION: u8 = 1;
const MAX_DATAGRAM: usize = 1200;
const MAX_WAIT: Duration = Duration::from_secs(5);
const CACHE_TTL: Duration = Duration::from_secs(90);
const RESPONSE_BURST: u64 = 16;
const RESPONSE_PER_SECOND: u64 = 8;
const DEDUP_TTL: Duration = Duration::from_secs(5);
const ROUND_MIN: Duration = Duration::from_secs(30);
const JITTER_MAX: Duration = Duration::from_secs(5);
const PROBE_BUDGET_BYTES: u64 = 16 * 1024;
const PROBE_BUDGET_WINDOW: Duration = Duration::from_secs(60);
const RESPONSE_DELAY_MAX_MS: u16 = 400;

fn is_transient_udp_error(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::Interrupted
    )
}

pub fn response_delay(seed: u16) -> Duration {
    Duration::from_millis(u64::from(seed % (RESPONSE_DELAY_MAX_MS + 1)))
}

pub fn random_jitter(seed: u16) -> Duration {
    Duration::from_millis(u64::from(seed) % 5001)
}

fn draw_jitter() -> Result<Duration, DiscoveryError> {
    let mut seed = [0u8; 2];
    getrandom::fill(&mut seed).map_err(|e| DiscoveryError::Io(e.to_string()))?;
    Ok(random_jitter(u16::from_le_bytes(seed)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryError {
    BadHeader,
    TooLarge,
    BadFrame,
    BadField(&'static str),
    Timeout,
    Io(String),
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadHeader => f.write_str("bad discovery header/version/type"),
            Self::TooLarge => f.write_str("discovery datagram exceeds 1200 bytes"),
            Self::BadFrame => f.write_str("malformed discovery probe"),
            Self::BadField(field) => write!(f, "invalid discovery field: {field}"),
            Self::Timeout => f.write_str("discovery response timed out"),
            Self::Io(e) => write!(f, "discovery io error: {e}"),
        }
    }
}

impl std::error::Error for DiscoveryError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    Probe,
    Response,
}

impl PacketKind {
    fn byte(self) -> u8 {
        match self {
            Self::Probe => 1,
            Self::Response => 2,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Self::Probe),
            2 => Some(Self::Response),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub probe_id: [u8; 16],
    pub instance_hint: [u8; 16],
    pub port: Option<u16>,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryPacket {
    pub kind: PacketKind,
    pub probe: Probe,
}

impl DiscoveryPacket {
    pub fn probe(probe_id: [u8; 16], instance_hint: [u8; 16], alias: Option<&str>) -> Self {
        Self {
            kind: PacketKind::Probe,
            probe: Probe {
                probe_id,
                instance_hint,
                port: None,
                alias: alias.map(str::to_string),
            },
        }
    }

    pub fn response(
        probe_id: [u8; 16],
        instance_hint: [u8; 16],
        port: u16,
        alias: Option<&str>,
    ) -> Self {
        Self {
            kind: PacketKind::Response,
            probe: Probe {
                probe_id,
                instance_hint,
                port: Some(port),
                alias: alias.map(str::to_string),
            },
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, DiscoveryError> {
        validate_probe(self.kind, &self.probe)?;
        let mut out = Vec::with_capacity(128);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.push(self.kind.byte());
        encode_bytes_field(1, &self.probe.probe_id, &mut out);
        encode_bytes_field(2, &self.probe.instance_hint, &mut out);
        if let Some(port) = self.probe.port {
            encode_varint_field(3, u64::from(port), &mut out);
        }
        if let Some(alias) = &self.probe.alias {
            encode_bytes_field(4, alias.as_bytes(), &mut out);
        }
        if out.len() > MAX_DATAGRAM {
            return Err(DiscoveryError::TooLarge);
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DiscoveryError> {
        if bytes.len() > MAX_DATAGRAM {
            return Err(DiscoveryError::TooLarge);
        }
        if bytes.len() < 6 || &bytes[0..4] != MAGIC || bytes[4] != VERSION {
            return Err(DiscoveryError::BadHeader);
        }
        let kind = PacketKind::from_byte(bytes[5]).ok_or(DiscoveryError::BadHeader)?;
        let mut pos = 6usize;
        let mut probe_id = None;
        let mut instance_hint = None;
        let mut port = None;
        let mut alias = None;
        while pos < bytes.len() {
            let tag = read_varint(bytes, &mut pos)?;
            if tag > u64::from(u32::MAX) {
                return Err(DiscoveryError::BadFrame);
            }
            let tag = tag as u32;
            let number = tag >> 3;
            let wire = (tag & 7) as u8;
            if number == 0 || (190..=199).contains(&number) || (19_000..=19_999).contains(&number) {
                return Err(DiscoveryError::BadFrame);
            }
            match number {
                1 => {
                    if wire != 2 || probe_id.is_some() {
                        return Err(DiscoveryError::BadFrame);
                    }
                    let v: [u8; 16] = read_bytes(bytes, &mut pos)?
                        .try_into()
                        .map_err(|_| DiscoveryError::BadField("probe_id"))?;
                    if v.iter().all(|b| *b == 0) {
                        return Err(DiscoveryError::BadField("probe_id"));
                    }
                    probe_id = Some(v);
                }
                2 => {
                    if wire != 2 || instance_hint.is_some() {
                        return Err(DiscoveryError::BadFrame);
                    }
                    let v: [u8; 16] = read_bytes(bytes, &mut pos)?
                        .try_into()
                        .map_err(|_| DiscoveryError::BadField("instance_hint"))?;
                    if v.iter().all(|b| *b == 0) {
                        return Err(DiscoveryError::BadField("instance_hint"));
                    }
                    instance_hint = Some(v);
                }
                3 => {
                    if wire != 0 || port.is_some() {
                        return Err(DiscoveryError::BadFrame);
                    }
                    let v = read_varint(bytes, &mut pos)?;
                    if v == 0 || v > 65_535 {
                        return Err(DiscoveryError::BadField("port"));
                    }
                    port = Some(v as u16);
                }
                4 => {
                    if wire != 2 || alias.is_some() {
                        return Err(DiscoveryError::BadFrame);
                    }
                    let raw = read_bytes(bytes, &mut pos)?;
                    if raw.len() > 64 {
                        return Err(DiscoveryError::BadField("alias"));
                    }
                    let text = std::str::from_utf8(raw)
                        .map_err(|_| DiscoveryError::BadField("alias"))?
                        .to_string();
                    alias = Some(text);
                }
                _ => return Err(DiscoveryError::BadFrame),
            }
        }
        let probe = Probe {
            probe_id: probe_id.ok_or(DiscoveryError::BadField("probe_id"))?,
            instance_hint: instance_hint.ok_or(DiscoveryError::BadField("instance_hint"))?,
            port,
            alias,
        };
        validate_probe(kind, &probe)?;
        Ok(Self { kind, probe })
    }
}

fn validate_probe(kind: PacketKind, probe: &Probe) -> Result<(), DiscoveryError> {
    if probe.probe_id.iter().all(|b| *b == 0) || probe.instance_hint.iter().all(|b| *b == 0) {
        return Err(DiscoveryError::BadField("zero id"));
    }
    if let Some(alias) = &probe.alias {
        if alias.len() > 64 {
            return Err(DiscoveryError::BadField("alias"));
        }
    }
    match kind {
        PacketKind::Probe => {
            if probe.port.is_some() {
                return Err(DiscoveryError::BadField("port"));
            }
        }
        PacketKind::Response => match probe.port {
            Some(0) | None => return Err(DiscoveryError::BadField("port")),
            Some(_) => {}
        },
    }
    Ok(())
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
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

fn encode_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3 | 2), out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn encode_varint_field(field: u32, value: u64, out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3), out);
    encode_varint(value, out);
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64, DiscoveryError> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for i in 0..10 {
        if *pos >= buf.len() {
            return Err(DiscoveryError::BadFrame);
        }
        let b = buf[*pos];
        *pos += 1;
        if i == 9 && b > 1 {
            return Err(DiscoveryError::BadFrame);
        }
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
    Err(DiscoveryError::BadFrame)
}

fn read_bytes<'a>(buf: &'a [u8], pos: &mut usize) -> Result<&'a [u8], DiscoveryError> {
    let len = read_varint(buf, pos)?;
    let len = usize::try_from(len).map_err(|_| DiscoveryError::BadFrame)?;
    if len > buf.len().saturating_sub(*pos) {
        return Err(DiscoveryError::BadFrame);
    }
    let slice = &buf[*pos..*pos + len];
    *pos += len;
    Ok(slice)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryCandidate {
    pub address: SocketAddr,
    pub instance_hint: [u8; 16],
    pub alias: Option<String>,
    pub probe_id: [u8; 16],
    pub observed_at: SystemTime,
}

pub struct DiscoveryProbeBudget {
    available_milli: u64,
    last_refill: SystemTime,
}

impl DiscoveryProbeBudget {
    pub fn new(now: SystemTime) -> Self {
        Self {
            available_milli: PROBE_BUDGET_BYTES * 1000,
            last_refill: now,
        }
    }

    fn refill(&mut self, now: SystemTime) {
        let Ok(elapsed) = now.duration_since(self.last_refill) else {
            return;
        };
        self.last_refill = now;
        let capacity = u128::from(PROBE_BUDGET_BYTES * 1000);
        let add = elapsed.as_nanos() * capacity / PROBE_BUDGET_WINDOW.as_nanos();
        self.available_milli = (self.available_milli + add as u64).min(PROBE_BUDGET_BYTES * 1000);
    }

    pub fn try_spend(&mut self, now: SystemTime, bytes: u64) -> bool {
        self.refill(now);
        let Some(cost) = bytes.checked_mul(1000) else {
            return false;
        };
        if bytes == 0 || cost > self.available_milli {
            return false;
        }
        self.available_milli -= cost;
        true
    }
}

pub struct DiscoveryCadence {
    next_due: Option<SystemTime>,
}

impl DiscoveryCadence {
    pub fn start(now: SystemTime, jitter: Duration) -> Result<Self, DiscoveryError> {
        if jitter > JITTER_MAX {
            return Err(DiscoveryError::BadField("jitter"));
        }
        Ok(Self {
            next_due: Some(now + ROUND_MIN + jitter),
        })
    }

    pub fn start_random(now: SystemTime) -> Result<Self, DiscoveryError> {
        Self::start(now, draw_jitter()?)
    }

    pub fn restart_random(&mut self, now: SystemTime) -> Result<(), DiscoveryError> {
        self.restart(now, draw_jitter()?)
    }

    pub fn on_sent_random(&mut self, now: SystemTime) -> Result<SystemTime, DiscoveryError> {
        self.on_sent(now, draw_jitter()?)
    }

    pub fn stop(&mut self) {
        self.next_due = None;
    }

    pub fn restart(&mut self, now: SystemTime, jitter: Duration) -> Result<(), DiscoveryError> {
        if jitter > JITTER_MAX {
            return Err(DiscoveryError::BadField("jitter"));
        }
        self.next_due = Some(now + ROUND_MIN + jitter);
        Ok(())
    }

    pub fn on_sent(
        &mut self,
        now: SystemTime,
        jitter: Duration,
    ) -> Result<SystemTime, DiscoveryError> {
        if jitter > JITTER_MAX {
            return Err(DiscoveryError::BadField("jitter"));
        }
        let next = now + ROUND_MIN + jitter;
        self.next_due = Some(next);
        Ok(next)
    }

    pub fn is_due(&self, now: SystemTime) -> bool {
        self.next_due.is_some_and(|due| now >= due)
    }

    pub fn next_due(&self) -> Option<SystemTime> {
        self.next_due
    }
}

pub struct DiscoveryResponder {
    instance_hint: [u8; 16],
    tcp_port: u16,
    alias: Option<String>,
    tokens_milli: u64,
    last_refill: SystemTime,
    seen: HashMap<(IpAddr, [u8; 16]), SystemTime>,
}

impl DiscoveryResponder {
    pub fn new(
        instance_hint: [u8; 16],
        tcp_port: u16,
        alias: Option<&str>,
    ) -> Result<Self, DiscoveryError> {
        if instance_hint.iter().all(|b| *b == 0) {
            return Err(DiscoveryError::BadField("zero id"));
        }
        if tcp_port == 0 {
            return Err(DiscoveryError::BadField("port"));
        }
        if alias.is_some_and(|a| a.len() > 64) {
            return Err(DiscoveryError::BadField("alias"));
        }
        Ok(Self {
            instance_hint,
            tcp_port,
            alias: alias.map(str::to_string),
            tokens_milli: RESPONSE_BURST * 1000,
            last_refill: SystemTime::UNIX_EPOCH,
            seen: HashMap::new(),
        })
    }

    fn refill(&mut self, now: SystemTime) {
        if self.last_refill == SystemTime::UNIX_EPOCH {
            self.last_refill = now;
            return;
        }
        let Ok(elapsed) = now.duration_since(self.last_refill) else {
            return;
        };
        self.last_refill = now;
        let add = (elapsed.as_nanos() * u128::from(RESPONSE_PER_SECOND) / 1_000_000) as u64;
        self.tokens_milli = (self.tokens_milli + add).min(RESPONSE_BURST * 1000);
    }

    fn prune_seen(&mut self, now: SystemTime) {
        self.seen.retain(|_, at| {
            now.duration_since(*at)
                .map(|d| d < DEDUP_TTL)
                .unwrap_or(false)
        });
    }

    pub fn response_for(
        &mut self,
        packet: &DiscoveryPacket,
        src: SocketAddr,
        now: SystemTime,
    ) -> Option<DiscoveryPacket> {
        if packet.kind != PacketKind::Probe {
            return None;
        }
        self.refill(now);
        self.prune_seen(now);
        let key = (src.ip(), packet.probe.probe_id);
        if self.seen.contains_key(&key) || self.tokens_milli < 1000 {
            return None;
        }
        self.tokens_milli -= 1000;
        self.seen.insert(key, now);
        Some(DiscoveryPacket::response(
            packet.probe.probe_id,
            self.instance_hint,
            self.tcp_port,
            self.alias.as_deref(),
        ))
    }

    pub async fn respond_once(
        &mut self,
        socket: &UdpSocket,
        now: SystemTime,
    ) -> Result<bool, DiscoveryError> {
        let mut buf = [0u8; MAX_DATAGRAM];
        let (n, src) = match socket.recv_from(&mut buf).await {
            Ok(value) => value,
            Err(error) if is_transient_udp_error(&error) => return Ok(false),
            Err(error) => return Err(DiscoveryError::Io(error.to_string())),
        };
        let packet = DiscoveryPacket::decode(&buf[..n])?;
        let Some(response) = self.response_for(&packet, src, now) else {
            return Ok(false);
        };
        let mut seed = [0u8; 2];
        getrandom::fill(&mut seed).map_err(|e| DiscoveryError::Io(e.to_string()))?;
        tokio::time::sleep(response_delay(u16::from_le_bytes(seed))).await;
        let bytes = response.encode()?;
        socket
            .send_to(&bytes, src)
            .await
            .map_err(|e| DiscoveryError::Io(e.to_string()))?;
        Ok(true)
    }
}

pub async fn respond_once(
    socket: &UdpSocket,
    instance_hint: [u8; 16],
    alias: Option<&str>,
    tcp_port: u16,
) -> Result<(), DiscoveryError> {
    let mut buf = [0u8; MAX_DATAGRAM];
    let (n, src) = match socket.recv_from(&mut buf).await {
        Ok(value) => value,
        Err(error) if is_transient_udp_error(&error) => return Ok(()),
        Err(error) => return Err(DiscoveryError::Io(error.to_string())),
    };
    let packet = DiscoveryPacket::decode(&buf[..n])?;
    if packet.kind != PacketKind::Probe {
        return Ok(());
    }
    let response = DiscoveryPacket::response(packet.probe.probe_id, instance_hint, tcp_port, alias);
    let bytes = response.encode()?;
    socket
        .send_to(&bytes, src)
        .await
        .map_err(|e| DiscoveryError::Io(e.to_string()))?;
    Ok(())
}

pub async fn probe_once(
    socket: &UdpSocket,
    target: SocketAddr,
    probe_id: [u8; 16],
    instance_hint: [u8; 16],
    max_wait: Duration,
) -> Result<DiscoveryCandidate, DiscoveryError> {
    let packet = DiscoveryPacket::probe(probe_id, instance_hint, None);
    let bytes = packet.encode()?;
    socket
        .send_to(&bytes, target)
        .await
        .map_err(|e| DiscoveryError::Io(e.to_string()))?;
    let limit = max_wait.min(MAX_WAIT);
    let start = tokio::time::Instant::now();
    loop {
        let elapsed = start.elapsed();
        if elapsed >= limit {
            return Err(DiscoveryError::Timeout);
        }
        let remain = limit - elapsed;
        let mut buf = [0u8; MAX_DATAGRAM];
        let (n, src) = match tokio::time::timeout(remain, socket.recv_from(&mut buf)).await {
            Ok(Ok(v)) => v,
            Ok(Err(e)) if is_transient_udp_error(&e) => continue,
            Ok(Err(e)) => return Err(DiscoveryError::Io(e.to_string())),
            Err(_) => return Err(DiscoveryError::Timeout),
        };
        if let Ok(packet) = DiscoveryPacket::decode(&buf[..n]) {
            if packet.kind == PacketKind::Response && packet.probe.probe_id == probe_id {
                let port = packet.probe.port.ok_or(DiscoveryError::BadField("port"))?;
                return Ok(DiscoveryCandidate {
                    address: SocketAddr::new(src.ip(), port),
                    instance_hint: packet.probe.instance_hint,
                    alias: packet.probe.alias,
                    probe_id,
                    observed_at: SystemTime::now(),
                });
            }
        }
    }
}

pub async fn browse_once(
    socket: &UdpSocket,
    target: SocketAddr,
    probe_id: [u8; 16],
    instance_hint: [u8; 16],
    max_wait: Duration,
) -> Result<Vec<DiscoveryCandidate>, DiscoveryError> {
    if probe_id.iter().all(|b| *b == 0) || instance_hint.iter().all(|b| *b == 0) {
        return Err(DiscoveryError::BadField("zero id"));
    }
    let packet = DiscoveryPacket::probe(probe_id, instance_hint, None);
    let bytes = packet.encode()?;
    socket
        .send_to(&bytes, target)
        .await
        .map_err(|e| DiscoveryError::Io(e.to_string()))?;
    let limit = max_wait.min(MAX_WAIT);
    let start = tokio::time::Instant::now();
    let mut candidates: Vec<DiscoveryCandidate> = Vec::new();
    loop {
        let elapsed = start.elapsed();
        if elapsed >= limit {
            break;
        }
        let remain = limit - elapsed;
        let mut buf = [0u8; MAX_DATAGRAM];
        let (n, src) = match tokio::time::timeout(remain, socket.recv_from(&mut buf)).await {
            Ok(Ok(value)) => value,
            Ok(Err(e)) if is_transient_udp_error(&e) => continue,
            Ok(Err(e)) => return Err(DiscoveryError::Io(e.to_string())),
            Err(_) => break,
        };
        let Ok(response) = DiscoveryPacket::decode(&buf[..n]) else {
            continue;
        };
        if response.kind != PacketKind::Response || response.probe.probe_id != probe_id {
            continue;
        }
        let Some(port) = response.probe.port else {
            continue;
        };
        if port == 0 || port == u16::MAX {
            continue;
        }
        let address = SocketAddr::new(src.ip(), port);
        if candidates.iter().any(|candidate| {
            candidate.address == address && candidate.instance_hint == response.probe.instance_hint
        }) {
            continue;
        }
        candidates.push(DiscoveryCandidate {
            address,
            instance_hint: response.probe.instance_hint,
            alias: response.probe.alias,
            probe_id,
            observed_at: SystemTime::now(),
        });
    }
    Ok(candidates)
}

#[derive(Debug, Clone)]
pub struct DiscoveryCache {
    ttl: Duration,
    entries: Vec<DiscoveryCandidate>,
}

impl Default for DiscoveryCache {
    fn default() -> Self {
        Self {
            ttl: CACHE_TTL,
            entries: Vec::new(),
        }
    }
}

impl DiscoveryCache {
    pub fn add(&mut self, mut candidate: DiscoveryCandidate, now: SystemTime) {
        candidate.observed_at = now;
        self.entries.retain(|c| {
            !(c.address == candidate.address && c.instance_hint == candidate.instance_hint)
        });
        self.entries.push(candidate);
    }

    pub fn candidates(&mut self, now: SystemTime) -> Vec<DiscoveryCandidate> {
        self.entries.retain(|c| {
            now.duration_since(c.observed_at)
                .map(|d| d < self.ttl)
                .unwrap_or(false)
        });
        self.entries.clone()
    }
}

pub struct DiscoveryService {
    socket: Arc<UdpSocket>,
    responder: DiscoveryResponder,
    cadence: DiscoveryCadence,
    budget: DiscoveryProbeBudget,
    cache: DiscoveryCache,
    instance_hint: [u8; 16],
    alias: Option<String>,
    targets: Vec<SocketAddr>,
    pending: HashSet<[u8; 16]>,
}

impl DiscoveryService {
    pub fn new(
        socket: Arc<UdpSocket>,
        instance_hint: [u8; 16],
        tcp_port: u16,
        alias: Option<&str>,
        targets: Vec<SocketAddr>,
        now: SystemTime,
    ) -> Result<Self, DiscoveryError> {
        Ok(Self {
            socket,
            responder: DiscoveryResponder::new(instance_hint, tcp_port, alias)?,
            cadence: DiscoveryCadence::start_random(now)?,
            budget: DiscoveryProbeBudget::new(now),
            cache: DiscoveryCache::default(),
            instance_hint,
            alias: alias.map(str::to_string),
            targets,
            pending: HashSet::new(),
        })
    }

    pub fn remember_probe(&mut self, probe_id: [u8; 16]) {
        self.pending.insert(probe_id);
    }

    pub fn candidates(&mut self, now: SystemTime) -> Vec<DiscoveryCandidate> {
        self.cache.candidates(now)
    }

    pub async fn probe_round(&mut self, now: SystemTime) -> Result<usize, DiscoveryError> {
        if self.targets.is_empty() {
            return Ok(0);
        }
        let mut probe_id = [0u8; 16];
        loop {
            getrandom::fill(&mut probe_id).map_err(|e| DiscoveryError::Io(e.to_string()))?;
            if probe_id.iter().any(|b| *b != 0) {
                break;
            }
        }
        self.pending.insert(probe_id);
        let packet = DiscoveryPacket::probe(probe_id, self.instance_hint, self.alias.as_deref());
        let bytes = packet.encode()?;
        let mut sent = 0;
        for target in &self.targets {
            if !self.budget.try_spend(now, bytes.len() as u64) {
                break;
            }
            self.socket
                .send_to(&bytes, target)
                .await
                .map_err(|e| DiscoveryError::Io(e.to_string()))?;
            sent += 1;
        }
        Ok(sent)
    }

    pub async fn handle_datagram(
        &mut self,
        bytes: &[u8],
        src: SocketAddr,
        now: SystemTime,
    ) -> Result<(), DiscoveryError> {
        let Ok(packet) = DiscoveryPacket::decode(bytes) else {
            return Ok(());
        };
        match packet.kind {
            PacketKind::Probe => {
                let Some(response) = self.responder.response_for(&packet, src, now) else {
                    return Ok(());
                };
                let mut seed = [0u8; 2];
                getrandom::fill(&mut seed).map_err(|e| DiscoveryError::Io(e.to_string()))?;
                tokio::time::sleep(response_delay(u16::from_le_bytes(seed))).await;
                let bytes = response.encode()?;
                self.socket
                    .send_to(&bytes, src)
                    .await
                    .map_err(|e| DiscoveryError::Io(e.to_string()))?;
            }
            PacketKind::Response => {
                if !self.pending.contains(&packet.probe.probe_id) {
                    return Ok(());
                }
                let Some(port) = packet.probe.port else {
                    return Ok(());
                };
                let candidate = DiscoveryCandidate {
                    address: SocketAddr::new(src.ip(), port),
                    instance_hint: packet.probe.instance_hint,
                    alias: packet.probe.alias,
                    probe_id: packet.probe.probe_id,
                    observed_at: now,
                };
                self.cache.add(candidate, now);
            }
        }
        Ok(())
    }

    pub async fn run(&mut self, mut stop: watch::Receiver<bool>) -> Result<(), DiscoveryError> {
        let mut buf = [0u8; MAX_DATAGRAM];
        loop {
            if *stop.borrow() {
                return Ok(());
            }
            let now = SystemTime::now();
            if self.cadence.is_due(now) {
                self.probe_round(now).await?;
                self.cadence.on_sent_random(now)?;
            }
            let wait = self
                .cadence
                .next_due()
                .map(|due| {
                    due.duration_since(SystemTime::now())
                        .unwrap_or(Duration::ZERO)
                })
                .unwrap_or(asend_kernel::config::DEFAULT_DISCOVERY_IDLE_WAIT);
            tokio::select! {
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        return Ok(());
                    }
                }
                _ = tokio::time::sleep(wait) => {}
                result = self.socket.recv_from(&mut buf) => {
                    let (n, src) = result.map_err(|e| DiscoveryError::Io(e.to_string()))?;
                    self.handle_datagram(&buf[..n], src, SystemTime::now()).await?;
                }
            }
        }
    }
}
