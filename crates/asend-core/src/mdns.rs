use std::collections::HashSet;
use std::fmt;
use std::net::IpAddr;
use std::time::{Duration, SystemTime};

pub const MDNS_T_SERVICE: &str = "_asend._tcp.local.";
pub const MDNS_Q_SERVICE: &str = "_asend._udp.local.";
pub const MDNS_Q_TXT: &str = "q=q1";
pub const MDNS_CACHE_CEILING: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MdnsServiceKind {
    Tcp,
    Q,
}

impl MdnsServiceKind {
    pub fn service_name(self) -> &'static str {
        match self {
            Self::Tcp => MDNS_T_SERVICE,
            Self::Q => MDNS_Q_SERVICE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdnsError {
    BadLabel,
    BadTxt(&'static str),
    BadRecord(&'static str),
    DuplicateRegistration,
    Conflict,
    UnauthorizedInterface,
    Backend(String),
}

impl fmt::Display for MdnsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLabel => f.write_str("invalid mDNS instance label"),
            Self::BadTxt(reason) => write!(f, "invalid mDNS TXT: {reason}"),
            Self::BadRecord(field) => write!(f, "invalid mDNS record: {field}"),
            Self::DuplicateRegistration => f.write_str("duplicate mDNS registration"),
            Self::Conflict => f.write_str("mDNS instance name conflict"),
            Self::UnauthorizedInterface => f.write_str("mDNS interface is not authorized"),
            Self::Backend(reason) => write!(f, "mDNS backend error: {reason}"),
        }
    }
}

impl std::error::Error for MdnsError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InstanceLabel([u8; 16]);

impl InstanceLabel {
    pub fn random() -> Result<Self, MdnsError> {
        let mut bytes = [0u8; 16];
        loop {
            getrandom::fill(&mut bytes).map_err(|e| MdnsError::Backend(e.to_string()))?;
            if bytes.iter().any(|b| *b != 0) {
                return Ok(Self(bytes));
            }
        }
    }

    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|b| *b == 0)
    }

    pub fn to_hex(self) -> String {
        let mut out = String::with_capacity(32);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for byte in self.0 {
            out.push(HEX[usize::from(byte >> 4)] as char);
            out.push(HEX[usize::from(byte & 0x0f)] as char);
        }
        out
    }

    pub fn parse(text: &str) -> Result<Self, MdnsError> {
        if text.len() != 32 {
            return Err(MdnsError::BadLabel);
        }
        let mut bytes = [0u8; 16];
        let raw = text.as_bytes();
        for (i, pair) in raw.chunks_exact(2).enumerate() {
            let hi = lower_hex(pair[0])?;
            let lo = lower_hex(pair[1])?;
            bytes[i] = (hi << 4) | lo;
        }
        let label = Self(bytes);
        if label.is_zero() {
            return Err(MdnsError::BadLabel);
        }
        Ok(label)
    }
}

fn lower_hex(byte: u8) -> Result<u8, MdnsError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(MdnsError::BadLabel),
    }
}

