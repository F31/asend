use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

use asend_kernel::{EndpointIdentity, PairingError, PairingOutcome, PairingSession};

use crate::identity::spki_sha256;

const MAX_PAIR_FRAME: usize = asend_kernel::config::MAX_CONTROL_FRAME_BYTES as usize;

pub struct PairingChannel {
    stream: TlsStream<TcpStream>,
    session: PairingSession,
    peer_pin: [u8; 32],
}

impl PairingChannel {
    pub fn session(&self) -> &PairingSession {
        &self.session
    }

    pub fn remote_pair_code(&self) -> Option<String> {
        self.session.remote_pair_code()
    }

    pub async fn start(&mut self, now: SystemTime) -> Result<(), PairingError> {
        let frame = self.session.local_info_frame(now)?;
        let deadline = self.session.deadline();
        write_frame(&mut self.stream, &frame, deadline).await?;
        let incoming = read_frame(&mut self.stream, deadline).await?;
        self.session
            .on_remote_frame(&incoming, self.peer_pin, now)?;
        Ok(())
    }

    pub async fn confirm(
        &mut self,
        remote_code: Option<&str>,
        decision: u32,
        now: SystemTime,
    ) -> Result<PairingOutcome, PairingError> {
        if decision == 1 {
            let code = remote_code.ok_or(PairingError::RemoteCodeNotVerified)?;
            self.session.verify_remote_code(code, now)?;
        }
        let frame = self.session.local_confirm(decision, now)?;
        let deadline = self.session.deadline();
        write_frame(&mut self.stream, &frame, deadline).await?;
        if decision == 2 {
            return Ok(PairingOutcome::Cancelled);
        }
        let incoming = read_frame(&mut self.stream, deadline).await?;
        self.session
            .on_remote_frame(&incoming, self.peer_pin, now)?;
        Ok(self.session.outcome())
    }
}

fn remaining(deadline: SystemTime) -> Result<Duration, PairingError> {
    match deadline.duration_since(SystemTime::now()) {
        Ok(d) if !d.is_zero() => Ok(d),
        _ => Err(PairingError::Expired),
    }
}

async fn read_frame(
    stream: &mut TlsStream<TcpStream>,
    deadline: SystemTime,
) -> Result<Vec<u8>, PairingError> {
    let wait = remaining(deadline)?;
    let mut prefix = [0u8; 4];
    tokio::time::timeout(wait, stream.read_exact(&mut prefix))
        .await
        .map_err(|_| PairingError::Expired)?
        .map_err(|e| PairingError::Io(e.to_string()))?;
    let len = u32::from_be_bytes(prefix);
    if len == 0 {
        return Err(PairingError::Decode("zero length frame".into()));
    }
    if len as usize > MAX_PAIR_FRAME {
        return Err(PairingError::Decode("frame too large".into()));
    }
    let mut body = vec![0u8; len as usize];
    let wait = remaining(deadline)?;
    tokio::time::timeout(wait, stream.read_exact(&mut body))
        .await
        .map_err(|_| PairingError::Expired)?
        .map_err(|e| PairingError::Io(e.to_string()))?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&prefix);
    frame.extend_from_slice(&body);
    Ok(frame)
}

async fn write_frame(
    stream: &mut TlsStream<TcpStream>,
    frame: &[u8],
    deadline: SystemTime,
) -> Result<(), PairingError> {
    let wait = remaining(deadline)?;
    tokio::time::timeout(wait, stream.write_all(frame))
        .await
        .map_err(|_| PairingError::Expired)?
        .map_err(|e| PairingError::Io(e.to_string()))
}

fn peer_pin_from_tls(stream: &TlsStream<TcpStream>) -> Result<[u8; 32], PairingError> {
    let certs = stream
        .get_ref()
        .1
        .peer_certificates()
        .ok_or(PairingError::Tls("peer certificate required".into()))?;
    let cert = certs
        .first()
        .ok_or(PairingError::Tls("peer certificate missing".into()))?;
    spki_sha256(cert.as_ref()).map_err(|e| PairingError::Tls(e.to_string()))
}

#[allow(clippy::too_many_arguments)]
pub async fn connect_pairing(
    addr: SocketAddr,
    config: Arc<ClientConfig>,
    identity: &EndpointIdentity,
    local_domain_id: [u8; 16],
    local_peer_id: [u8; 16],
    expected_remote_pin: Option<[u8; 32]>,
    deadline: SystemTime,
    now: SystemTime,
) -> Result<PairingChannel, PairingError> {
    let connector = TlsConnector::from(config);
    let wait = remaining(deadline)?;
    let stream = tokio::time::timeout(wait, TcpStream::connect(addr))
        .await
        .map_err(|_| PairingError::Expired)?
        .map_err(|e| PairingError::Io(e.to_string()))?;
    let server_name =
        ServerName::try_from("asend").map_err(|e| PairingError::Tls(e.to_string()))?;
    let wait = remaining(deadline)?;
    let stream = tokio::time::timeout(wait, connector.connect(server_name, stream))
        .await
        .map_err(|_| PairingError::Expired)?
        .map_err(|e| PairingError::Tls(e.to_string()))?;
    let stream = TlsStream::Client(stream);
    let peer_pin = peer_pin_from_tls(&stream)?;
    let session = PairingSession::new(
        local_domain_id,
        local_peer_id,
        identity.endpoint_id(),
        expected_remote_pin,
        deadline,
        now,
    )?;
    Ok(PairingChannel {
        stream,
        session,
        peer_pin,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn accept_pairing(
    listener: &TcpListener,
    config: Arc<ServerConfig>,
    identity: &EndpointIdentity,
    local_domain_id: [u8; 16],
    local_peer_id: [u8; 16],
    expected_remote_pin: Option<[u8; 32]>,
    deadline: SystemTime,
    now: SystemTime,
) -> Result<PairingChannel, PairingError> {
    let acceptor = TlsAcceptor::from(config);
    loop {
        let wait = remaining(deadline)?;
        let (stream, _) = tokio::time::timeout(wait, listener.accept())
            .await
            .map_err(|_| PairingError::Expired)?
            .map_err(|e| PairingError::Io(e.to_string()))?;
        let step = remaining(deadline)?.min(asend_kernel::config::DEFAULT_PAIRING_HANDSHAKE_STEP);
        let stream = match tokio::time::timeout(step, acceptor.accept(stream)).await {
            Ok(Ok(stream)) => TlsStream::Server(stream),
            Ok(Err(_)) | Err(_) => continue,
        };
        let Ok(peer_pin) = peer_pin_from_tls(&stream) else {
            continue;
        };
        let session = PairingSession::new(
            local_domain_id,
            local_peer_id,
            identity.endpoint_id(),
            expected_remote_pin,
            deadline,
            now,
        )?;
        return Ok(PairingChannel {
            stream,
            session,
            peer_pin,
        });
    }
}
