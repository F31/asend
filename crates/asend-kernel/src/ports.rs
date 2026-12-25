use std::sync::Arc;

use asend_protocol::{Envelope, Receipt};

use crate::domain::*;

/// Read-side port for conversation history and inbox queries.
pub trait ConversationQuery: Send + Sync {
    fn list_conversations_page(
        &self,
        filter: ConversationFilter,
        cursor: Option<ConversationCursor>,
        limit: usize,
    ) -> Result<ConversationPage, StorageError>;
    fn conversation_totals(
        &self,
        filter: ConversationFilter,
    ) -> Result<ConversationTotals, StorageError>;
    fn list_conversation_drafts(&self) -> Result<Vec<ConversationDraft>, StorageError>;
    fn conversation(
        &self,
        conversation_id: [u8; 16],
    ) -> Result<Option<ConversationSummary>, StorageError>;
    fn conversation_messages(
        &self,
        conversation_id: [u8; 16],
        before_ms: Option<u64>,
        before_id: Option<[u8; 16]>,
        limit: usize,
    ) -> Result<ConversationMessagePage, StorageError>;
}

/// Write-side port for direct conversation creation, drafts and read state.
pub trait ConversationCommit: Send + Sync {
    fn create_direct_conversation(
        &self,
        local: Subject,
        target: Subject,
        operation_id: &str,
        now_ms: u64,
    ) -> Result<ConversationSummary, StorageError>;
    fn validate_direct_conversation(
        &self,
        conversation_id: [u8; 16],
        local: Subject,
        target: Subject,
    ) -> Result<(), StorageError>;
    fn set_conversation_draft(
        &self,
        conversation_id: [u8; 16],
        text: &str,
        updated_ms: u64,
    ) -> Result<Option<ConversationDraft>, StorageError>;
    fn mark_conversation_read(
        &self,
        conversation_id: [u8; 16],
        message_ids: &[[u8; 16]],
        read_ms: u64,
    ) -> Result<usize, StorageError>;
}

