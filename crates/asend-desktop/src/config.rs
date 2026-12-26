use std::time::Duration;

use asend_kernel::config::DesktopHttpConfig;

const HTTP: DesktopHttpConfig = DesktopHttpConfig::DEFAULT;

pub(crate) const LEGACY_OPERATION_FILES: [&str; 3] = [
    "desktop-files.json",
    "desktop-send.json",
    "desktop-group.json",
];

pub(crate) const MAX_BODY: usize = HTTP.max_body;

pub(crate) const MAX_HEADERS: usize = HTTP.max_headers;

pub(crate) const MAX_HTTP_CONNECTIONS: usize = HTTP.max_connections;

pub(crate) const MAX_HTTP_IN_FLIGHT_REQUESTS: usize = HTTP.max_in_flight_requests;

pub(crate) const HTTP_REQUEST_TIMEOUT: Duration = HTTP.request_timeout;

pub(crate) const HTTP_DRAIN_TIMEOUT: Duration = HTTP.drain_timeout;
pub(crate) const HTTP_CLOSE_DRAIN_TIMEOUT: Duration = HTTP.close_drain_timeout;

pub(crate) const RUNTIME_STOP_TIMEOUT: Duration = HTTP.runtime_stop_timeout;

pub(crate) const ROUTE_SNAPSHOT: &str = "/api/v1/snapshot";
pub(crate) const ROUTE_PREFERENCES: &str = "/api/v1/preferences";
pub(crate) const ROUTE_RUNTIME: &str = "/api/v1/runtime";
pub(crate) const ROUTE_MEMBERS: &str = "/api/v1/members";
pub(crate) const ROUTE_CONVERSATIONS: &str = "/api/v1/conversations";
pub(crate) const ROUTE_CONVERSATIONS_PREFIX: &str = "/api/v1/conversations/";
pub(crate) const ROUTE_CONVERSATION_MESSAGES_SUFFIX: &str = "/messages";
pub(crate) const ROUTE_CONVERSATION_DRAFT_SUFFIX: &str = "/draft";
pub(crate) const ROUTE_CONVERSATION_TITLE_SUFFIX: &str = "/title";
pub(crate) const ROUTE_INBOX: &str = "/api/v1/inbox";
pub(crate) const ROUTE_INBOX_READ: &str = "/api/v1/inbox/read";
pub(crate) const ROUTE_ASSISTANT: &str = "/api/v1/assistant";
pub(crate) const ROUTE_ASSISTANT_DRAFTS: &str = "/api/v1/assistant/drafts";
pub(crate) const ROUTE_ASSISTANT_DRAFTS_PREFIX: &str = "/api/v1/assistant/drafts/";
pub(crate) const ROUTE_ASSISTANT_DISCARD_SUFFIX: &str = "/discard";
pub(crate) const ROUTE_ASSISTANT_PUBLISH_SUFFIX: &str = "/publish-notice";
pub(crate) const ROUTE_FILES: &str = "/api/v1/files";
pub(crate) const ROUTE_FILES_EVENTS: &str = "/api/v1/files/events";
pub(crate) const ROUTE_FILES_CONVERSATION: &str = "/api/v1/files/conversation";
pub(crate) const ROUTE_FILES_SEND: &str = "/api/v1/files/send";
pub(crate) const ROUTE_FILES_SEND_RESUME: &str = "/api/v1/files/send/resume";
pub(crate) const ROUTE_FILES_PAUSE: &str = "/api/v1/files/pause";
pub(crate) const ROUTE_FILES_RESUME: &str = "/api/v1/files/resume";
pub(crate) const ROUTE_DIRECTORY: &str = "/api/v1/directory";
pub(crate) const ROUTE_RELAY: &str = "/api/v1/relay";
pub(crate) const ROUTE_RELAY_SETTINGS: &str = "/api/v1/relay/settings";
pub(crate) const ROUTE_RELAY_SEND: &str = "/api/v1/relay/send";
pub(crate) const ROUTE_RELAY_CLEAR: &str = "/api/v1/relay/clear";
pub(crate) const ROUTE_RELAY_PREFIX: &str = "/api/v1/relay/";
pub(crate) const ROUTE_RELAY_COPY_SUFFIX: &str = "/copy";
pub(crate) const ROUTE_RELAY_IGNORE_SUFFIX: &str = "/ignore";
pub(crate) const ROUTE_FLOWS: &str = "/api/v1/flows";
pub(crate) const ROUTE_DEVICES: &str = "/api/v1/devices";
pub(crate) const ROUTE_HOSTING: &str = "/api/v1/hosting";
pub(crate) const ROUTE_HOSTING_NODES: &str = "/api/v1/hosting/nodes";
pub(crate) const ROUTE_HOSTING_DEVICE_GRANTS: &str = "/api/v1/hosting/grants/device";
pub(crate) const ROUTE_HOSTING_GROUP_GRANTS: &str = "/api/v1/hosting/grants/group";
pub(crate) const ROUTE_HOSTING_PERMITS: &str = "/api/v1/hosting/permits";
pub(crate) const ROUTE_HOSTING_AUTHORIZE: &str = "/api/v1/hosting/authorize";
pub(crate) const ROUTE_HOSTING_ASSIGNMENTS: &str = "/api/v1/hosting/assignments";
pub(crate) const ROUTE_HOSTING_ASSIGNMENTS_REVOKE: &str = "/api/v1/hosting/assignments/revoke";
pub(crate) const ROUTE_HOSTING_LEASES: &str = "/api/v1/hosting/leases";
pub(crate) const ROUTE_HOSTING_OBJECTS_IMPORT: &str = "/api/v1/hosting/objects/import";
pub(crate) const ROUTE_HOSTING_OBJECTS_SAVE: &str = "/api/v1/hosting/objects/save";
pub(crate) const ROUTE_HOSTING_CONTRIBUTIONS: &str = "/api/v1/hosting/contributions";
pub(crate) const ROUTE_HOSTING_CONTRIBUTIONS_UPLOAD: &str = "/api/v1/hosting/contributions/upload";
pub(crate) const ROUTE_HOSTING_CONTRIBUTIONS_STOP: &str = "/api/v1/hosting/contributions/stop";
pub(crate) const ROUTE_HOSTING_GRANTS_REVOKE: &str = "/api/v1/hosting/grants/revoke";
pub(crate) const ROUTE_HOSTING_CLEANUP: &str = "/api/v1/hosting/cleanup";
pub(crate) const ROUTE_RECOVERY: &str = "/api/v1/recovery";
pub(crate) const ROUTE_NOTICES: &str = "/api/v1/notices";
pub(crate) const ROUTE_NOTICES_PREFIX: &str = "/api/v1/notices/";
pub(crate) const ROUTE_NOTICES_OPERATIONS_PREFIX: &str = "/api/v1/notices/operations/";
pub(crate) const ROUTE_NOTICES_ACK_SUFFIX: &str = "/ack";
pub(crate) const ROUTE_GROUP_SEND: &str = "/api/v1/group/send";
pub(crate) const ROUTE_MESSAGES_SEND: &str = "/api/v1/messages/send";
pub(crate) const ROUTE_CONNECT_SESSION_START: &str = "/api/v1/connect/session/start";
pub(crate) const ROUTE_CONNECT_SESSION_PREFIX: &str = "/api/v1/connect/session/";
pub(crate) const ROUTE_CONFIRM_SUFFIX: &str = "/confirm";
pub(crate) const ROUTE_CONNECT_CANCEL_SUFFIX: &str = "/cancel";
pub(crate) const ROUTE_CONNECT_PREVIEW: &str = "/api/v1/connect/preview";
pub(crate) const ROUTE_CONNECT_INVITE: &str = "/api/v1/connect/invite";
pub(crate) const ROUTE_NEARBY_SCAN: &str = "/api/v1/nearby/scan";
pub(crate) const ROUTE_CONTACTS_PREFIX: &str = "/api/v1/contacts/";
pub(crate) const ROUTE_RUNTIME_START: &str = "/api/v1/runtime/start";
pub(crate) const ROUTE_RUNTIME_STOP: &str = "/api/v1/runtime/stop";
pub(crate) const ROUTE_RUNTIME_TRUST: &str = "/api/v1/runtime/trust";
pub(crate) const ROUTE_RUNTIME_REVOKE: &str = "/api/v1/runtime/revoke";
