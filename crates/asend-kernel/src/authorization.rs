use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_protocol::{self, Message};
use serde::{Deserialize, Serialize};

pub const PAIRING_WINDOW_SECS: u64 = 120;
const MAX_UNCONFIRMED: u8 = 2;
const MAX_CONSECUTIVE_FAILURES: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingError {
    CodeFormat,
    CodeMismatch,
    FingerprintMismatch,
    Revoked,
    Expired,
    WindowClosed,
    TooManyConnections,
    BusinessFrameOnPairing,
    UnexpectedOrder,
    NonceMismatch,
    DuplicateOrUnexpectedMessage,
    InvalidDecision,
    RemoteCodeNotVerified,
    NotConfirmed,
    SessionClosed,
    InvalidField(&'static str),
    Decode(String),
    Tls(String),
    Io(String),
    AgreeRequired,
    BindingExpiredOrMissing,
    SubjectConflict,
    KeyChangeRequiresUnbind,
}

impl fmt::Display for PairingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CodeFormat => f.write_str("malformed pairing code"),
            Self::CodeMismatch => f.write_str("pairing code does not match session"),
            Self::FingerprintMismatch => f.write_str("SPKI fingerprint mismatch"),
            Self::Revoked => f.write_str("endpoint certificate revoked"),
            Self::Expired => f.write_str("pairing window or session expired"),
            Self::WindowClosed => f.write_str("pairing window closed"),
            Self::TooManyConnections => f.write_str("too many unconfirmed pairing connections"),
            Self::BusinessFrameOnPairing => f.write_str("business frame on pairing channel"),
            Self::UnexpectedOrder => f.write_str("unexpected pairing message order"),
            Self::NonceMismatch => f.write_str("pairing nonce mismatch"),
            Self::DuplicateOrUnexpectedMessage => f.write_str("duplicate or unexpected message"),
            Self::InvalidDecision => f.write_str("invalid pairing decision"),
            Self::RemoteCodeNotVerified => f.write_str("remote pairing code not verified"),
            Self::NotConfirmed => f.write_str("pairing is not mutually confirmed"),
            Self::SessionClosed => f.write_str("pairing session closed"),
            Self::InvalidField(e) => write!(f, "invalid pairing field: {e}"),
            Self::Decode(e) => write!(f, "decode error: {e}"),
            Self::Tls(e) => write!(f, "tls error: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::AgreeRequired => f.write_str("AGREE success required to activate binding"),
            Self::BindingExpiredOrMissing => f.write_str("pending binding expired or missing"),
            Self::SubjectConflict => f.write_str("binding subject conflict"),
            Self::KeyChangeRequiresUnbind => f.write_str("key change requires unbinding"),
        }
    }
}

impl std::error::Error for PairingError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairCode {
    pub domain_id: [u8; 16],
    pub peer_id: [u8; 16],
    pub spki_sha256: [u8; 32],
    pub nonce: [u8; 16],
}

impl PairCode {
    pub fn format(&self) -> String {
        format!(
            "asend-pair:1:{}:{}:{}:{}",
            hex_lower(&self.domain_id),
            hex_lower(&self.peer_id),
            hex_lower(&self.spki_sha256),
            hex_lower(&self.nonce)
        )
    }

