use super::{AppError, AppResult, AppService};
use asend_kernel::{
    read_snapshot, ConversationCommit, ConversationCursor, ConversationDraft, ConversationFilter,
    ConversationMessagePage, ConversationPage, ConversationQuery, ConversationSummary,
    ConversationTotals, GroupRepository, NodeSnapshot, StorageError, StoredGroup, Subject,
};

pub type ConversationPageResult = (ConversationPage, ConversationTotals);

impl AppService {
    pub fn snapshot(&self) -> AppResult<NodeSnapshot> {
        let store = self.message_store_read_only()?;
        read_snapshot(store.as_ref()).map_err(AppError::from_storage)
    }

    pub fn list_groups(&self) -> AppResult<Vec<StoredGroup>> {
        let store = self.message_store_read_only()?;
        store.list_groups().map_err(AppError::from_storage)
    }

    pub fn load_group(&self, conversation_id: [u8; 16]) -> AppResult<Option<StoredGroup>> {
        let store = self.message_store_read_only()?;
        store
            .load_group(conversation_id)
            .map_err(AppError::from_storage)
    }

    pub fn save_group(
        &self,
        conversation_id: [u8; 16],
        epoch: u64,
        members: &[(Subject, [u8; 32])],
    ) -> AppResult<()> {
        let store = self.message_store()?;
        store
            .save_group(conversation_id, epoch, members)
            .map_err(AppError::from_storage)
    }

    pub fn revoke_group_member(
        &self,
        conversation_id: [u8; 16],
        subject: Subject,
    ) -> AppResult<bool> {
        let store = self.message_store()?;
        store
            .revoke_group_member(conversation_id, subject)
            .map_err(AppError::from_storage)
    }

    pub fn conversation_page(
        &self,
        filter: ConversationFilter,
        cursor: Option<ConversationCursor>,
        limit: usize,
    ) -> AppResult<ConversationPageResult> {
        let store = self.message_store_read_only()?;
        let page = store
            .list_conversations_page(filter, cursor, limit)
            .map_err(storage_mapping)?;
        let totals = store.conversation_totals(filter).map_err(storage_mapping)?;
        Ok((page, totals))
    }

    pub fn conversation_drafts(&self) -> AppResult<Vec<ConversationDraft>> {
        let store = self.message_store_read_only()?;
        store.list_conversation_drafts().map_err(storage_mapping)
    }

    pub fn conversation(
        &self,
        conversation_id: [u8; 16],
    ) -> AppResult<Option<ConversationSummary>> {
        let store = self.message_store_read_only()?;
        store.conversation(conversation_id).map_err(storage_mapping)
    }

    pub fn conversation_messages(
        &self,
        conversation_id: [u8; 16],
        before_ms: Option<u64>,
        before_id: Option<[u8; 16]>,
        limit: usize,
    ) -> AppResult<ConversationMessagePage> {
        let store = self.message_store_read_only()?;
        store
            .conversation_messages(conversation_id, before_ms, before_id, limit)
            .map_err(|error| match error {
                StorageError::ConversationNotFound => {
                    AppError::not_found("CONVERSATION_NOT_FOUND", error.to_string())
                }
                other => AppError::invalid("INVALID_CONVERSATION", other.to_string()),
            })
    }

    pub fn set_conversation_draft(
        &self,
        conversation_id: [u8; 16],
        text: &str,
    ) -> AppResult<Option<ConversationDraft>> {
        let store = self.message_store()?;
        store
            .set_conversation_draft(conversation_id, text, self.now_ms())
            .map_err(|error| match error {
                StorageError::ConversationNotFound => {
                    AppError::not_found("CONVERSATION_NOT_FOUND", error.to_string())
                }
                StorageError::QuotaExceeded => {
                    AppError::invalid("INVALID_DRAFT", "draft text must be <=4096 bytes")
                }
                other => AppError::from_storage(other),
            })
    }

    pub fn mark_conversation_read(
        &self,
        conversation_id: [u8; 16],
        message_ids: &[[u8; 16]],
    ) -> AppResult<()> {
        let store = self.message_store()?;
        store
            .mark_conversation_read(conversation_id, message_ids, self.now_ms())
            .map(|_| ())
            .map_err(|error| match error {
                StorageError::ConversationNotFound => {
                    AppError::invalid("INVALID_INBOX", "message_id is not in this conversation")
                }
                other => AppError::invalid("INVALID_INBOX", other.to_string()),
            })
    }
}

fn storage_mapping(error: StorageError) -> AppError {
    AppError::from_storage(error)
}