/// Read-side port for delivery snapshots and sanitized summaries.
pub trait DeliveryQuery: Send + Sync {
    fn counts(&self) -> Result<StoreCounts, StorageError>;
    fn sanitized_snapshot(&self) -> Result<Vec<DeliverySnapshot>, StorageError>;
    fn sanitized_messages(&self) -> Result<Vec<MessageSummary>, StorageError>;
    fn delivery(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError>;
    fn delivery_created_ms(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<Option<u64>, StorageError>;
}

/// Commit-side port for durable outbound/inbound delivery state.
pub trait DeliveryCommit: Send + Sync {
    fn prepare_outbound(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        envelope: &Envelope,
        now_ms: u64,
    ) -> Result<DeliverySnapshot, StorageError>;
    fn prepare_group_outbound(
        &self,
        sender: Subject,
        targets: &[(Subject, [u8; 32])],
        template: &Envelope,
        quota: usize,
    ) -> Result<Vec<DeliverySnapshot>, StorageError>;
    fn receive_envelope(
        &self,
        local: Subject,
        origin: Subject,
        local_endpoint: [u8; 32],
        envelope: &Envelope,
        now_ms: u64,
    ) -> Result<ReceiveResult, StorageError>;
    fn begin_attempt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError>;
    fn mark_unknown(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError>;
    fn apply_receipt(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        actual_peer_endpoint: [u8; 32],
        receipt: &Receipt,
    ) -> Result<DeliverySnapshot, StorageError>;
    fn complete_local_write(
        &self,
        sender: Subject,
        target: Subject,
        target_endpoint: [u8; 32],
        message_id: &[u8],
    ) -> Result<DeliverySnapshot, StorageError>;
}

/// Port for fixed group membership persistence.
pub trait GroupRepository: Send + Sync {
    fn save_group(
        &self,
        conversation_id: [u8; 16],
        epoch: u64,
        members: &[(Subject, [u8; 32])],
    ) -> Result<(), StorageError>;
    fn revoke_group_member(
        &self,
        conversation_id: [u8; 16],
        subject: Subject,
    ) -> Result<bool, StorageError>;
    fn list_groups(&self) -> Result<Vec<StoredGroup>, StorageError>;
    fn load_group(&self, conversation_id: [u8; 16]) -> Result<Option<StoredGroup>, StorageError>;
}

/// Aggregate facade used only where a consumer needs the complete message store.
pub trait MessageStore:
    ConversationQuery
    + ConversationCommit
    + DeliveryQuery
    + DeliveryCommit
    + GroupRepository
    + Send
    + Sync
{
}

impl<T> MessageStore for T where
    T: ConversationQuery
        + ConversationCommit
        + DeliveryQuery
        + DeliveryCommit
        + GroupRepository
        + Send
        + Sync
{
}

/// Factory port injected at the composition root to create store handles.
pub trait MessageStoreFactory: Send + Sync {
    fn open(&self) -> Result<Arc<dyn MessageStore>, StorageError>;
    fn open_read_only(&self) -> Result<Arc<dyn MessageStore>, StorageError>;
}

macro_rules! forward_conversation_query {
    ($ty:ty) => {
        impl<T: ConversationQuery + ?Sized> ConversationQuery for $ty {
            fn list_conversations_page(
                &self,
                filter: ConversationFilter,
                cursor: Option<ConversationCursor>,
                limit: usize,
            ) -> Result<ConversationPage, StorageError> {
                (**self).list_conversations_page(filter, cursor, limit)
            }
            fn conversation_totals(
                &self,
                filter: ConversationFilter,
            ) -> Result<ConversationTotals, StorageError> {
                (**self).conversation_totals(filter)
            }
            fn list_conversation_drafts(&self) -> Result<Vec<ConversationDraft>, StorageError> {
                (**self).list_conversation_drafts()
            }
            fn conversation(
                &self,
                conversation_id: [u8; 16],
            ) -> Result<Option<ConversationSummary>, StorageError> {
                (**self).conversation(conversation_id)
            }
            fn conversation_messages(
                &self,
                conversation_id: [u8; 16],
                before_ms: Option<u64>,
                before_id: Option<[u8; 16]>,
                limit: usize,
            ) -> Result<ConversationMessagePage, StorageError> {
                (**self).conversation_messages(conversation_id, before_ms, before_id, limit)
            }
        }
    };
}

macro_rules! forward_conversation_commit {
    ($ty:ty) => {
        impl<T: ConversationCommit + ?Sized> ConversationCommit for $ty {
            fn create_direct_conversation(
                &self,
                local: Subject,
                target: Subject,
                operation_id: &str,
                now_ms: u64,
            ) -> Result<ConversationSummary, StorageError> {
                (**self).create_direct_conversation(local, target, operation_id, now_ms)
            }
            fn validate_direct_conversation(
                &self,
                conversation_id: [u8; 16],
                local: Subject,
                target: Subject,
            ) -> Result<(), StorageError> {
                (**self).validate_direct_conversation(conversation_id, local, target)
            }
            fn set_conversation_draft(
                &self,
                conversation_id: [u8; 16],
                text: &str,
                updated_ms: u64,
            ) -> Result<Option<ConversationDraft>, StorageError> {
                (**self).set_conversation_draft(conversation_id, text, updated_ms)
            }
            fn mark_conversation_read(
                &self,
                conversation_id: [u8; 16],
                message_ids: &[[u8; 16]],
                read_ms: u64,
            ) -> Result<usize, StorageError> {
                (**self).mark_conversation_read(conversation_id, message_ids, read_ms)
            }
        }
    };
}

macro_rules! forward_delivery_query {
    ($ty:ty) => {
        impl<T: DeliveryQuery + ?Sized> DeliveryQuery for $ty {
            fn counts(&self) -> Result<StoreCounts, StorageError> {
                (**self).counts()
            }
            fn sanitized_snapshot(&self) -> Result<Vec<DeliverySnapshot>, StorageError> {
                (**self).sanitized_snapshot()
            }
            fn sanitized_messages(&self) -> Result<Vec<MessageSummary>, StorageError> {
                (**self).sanitized_messages()
            }
            fn delivery(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                message_id: &[u8],
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).delivery(sender, target, target_endpoint, message_id)
            }
            fn delivery_created_ms(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                message_id: &[u8],
            ) -> Result<Option<u64>, StorageError> {
                (**self).delivery_created_ms(sender, target, target_endpoint, message_id)
            }
        }
    };
}

macro_rules! forward_delivery_commit {
    ($ty:ty) => {
        impl<T: DeliveryCommit + ?Sized> DeliveryCommit for $ty {
            fn prepare_outbound(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                envelope: &Envelope,
                now_ms: u64,
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).prepare_outbound(sender, target, target_endpoint, envelope, now_ms)
            }
            fn prepare_group_outbound(
                &self,
                sender: Subject,
                targets: &[(Subject, [u8; 32])],
                template: &Envelope,
                quota: usize,
            ) -> Result<Vec<DeliverySnapshot>, StorageError> {
                (**self).prepare_group_outbound(sender, targets, template, quota)
            }
            fn receive_envelope(
                &self,
                local: Subject,
                origin: Subject,
                local_endpoint: [u8; 32],
                envelope: &Envelope,
                now_ms: u64,
            ) -> Result<ReceiveResult, StorageError> {
                (**self).receive_envelope(local, origin, local_endpoint, envelope, now_ms)
            }
            fn begin_attempt(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                message_id: &[u8],
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).begin_attempt(sender, target, target_endpoint, message_id)
            }
            fn mark_unknown(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                message_id: &[u8],
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).mark_unknown(sender, target, target_endpoint, message_id)
            }
            fn apply_receipt(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                actual_peer_endpoint: [u8; 32],
                receipt: &Receipt,
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).apply_receipt(
                    sender,
                    target,
                    target_endpoint,
                    actual_peer_endpoint,
                    receipt,
                )
            }
            fn complete_local_write(
                &self,
                sender: Subject,
                target: Subject,
                target_endpoint: [u8; 32],
                message_id: &[u8],
            ) -> Result<DeliverySnapshot, StorageError> {
                (**self).complete_local_write(sender, target, target_endpoint, message_id)
            }
        }
    };
}

