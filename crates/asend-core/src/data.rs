use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

use crate::identity::{pairing_client_config, pairing_server_config, spki_sha256};
use asend_kernel::config::{DATA_READ_CHUNK, DEFAULT_DATA_HANDSHAKE_LIMIT, DEFAULT_DATA_TIMEOUT};
use asend_kernel::Subject;
use asend_kernel::{ConnectionPermit, Direction, Lifecycle, LoadControl, LoadError};
use asend_kernel::{EndpointIdentity, IdentityError, DATA_ALPN};
use asend_kernel::{FileError, TransferKey, TransferOperations};
use asend_protocol::{
    decode_frame_with_limit, decode_message, encode_message_with_limit, Block, DataMark, Message,
    Open, MAX_DATA_FRAME,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataOutcome {
    Block,
    End,
}

type DataStream = TlsStream<TcpStream>;

struct RxFileSlot {
    load: Arc<LoadControl>,
}

impl Drop for RxFileSlot {
    fn drop(&mut self) {
        self.load.budget.release_file_slot(Direction::Rx);
    }
}

pub struct DataReadHalf {
    reader: ReadHalf<DataStream>,
    buffer: Vec<u8>,
    timeout: Duration,
    load: Option<Arc<LoadControl>>,
    load_target: Option<Subject>,
    rx_slot: Option<RxFileSlot>,
    connection_permit: Option<ConnectionPermit>,
}

impl DataReadHalf {
    pub fn attach_load(&mut self, load: Arc<LoadControl>, target: Subject) {
        self.load = Some(load);
        self.load_target = Some(target);
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    fn prepend_frame(&mut self, frame: Vec<u8>) {
        let mut combined = frame;
        combined.extend_from_slice(&self.buffer);
        self.buffer = combined;
    }

    pub async fn receive(&mut self) -> Result<Message, FileError> {
        loop {
            if self.buffer.len() >= 4 {
                let len = u32::from_be_bytes(self.buffer[..4].try_into().expect("prefix"));
                if len == 0 || len > MAX_DATA_FRAME {
                    self.buffer.clear();
                    return Err(FileError::InvalidState);
                }
                let total = 4 + len as usize;
                if self.buffer.len() >= total {
                    let frame: Vec<u8> = self.buffer.drain(..total).collect();
                    let decoded = decode_frame_with_limit(&frame, MAX_DATA_FRAME)
                        .map_err(|_| FileError::InvalidState)?;
                    let msg = decode_message(&decoded).map_err(|_| FileError::InvalidState)?;
                    return match msg {
                        Message::Open(_) | Message::Block(_) | Message::DataEnd(_) => Ok(msg),
                        _ => Err(FileError::InvalidState),
                    };
                }
            }
            let mut chunk = [0u8; DATA_READ_CHUNK];
            let n = tokio::time::timeout(self.timeout, self.reader.read(&mut chunk))
                .await
                .map_err(|_| FileError::Io("read timeout".into()))?
                .map_err(|e| FileError::Io(e.to_string()))?;
            if n == 0 {
                return Err(FileError::Io("connection closed".into()));
            }
            self.buffer.extend_from_slice(&chunk[..n]);
        }
    }

    pub async fn receive_open(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        now_ms: u64,
    ) -> Result<(), FileError> {
        self.receive_open_on(mgr, key, now_ms, [0u8; 32]).await
    }

    pub async fn receive_open_on(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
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
        if let (Some(load), Some(target)) = (&self.load, &self.load_target) {
            if load.lifecycle() == Lifecycle::Stopped {
                return Err(FileError::Load(LoadError::Busy));
            }
            load.check_write(target)?;
            load.budget.try_acquire_file_slot(Direction::Rx, 1)?;
            self.rx_slot = Some(RxFileSlot { load: load.clone() });
        }
        mgr.consume_ticket_on(key, &ticket, open.route_epoch, now_ms, control_id)?;
        mgr.open_data(key)?;
        Ok(())
    }

    pub async fn receive_and_apply(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        epoch: u64,
    ) -> Result<DataOutcome, FileError> {
        self.receive_and_apply_inner(mgr, key, epoch, true).await
    }

    pub async fn receive_and_apply_deferred_end(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        epoch: u64,
    ) -> Result<DataOutcome, FileError> {
        self.receive_and_apply_inner(mgr, key, epoch, false).await
    }

    async fn receive_and_apply_inner(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        epoch: u64,
        finish_end: bool,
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
                if finish_end {
                    mgr.data_end(key, epoch)?;
                }
                Ok(DataOutcome::End)
            }
            _ => Err(FileError::InvalidState),
        }
    }
}

