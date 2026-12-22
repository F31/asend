use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

use crate::files::{FileError, FileManager, TransferKey};
use crate::identity::{
    pairing_client_config, pairing_server_config, EndpointIdentity, IdentityError, DATA_ALPN,
};
use crate::load::{Direction, Lifecycle, LoadControl};
use crate::protocol::{
    decode_frame_with_limit, decode_message, encode_message_with_limit, Block, DataMark, Message,
    Open,
};
use crate::storage::Subject;

const MAX_DATA_FRAME: u32 = 4 * 1024 * 1024 + 1024;
const DATA_STEP_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataOutcome {
    Block,
    End,
}

pub struct DataChannel {
    stream: TlsStream<TcpStream>,
    load: Option<Arc<LoadControl>>,
    load_target: Option<Subject>,
}

fn map_identity(e: IdentityError) -> FileError {
    match e {
        IdentityError::FingerprintMismatch => FileError::TicketInvalid,
        other => FileError::Tls(other.to_string()),
    }
}

impl DataChannel {
    pub async fn connect(
        addr: SocketAddr,
        identity: &EndpointIdentity,
        expected_peer_pin: Option<[u8; 32]>,
        revoked: &[[u8; 32]],
    ) -> Result<Self, FileError> {
        let cfg = pairing_client_config(identity, expected_peer_pin, revoked, DATA_ALPN)
            .map_err(map_identity)?;
        let tcp = tokio::time::timeout(DATA_STEP_TIMEOUT, TcpStream::connect(addr))
            .await
            .map_err(|_| FileError::Io("connect timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let connector = TlsConnector::from(cfg);
        let name = rustls::pki_types::ServerName::try_from("asend")
            .map_err(|e| FileError::Tls(e.to_string()))?;
        let tls = tokio::time::timeout(DATA_STEP_TIMEOUT, connector.connect(name, tcp))
            .await
            .map_err(|_| FileError::Io("tls timeout".into()))?
            .map_err(|e| FileError::Tls(e.to_string()))?;
        Ok(Self {
            stream: TlsStream::Client(tls),
            load: None,
            load_target: None,
        })
    }

    pub async fn accept(
        listener: &TcpListener,
        identity: &EndpointIdentity,
        expected_peer_pin: Option<[u8; 32]>,
        revoked: &[[u8; 32]],
    ) -> Result<Self, FileError> {
        let cfg = pairing_server_config(identity, expected_peer_pin, revoked, DATA_ALPN)
            .map_err(map_identity)?;
        let (tcp, _) = tokio::time::timeout(DATA_STEP_TIMEOUT, listener.accept())
            .await
            .map_err(|_| FileError::Io("accept timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let acceptor = TlsAcceptor::from(cfg);
        let tls = tokio::time::timeout(DATA_STEP_TIMEOUT, acceptor.accept(tcp))
            .await
            .map_err(|_| FileError::Io("tls timeout".into()))?
            .map_err(|e| FileError::Tls(e.to_string()))?;
        Ok(Self {
            stream: TlsStream::Server(tls),
            load: None,
            load_target: None,
        })
    }

    pub fn attach_load(&mut self, load: Arc<LoadControl>, target: Subject) {
        self.load = Some(load);
        self.load_target = Some(target);
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), FileError> {
        if !matches!(
            message,
            Message::Open(_) | Message::Block(_) | Message::DataEnd(_)
        ) {
            return Err(FileError::InvalidState);
        }
        let frame = encode_message_with_limit(message, MAX_DATA_FRAME)
            .map_err(|_| FileError::InvalidState)?;
        if let Some(load) = self.load.as_ref() {
            let target = self.load_target.as_ref().ok_or(FileError::InvalidState)?;
            let lifecycle = load.lifecycle();
            if lifecycle == Lifecycle::Stopped
                || (matches!(message, Message::Block(_)) && lifecycle != Lifecycle::Running)
            {
                return Err(FileError::Load(crate::load::LoadError::Busy));
            }
            load.check_write(target)?;
            if let Message::Block(block) = message {
                let guard = load
                    .budget
                    .reserve_file_slot(Direction::Tx, block.data.len())?;
                let result = tokio::time::timeout(DATA_STEP_TIMEOUT, self.stream.write_all(&frame))
                    .await
                    .map_err(|_| FileError::Io("write timeout".into()))
                    .and_then(|r| r.map_err(|e| FileError::Io(e.to_string())));
                drop(guard);
                return result;
            }
        }
        tokio::time::timeout(DATA_STEP_TIMEOUT, self.stream.write_all(&frame))
            .await
            .map_err(|_| FileError::Io("write timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))
    }

    pub async fn receive(&mut self) -> Result<Message, FileError> {
        let mut prefix = [0u8; 4];
        tokio::time::timeout(DATA_STEP_TIMEOUT, self.stream.read_exact(&mut prefix))
            .await
            .map_err(|_| FileError::Io("read timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let len = u32::from_be_bytes(prefix);
        if len == 0 || len > MAX_DATA_FRAME {
            return Err(FileError::InvalidState);
        }
        let mut body = vec![0u8; len as usize];
        tokio::time::timeout(DATA_STEP_TIMEOUT, self.stream.read_exact(&mut body))
            .await
            .map_err(|_| FileError::Io("read timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let mut frame = Vec::with_capacity(4 + body.len());
        frame.extend_from_slice(&prefix);
        frame.extend_from_slice(&body);
        let decoded =
            decode_frame_with_limit(&frame, MAX_DATA_FRAME).map_err(|_| FileError::InvalidState)?;
        let msg = decode_message(&decoded).map_err(|_| FileError::InvalidState)?;
        match msg {
            Message::Open(_) | Message::Block(_) | Message::DataEnd(_) => Ok(msg),
            _ => Err(FileError::InvalidState),
        }
    }

    pub async fn send_open(
        &mut self,
        key: &TransferKey,
        epoch: u64,
        ticket: &[u8; 32],
    ) -> Result<(), FileError> {
        self.send_open_id(key.transfer_id, epoch, ticket).await
    }

    pub async fn send_open_id(
        &mut self,
        transfer_id: [u8; 16],
        epoch: u64,
        ticket: &[u8; 32],
    ) -> Result<(), FileError> {
        self.send(&Message::Open(Open {
            transfer_id: transfer_id.to_vec(),
            route_epoch: epoch,
            ticket: ticket.to_vec(),
        }))
        .await
    }

    pub async fn receive_open(
        &mut self,
        mgr: &FileManager,
        key: &TransferKey,
        now_ms: u64,
    ) -> Result<(), FileError> {
        let msg = self.receive().await?;
        let Message::Open(open) = msg else {
            return Err(FileError::InvalidState);
        };
        if open.transfer_id.as_slice() != key.transfer_id.as_slice() {
            return Err(FileError::InvalidState);
        }
        let ticket: [u8; 32] = open
            .ticket
            .as_slice()
            .try_into()
            .map_err(|_| FileError::TicketInvalid)?;
        mgr.consume_ticket(key, &ticket, open.route_epoch, now_ms)?;
        mgr.open_data(key)?;
        Ok(())
    }

    pub async fn send_block(
        &mut self,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        self.send(&Message::Block(Block {
            file_id,
            offset,
            digest: digest.to_vec(),
            data,
        }))
        .await
    }

    pub async fn send_data_end(&mut self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        self.send(&Message::DataEnd(DataMark {
            transfer_id: key.transfer_id.to_vec(),
            route_epoch: epoch,
        }))
        .await
    }

    pub async fn send_data_end_id(
        &mut self,
        transfer_id: [u8; 16],
        epoch: u64,
    ) -> Result<(), FileError> {
        self.send(&Message::DataEnd(DataMark {
            transfer_id: transfer_id.to_vec(),
            route_epoch: epoch,
        }))
        .await
    }

    pub async fn receive_and_apply(
        &mut self,
        mgr: &FileManager,
        key: &TransferKey,
        epoch: u64,
    ) -> Result<DataOutcome, FileError> {
        let msg = self.receive().await?;
        match msg {
            Message::Block(block) => {
                let digest: [u8; 32] = block
                    .digest
                    .as_slice()
                    .try_into()
                    .map_err(|_| FileError::BadBlock("digest length"))?;
                mgr.write_block(key, block.file_id, block.offset, digest, block.data)?;
                Ok(DataOutcome::Block)
            }
            Message::DataEnd(mark) => {
                if mark.transfer_id.as_slice() != key.transfer_id.as_slice() {
                    return Err(FileError::InvalidState);
                }
                if mark.route_epoch != epoch {
                    return Err(FileError::StaleEpoch);
                }
                mgr.data_end(key, epoch)?;
                Ok(DataOutcome::End)
            }
            _ => Err(FileError::InvalidState),
        }
    }
}
