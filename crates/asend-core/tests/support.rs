#![allow(dead_code)]
#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use tokio::net::TcpListener;

use asend_core::business::{BusinessConfig, BusinessConnection, ProviderPolicy};
use asend_core::data::DataAcceptor;
use asend_core::group::{
    dispatch_fixed_group, FixedGroup, GroupDispatchResult, GroupEndpointKeys, GroupError,
};
use asend_core::runtime::RuntimeContext;
use asend_core::scheduler::TrafficScheduler;
use asend_core::transfer::{FileTransferService, TransferOptions, TransferTimeouts};
use asend_kernel::BindingStore;
use asend_kernel::EndpointIdentity;
use asend_kernel::LoadControl;
use asend_kernel::Subject;
use asend_kernel::{CommitEcho, FileError, FileManifest, ManifestConfirmation, ManifestPolicy};
use asend_protocol::Envelope;
use asend_store_sqlite::FileManager;
use asend_store_sqlite::MessageStore;

async fn receive_with_scheduler(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    options: TransferOptions<'_>,
    load: Arc<LoadControl>,
) -> Result<CommitEcho, FileError> {
    let context = RuntimeContext::from_load_and_scheduler(load, scheduler.clone());
    let acceptor = DataAcceptor::start(
        data_listener,
        Arc::new(receiver_identity.clone()),
        revoked.to_vec(),
        context.data_router(),
        context.load(),
    );
    let service = FileTransferService::new(context);
    let result = service
        .receive(
            control,
            endpoint,
            target,
            receiver_identity,
            expected_sender_pin,
            mgr,
            local,
            now_ms,
            options,
        )
        .await;
    acceptor.shutdown().await;
    result
}

pub async fn receive_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    _load_target: Subject,
) -> Result<CommitEcho, FileError> {
    receive_with_scheduler(
        control,
        scheduler,
        endpoint,
        target,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferOptions::default(),
        load,
    )
    .await
}

pub async fn receive_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
    load: Arc<LoadControl>,
    _load_target: Subject,
) -> Result<CommitEcho, FileError> {
    receive_with_scheduler(
        control,
        scheduler,
        endpoint,
        target,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferOptions {
            timeouts,
            ..TransferOptions::default()
        },
        load,
    )
    .await
}

pub async fn receive_file_transfer_scheduled_with_policy(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    policy: &dyn ManifestPolicy,
    load: Arc<LoadControl>,
    _load_target: Subject,
) -> Result<CommitEcho, FileError> {
    receive_with_scheduler(
        control,
        scheduler,
        endpoint,
        target,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferOptions {
            policy: Some(policy),
            ..TransferOptions::default()
        },
        load,
    )
    .await
}

pub async fn receive_file_transfer_scheduled_with_confirmation(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    _load_target: Subject,
    confirmation: &dyn ManifestConfirmation,
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    receive_with_scheduler(
        control,
        scheduler,
        endpoint,
        target,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferOptions {
            timeouts,
            confirmation: Some(confirmation),
            ..TransferOptions::default()
        },
        load,
    )
    .await
}

pub async fn send_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let service = FileTransferService::new(RuntimeContext::from_scheduler(scheduler.clone()));
    service
        .send(
            control,
            endpoint,
            target,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            revoked,
            TransferOptions::default(),
        )
        .await
}

pub async fn send_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let service = FileTransferService::new(RuntimeContext::from_scheduler(scheduler.clone()));
    service
        .send(
            control,
            endpoint,
            target,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            revoked,
            TransferOptions {
                timeouts,
                ..TransferOptions::default()
            },
        )
        .await
}

pub async fn resume_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let service = FileTransferService::new(RuntimeContext::from_scheduler(scheduler.clone()));
    service
        .resume(
            control,
            endpoint,
            target,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            last_epoch,
            revoked,
            TransferOptions::default(),
        )
        .await
}

pub async fn resume_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let service = FileTransferService::new(RuntimeContext::from_scheduler(scheduler.clone()));
    service
        .resume(
            control,
            endpoint,
            target,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            last_epoch,
            revoked,
            TransferOptions {
                timeouts,
                ..TransferOptions::default()
            },
        )
        .await
}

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
    let context = RuntimeContext::from_scheduler(scheduler.clone());
    dispatch_fixed_group(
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
        &context,
        endpoint_keys,
    )
    .await
}