pub fn validate_mdns_txt(kind: MdnsServiceKind, txt: &[&str]) -> Result<(), MdnsError> {
    match kind {
        MdnsServiceKind::Tcp => {
            if txt.is_empty() {
                Ok(())
            } else {
                Err(MdnsError::BadTxt("T service requires empty TXT"))
            }
        }
        MdnsServiceKind::Q => {
            let q_entries: Vec<&str> = txt
                .iter()
                .copied()
                .filter(|entry| *entry == "q" || entry.starts_with("q="))
                .collect();
            match q_entries.as_slice() {
                [] => Err(MdnsError::BadTxt("missing q key")),
                ["q=q1"] => Ok(()),
                [entry] if *entry != MDNS_Q_TXT => Err(MdnsError::BadTxt("q must be q1")),
                _ => Err(MdnsError::BadTxt("duplicate q key")),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsCandidate {
    pub interface: String,
    pub address: IpAddr,
    pub scope_id: Option<u32>,
    pub port: u16,
    pub kind: MdnsServiceKind,
    pub instance_label: InstanceLabel,
    pub txt: Vec<String>,
    pub ttl: Duration,
}

pub(crate) fn validate_candidate(candidate: &MdnsCandidate) -> Result<(), MdnsError> {
    if candidate.interface.is_empty() {
        return Err(MdnsError::BadRecord("interface"));
    }
    if candidate.port == 0 {
        return Err(MdnsError::BadRecord("port"));
    }
    if candidate.instance_label.is_zero() {
        return Err(MdnsError::BadLabel);
    }
    let txt: Vec<&str> = candidate.txt.iter().map(String::as_str).collect();
    validate_mdns_txt(candidate.kind, &txt)
}

#[derive(Debug, Clone)]
struct CachedCandidate {
    candidate: MdnsCandidate,
    expires_at: SystemTime,
}

#[derive(Debug, Default)]
pub struct MdnsCache {
    entries: Vec<CachedCandidate>,
}

impl MdnsCache {
    pub fn add(&mut self, candidate: MdnsCandidate, now: SystemTime) -> Result<(), MdnsError> {
        validate_candidate(&candidate)?;
        let ttl = candidate.ttl.min(MDNS_CACHE_CEILING);
        let expires_at = now.checked_add(ttl).unwrap_or(now);
        self.entries.retain(|entry| {
            !(entry.candidate.interface == candidate.interface
                && entry.candidate.address == candidate.address
                && entry.candidate.scope_id == candidate.scope_id
                && entry.candidate.port == candidate.port
                && entry.candidate.kind == candidate.kind)
        });
        self.entries.push(CachedCandidate {
            candidate,
            expires_at,
        });
        Ok(())
    }

    pub fn candidates(&mut self, now: SystemTime) -> Vec<MdnsCandidate> {
        self.entries.retain(|entry| now < entry.expires_at);
        self.entries
            .iter()
            .map(|entry| entry.candidate.clone())
            .collect()
    }

    pub fn remove_interface(&mut self, interface: &str) -> usize {
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.candidate.interface != interface);
        before - self.entries.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsAdvertisement {
    pub interface: String,
    pub kind: MdnsServiceKind,
    pub instance_label: InstanceLabel,
    pub host: String,
    pub port: u16,
    pub txt: Vec<String>,
    pub ttl: Duration,
}

impl MdnsAdvertisement {
    pub fn validate(&self) -> Result<(), MdnsError> {
        if self.interface.is_empty() {
            return Err(MdnsError::BadRecord("interface"));
        }
        if self.host.is_empty() {
            return Err(MdnsError::BadRecord("host"));
        }
        if self.port == 0 {
            return Err(MdnsError::BadRecord("port"));
        }
        if self.instance_label.is_zero() {
            return Err(MdnsError::BadLabel);
        }
        if self.ttl.is_zero() {
            return Err(MdnsError::BadRecord("ttl"));
        }
        let txt: Vec<&str> = self.txt.iter().map(String::as_str).collect();
        validate_mdns_txt(self.kind, &txt)
    }
}

pub trait MdnsBackend {
    fn register(&mut self, advertisement: &MdnsAdvertisement) -> Result<(), MdnsError>;
    fn unregister(
        &mut self,
        interface: &str,
        kind: MdnsServiceKind,
        label: &InstanceLabel,
    ) -> Result<(), MdnsError>;
    fn browse(&mut self, interface: &str, now: SystemTime)
        -> Result<Vec<MdnsCandidate>, MdnsError>;
}

pub struct MdnsRegistrar<B: MdnsBackend> {
    backend: B,
    active: HashSet<(String, MdnsServiceKind, InstanceLabel)>,
}

impl<B: MdnsBackend> MdnsRegistrar<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active: HashSet::new(),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn into_backend(self) -> B {
        self.backend
    }

    pub fn register(&mut self, advertisement: &MdnsAdvertisement) -> Result<(), MdnsError> {
        advertisement.validate()?;
        let key = (
            advertisement.interface.clone(),
            advertisement.kind,
            advertisement.instance_label,
        );
        if !self.active.insert(key.clone()) {
            return Err(MdnsError::DuplicateRegistration);
        }
        if let Err(error) = self.backend.register(advertisement) {
            self.active.remove(&key);
            return Err(error);
        }
        Ok(())
    }

    pub fn unregister(
        &mut self,
        interface: &str,
        kind: MdnsServiceKind,
        label: &InstanceLabel,
    ) -> Result<(), MdnsError> {
        self.backend.unregister(interface, kind, label)?;
        self.active.remove(&(interface.to_string(), kind, *label));
        Ok(())
    }

    pub fn browse(
        &mut self,
        interface: &str,
        now: SystemTime,
    ) -> Result<Vec<MdnsCandidate>, MdnsError> {
        let candidates = self.backend.browse(interface, now)?;
        for candidate in &candidates {
            validate_candidate(candidate)?;
        }
        Ok(candidates)
    }
}
