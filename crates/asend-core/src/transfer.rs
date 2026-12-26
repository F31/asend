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
use asend_protocol::{Message, Offer, Resume, Status};

#[derive(Default)]
pub struct TransferOptions<'a> {
    pub timeouts: TransferTimeouts,
    pub policy: Option<&'a dyn ManifestPolicy>,
    pub confirmation: Option<&'a dyn ManifestConfirmation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFileStatus {
    pub state: String,
    pub epoch: u64,
    pub manifest_id: Option<[u8; 32]>,
    pub final_digest: Option<[u8; 32]>,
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
        let mut accepted_epoch = None;
        self.send_observed(
            control,
            endpoint,
            target,
            data_addr,
            sender_identity,
            expected_receiver_pin,
            manifest,
            source_dir,
            revoked,
            options,
            &mut accepted_epoch,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_observed(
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
        accepted_epoch: &mut Option<u64>,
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
            accepted_epoch,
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
        let mut accepted_epoch = None;
        self.resume_observed(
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
            options,
            &mut accepted_epoch,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resume_observed(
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
        accepted_epoch: &mut Option<u64>,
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
            accepted_epoch,
        )
        .await
    }

    pub async fn probe_status(
        &self,
        control: &mut BusinessConnection,
        endpoint: [u8; 16],
        target: Subject,
        transfer_id: [u8; 16],
        timeout: std::time::Duration,
    ) -> Result<RemoteFileStatus, FileError> {
        let scheduler = self.context.scheduler();
        let mut io = ConnectionIo::scheduled(control, &scheduler, endpoint, target);
        io.send(&Message::Status(Status {
            transfer_id: transfer_id.to_vec(),
        }))
        .await?;
        let message = match tokio::time::timeout(timeout, io.receive()).await {
            Ok(result) => result?,
            Err(_) => return Err(FileError::Io("status timeout".into())),
        };
        match message {
            Message::State(state) if state.transfer_id.as_slice() == transfer_id.as_slice() => {
                Ok(RemoteFileStatus {
                    state: state.state,
                    epoch: state.route_epoch,
                    manifest_id: None,
                    final_digest: None,
                })
            }
            Message::Saved(saved) if saved.transfer_id.as_slice() == transfer_id.as_slice() => {
                let manifest_id: [u8; 32] = saved
                    .manifest_id
                    .as_slice()
                    .try_into()
                    .map_err(|_| FileError::InvalidState)?;
                let final_digest: [u8; 32] = saved
                    .final_digest
                    .as_slice()
                    .try_into()
                    .map_err(|_| FileError::InvalidState)?;
                Ok(RemoteFileStatus {
                    state: "SAVED".to_string(),
                    epoch: saved.route_epoch,
                    manifest_id: Some(manifest_id),
                    final_digest: Some(final_digest),
                })
            }
            _ => Err(FileError::InvalidState),
        }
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
    pub async fn resume_existing(
        &self,
        control: &mut BusinessConnection,
        resume: Resume,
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
        receive::resume_file_transfer_from_io(
            &mut io,
            resume,
            &self.context.data_router(),
            receiver_identity,
            expected_sender_pin,
            mgr,
            local,
            now_ms,
            options.timeouts,
            (self.context.load(), local),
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
