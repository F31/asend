use std::collections::HashMap;
use std::fmt;
use std::net::SocketAddr;
use std::time::SystemTime;

use tokio::task::JoinSet;

use crate::business::{connect_business, BusinessConfig, BusinessError, ProviderPolicy};
use crate::connection_io::ConnectionIo;
use crate::identity::EndpointIdentity;
use crate::pairing::BindingStore;
use crate::protocol::{Envelope, Message};
use crate::scheduler::TrafficScheduler;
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
        Self::restore(conversation_id, 1, members)
    }

    pub fn restore(
        conversation_id: [u8; 16],
        epoch: u64,
        members: Vec<GroupMember>,
    ) -> Result<Self, GroupError> {
        if conversation_id.iter().all(|b| *b == 0) || members.is_empty() || epoch == 0 {
            return Err(GroupError::InvalidGroup(
                "zero conversation/epoch or empty members",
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
            epoch,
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

    pub fn sorted_members(&self) -> Vec<GroupMember> {
        let mut sorted = self.members.clone();
        sorted.sort_by(|a, b| {
            a.subject
                .domain_id
                .cmp(&b.subject.domain_id)
                .then_with(|| a.subject.peer_id.cmp(&b.subject.peer_id))
                .then_with(|| a.endpoint_id.cmp(&b.endpoint_id))
        });
        sorted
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
    MissingEndpointKey,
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
            Self::MissingEndpointKey => f.write_str("missing scheduler endpoint key"),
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupEndpointKeys {
    keys: HashMap<Subject, [u8; 16]>,
}

impl GroupEndpointKeys {
    pub fn insert(&mut self, subject: Subject, key: [u8; 16]) -> Result<(), GroupError> {
        if subject.domain_id.iter().all(|b| *b == 0)
            || subject.peer_id.iter().all(|b| *b == 0)
            || key.iter().all(|b| *b == 0)
        {
            return Err(GroupError::InvalidGroup("zero endpoint key or subject"));
        }
        self.keys.insert(subject, key);
        Ok(())
    }

    pub fn get(&self, subject: &Subject) -> Option<[u8; 16]> {
        self.keys.get(subject).copied()
    }

    pub fn validate_for(&self, group: &FixedGroup, sender: Subject) -> Result<(), GroupError> {
        for member in group.members() {
            if member.subject != sender && !self.keys.contains_key(&member.subject) {
                return Err(GroupError::MissingEndpointKey);
            }
        }
        Ok(())
    }
}

impl From<HashMap<Subject, [u8; 16]>> for GroupEndpointKeys {
    fn from(keys: HashMap<Subject, [u8; 16]>) -> Self {
        Self { keys }
    }
}

enum TargetOutcome {
    Offline,
    Failed,
    Connected(Box<Option<Message>>),
}

struct GroupSchedule<'a> {
    scheduler: &'a TrafficScheduler,
    endpoint_keys: &'a GroupEndpointKeys,
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_fixed_group_inner(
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
    schedule: Option<GroupSchedule<'_>>,
) -> Result<GroupDispatchResult, GroupError> {
    let targets = group.validate_outgoing_envelope(sender, template)?;
    if let Some(schedule) = schedule.as_ref() {
        schedule.endpoint_keys.validate_for(group, sender)?;
    }
    let _ = store.prepare_group_outbound(sender, &targets, template, quota)?;
    let message_id = template.message_id.clone();
    let mut delivered = Vec::new();
    let mut offline = Vec::new();
    let mut failed = Vec::new();

    let mut outcomes: Vec<Option<TargetOutcome>> = (0..targets.len()).map(|_| None).collect();
    let mut tasks = JoinSet::new();
    for (idx, (subject, endpoint)) in targets.iter().enumerate() {
        let Some(addr) = addresses.get(subject).copied() else {
            outcomes[idx] = Some(TargetOutcome::Offline);
            continue;
        };
        let mut task_bindings = bindings.clone();
        let task_policy = *policy;
        let task_identity = identity.clone();
        let task_config = local_config.clone();
        let task_subject = *subject;
        let task_endpoint = *endpoint;
        let mut envelope = template.clone();
        envelope.target = subject.target_bytes().to_vec();
        let schedule_for_task = match schedule.as_ref() {
            Some(sched) => Some((
                sched.scheduler.clone(),
                sched
                    .endpoint_keys
                    .get(subject)
                    .ok_or(GroupError::MissingEndpointKey)?,
            )),
            None => None,
        };
        tasks.spawn(async move {
            let outcome = match connect_business(
                addr,
                &task_policy,
                &task_identity,
                &task_config,
                task_endpoint,
                &[],
                &mut task_bindings,
                now,
            )
            .await
            {
                Ok(mut conn) => {
                    let exchange = {
                        if let Some((scheduler, key)) = schedule_for_task {
                            let mut io =
                                ConnectionIo::scheduled(&mut conn, &scheduler, key, task_subject);
                            match io.send(&Message::Envelope(envelope)).await {
                                Ok(()) => io.receive().await,
                                Err(error) => Err(error),
                            }
                        } else {
                            let mut io = ConnectionIo::direct(&mut conn);
                            match io.send(&Message::Envelope(envelope)).await {
                                Ok(()) => io.receive().await,
                                Err(error) => Err(error),
                            }
                        }
                    };
                    let _ =
                        tokio::time::timeout(std::time::Duration::from_secs(1), conn.shutdown())
                            .await;
                    TargetOutcome::Connected(Box::new(exchange.ok()))
                }
                Err(BusinessError::Io(_)) | Err(BusinessError::HandshakeTimeout) => {
                    TargetOutcome::Offline
                }
                Err(_) => TargetOutcome::Failed,
            };
            (idx, outcome)
        });
    }
    while let Some(joined) = tasks.join_next().await {
        if let Ok((idx, outcome)) = joined {
            outcomes[idx] = Some(outcome);
        }
    }
    for (idx, (subject, endpoint)) in targets.iter().enumerate() {
        match outcomes[idx].take().unwrap_or(TargetOutcome::Failed) {
            TargetOutcome::Offline => offline.push(*subject),
            TargetOutcome::Failed => failed.push(*subject),
            TargetOutcome::Connected(receipt) => {
                let _ = bindings.activate_after_agree(*endpoint, now, true);
                store.begin_attempt(sender, *subject, *endpoint, &message_id)?;
                match *receipt {
                    Some(Message::Receipt(receipt)) => {
                        match store.apply_receipt(sender, *subject, *endpoint, *endpoint, &receipt)
                        {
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
    dispatch_fixed_group_inner(
        policy,
        identity,
        local_config,
        group,
        sender,
        template,
        addresses,
        bindings,
        store,
        quota,
        now,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn dispatch_fixed_group_scheduled(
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
    scheduler: &TrafficScheduler,
    endpoint_keys: &GroupEndpointKeys,
) -> Result<GroupDispatchResult, GroupError> {
    dispatch_fixed_group_inner(
        policy,
        identity,
        local_config,
        group,
        sender,
        template,
        addresses,
        bindings,
        store,
        quota,
        now,
        Some(GroupSchedule {
            scheduler,
            endpoint_keys,
        }),
    )
    .await
}

pub fn persist_group(store: &MessageStore, group: &FixedGroup) -> Result<(), GroupError> {
    let members: Vec<(Subject, [u8; 32])> = group
        .sorted_members()
        .into_iter()
        .map(|member| (member.subject, member.endpoint_id))
        .collect();
    store
        .save_group(group.conversation_id(), group.epoch(), &members)
        .map_err(GroupError::Storage)
}

pub fn revoke_group_member(
    store: &MessageStore,
    conversation_id: [u8; 16],
    subject: Subject,
) -> Result<bool, GroupError> {
    store
        .revoke_group_member(conversation_id, subject)
        .map_err(GroupError::Storage)
}

pub fn load_fixed_group(
    store: &MessageStore,
    conversation_id: [u8; 16],
) -> Result<Option<FixedGroup>, GroupError> {
    let Some(record) = store
        .load_group(conversation_id)
        .map_err(GroupError::Storage)?
    else {
        return Ok(None);
    };
    let members: Vec<GroupMember> = record
        .members
        .into_iter()
        .filter(|member| !member.revoked)
        .map(|member| GroupMember::new(member.subject, member.endpoint_id))
        .collect();
    Ok(Some(FixedGroup::restore(
        record.conversation_id,
        record.epoch,
        members,
    )?))
}