async fn flush_pending_fields(
    writer: &mut WriteHalf<DataStream>,
    timeout: Duration,
    pending: &mut Option<Vec<u8>>,
    offset: &mut usize,
) -> Result<(), FileError> {
    let Some(frame) = pending.take() else {
        *offset = 0;
        return Ok(());
    };
    let mut pos = *offset;
    loop {
        if pos >= frame.len() {
            let result = tokio::time::timeout(timeout, writer.flush()).await;
            match result {
                Ok(Ok(())) => {
                    *offset = 0;
                    return Ok(());
                }
                Ok(Err(e)) => {
                    *pending = Some(frame);
                    *offset = pos;
                    return Err(FileError::Io(e.to_string()));
                }
                Err(_) => {
                    *pending = Some(frame);
                    *offset = pos;
                    return Err(FileError::Io("write timeout".into()));
                }
            }
        }
        let result = tokio::time::timeout(timeout, writer.write(&frame[pos..])).await;
        match result {
            Ok(Ok(0)) => {
                *pending = Some(frame);
                *offset = pos;
                return Err(FileError::Io("write zero".into()));
            }
            Ok(Ok(n)) => pos += n,
            Ok(Err(e)) => {
                *pending = Some(frame);
                *offset = pos;
                return Err(FileError::Io(e.to_string()));
            }
            Err(_) => {
                *pending = Some(frame);
                *offset = pos;
                return Err(FileError::Io("write timeout".into()));
            }
        }
    }
}

async fn write_resumable(
    writer: &mut WriteHalf<DataStream>,
    timeout: Duration,
    pending: &mut Option<Vec<u8>>,
    offset: &mut usize,
    frame: Vec<u8>,
) -> Result<(), FileError> {
    if pending.as_ref().is_some_and(|existing| *existing == frame) {
        return flush_pending_fields(writer, timeout, pending, offset).await;
    }
    flush_pending_fields(writer, timeout, pending, offset).await?;
    *pending = Some(frame);
    *offset = 0;
    flush_pending_fields(writer, timeout, pending, offset).await
}

pub struct DataWriteHalf {
    writer: WriteHalf<DataStream>,
    load: Option<Arc<LoadControl>>,
    load_target: Option<Subject>,
    timeout: Duration,
    pending: Option<Vec<u8>>,
    pending_offset: usize,
}