macro_rules! forward_group_repository {
    ($ty:ty) => {
        impl<T: GroupRepository + ?Sized> GroupRepository for $ty {
            fn save_group(
                &self,
                conversation_id: [u8; 16],
                epoch: u64,
                members: &[(Subject, [u8; 32])],
            ) -> Result<(), StorageError> {
                (**self).save_group(conversation_id, epoch, members)
            }
            fn revoke_group_member(
                &self,
                conversation_id: [u8; 16],
                subject: Subject,
            ) -> Result<bool, StorageError> {
                (**self).revoke_group_member(conversation_id, subject)
            }
            fn list_groups(&self) -> Result<Vec<StoredGroup>, StorageError> {
                (**self).list_groups()
            }
            fn load_group(
                &self,
                conversation_id: [u8; 16],
            ) -> Result<Option<StoredGroup>, StorageError> {
                (**self).load_group(conversation_id)
            }
        }
    };
}

forward_conversation_query!(Arc<T>);
forward_conversation_commit!(Arc<T>);
forward_delivery_query!(Arc<T>);
forward_delivery_commit!(Arc<T>);
forward_group_repository!(Arc<T>);

use std::time::SystemTime;

use crate::authorization::{BindingSnapshot, BindingStore};
use crate::operations::{
    BeginOutcome, NewOperation, OperationError, OperationRecord, OperationStore,
};
use crate::PersistError;

pub trait BindingRepository: Send + Sync {
    fn load(&self) -> Result<BindingSnapshot, PersistError>;
    fn save(&self, expected_revision: u64, store: &BindingStore) -> Result<u64, PersistError>;
    fn revoke(&self, endpoint: [u8; 32]) -> Result<BindingSnapshot, PersistError>;
}

pub struct OperationMutation(Box<dyn FnOnce(&mut OperationRecord) + Send>);

impl OperationMutation {
    pub fn new<F>(mutation: F) -> Self
    where
        F: FnOnce(&mut OperationRecord) + Send + 'static,
    {
        Self(Box::new(mutation))
    }

    pub fn apply(self, record: &mut OperationRecord) {
        (self.0)(record);
    }
}

pub trait OperationPort: Send + Sync {
    fn load(&self) -> Result<OperationStore, OperationError>;
    fn get(&self, operation_id: &str) -> Result<Option<OperationRecord>, OperationError>;
    fn begin(&self, new: NewOperation) -> Result<BeginOutcome, OperationError>;
    fn update(
        &self,
        operation_id: &str,
        expected_version: u64,
        mutation: OperationMutation,
    ) -> Result<OperationRecord, OperationError>;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Sanitized local snapshot exposed to read-only helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSnapshot {
    pub counts: StoreCounts,
    pub deliveries: Vec<DeliverySnapshot>,
}

pub fn read_snapshot(store: &dyn DeliveryQuery) -> Result<NodeSnapshot, StorageError> {
    Ok(NodeSnapshot {
        counts: store.counts()?,
        deliveries: store.sanitized_snapshot()?,
    })
}
