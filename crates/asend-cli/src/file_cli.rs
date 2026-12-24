use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::net::UdpSocket;

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::discovery::{DiscoveryPacket, DiscoveryResponder, PacketKind};
use asend_core::files::{FileManager, FileManifest, ManifestEntry};
use asend_core::identity::load_or_generate_in_dir;
use asend_core::load::LoadControl;
use asend_core::pairing::BindingStore;
use asend_core::storage::Subject;
use asend_core::transfer::{receive_file_transfer, send_file_transfer};

use super::{hex, local_id, parse_hex, parse_trust, TrustedPeer};

const CAPS: [&str; 4] = ["durable_receipt", "envelope", "file_v1", "route_epoch"];

struct SendFileArgs {
    data_dir: PathBuf,
    addr: Option<SocketAddr>,
    data_addr: Option<SocketAddr>,
    discover: Option<SocketAddr>,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: Option<FileTrust>,
    file: PathBuf,
    transfer_id: Option<[u8; 16]>,
}

struct ReceiveFileArgs {
    data_dir: PathBuf,
    control_listen: SocketAddr,
    data_listen: SocketAddr,
    discover: Option<SocketAddr>,
    alias: Option<String>,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: Option<FileTrust>,
}

#[derive(Debug, Clone)]
enum FileTrust {
    Explicit(TrustedPeer),
    Saved { domain: [u8; 16], peer: [u8; 16] },
}

fn parse_file_trust(value: &str) -> Result<FileTrust, String> {
    let parts: Vec<&str> = value.split(':').collect();
    match parts.as_slice() {
        [domain, peer] => Ok(FileTrust::Saved {
            domain: parse_hex::<16>(domain).ok_or_else(|| "invalid --trust".to_string())?,
            peer: parse_hex::<16>(peer).ok_or_else(|| "invalid --trust".to_string())?,
        }),
        _ => Ok(FileTrust::Explicit(parse_trust(value)?)),
    }
}

fn bindings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("bindings.json")
}

fn load_file_bindings(data_dir: &Path) -> Result<BindingStore, String> {
    let path = bindings_path(data_dir);
    if !path.exists() {
        return Ok(BindingStore::new());
    }
    BindingStore::load(&path).map_err(|error| error.to_string())
}

fn resolve_file_trust(
    data_dir: &Path,
    trust: Option<&FileTrust>,
    now: SystemTime,
) -> Result<TrustedPeer, String> {
    match trust {
        Some(FileTrust::Explicit(peer)) => Ok(peer.clone()),
        Some(FileTrust::Saved { domain, peer }) => {
            let bindings = load_file_bindings(data_dir)?;
            let matches: Vec<_> = bindings
                .entries(now)
                .into_iter()
                .filter(|entry| {
                    entry.domain_id == *domain && entry.peer_id == *peer && !entry.expired
                })
                .collect();
            match matches.as_slice() {
                [] => Err(
                    "no saved trusted binding for peer; pass --trust DOMAIN:PEER:ENDPOINT"
                        .to_string(),
                ),
                [entry] => Ok(TrustedPeer {
                    domain: entry.domain_id,
                    peer: entry.peer_id,
                    endpoint: entry.endpoint_id,
                }),
                _ => Err(
                    "multiple saved endpoints for peer; pass explicit --trust DOMAIN:PEER:ENDPOINT"
                        .to_string(),
                ),
            }
        }
        None => {
            let bindings = load_file_bindings(data_dir)?;
            let matches: Vec<_> = bindings
                .entries(now)
                .into_iter()
                .filter(|entry| !entry.expired)
                .collect();
            match matches.as_slice() {
                [] => {
                    Err("no saved trusted binding; pass --trust DOMAIN:PEER:ENDPOINT".to_string())
                }
                [entry] => Ok(TrustedPeer {
                    domain: entry.domain_id,
                    peer: entry.peer_id,
                    endpoint: entry.endpoint_id,
                }),
                _ => Err(
                    "multiple saved trusted bindings; pass --trust DOMAIN:PEER[:ENDPOINT]"
                        .to_string(),
                ),
            }
        }
    }
}

fn remember_peer(
    data_dir: &Path,
    bindings: &mut BindingStore,
    peer: &TrustedPeer,
    now: SystemTime,
) -> Result<(), String> {
    bindings
        .activate_after_agree(peer.endpoint, now, true)
        .map_err(|error| error.to_string())?;
    bindings
        .save(&bindings_path(data_dir))
        .map_err(|error| error.to_string())
}