    pub fn parse(text: &str) -> Result<Self, PairingError> {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 6 || parts[0] != "asend-pair" || parts[1] != "1" {
            return Err(PairingError::CodeFormat);
        }
        let domain = parse_hex_exact::<16>(parts[2])?;
        let peer = parse_hex_exact::<16>(parts[3])?;
        let spki = parse_hex_exact::<32>(parts[4])?;
        let nonce = parse_hex_exact::<16>(parts[5])?;
        Ok(Self {
            domain_id: domain,
            peer_id: peer,
            spki_sha256: spki,
            nonce,
        })
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn parse_hex_exact<const N: usize>(text: &str) -> Result<[u8; N], PairingError> {
    if text.len() != N * 2 {
        return Err(PairingError::CodeFormat);
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(PairingError::CodeFormat);
    }
    let mut out = [0u8; N];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = &text[i * 2..i * 2 + 2];
        *slot = u8::from_str_radix(pair, 16).map_err(|_| PairingError::CodeFormat)?;
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingOutcome {
    InProgress,
    Confirmed,
    Cancelled,
}

#[derive(Debug, Clone)]
struct RemoteInfo {
    domain_id: [u8; 16],
    peer_id: [u8; 16],
    endpoint_id: [u8; 32],
    nonce: [u8; 16],
}

#[derive(Debug, Clone)]
pub struct PairingSession {
    local_domain_id: [u8; 16],
    local_peer_id: [u8; 16],
    local_endpoint_id: [u8; 32],
    local_nonce: [u8; 16],
    expected_remote_pin: Option<[u8; 32]>,
    deadline: SystemTime,
    local_info_sent: bool,
    remote: Option<RemoteInfo>,
    remote_code_verified: bool,
    local_decision: Option<u32>,
    remote_decision: Option<u32>,
    outcome: PairingOutcome,
}

impl PairingSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        local_domain_id: [u8; 16],
        local_peer_id: [u8; 16],
        local_endpoint_id: [u8; 32],
        expected_remote_pin: Option<[u8; 32]>,
        deadline: SystemTime,
        now: SystemTime,
    ) -> Result<Self, PairingError> {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|e| PairingError::Io(e.to_string()))?;
        if nonce.iter().all(|b| *b == 0) {
            nonce[0] = 1;
        }
        Self::with_nonce(
            local_domain_id,
            local_peer_id,
            local_endpoint_id,
            expected_remote_pin,
            nonce,
            deadline,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_nonce(
        local_domain_id: [u8; 16],
        local_peer_id: [u8; 16],
        local_endpoint_id: [u8; 32],
        expected_remote_pin: Option<[u8; 32]>,
        local_nonce: [u8; 16],
        deadline: SystemTime,
        now: SystemTime,
    ) -> Result<Self, PairingError> {
        if local_domain_id.iter().all(|b| *b == 0)
            || local_peer_id.iter().all(|b| *b == 0)
            || local_nonce.iter().all(|b| *b == 0)
        {
            return Err(PairingError::InvalidField("zero id or nonce"));
        }
        if now >= deadline {
            return Err(PairingError::Expired);
        }
        Ok(Self {
            local_domain_id,
            local_peer_id,
            local_endpoint_id,
            local_nonce,
            expected_remote_pin,
            deadline,
            local_info_sent: false,
            remote: None,
            remote_code_verified: false,
            local_decision: None,
            remote_decision: None,
            outcome: PairingOutcome::InProgress,
        })
    }

    pub fn deadline(&self) -> SystemTime {
        self.deadline
    }

    pub fn local_nonce(&self) -> [u8; 16] {
        self.local_nonce
    }

    pub fn local_pair_code(&self) -> String {
        PairCode {
            domain_id: self.local_domain_id,
            peer_id: self.local_peer_id,
            spki_sha256: self.local_endpoint_id,
            nonce: self.local_nonce,
        }
        .format()
    }

    pub fn outcome(&self) -> PairingOutcome {
        self.outcome
    }

    pub fn remote_nonce(&self) -> Option<[u8; 16]> {
        self.remote.as_ref().map(|r| r.nonce)
    }

    pub fn remote_domain_id(&self) -> Option<[u8; 16]> {
        self.remote.as_ref().map(|r| r.domain_id)
    }

    pub fn remote_peer_id(&self) -> Option<[u8; 16]> {
        self.remote.as_ref().map(|r| r.peer_id)
    }

    pub fn remote_endpoint_id(&self) -> Option<[u8; 32]> {
        self.remote.as_ref().map(|r| r.endpoint_id)
    }

    pub fn verification_code(&self) -> Option<String> {
        let remote = self.remote.as_ref()?;
        let mut local = Vec::with_capacity(80);
        local.extend_from_slice(&self.local_domain_id);
        local.extend_from_slice(&self.local_peer_id);
        local.extend_from_slice(&self.local_endpoint_id);
        local.extend_from_slice(&self.local_nonce);
        let mut peer = Vec::with_capacity(80);
        peer.extend_from_slice(&remote.domain_id);
        peer.extend_from_slice(&remote.peer_id);
        peer.extend_from_slice(&remote.endpoint_id);
        peer.extend_from_slice(&remote.nonce);
        let (first, second) = if local <= peer {
            (local, peer)
        } else {
            (peer, local)
        };
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"asend-pair-verify-v1");
        hasher.update(&first);
        hasher.update(&second);
        let digest = hasher.finalize();
        let value = u32::from_be_bytes([
            digest.as_bytes()[0],
            digest.as_bytes()[1],
            digest.as_bytes()[2],
            digest.as_bytes()[3],
        ]) % 1_000_000;
        Some(format!("{value:06}"))
    }

    pub fn remote_pair_code(&self) -> Option<String> {
        self.remote.as_ref().map(|r| {
            PairCode {
                domain_id: r.domain_id,
                peer_id: r.peer_id,
                spki_sha256: r.endpoint_id,
                nonce: r.nonce,
            }
            .format()
        })
    }

    fn check_open(&self, now: SystemTime) -> Result<(), PairingError> {
        if now >= self.deadline {
            return Err(PairingError::Expired);
        }
        if self.outcome != PairingOutcome::InProgress {
            return Err(PairingError::SessionClosed);
        }
        Ok(())
    }

    pub fn local_info_frame(&mut self, now: SystemTime) -> Result<Vec<u8>, PairingError> {
        self.check_open(now)?;
        if self.local_info_sent {
            return Err(PairingError::DuplicateOrUnexpectedMessage);
        }
        self.local_info_sent = true;
        Ok(asend_protocol::encode_pair_info_frame(
            &self.local_domain_id,
            &self.local_peer_id,
            &self.local_nonce,
        ))
    }

    pub fn on_remote_frame(
        &mut self,
        frame_bytes: &[u8],
        actual_remote_pin: [u8; 32],
        now: SystemTime,
    ) -> Result<PairingOutcome, PairingError> {
        self.check_open(now)?;
        let frame = asend_protocol::decode_frame(frame_bytes)
            .map_err(|e| PairingError::Decode(e.to_string()))?;
        match frame.frame_type {
            50 => {
                if self.remote.is_some() {
                    return Err(PairingError::DuplicateOrUnexpectedMessage);
                }
                if !self.local_info_sent {
                    return Err(PairingError::UnexpectedOrder);
                }
                let message = asend_protocol::decode_message(&frame)
                    .map_err(|e| PairingError::Decode(e.to_string()))?;
                let info = match message {
                    Message::PairInfo(info) => info,
                    _ => return Err(PairingError::UnexpectedOrder),
                };
                let domain_id = to_16(&info.domain_id)?;
                let peer_id = to_16(&info.peer_id)?;
                let nonce = to_16(&info.nonce)?;
                if domain_id.iter().all(|b| *b == 0)
                    || peer_id.iter().all(|b| *b == 0)
                    || nonce.iter().all(|b| *b == 0)
                {
                    return Err(PairingError::InvalidField("zero id or nonce"));
                }
                if let Some(expected) = self.expected_remote_pin {
                    if expected != actual_remote_pin {
                        return Err(PairingError::FingerprintMismatch);
                    }
                }
                if actual_remote_pin.iter().all(|b| *b == 0) {
                    return Err(PairingError::InvalidField("zero endpoint id"));
                }
                self.remote = Some(RemoteInfo {
                    domain_id,
                    peer_id,
                    endpoint_id: actual_remote_pin,
                    nonce,
                });
                Ok(self.outcome)
            }
            51 => {
                let Some(remote) = self.remote.as_ref() else {
                    return Err(PairingError::UnexpectedOrder);
                };
                if actual_remote_pin != remote.endpoint_id {
                    return Err(PairingError::FingerprintMismatch);
                }
                if self.remote_decision.is_some() {
                    return Err(PairingError::DuplicateOrUnexpectedMessage);
                }
                let message = asend_protocol::decode_message(&frame)
                    .map_err(|e| PairingError::Decode(e.to_string()))?;
                let confirm = match message {
                    Message::PairConfirm(confirm) => confirm,
                    _ => return Err(PairingError::UnexpectedOrder),
                };
                let local_nonce = to_16(&confirm.local_nonce)?;
                let remote_nonce = to_16(&confirm.remote_nonce)?;
                if local_nonce != remote.nonce || remote_nonce != self.local_nonce {
                    return Err(PairingError::NonceMismatch);
                }
                if confirm.decision != 1 && confirm.decision != 2 {
                    return Err(PairingError::InvalidDecision);
                }
                self.remote_decision = Some(confirm.decision);
                self.update_outcome();
                Ok(self.outcome)
            }
            _ => Err(PairingError::BusinessFrameOnPairing),
        }
    }

    pub fn verify_remote_code(&mut self, code: &str, now: SystemTime) -> Result<(), PairingError> {
        self.check_open(now)?;
        let remote = self.remote.as_ref().ok_or(PairingError::UnexpectedOrder)?;
        let parsed = PairCode::parse(code)?;
        if parsed.spki_sha256 != remote.endpoint_id {
            return Err(PairingError::FingerprintMismatch);
        }
        if parsed.domain_id != remote.domain_id
            || parsed.peer_id != remote.peer_id
            || parsed.nonce != remote.nonce
        {
            return Err(PairingError::CodeMismatch);
        }
        self.remote_code_verified = true;
        Ok(())
    }

    pub fn local_confirm(
        &mut self,
        decision: u32,
        now: SystemTime,
    ) -> Result<Vec<u8>, PairingError> {
        self.check_open(now)?;
        let Some(remote) = self.remote.as_ref() else {
            return Err(PairingError::UnexpectedOrder);
        };
        if self.local_decision.is_some() {
            return Err(PairingError::DuplicateOrUnexpectedMessage);
        }
        if decision != 1 && decision != 2 {
            return Err(PairingError::InvalidDecision);
        }
        if decision == 1 && !self.remote_code_verified {
            return Err(PairingError::RemoteCodeNotVerified);
        }
        let remote_nonce = remote.nonce;
        self.local_decision = Some(decision);
        if decision == 2 {
            self.outcome = PairingOutcome::Cancelled;
        } else {
            self.update_outcome();
        }
        Ok(asend_protocol::encode_pair_confirm_frame(
            self.local_nonce,
            remote_nonce,
            decision,
        ))
    }

    pub fn register_pending_if_confirmed(
        &self,
        store: &mut BindingStore,
        now: SystemTime,
        deadline: SystemTime,
    ) -> Result<BindingState, PairingError> {
        if self.outcome != PairingOutcome::Confirmed {
            return Err(PairingError::NotConfirmed);
        }
        let remote = self.remote.as_ref().ok_or(PairingError::UnexpectedOrder)?;
        store.register_pending(
            remote.domain_id,
            remote.peer_id,
            remote.endpoint_id,
            now,
            deadline,
        )
    }

    fn update_outcome(&mut self) {
        match (self.local_decision, self.remote_decision) {
            (Some(2), _) | (_, Some(2)) => self.outcome = PairingOutcome::Cancelled,
            (Some(1), Some(1)) => self.outcome = PairingOutcome::Confirmed,
            _ => {}
        }
    }
}

fn to_16(bytes: &[u8]) -> Result<[u8; 16], PairingError> {
    bytes
        .try_into()
        .map_err(|_| PairingError::InvalidField("expected 16-byte field"))
}

#[derive(Debug, Clone)]
pub struct PairingWindow {
    deadline: SystemTime,
    open: bool,
    failures: u8,
    unconfirmed: u8,
}

impl PairingWindow {
    pub fn open_default(now: SystemTime) -> Self {
        Self {
            deadline: now + Duration::from_secs(PAIRING_WINDOW_SECS),
            open: true,
            failures: 0,
            unconfirmed: 0,
        }
    }

