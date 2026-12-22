use std::collections::HashMap;
use std::fmt;
use std::net::SocketAddr;
use std::time::SystemTime;

use crate::business::{connect_business, BusinessConfig, BusinessError, ProviderPolicy};
use crate::identity::EndpointIdentity;
use crate::pairing::BindingStore;
use crate::protocol::{Envelope, Message};
use crate::storage::{DeliverySnapshot, MessageStore, ReceiveResult, StorageError, Subject};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupMember {
    pub subject: Subject,
    pub endpoint_id: [u8; 32],
}

impl GroupMember {
    pub fn new(subject: Subject, endpoint_id: [u8; 32]) -> Self {
        Self {
            subject,
            endpoint_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedGroup {
    conversation_id: [u8; 16],
    epoch: u64,
    members: Vec<GroupMember>,
}

impl FixedGroup {
    pub fn new(conversation_id: [u8; 16], members: Vec<GroupMember>) -> Result<Self, GroupError> {
        if conversation_id.iter().all(|b| *b == 0) || members.is_empty() {
            return Err(GroupError::InvalidGroup(
                "zero conversation or empty members",
            ));
        }
        for (i, member) in members.iter().enumerate() {
            if member.subject.domain_id.iter().all(|b| *b == 0)
                || member.subject.peer_id.iter().all(|b| *b == 0)
                || member.endpoint_id.iter().all(|b| *b == 0)
            {
                return Err(GroupError::InvalidGroup("zero member subject or endpoint"));
            }
            for other in &members[..i] {
                if other.subject == member.subject {
                    return Err(GroupError::InvalidGroup("duplicate member subject"));
                }
                if other.endpoint_id == member.endpoint_id {
                    return Err(GroupError::InvalidGroup("duplicate member endpoint"));
                }
            }
        }
        Ok(Self {
            conversation_id,
            epoch: 1,
            members,
        })
    }

    pub fn conversation_id(&self) -> [u8; 16] {
        self.conversation_id
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn members(&self) -> &[GroupMember] {
        &self.members
    }

    fn check_envelope_group_fields(
        &self,
        sender: Subject,
        envelope: &Envelope,
    ) -> Result<(), GroupError> {
        if self
            .members
            .iter()
            .position(|m| m.subject == sender)
            .is_none()
        {
            return Err(GroupError::NotMember);
        }
        if envelope.conversation_id.as_slice() != self.conversation_id.as_slice() {
            return Err(GroupError::UnknownConversation);
        }
        if envelope.group_epoch != Some(self.epoch) {
            return Err(GroupError::InvalidEpoch);
        }
        if !envelope.required.iter().any(|c| c == "group_v1") {
            return Err(GroupError::MissingCapability);
        }
        for pair in envelope.required.windows(2) {
            if pair[0].as_bytes() >= pair[1].as_bytes() {
                return Err(GroupError::InvalidGroup(
                    "required capability list unsorted/duplicate",
                ));
            }
        }
        Ok(())
    }

    pub fn validate_outgoing_envelope(
        &self,
        sender: Subject,
        envelope: &Envelope,
    ) -> Result<Vec<(Subject, [u8; 32])>, GroupError> {
        self.check_envelope_group_fields(sender, envelope)?;
        Ok(self
            .members
            .iter()
            .filter(|m| m.subject != sender)
            .map(|m| (m.subject, m.endpoint_id))
            .collect())
    }

    pub fn validate_incoming_envelope(
        &self,
        sender: Subject,
        local: Subject,
        envelope: &Envelope,
    ) -> Result<(), GroupError> {
        if self.members.iter().all(|m| m.subject != local) {
            return Err(GroupError::NotMember);
        }
        self.check_envelope_group_fields(sender, envelope)?;
        if envelope.target.as_slice() != local.target_bytes().as_slice() {
            return Err(GroupError::InvalidGroup(
                "envelope target is not local member",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    InvalidGroup(&'static str),
    NotMember,
    UnknownConversation,
    InvalidEpoch,
    MissingCapability,
    Storage(StorageError),
}

impl fmt::Display for GroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGroup(e) => write!(f, "invalid fixed group: {e}"),
            Self::NotMember => f.write_str("sender/local is not a group member"),
            Self::UnknownConversation => f.write_str("unknown group conversation"),
            Self::InvalidEpoch => f.write_str("group epoch must be 1"),
            Self::MissingCapability => f.write_str("group_v1 capability required"),
            Self::Storage(e) => write!(f, "group storage error: {e}"),
        }
    }
}

impl std::error::Error for GroupError {}

impl From<StorageError> for GroupError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}

pub fn receive_group_envelope(
    store: &MessageStore,
    group: &FixedGroup,
    local: Subject,
    origin: Subject,
    local_endpoint: [u8; 32],
    envelope: &Envelope,
    now_ms: u64,
) -> Result<ReceiveResult, GroupError> {
    group.validate_incoming_envelope(origin, local, envelope)?;
    store
        .receive_envelope(local, origin, local_endpoint, envelope, now_ms)
        .map_err(GroupError::Storage)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupDispatchResult {
    pub delivered: Vec<Subject>,
    pub offline: Vec<Subject>,
    pub failed: Vec<Subject>,
    pub snapshots: Vec<DeliverySnapshot>,
}

#[allow(clippy::too_many_arguments)]
pub async fn dispatch_fixed_group(
    policy: &ProviderPolicy,
    identity: &EndpointIdentity,
    local_config: &BusinessConfig,
    group: &FixedGroup,
    sender: Subject,
    template: &Envelope,
    addresses: &HashMap<Subject, SocketAddr>,
    bindings: &mut BindingStore,
    store: &MessageStore,
    quota: usize,
    now: SystemTime,
) -> Result<GroupDispatchResult, GroupError> {
    let targets = group.validate_outgoing_envelope(sender, template)?;
    let _ = store.prepare_group_outbound(sender, &targets, template, quota)?;
    let message_id = template.message_id.clone();
    let mut delivered = Vec::new();
    let mut offline = Vec::new();
    let mut failed = Vec::new();

    for (subject, endpoint) in &targets {
        let Some(addr) = addresses.get(subject).copied() else {
            offline.push(*subject);
            continue;
        };
        let mut envelope = template.clone();
        envelope.target = subject.target_bytes().to_vec();
        let mut conn = match connect_business(
            addr,
            policy,
            identity,
            local_config,
            *endpoint,
            &[],
            bindings,
            now,
        )
        .await
        {
            Ok(conn) => conn,
            Err(BusinessError::Io(_)) | Err(BusinessError::HandshakeTimeout) => {
                offline.push(*subject);
                continue;
            }
            Err(_) => {
                failed.push(*subject);
                continue;
            }
        };
        store.begin_attempt(sender, *subject, *endpoint, &message_id)?;
        if conn.send(&Message::Envelope(envelope)).await.is_err() {
            let _ = store.mark_unknown(sender, *subject, *endpoint, &message_id);
            failed.push(*subject);
            continue;
        }
        match conn.receive().await {
            Ok(Message::Receipt(receipt)) => {
                match store.apply_receipt(sender, *subject, *endpoint, *endpoint, &receipt) {
                    Ok(_) => delivered.push(*subject),
                    Err(_) => failed.push(*subject),
                }
            }
            _ => {
                let _ = store.mark_unknown(sender, *subject, *endpoint, &message_id);
                failed.push(*subject);
            }
        }
    }

    let mut snapshots = Vec::new();
    for (subject, endpoint) in &targets {
        snapshots.push(store.delivery(sender, *subject, *endpoint, &message_id)?);
    }
    Ok(GroupDispatchResult {
        delivered,
        offline,
        failed,
        snapshots,
    })
}