pub async fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("send-file") => match parse_send_file_args(&args[1..]) {
            Ok(args) => match run_send_file(args).await {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(error) => {
                    eprintln!("asend-send-file failed: {error}");
                    1
                }
            },
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli send-file --data-dir DIR ( --addr ADDR --data-addr ADDR | --discover UDP_ADDR ) --domain HEX --peer HEX [--trust DOMAIN:PEER[:ENDPOINT]] --file PATH [--transfer-id HEX]");
                2
            }
        },
        Some("discover") => {
            let mut target = None;
            let mut index = 1;
            while index < args.len() {
                let flag = args[index].as_str();
                let value = match next_value(args, &mut index, flag) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("{error}");
                        return 2;
                    }
                };
                if flag == "--addr" {
                    match parse_addr(value, "--addr") {
                        Ok(addr) => target = Some(addr),
                        Err(error) => {
                            eprintln!("{error}");
                            return 2;
                        }
                    }
                } else {
                    eprintln!("invalid discover flag: {flag}");
                    eprintln!("usage: asend-cli discover --addr UDP_ADDR");
                    return 2;
                }
            }
            let Some(target) = target else {
                eprintln!("missing --addr");
                eprintln!("usage: asend-cli discover --addr UDP_ADDR");
                return 2;
            };
            match probe_nearby(target).await {
                Ok(candidates) if candidates.is_empty() => {
                    eprintln!("no nearby receiver responded");
                    1
                }
                Ok(candidates) => {
                    for candidate in candidates {
                        println!(
                            "nearby addr={} alias={} instance={}",
                            candidate.addr,
                            candidate.alias.as_deref().unwrap_or("-"),
                            hex(&candidate.instance_hint)
                        );
                    }
                    0
                }
                Err(error) => {
                    eprintln!("asend-discover failed: {error}");
                    1
                }
            }
        }
        Some("receive-file") => match parse_receive_file_args(&args[1..]) {
            Ok(args) => match run_receive_file(args).await {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(error) => {
                    eprintln!("asend-receive-file failed: {error}");
                    1
                }
            },
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli receive-file --data-dir DIR --control-listen ADDR --data-listen ADDR [--discover UDP_ADDR --alias NAME] --domain HEX --peer HEX [--trust DOMAIN:PEER[:ENDPOINT]]");
                2
            }
        },
        _ => {
            eprintln!("usage: asend-cli send-file|receive-file|discover");
            2
        }
    }
}

fn now() -> SystemTime {
    SystemTime::now()
}

fn now_ms() -> u64 {
    now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn next_value<'a>(args: &'a [String], index: &mut usize, flag: &str) -> Result<&'a str, String> {
    let value = args
        .get(*index + 1)
        .ok_or_else(|| format!("missing value for {flag}"))?;
    *index += 2;
    Ok(value)
}

fn parse_addr(value: &str, flag: &str) -> Result<SocketAddr, String> {
    value
        .parse::<SocketAddr>()
        .map_err(|_| format!("invalid {flag}"))
}

fn parse_hex_arg<const N: usize>(value: &str, flag: &str) -> Result<[u8; N], String> {
    parse_hex::<N>(value).ok_or_else(|| format!("invalid {flag}"))
}

fn parse_send_file_args(args: &[String]) -> Result<SendFileArgs, String> {
    let mut data_dir = None;
    let mut addr = None;
    let mut data_addr = None;
    let mut discover = None;
    let mut domain = None;
    let mut peer = None;
    let mut trust = None;
    let mut file = None;
    let mut transfer_id = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = next_value(args, &mut index, flag)?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--addr" => addr = Some(parse_addr(value, "--addr")?),
            "--data-addr" => data_addr = Some(parse_addr(value, "--data-addr")?),
            "--discover" => discover = Some(parse_addr(value, "--discover")?),
            "--domain" => domain = Some(parse_hex_arg::<16>(value, "--domain")?),
            "--peer" => peer = Some(parse_hex_arg::<16>(value, "--peer")?),
            "--trust" => {
                if trust.is_some() {
                    return Err("duplicate --trust".to_string());
                }
                trust = Some(parse_file_trust(value)?);
            }
            "--file" if !value.is_empty() => file = Some(PathBuf::from(value)),
            "--transfer-id" => transfer_id = Some(parse_hex_arg::<16>(value, "--transfer-id")?),
            _ => return Err(format!("invalid send-file flag: {flag}")),
        }
    }
    if discover.is_some() && (addr.is_some() || data_addr.is_some()) {
        return Err("--discover cannot be combined with --addr/--data-addr".to_string());
    }
    if discover.is_none() && (addr.is_none() || data_addr.is_none()) {
        return Err("missing --addr/--data-addr or --discover".to_string());
    }
    Ok(SendFileArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        addr,
        data_addr,
        discover,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust,
        file: file.ok_or_else(|| "missing --file".to_string())?,
        transfer_id,
    })
}