impl DataWriteHalf {
    pub fn attach_load(&mut self, load: Arc<LoadControl>, target: Subject) {
        self.load = Some(load);
        self.load_target = Some(target);
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub fn has_pending_write(&self) -> bool {
        self.pending.is_some()
    }

    pub async fn flush_pending(&mut self) -> Result<(), FileError> {
        flush_pending_fields(
            &mut self.writer,
            self.timeout,
            &mut self.pending,
            &mut self.pending_offset,
        )
        .await
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), FileError> {
        if !matches!(
            message,
            Message::Open(_) | Message::Block(_) | Message::DataEnd(_)
        ) {
            return Err(FileError::InvalidState);
        }
        let block_len = match message {
            Message::Block(block) => Some(block.data.len()),
            _ => None,
        };
        let frame = encode_message_with_limit(message, MAX_DATA_FRAME)
            .map_err(|_| FileError::InvalidState)?;
        let guard = if let Some(load) = self.load.as_ref() {
            let target = self.load_target.as_ref().ok_or(FileError::InvalidState)?;
            let lifecycle = load.lifecycle();
            if lifecycle == Lifecycle::Stopped
                || (block_len.is_some() && lifecycle != Lifecycle::Running)
            {
                return Err(FileError::Load(asend_kernel::LoadError::Busy));
            }
            load.check_write(target)?;
            match block_len {
                Some(len) => Some(load.budget.reserve_file_slot(Direction::Tx, len)?),
                None => None,
            }
        } else {
            None
        };
        let result = write_resumable(
            &mut self.writer,
            self.timeout,
            &mut self.pending,
            &mut self.pending_offset,
            frame,
        )
        .await;
        drop(guard);
        result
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
        self.send_data_end_id(key.transfer_id, epoch).await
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
}

fn map_identity(e: IdentityError) -> FileError {
    match e {
        IdentityError::FingerprintMismatch => FileError::TicketInvalid,
        other => FileError::Tls(other.to_string()),
    }
}

fn from_stream(stream: DataStream) -> DataChannel {
    let (reader, writer) = tokio::io::split(stream);
    DataChannel {
        read: DataReadHalf {
            reader,
            buffer: Vec::new(),
            timeout: DEFAULT_DATA_TIMEOUT,
            load: None,
            load_target: None,
            rx_slot: None,
            connection_permit: None,
        },
        write: DataWriteHalf {
            writer,
            load: None,
            load_target: None,
            timeout: DEFAULT_DATA_TIMEOUT,
            pending: None,
            pending_offset: 0,
        },
    }
}

#[derive(Clone)]
pub struct DataRouter {
    inner: Arc<std::sync::Mutex<RouterInner>>,
}

struct RouterInner {
    next_id: u64,
    routes: Vec<RouteEntry>,
}

struct RouteEntry {
    id: u64,
    transfer_id: [u8; 16],
    expected_peer: Option<[u8; 32]>,
    sender: mpsc::Sender<Result<DataChannel, FileError>>,
}

impl Default for DataRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl DataRouter {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(std::sync::Mutex::new(RouterInner {
                next_id: 1,
                routes: Vec::new(),
            })),
        }
    }

    pub fn register(&self, transfer_id: [u8; 16], expected_peer: Option<[u8; 32]>) -> DataRoute {
        let (sender, receiver) = mpsc::channel(1);
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = inner.next_id;
        inner.next_id += 1;
        inner.routes.push(RouteEntry {
            id,
            transfer_id,
            expected_peer,
            sender,
        });
        DataRoute {
            router: self.clone(),
            id,
            receiver,
        }
    }

    fn dispatch(&self, transfer_id: [u8; 16], peer_pin: [u8; 32], channel: DataChannel) -> bool {
        let sender = {
            let inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(index) = inner.routes.iter().position(|route| {
                route.transfer_id == transfer_id
                    && route
                        .expected_peer
                        .is_none_or(|expected| expected == peer_pin)
            }) else {
                return false;
            };
            inner.routes[index].sender.clone()
        };
        sender.try_send(Ok(channel)).is_ok()
    }

    fn unregister(&self, id: u64) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.routes.retain(|route| route.id != id);
    }

    pub fn pending_routes(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .routes
            .len()
    }
}

pub struct DataRoute {
    router: DataRouter,
    id: u64,
    receiver: mpsc::Receiver<Result<DataChannel, FileError>>,
}

impl DataRoute {
    pub async fn next(&mut self) -> Option<Result<DataChannel, FileError>> {
        self.receiver.recv().await
    }
}

impl Drop for DataRoute {
    fn drop(&mut self) {
        self.router.unregister(self.id);
    }
}

pub struct DataAcceptor {
    stop: watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
}

