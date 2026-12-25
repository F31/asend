use std::net::SocketAddr;
use std::time::SystemTime;

use crate::business::{
    connect_business, BusinessConfig, BusinessConnection, BusinessError, ProviderPolicy,
};
use crate::connection_io::ConnectionIo;
use crate::runtime::RuntimeContext;
use asend_kernel::BindingStore;
use asend_kernel::EndpointIdentity;
use asend_kernel::{parse_resource_reference, ResourceReference};
use asend_kernel::{DeliveryCommit, DeliveryState, StorageError, Subject};
use asend_protocol::{Envelope, Message, Receipt};

pub struct SendContext<'a, S: DeliveryCommit> {
    pub addr: SocketAddr,
    pub policy: &'a ProviderPolicy,
    pub identity: &'a EndpointIdentity,
    pub config: &'a BusinessConfig,
    pub peer_pin: [u8; 32],
    pub revoked: &'a [[u8; 32]],
    pub bindings: &'a mut BindingStore,
    pub store: &'a S,
    pub sender: Subject,
    pub target: Subject,
    pub target_endpoint: [u8; 32],
    pub now: SystemTime,
    pub context: &'a RuntimeContext,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendOutcome {
    pub result: Option<u32>,
    pub endpoint_id: [u8; 32],
    pub state: DeliveryState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeSendError {
    Connect(String),
    Send(String),
    Receipt(String),
    Store(String),
}

impl std::fmt::Display for NodeSendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect(m) => write!(f, "connect error: {m}"),
            Self::Send(m) => write!(f, "send error: {m}"),
            Self::Receipt(m) => write!(f, "receipt error: {m}"),
            Self::Store(m) => write!(f, "store error: {m}"),
        }
    }
}

impl std::error::Error for NodeSendError {}

