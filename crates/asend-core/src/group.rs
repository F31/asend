use std::collections::HashMap;
use std::fmt;
use std::net::SocketAddr;
use std::time::SystemTime;

use tokio::task::JoinSet;

use crate::business::{connect_business, BusinessConfig, BusinessError, ProviderPolicy};
use crate::connection_io::ConnectionIo;
use crate::runtime::RuntimeContext;
use asend_kernel::BindingStore;
use asend_kernel::EndpointIdentity;
use asend_kernel::{DeliverySnapshot, MessageStore, ReceiveResult, StorageError, Subject};
use asend_protocol::{Envelope, Message};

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

pub fn receive_group_envelope<S: MessageStore>(
    store: &S,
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

#[allow(clippy::too_many_arguments)]
async fn offload_store<S, T, F>(store: &S, operation: F) -> Result<T, GroupError>
where
    S: MessageStore + Clone + 'static,
    T: Send + 'static,
    F: FnOnce(&S) -> Result<T, StorageError> + Send + 'static,
{
    let store = store.clone();
    tokio::task::spawn_blocking(move || operation(&store))
        .await
        .map_err(|error| GroupError::Storage(StorageError::Storage(error.to_string())))?
        .map_err(GroupError::Storage)
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_fixed_group_inner<S: MessageStore + Clone + 'static>(
    policy: &ProviderPolicy,
    identity: &EndpointIdentity,
    local_config: &BusinessConfig,
    group: &FixedGroup,
    sender: Subject,
    template: &Envelope,
    addresses: &HashMap<Subject, SocketAddr>,
    bindings: &mut BindingStore,
    store: &S,
    quota: usize,
    now: SystemTime,
    context: &RuntimeContext,
    endpoint_keys: &GroupEndpointKeys,
) -> Result<GroupDispatchResult, GroupError> {
    let targets = group.validate_outgoing_envelope(sender, template)?;
    endpoint_keys.validate_for(group, sender)?;
    let scheduler = context.scheduler();
    let template_for_store = template.clone();
    let targets_for_store = targets.clone();
    let prepare_result = offload_store(store, move |store| {
        store.prepare_group_outbound(sender, &targets_for_store, &template_for_store, quota)
    })
    .await;
    if let Err(GroupError::Storage(error)) = &prepare_result {
        if matches!(error, StorageError::QuotaExceeded) {
            return Err(GroupError::Storage(StorageError::QuotaExceeded));
        }
    }
    let _ = prepare_result?;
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
        let scheduler_for_task = scheduler.clone();
        let endpoint_key = endpoint_keys
            .get(subject)
            .ok_or(GroupError::MissingEndpointKey)?;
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
                        let mut io = ConnectionIo::scheduled(
                            &mut conn,
                            &scheduler_for_task,
                            endpoint_key,
                            task_subject,
                        );
                        match io.send(&Message::Envelope(envelope)).await {
                            Ok(()) => io.receive().await,
                            Err(error) => Err(error),
                        }
                    };
                    let _ = tokio::time::timeout(
                        asend_kernel::config::DEFAULT_CONNECTION_SHUTDOWN_GRACE,
                        conn.shutdown(),
                    )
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
                let subject_copy = *subject;
                let endpoint_copy = *endpoint;
                let message_id_for_store = message_id.clone();
                offload_store(store, move |store| {
                    store.begin_attempt(sender, subject_copy, endpoint_copy, &message_id_for_store)
                })
                .await?;
                match *receipt {
                    Some(Message::Receipt(receipt)) => {
                        let subject_copy = *subject;
                        let endpoint_copy = *endpoint;
                        let receipt_for_store = receipt.clone();
                        match offload_store(store, move |store| {
                            store.apply_receipt(
                                sender,
                                subject_copy,
                                endpoint_copy,
                                endpoint_copy,
                                &receipt_for_store,
                            )
                        })
                        .await
                        {
                            Ok(_) => delivered.push(*subject),
                            Err(_) => failed.push(*subject),
                        }
                    }
                    _ => {
                        let subject_copy = *subject;
                        let endpoint_copy = *endpoint;
                        let message_id_for_store = message_id.clone();
                        let _ = offload_store(store, move |store| {
                            store.mark_unknown(
                                sender,
                                subject_copy,
                                endpoint_copy,
                                &message_id_for_store,
                            )
                        })
                        .await;
                        failed.push(*subject);
                    }
                }
            }
        }
    }

    let mut snapshots = Vec::new();
    for (subject, endpoint) in &targets {
        let subject_copy = *subject;
        let endpoint_copy = *endpoint;
        let message_id_for_store = message_id.clone();
        snapshots.push(
            offload_store(store, move |store| {
                store.delivery(sender, subject_copy, endpoint_copy, &message_id_for_store)
            })
            .await?,
        );
    }
    Ok(GroupDispatchResult {
        delivered,
        offline,
        failed,
        snapshots,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn dispatch_fixed_group<S: MessageStore + Clone + 'static>(
    policy: &ProviderPolicy,
    identity: &EndpointIdentity,
    local_config: &BusinessConfig,
    group: &FixedGroup,
    sender: Subject,
    template: &Envelope,
    addresses: &HashMap<Subject, SocketAddr>,
    bindings: &mut BindingStore,
    store: &S,
    quota: usize,
    now: SystemTime,
    context: &RuntimeContext,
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
        context,
        endpoint_keys,
    )
    .await
}

pub fn persist_group<S: MessageStore>(store: &S, group: &FixedGroup) -> Result<(), GroupError> {
    let members: Vec<(Subject, [u8; 32])> = group
        .sorted_members()
        .into_iter()
        .map(|member| (member.subject, member.endpoint_id))
        .collect();
    store
        .save_group(group.conversation_id(), group.epoch(), &members)
        .map_err(GroupError::Storage)
}

pub fn revoke_group_member<S: MessageStore>(
    store: &S,
    conversation_id: [u8; 16],
    subject: Subject,
) -> Result<bool, GroupError> {
    store
        .revoke_group_member(conversation_id, subject)
        .map_err(GroupError::Storage)
}

pub fn load_fixed_group<S: MessageStore>(
    store: &S,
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