fn parse_receive_file_args(args: &[String]) -> Result<ReceiveFileArgs, String> {
    let mut data_dir = None;
    let mut control_listen = None;
    let mut data_listen = None;
    let mut discover = None;
    let mut alias = None;
    let mut domain = None;
    let mut peer = None;
    let mut trust = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = next_value(args, &mut index, flag)?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--control-listen" => control_listen = Some(parse_addr(value, "--control-listen")?),
            "--data-listen" => data_listen = Some(parse_addr(value, "--data-listen")?),
            "--discover" => discover = Some(parse_addr(value, "--discover")?),
            "--alias" if !value.is_empty() => alias = Some(value.to_string()),
            "--domain" => domain = Some(parse_hex_arg::<16>(value, "--domain")?),
            "--peer" => peer = Some(parse_hex_arg::<16>(value, "--peer")?),
            "--trust" => {
                if trust.is_some() {
                    return Err("duplicate --trust".to_string());
                }
                trust = Some(parse_file_trust(value)?);
            }
            _ => return Err(format!("invalid receive-file flag: {flag}")),
        }
    }
    let control_listen = control_listen.ok_or_else(|| "missing --control-listen".to_string())?;
    let data_listen = data_listen.ok_or_else(|| "missing --data-listen".to_string())?;
    if discover.is_some()
        && (control_listen.port() == 0 || data_listen.port() != control_listen.port() + 1)
    {
        return Err(
            "discover mode requires fixed control port and data port = control port + 1"
                .to_string(),
        );
    }
    Ok(ReceiveFileArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        control_listen,
        data_listen,
        discover,
        alias,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust,
    })
}

fn register_peer(
    bindings: &mut BindingStore,
    peer: &TrustedPeer,
    now: SystemTime,
) -> Result<(), String> {
    bindings
        .register_pending(
            peer.domain,
            peer.peer,
            peer.endpoint,
            now,
            now + Duration::from_secs(120),
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn business_config(domain: [u8; 16], peer: [u8; 16]) -> Result<BusinessConfig, String> {
    BusinessConfig::new(domain, peer, &CAPS, &["file_v1"], 65_536)
        .map_err(|error| error.to_string())
}

fn manifest_for_file(
    path: &Path,
    transfer_id: [u8; 16],
) -> Result<(FileManifest, PathBuf), String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("file metadata: {error}"))?;
    if !metadata.is_file() {
        return Err("--file must be a regular file".to_string());
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "file name must be valid UTF-8".to_string())?;
    let source_dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let entry =
        ManifestEntry::new(1, name, metadata.len(), 1).map_err(|error| error.to_string())?;
    let manifest =
        FileManifest::build(transfer_id, 65_536, vec![entry]).map_err(|error| error.to_string())?;
    Ok((manifest, source_dir))
}

struct NearbyCandidate {
    addr: SocketAddr,
    alias: Option<String>,
    instance_hint: [u8; 16],
}

async fn probe_nearby(target: SocketAddr) -> Result<Vec<NearbyCandidate>, String> {
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|error| format!("bind discovery socket: {error}"))?;
    socket
        .set_broadcast(true)
        .map_err(|error| format!("enable broadcast: {error}"))?;
    let mut probe_id = local_id(4);
    while probe_id.iter().all(|byte| *byte == 0) {
        probe_id = local_id(5);
    }
    let packet = DiscoveryPacket::probe(probe_id, local_id(6), None);
    let bytes = packet.encode().map_err(|error| error.to_string())?;
    socket
        .send_to(&bytes, target)
        .await
        .map_err(|error| format!("send discovery probe: {error}"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut candidates: Vec<NearbyCandidate> = Vec::new();
    let mut buf = [0u8; 1200];
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let (n, src) = match tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => return Err(format!("discovery receive: {error}")),
            Err(_) => break,
        };
        let Ok(response) = DiscoveryPacket::decode(&buf[..n]) else {
            continue;
        };
        if response.kind != PacketKind::Response || response.probe.probe_id != probe_id {
            continue;
        }
        let Some(port) = response.probe.port else {
            continue;
        };
        if port == 0 || port == u16::MAX {
            continue;
        }
        let addr = SocketAddr::new(src.ip(), port);
        if candidates.iter().any(|candidate| candidate.addr == addr) {
            continue;
        }
        candidates.push(NearbyCandidate {
            addr,
            alias: response.probe.alias,
            instance_hint: response.probe.instance_hint,
        });
    }
    Ok(candidates)
}