pub async fn send_envelope<S: DeliveryCommit + Clone + 'static>(
    ctx: SendContext<'_, S>,
    envelope: &Envelope,
) -> Result<SendOutcome, NodeSendError> {
    let message_id: [u8; 16] = envelope
        .message_id
        .as_slice()
        .try_into()
        .map_err(|_| NodeSendError::Store("invalid message id".to_string()))?;
    let mut connection = connect_business(
        ctx.addr,
        ctx.policy,
        ctx.identity,
        ctx.config,
        ctx.peer_pin,
        ctx.revoked,
        ctx.bindings,
        ctx.now,
    )
    .await
    .map_err(|error| NodeSendError::Connect(error.to_string()))?;
    let endpoint_key: [u8; 16] = ctx.target_endpoint[..16]
        .try_into()
        .map_err(|_| NodeSendError::Store("invalid endpoint key".to_string()))?;
    let scheduler = ctx.context.scheduler();
    let mut io = ConnectionIo::scheduled(&mut connection, &scheduler, endpoint_key, ctx.target);
    io.send(&Message::Envelope(envelope.clone()))
        .await
        .map_err(|error| NodeSendError::Send(error.to_string()))?;
    if envelope.delivery == 1 {
        let store = ctx.store.clone();
        let sender = ctx.sender;
        let target = ctx.target;
        let endpoint = ctx.target_endpoint;
        let snapshot = tokio::task::spawn_blocking(move || {
            store.complete_local_write(sender, target, endpoint, &message_id)
        })
        .await
        .map_err(|error| NodeSendError::Store(error.to_string()))?
        .map_err(|error| NodeSendError::Store(error.to_string()))?;
        let _ = tokio::time::timeout(
            asend_kernel::config::DEFAULT_CONNECTION_SHUTDOWN_GRACE,
            connection.shutdown(),
        )
        .await;
        return Ok(SendOutcome {
            result: None,
            endpoint_id: ctx.target_endpoint,
            state: snapshot.state,
        });
    }
    let receipt = match io.receive().await {
        Ok(Message::Receipt(receipt)) if receipt.message_id == message_id => receipt,
        Ok(other) => {
            return Err(NodeSendError::Receipt(format!(
                "unexpected {}",
                other.frame_type()
            )))
        }
        Err(error) => return Err(NodeSendError::Receipt(error.to_string())),
    };
    let endpoint_id: [u8; 32] = receipt
        .endpoint_id
        .as_slice()
        .try_into()
        .map_err(|_| NodeSendError::Store("invalid receipt endpoint".to_string()))?;
    let store = ctx.store.clone();
    let sender = ctx.sender;
    let target = ctx.target;
    let endpoint = ctx.target_endpoint;
    let receipt_for_store = receipt.clone();
    let snapshot = tokio::task::spawn_blocking(move || {
        store.apply_receipt(sender, target, endpoint, endpoint, &receipt_for_store)
    })
    .await
    .map_err(|error| NodeSendError::Store(error.to_string()))?
    .map_err(|error| NodeSendError::Store(error.to_string()))?;
    let _ = tokio::time::timeout(
        asend_kernel::config::DEFAULT_CONNECTION_SHUTDOWN_GRACE,
        connection.shutdown(),
    )
    .await;
    Ok(SendOutcome {
        result: Some(receipt.result),
        endpoint_id,
        state: snapshot.state,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeSessionEvent {
    Ping(u32),
    Pong,
    Envelope {
        duplicate: bool,
        count: u64,
        receipt: bool,
        resource_reference: Option<ResourceReference>,
    },
    Rejected {
        kind: &'static str,
        result: u32,
    },
    Unsupported(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeSessionError {
    Envelope(String),
    Connection(String),
}

impl std::fmt::Display for NodeSessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Envelope(message) => write!(f, "envelope error: {message}"),
            Self::Connection(message) => write!(f, "connection error: {message}"),
        }
    }
}

impl std::error::Error for NodeSessionError {}

#[allow(clippy::too_many_arguments)]
pub async fn handle_message<S: DeliveryCommit + Clone + 'static>(
    connection: &mut BusinessConnection,
    message: Message,
    store: &S,
    local: Subject,
    local_endpoint: [u8; 32],
    origin: Subject,
    now_ms: u64,
) -> Result<NodeSessionEvent, NodeSessionError> {
    match message {
        Message::Ping(ping) => Ok(NodeSessionEvent::Ping(ping.nonce)),
        Message::Pong(_) => Ok(NodeSessionEvent::Pong),
        Message::Envelope(envelope) => {
            let resource_reference = parse_resource_reference(&envelope);
            let store = store.clone();
            let envelope_for_store = envelope.clone();
            let stored = tokio::task::spawn_blocking(move || {
                store.receive_envelope(local, origin, local_endpoint, &envelope_for_store, now_ms)
            })
            .await
            .map_err(|error| NodeSessionError::Envelope(error.to_string()))?;
            match stored {
                Ok(result) => {
                    let has_receipt = result.receipt.is_some();
                    if let Some(receipt) = result.receipt {
                        connection
                            .send(&Message::Receipt(receipt))
                            .await
                            .map_err(|error| connection_error(&error))?;
                    }
                    Ok(NodeSessionEvent::Envelope {
                        duplicate: result.duplicate,
                        count: result.message_count,
                        receipt: has_receipt,
                        resource_reference,
                    })
                }
                Err(error) => {
                    let mapped = match error {
                        StorageError::Expired => Some((4, "expired")),
                        StorageError::BadFrame
                        | StorageError::InvalidTarget
                        | StorageError::IdConflict
                        | StorageError::ImmutableTargetViolation
                        | StorageError::QuotaExceeded
                        | StorageError::ClockUntrusted => Some((3, "rejected")),
                        _ => None,
                    };
                    if let Some((result, kind)) = mapped {
                        if envelope.message_id.len() == 16
                            && !envelope.message_id.iter().all(|b| *b == 0)
                        {
                            let receipt = Receipt {
                                message_id: envelope.message_id.clone(),
                                result,
                                endpoint_id: local_endpoint.to_vec(),
                            };
                            connection
                                .send(&Message::Receipt(receipt))
                                .await
                                .map_err(|error| connection_error(&error))?;
                        }
                        Ok(NodeSessionEvent::Rejected { kind, result })
                    } else {
                        Err(NodeSessionError::Envelope(error.to_string()))
                    }
                }
            }
        }
        other => Ok(NodeSessionEvent::Unsupported(other.frame_type())),
    }
}

fn connection_error(error: &BusinessError) -> NodeSessionError {
    NodeSessionError::Connection(error.to_string())
}
