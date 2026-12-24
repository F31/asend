mod common;
pub use common::TransferTimeouts;
mod receive;
mod send;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use tokio::net::TcpListener;

use crate::business::BusinessConnection;
use crate::connection_io::ConnectionIo;
use crate::files::{
    CommitEcho, FileError, FileManager, FileManifest, ManifestConfirmation, ManifestPolicy,
};
use crate::identity::EndpointIdentity;
use crate::load::LoadControl;
use crate::protocol::Offer;
use crate::storage::Subject;

#[allow(clippy::too_many_arguments)]
pub async fn send_file_transfer(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    send::send_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        revoked,
        TransferTimeouts::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn send_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    send::send_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        revoked,
        TransferTimeouts::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn send_file_transfer_with_timeouts(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    send::send_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        revoked,
        timeouts,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn send_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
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
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    send::send_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        revoked,
        timeouts,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn resume_file_transfer(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    send::resume_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        last_epoch,
        revoked,
        TransferTimeouts::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn resume_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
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
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    send::resume_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        last_epoch,
        revoked,
        TransferTimeouts::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn resume_file_transfer_with_timeouts(
    control: &mut BusinessConnection,
    data_addr: SocketAddr,
    sender_identity: &EndpointIdentity,
    expected_receiver_pin: [u8; 32],
    manifest: &FileManifest,
    source_dir: &Path,
    last_epoch: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    send::resume_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        last_epoch,
        revoked,
        timeouts,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn resume_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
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
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    send::resume_file_transfer_io(
        &mut io,
        data_addr,
        sender_identity,
        expected_receiver_pin,
        manifest,
        source_dir,
        last_epoch,
        revoked,
        timeouts,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer(
    control: &mut BusinessConnection,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferTimeouts::default(),
        (load, load_target),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_from_offer(
    control: &mut BusinessConnection,
    offer: Offer,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    receive::receive_file_transfer_from_offer_io(
        &mut io,
        offer,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferTimeouts::default(),
        (load, load_target),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_scheduled(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferTimeouts::default(),
        (load, load_target),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_with_timeouts(
    control: &mut BusinessConnection,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        timeouts,
        (load, load_target),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_scheduled_with_timeouts(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    timeouts: TransferTimeouts,
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        timeouts,
        (load, load_target),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_with_policy(
    control: &mut BusinessConnection,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    policy: &dyn ManifestPolicy,
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferTimeouts::default(),
        (load, load_target),
        Some(policy),
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_scheduled_with_policy(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    policy: &dyn ManifestPolicy,
    load: Arc<LoadControl>,
    load_target: Subject,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        TransferTimeouts::default(),
        (load, load_target),
        Some(policy),
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_with_confirmation(
    control: &mut BusinessConnection,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    load_target: Subject,
    confirmation: &dyn ManifestConfirmation,
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::direct(control);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        timeouts,
        (load, load_target),
        None,
        Some(confirmation),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn receive_file_transfer_scheduled_with_confirmation(
    control: &mut BusinessConnection,
    scheduler: &crate::scheduler::TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
    data_listener: &TcpListener,
    receiver_identity: &EndpointIdentity,
    expected_sender_pin: Option<[u8; 32]>,
    mgr: &FileManager,
    local: Subject,
    now_ms: u64,
    revoked: &[[u8; 32]],
    load: Arc<LoadControl>,
    load_target: Subject,
    confirmation: &dyn ManifestConfirmation,
    timeouts: TransferTimeouts,
) -> Result<CommitEcho, FileError> {
    let mut io = ConnectionIo::scheduled(control, scheduler, endpoint, target);
    receive::receive_file_transfer_io(
        &mut io,
        data_listener,
        receiver_identity,
        expected_sender_pin,
        mgr,
        local,
        now_ms,
        revoked,
        timeouts,
        (load, load_target),
        None,
        Some(confirmation),
    )
    .await
}