async fn discover_receiver(target: SocketAddr) -> Result<(SocketAddr, SocketAddr), String> {
    let candidates = probe_nearby(target).await?;
    match candidates.as_slice() {
        [candidate] => Ok((
            candidate.addr,
            SocketAddr::new(candidate.addr.ip(), candidate.addr.port() + 1),
        )),
        [] => {
            Err("no nearby receiver responded; check UDP discovery port and firewall".to_string())
        }
        _ => {
            let list = candidates
                .iter()
                .map(|candidate| candidate.addr.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            Err(format!(
                "multiple nearby receivers responded: {list}; use explicit --addr/--data-addr"
            ))
        }
    }
}

async fn run_send_file(args: SendFileArgs) -> Result<String, String> {
    let identity = load_or_generate_in_dir(&args.data_dir).map_err(|error| error.to_string())?;
    let started = now();
    let transfer_id = args.transfer_id.unwrap_or_else(|| local_id(3));
    let (manifest, source_dir) = manifest_for_file(&args.file, transfer_id)?;
    let trust = resolve_file_trust(&args.data_dir, args.trust.as_ref(), started)?;
    let (addr, data_addr) = if let Some(target) = args.discover {
        discover_receiver(target).await?
    } else {
        (
            args.addr.ok_or_else(|| "missing --addr".to_string())?,
            args.data_addr
                .ok_or_else(|| "missing --data-addr".to_string())?,
        )
    };
    let mut bindings = load_file_bindings(&args.data_dir)?;
    register_peer(&mut bindings, &trust, started)?;
    let config = business_config(args.domain, args.peer)?;
    let mut connection = connect_business(
        addr,
        &ProviderPolicy::default(),
        &identity,
        &config,
        trust.endpoint,
        &[],
        &mut bindings,
        started,
    )
    .await
    .map_err(|error| error.to_string())?;
    let echo = send_file_transfer(
        &mut connection,
        data_addr,
        &identity,
        trust.endpoint,
        &manifest,
        &source_dir,
        &[],
    )
    .await
    .map_err(|error| error.to_string())?;
    if echo.transfer_id != transfer_id {
        return Err("transfer id mismatch".to_string());
    }
    remember_peer(&args.data_dir, &mut bindings, &trust, now())?;
    let _ = connection.shutdown().await;
    Ok(format!(
        "asend-send-file saved transfer_id={} manifest_id={} final_digest={} route_epoch={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch
    ))
}

async fn run_receive_file(args: ReceiveFileArgs) -> Result<String, String> {
    let identity = load_or_generate_in_dir(&args.data_dir).map_err(|error| error.to_string())?;
    let started = now();
    let local = Subject::new(args.domain, args.peer);
    let trust = resolve_file_trust(&args.data_dir, args.trust.as_ref(), started)?;
    let mut bindings = load_file_bindings(&args.data_dir)?;
    register_peer(&mut bindings, &trust, started)?;
    let config = business_config(args.domain, args.peer)?;
    let control_listener = bind_business_listener(args.control_listen, &ProviderPolicy::default())
        .await
        .map_err(|error| error.to_string())?;
    let data_listener = tokio::net::TcpListener::bind(args.data_listen)
        .await
        .map_err(|error| format!("bind data listener: {error}"))?;
    let control_addr = control_listener
        .local_addr()
        .map_err(|error| error.to_string())?;
    let data_addr = data_listener
        .local_addr()
        .map_err(|error| error.to_string())?;
    if let Some(discover) = args.discover {
        let socket = Arc::new(
            UdpSocket::bind(discover)
                .await
                .map_err(|error| format!("bind discovery listener: {error}"))?,
        );
        let mut responder =
            DiscoveryResponder::new(local_id(7), control_addr.port(), args.alias.as_deref())
                .map_err(|error| error.to_string())?;
        tokio::spawn(async move {
            loop {
                if responder
                    .respond_once(&socket, SystemTime::now())
                    .await
                    .is_err()
                {
                    tokio::task::yield_now().await;
                }
            }
        });
    }
    println!("asend-receive-file ready control_addr={control_addr} data_addr={data_addr}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut connection = accept_business(
        &control_listener,
        &ProviderPolicy::default(),
        &identity,
        &config,
        Some(trust.endpoint),
        &[],
        &mut bindings,
        started,
    )
    .await
    .map_err(|error| error.to_string())?;
    let manager = FileManager::open(
        &args.data_dir.join("files.sqlite"),
        &args.data_dir.join("files"),
    )
    .map_err(|error| error.to_string())?;
    let load = Arc::new(LoadControl::new(8));
    let echo = receive_file_transfer(
        &mut connection,
        &data_listener,
        &identity,
        Some(trust.endpoint),
        &manager,
        local,
        now_ms(),
        &[],
        load,
        local,
    )
    .await
    .map_err(|error| error.to_string())?;
    let _ = connection.shutdown().await;
    remember_peer(&args.data_dir, &mut bindings, &trust, now())?;
    Ok(format!(
        "asend-receive-file saved transfer_id={} manifest_id={} final_digest={} route_epoch={} output_dir={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch,
        args.data_dir.join("files").join("output").display()
    ))
}