    pub fn is_open(&self, now: SystemTime) -> bool {
        self.open && now < self.deadline
    }

    pub fn try_admit(&mut self, now: SystemTime) -> Result<(), PairingError> {
        if !self.is_open(now) {
            return Err(PairingError::WindowClosed);
        }
        if self.unconfirmed >= MAX_UNCONFIRMED {
            return Err(PairingError::TooManyConnections);
        }
        self.unconfirmed += 1;
        Ok(())
    }

    pub fn release(&mut self, success: bool) {
        self.unconfirmed = self.unconfirmed.saturating_sub(1);
        if success {
            self.failures = 0;
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.failures >= MAX_CONSECUTIVE_FAILURES {
                self.open = false;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingState {
    Pending,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingEntry {
    pub domain_id: [u8; 16],
    pub peer_id: [u8; 16],
    pub endpoint_id: [u8; 32],
    pub state: BindingState,
    pub expired: bool,
    pub expires_at_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Binding {
    domain_id: [u8; 16],
    peer_id: [u8; 16],
    endpoint_id: [u8; 32],
    state: BindingState,
    expires_at_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BindingStore {
    bindings: Vec<Binding>,
    revoked: Vec<[u8; 32]>,
}

impl BindingStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub fn live_len(&self, now: SystemTime) -> usize {
        let now_secs = to_secs(now);
        self.bindings
            .iter()
            .filter(|binding| {
                binding.state == BindingState::Active || binding.expires_at_secs > now_secs
            })
            .count()
    }

    pub fn entries(&self, now: SystemTime) -> Vec<BindingEntry> {
        let now_secs = to_secs(now);
        let mut entries: Vec<BindingEntry> = self
            .bindings
            .iter()
            .map(|binding| BindingEntry {
                domain_id: binding.domain_id,
                peer_id: binding.peer_id,
                endpoint_id: binding.endpoint_id,
                state: binding.state,
                expired: binding.state == BindingState::Pending
                    && binding.expires_at_secs <= now_secs,
                expires_at_secs: binding.expires_at_secs,
            })
            .collect();
        entries.sort_by(|a, b| {
            a.domain_id
                .cmp(&b.domain_id)
                .then_with(|| a.peer_id.cmp(&b.peer_id))
                .then_with(|| a.endpoint_id.cmp(&b.endpoint_id))
        });
        entries
    }

    pub fn validate_business_identity(
        &self,
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        endpoint_id: [u8; 32],
        now: SystemTime,
    ) -> Result<BindingState, PairingError> {
        let now_secs = to_secs(now);
        let live = |b: &Binding| b.state == BindingState::Active || b.expires_at_secs > now_secs;
        if let Some(binding) = self
            .bindings
            .iter()
            .find(|b| b.endpoint_id == endpoint_id && live(b))
        {
            if binding.domain_id != domain_id || binding.peer_id != peer_id {
                return Err(PairingError::SubjectConflict);
            }
            return Ok(binding.state);
        }
        if self.bindings.iter().any(|b| {
            b.domain_id == domain_id
                && b.peer_id == peer_id
                && b.endpoint_id != endpoint_id
                && live(b)
        }) {
            return Err(PairingError::SubjectConflict);
        }
        Err(PairingError::BindingExpiredOrMissing)
    }

    pub fn revoked(&self) -> &[[u8; 32]] {
        &self.revoked
    }

    pub fn revoke(&mut self, endpoint_id: [u8; 32]) {
        if !self.revoked.contains(&endpoint_id) {
            self.revoked.push(endpoint_id);
        }
        self.bindings.retain(|b| b.endpoint_id != endpoint_id);
    }

    pub fn cleanup_expired(&mut self, now: SystemTime) -> usize {
        let now_secs = to_secs(now);
        let before = self.bindings.len();
        self.bindings
            .retain(|b| b.state == BindingState::Active || b.expires_at_secs > now_secs);
        before - self.bindings.len()
    }

    pub fn state(&self, endpoint_id: [u8; 32], now: SystemTime) -> Option<BindingState> {
        let now_secs = to_secs(now);
        self.bindings
            .iter()
            .find(|b| {
                b.endpoint_id == endpoint_id
                    && (b.state == BindingState::Active || b.expires_at_secs > now_secs)
            })
            .map(|b| b.state)
    }

    pub fn is_active(&self, endpoint_id: [u8; 32], now: SystemTime) -> bool {
        self.state(endpoint_id, now) == Some(BindingState::Active)
    }

    pub fn allow_hello_identity_check(&self, endpoint_id: [u8; 32], now: SystemTime) -> bool {
        self.state(endpoint_id, now).is_some()
    }

    pub fn register_pending(
        &mut self,
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        endpoint_id: [u8; 32],
        now: SystemTime,
        deadline: SystemTime,
    ) -> Result<BindingState, PairingError> {
        self.cleanup_expired(now);
        if self.revoked.contains(&endpoint_id) {
            return Err(PairingError::Revoked);
        }
        if deadline <= now {
            return Err(PairingError::BindingExpiredOrMissing);
        }
        if let Some(existing) = self.bindings.iter().find(|b| b.endpoint_id == endpoint_id) {
            if existing.domain_id != domain_id || existing.peer_id != peer_id {
                return Err(PairingError::SubjectConflict);
            }
            return Ok(existing.state);
        }
        if self
            .bindings
            .iter()
            .any(|b| b.domain_id == domain_id && b.peer_id == peer_id)
        {
            return Err(PairingError::KeyChangeRequiresUnbind);
        }
        self.bindings.push(Binding {
            domain_id,
            peer_id,
            endpoint_id,
            state: BindingState::Pending,
            expires_at_secs: to_secs(deadline),
        });
        Ok(BindingState::Pending)
    }

    pub fn activate_after_agree(
        &mut self,
        endpoint_id: [u8; 32],
        now: SystemTime,
        agree_succeeded: bool,
    ) -> Result<(), PairingError> {
        self.cleanup_expired(now);
        let binding = self
            .bindings
            .iter_mut()
            .find(|b| b.endpoint_id == endpoint_id)
            .ok_or(PairingError::BindingExpiredOrMissing)?;
        match binding.state {
            BindingState::Active => Ok(()),
            BindingState::Pending => {
                if !agree_succeeded {
                    return Err(PairingError::AgreeRequired);
                }
                binding.state = BindingState::Active;
                Ok(())
            }
        }
    }
}

fn to_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct BindingSnapshot {
    pub store: BindingStore,
    pub revision: u64,
}