impl DataAcceptor {
    pub fn start(
        listener: TcpListener,
        identity: Arc<EndpointIdentity>,
        revoked: Vec<[u8; 32]>,
        router: DataRouter,
        load: Arc<LoadControl>,
    ) -> Self {
        let (stop, mut stop_rx) = watch::channel(false);
        let handle = tokio::spawn(async move {
            let mut tasks: JoinSet<()> = JoinSet::new();
            loop {
                while tasks.try_join_next().is_some() {}
                tokio::select! {
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                    }
                    result = listener.accept() => {
                        let (stream, _) = match result {
                            Ok(value) => value,
                            Err(_) => continue,
                        };
                        if tasks.len() >= DEFAULT_DATA_HANDSHAKE_LIMIT {
                            drop(stream);
                            continue;
                        }
                        let identity = Arc::clone(&identity);
                        let revoked = revoked.clone();
                        let router = router.clone();
                        let load = load.clone();
                        tasks.spawn(async move {
                            let Ok(permit) = load.try_acquire_connection() else {
                                return;
                            };
                            let Ok((mut channel, peer_pin)) =
                                DataChannel::accept_tcp(stream, identity.as_ref(), &revoked).await
                            else {
                                return;
                            };
                            channel.attach_connection_permit(permit);
                            let Ok(Message::Open(open)) = channel.receive().await else {
                                return;
                            };
                            let Ok(transfer_id) = <[u8; 16]>::try_from(open.transfer_id.as_slice())
                            else {
                                return;
                            };
                            let Ok(frame) = encode_message_with_limit(
                                &Message::Open(open),
                                MAX_DATA_FRAME,
                            ) else {
                                return;
                            };
                            channel.prepend_frame(frame);
                            let _ = router.dispatch(transfer_id, peer_pin, channel);
                        });
                    }
                }
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        });
        Self { stop, handle }
    }

    pub async fn shutdown(self) {
        let _ = self.stop.send(true);
        let _ = self.handle.await;
    }
}

pub struct DataChannel {
    read: DataReadHalf,
    write: DataWriteHalf,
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
        let tcp = tokio::time::timeout(DEFAULT_DATA_TIMEOUT, TcpStream::connect(addr))
            .await
            .map_err(|_| FileError::Io("connect timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let connector = TlsConnector::from(cfg);
        let name = rustls::pki_types::ServerName::try_from("asend")
            .map_err(|e| FileError::Tls(e.to_string()))?;
        let tls = tokio::time::timeout(DEFAULT_DATA_TIMEOUT, connector.connect(name, tcp))
            .await
            .map_err(|_| FileError::Io("tls timeout".into()))?
            .map_err(|e| FileError::Tls(e.to_string()))?;
        Ok(from_stream(TlsStream::Client(tls)))
    }

    pub async fn accept(
        listener: &TcpListener,
        identity: &EndpointIdentity,
        expected_peer_pin: Option<[u8; 32]>,
        revoked: &[[u8; 32]],
    ) -> Result<Self, FileError> {
        let cfg = pairing_server_config(identity, expected_peer_pin, revoked, DATA_ALPN)
            .map_err(map_identity)?;
        let (tcp, _) = tokio::time::timeout(DEFAULT_DATA_TIMEOUT, listener.accept())
            .await
            .map_err(|_| FileError::Io("accept timeout".into()))?
            .map_err(|e| FileError::Io(e.to_string()))?;
        let acceptor = TlsAcceptor::from(cfg);
        let tls = tokio::time::timeout(DEFAULT_DATA_TIMEOUT, acceptor.accept(tcp))
            .await
            .map_err(|_| FileError::Io("tls timeout".into()))?
            .map_err(|e| FileError::Tls(e.to_string()))?;
        Ok(from_stream(TlsStream::Server(tls)))
    }

    fn prepend_frame(&mut self, frame: Vec<u8>) {
        self.read.prepend_frame(frame);
    }

    fn attach_connection_permit(&mut self, permit: ConnectionPermit) {
        self.read.connection_permit = Some(permit);
    }

    pub async fn accept_tcp(
        tcp: TcpStream,
        identity: &EndpointIdentity,
        revoked: &[[u8; 32]],
    ) -> Result<(Self, [u8; 32]), FileError> {
        let cfg =
            pairing_server_config(identity, None, revoked, DATA_ALPN).map_err(map_identity)?;
        let acceptor = TlsAcceptor::from(cfg);
        let tls = tokio::time::timeout(DEFAULT_DATA_TIMEOUT, acceptor.accept(tcp))
            .await
            .map_err(|_| FileError::Io("tls timeout".into()))?
            .map_err(|e| FileError::Tls(e.to_string()))?;
        let cert = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|certs| certs.first())
            .ok_or(FileError::Tls("missing peer certificate".into()))?;
        let peer_pin = spki_sha256(cert.as_ref()).map_err(|e| FileError::Tls(e.to_string()))?;
        Ok((from_stream(TlsStream::Server(tls)), peer_pin))
    }

