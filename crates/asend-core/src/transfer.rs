mod common;
pub use common::TransferTimeouts;
mod receive;
mod send;

use std::net::SocketAddr;
use std::path::Path;

use crate::business::BusinessConnection;
use crate::connection_io::ConnectionIo;
use crate::runtime::RuntimeContext;
use asend_kernel::EndpointIdentity;
use asend_kernel::Subject;
use asend_kernel::{
    CommitEcho, FileError, FileManifest, ManifestConfirmation, ManifestPolicy, TransferOperations,
};
use asend_protocol::Offer;

#[derive(Default)]
pub struct TransferOptions<'a> {
    pub timeouts: TransferTimeouts,
    pub policy: Option<&'a dyn ManifestPolicy>,
    pub confirmation: Option<&'a dyn ManifestConfirmation>,
}

#[derive(Clone)]
pub struct FileTransferService {
    context: RuntimeContext,
}

impl FileTransferService {
    pub fn new(context: RuntimeContext) -> Self {
        Self { context }
    }

    pub fn context(&self) -> &RuntimeContext {
        &self.context
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send(
        &self,
        control: &mut BusinessConnection,
        endpoint: [u8; 16],
        target: Subject,
        data_addr: SocketAddr,
        sender_identity: &EndpointIdentity,
        expected_receiver_pin: [u8; 32],
        manifest: &FileManifest,
        source_dir: &Path,
        revoked: &[[u8; 32]],
        options: TransferOptions<'_>,
    ) -> Result<CommitEcho, FileError> {
        let scheduler = self.context.scheduler();
        let mut io = ConnectionIo::scheduled(control, &scheduler, endpoint, target);
        send::send_file_transfer_io(
            &mut io,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            revoked,
            options.timeouts,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resume(
        &self,
        control: &mut BusinessConnection,
        endpoint: [u8; 16],
        target: Subject,
        data_addr: SocketAddr,
        sender_identity: &EndpointIdentity,
        expected_receiver_pin: [u8; 32],
        manifest: &FileManifest,
        source_dir: &Path,
        last_epoch: u64,
        revoked: &[[u8; 32]],
        options: TransferOptions<'_>,
    ) -> Result<CommitEcho, FileError> {
        let scheduler = self.context.scheduler();
        let mut io = ConnectionIo::scheduled(control, &scheduler, endpoint, target);
        send::resume_file_transfer_io(
            &mut io,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            last_epoch,
            revoked,
            options.timeouts,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive(
        &self,
        control: &mut BusinessConnection,
        endpoint: [u8; 16],
        target: Subject,
        receiver_identity: &EndpointIdentity,
        expected_sender_pin: Option<[u8; 32]>,
        mgr: &dyn TransferOperations,
        local: Subject,
        now_ms: u64,
        options: TransferOptions<'_>,
    ) -> Result<CommitEcho, FileError> {
        let scheduler = self.context.scheduler();
        let mut io = ConnectionIo::scheduled(control, &scheduler, endpoint, target);
        receive::receive_file_transfer_io(
            &mut io,
            &self.context.data_router(),
            receiver_identity,
            expected_sender_pin,
            mgr,
            local,
            now_ms,
            options.timeouts,
            (self.context.load(), local),
            options.policy,
            options.confirmation,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive_from_offer(
        &self,
        control: &mut BusinessConnection,
        offer: Offer,
        endpoint: [u8; 16],
        target: Subject,
        receiver_identity: &EndpointIdentity,
        expected_sender_pin: Option<[u8; 32]>,
        mgr: &dyn TransferOperations,
        local: Subject,
        now_ms: u64,
        options: TransferOptions<'_>,
    ) -> Result<CommitEcho, FileError> {
        let scheduler = self.context.scheduler();
        let mut io = ConnectionIo::scheduled(control, &scheduler, endpoint, target);
        receive::receive_file_transfer_from_offer_io(
            &mut io,
            offer,
            &self.context.data_router(),
            receiver_identity,
            expected_sender_pin,
            mgr,
            local,
            now_ms,
            options.timeouts,
            (self.context.load(), local),
            options.policy,
            options.confirmation,
        )
        .await
    }
}