    pub fn into_split(self) -> (DataReadHalf, DataWriteHalf) {
        (self.read, self.write)
    }

    pub fn attach_load(&mut self, load: Arc<LoadControl>, target: Subject) {
        self.read.attach_load(load.clone(), target);
        self.write.attach_load(load, target);
    }

    pub fn set_read_timeout(&mut self, timeout: Duration) {
        self.read.set_timeout(timeout);
    }

    pub fn set_write_timeout(&mut self, timeout: Duration) {
        self.write.set_timeout(timeout);
    }

    pub fn has_pending_write(&self) -> bool {
        self.write.has_pending_write()
    }

    pub async fn flush_pending(&mut self) -> Result<(), FileError> {
        self.write.flush_pending().await
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), FileError> {
        self.write.send(message).await
    }

    pub async fn receive(&mut self) -> Result<Message, FileError> {
        self.read.receive().await
    }

    pub async fn send_open(
        &mut self,
        key: &TransferKey,
        epoch: u64,
        ticket: &[u8; 32],
    ) -> Result<(), FileError> {
        self.write.send_open(key, epoch, ticket).await
    }

    pub async fn send_open_id(
        &mut self,
        transfer_id: [u8; 16],
        epoch: u64,
        ticket: &[u8; 32],
    ) -> Result<(), FileError> {
        self.write.send_open_id(transfer_id, epoch, ticket).await
    }

    pub async fn receive_open(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        now_ms: u64,
    ) -> Result<(), FileError> {
        self.read.receive_open(mgr, key, now_ms).await
    }

    pub async fn receive_open_on(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        now_ms: u64,
        control_id: [u8; 32],
    ) -> Result<(), FileError> {
        self.read
            .receive_open_on(mgr, key, now_ms, control_id)
            .await
    }

    pub async fn send_block(
        &mut self,
        file_id: u32,
        offset: u64,
        digest: [u8; 32],
        data: Vec<u8>,
    ) -> Result<(), FileError> {
        self.write.send_block(file_id, offset, digest, data).await
    }

    pub async fn send_data_end(&mut self, key: &TransferKey, epoch: u64) -> Result<(), FileError> {
        self.write.send_data_end(key, epoch).await
    }

    pub async fn send_data_end_id(
        &mut self,
        transfer_id: [u8; 16],
        epoch: u64,
    ) -> Result<(), FileError> {
        self.write.send_data_end_id(transfer_id, epoch).await
    }

    pub async fn receive_and_apply(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        epoch: u64,
    ) -> Result<DataOutcome, FileError> {
        self.read.receive_and_apply(mgr, key, epoch).await
    }

    pub async fn receive_and_apply_deferred_end(
        &mut self,
        mgr: &dyn TransferOperations,
        key: &TransferKey,
        epoch: u64,
    ) -> Result<DataOutcome, FileError> {
        self.read
            .receive_and_apply_deferred_end(mgr, key, epoch)
            .await
    }
}
