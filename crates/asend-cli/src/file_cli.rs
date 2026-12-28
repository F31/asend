use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::net::UdpSocket;

use asend_core::app::{
    CallerContext, CallerKind, FileResumeSendRequest, FileSendRequest, ReceiveFileRequest,
    TargetSelector, TrustPolicy,
};
use asend_core::business::{BusinessConfig, ProviderPolicy};
use asend_core::data_dir::DataDir;
use asend_core::discovery::{browse_once, DiscoveryResponder};
use asend_core::runtime::NodeRuntime;
use asend_kernel::config::{
    RuntimeConfig, CAPABILITY_FILE_TRANSFER, DEFAULT_DISCOVERY_BROWSE_TIMEOUT,
    DEFAULT_FILE_RECEIVE_WAIT, FILES_ROOT_DIR,
};
use asend_kernel::Subject;

use super::{hex, local_id, parse_hex, parse_trust, TrustedPeer};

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

struct ResumeSendFileArgs {
    data_dir: PathBuf,
    addr: Option<SocketAddr>,
    data_addr: Option<SocketAddr>,
    discover: Option<SocketAddr>,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: Option<FileTrust>,
    transfer_id: [u8; 16],
    last_epoch: u64,
    file: PathBuf,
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

fn selector_for_trust(trust: &Option<FileTrust>) -> TargetSelector {
    match trust {
        Some(FileTrust::Explicit(peer)) => TargetSelector::Explicit {
            domain: peer.domain,
            peer: peer.peer,
            endpoint: peer.endpoint,
        },
        Some(FileTrust::Saved { domain, peer }) => TargetSelector::Saved {
            domain: *domain,
            peer: *peer,
        },
        None => TargetSelector::UniqueSaved,
    }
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
        Some("resume-file-send") => match parse_resume_send_file_args(&args[1..]) {
            Ok(args) => match run_resume_send_file(args).await {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(error) => {
                    eprintln!("asend-resume-file-send failed: {error}");
                    1
                }
            },
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli resume-file-send --data-dir DIR ( --addr ADDR --data-addr ADDR | --discover UDP_ADDR ) --domain HEX --peer HEX [--trust DOMAIN:PEER[:ENDPOINT]] --transfer-id HEX --last-epoch N --file PATH");
                2
            }
        },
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
            eprintln!("usage: asend-cli send-file|resume-file-send|receive-file|discover");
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

fn parse_resume_send_file_args(args: &[String]) -> Result<ResumeSendFileArgs, String> {
    let mut data_dir = None;
    let mut addr = None;
    let mut data_addr = None;
    let mut discover = None;
    let mut domain = None;
    let mut peer = None;
    let mut trust = None;
    let mut transfer_id = None;
    let mut last_epoch = None;
    let mut file = None;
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
            "--transfer-id" => transfer_id = Some(parse_hex_arg::<16>(value, "--transfer-id")?),
            "--last-epoch" => last_epoch = value.parse::<u64>().ok().filter(|epoch| *epoch >= 1),
            "--file" if !value.is_empty() => file = Some(PathBuf::from(value)),
            _ => return Err(format!("invalid resume-file-send flag: {flag}")),
        }
    }
    if discover.is_some() && (addr.is_some() || data_addr.is_some()) {
        return Err("--discover cannot be combined with --addr/--data-addr".to_string());
    }
    if discover.is_none() && (addr.is_none() || data_addr.is_none()) {
        return Err("missing --addr/--data-addr or --discover".to_string());
    }
    Ok(ResumeSendFileArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        addr,
        data_addr,
        discover,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust,
        transfer_id: transfer_id.ok_or_else(|| "missing --transfer-id".to_string())?,
        last_epoch: last_epoch.ok_or_else(|| "missing or invalid --last-epoch".to_string())?,
        file: file.ok_or_else(|| "missing --file".to_string())?,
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

fn business_config(domain: [u8; 16], peer: [u8; 16]) -> Result<BusinessConfig, String> {
    BusinessConfig::from_profile(domain, peer, CAPABILITY_FILE_TRANSFER)
        .map_err(|error| error.to_string())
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
    let candidates = browse_once(
        &socket,
        target,
        probe_id,
        local_id(6),
        DEFAULT_DISCOVERY_BROWSE_TIMEOUT,
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok(candidates
        .into_iter()
        .map(|candidate| NearbyCandidate {
            addr: candidate.address,
            alias: candidate.alias,
            instance_hint: candidate.instance_hint,
        })
        .collect())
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
    let _data_dir_guard =
        DataDir::open_writable(&args.data_dir).map_err(|error| error.to_string())?;
    let app = crate::open_app(&_data_dir_guard)?;
    let sender = Subject::new(args.domain, args.peer);
    let caller = app
        .caller(CallerKind::Cli, sender)
        .map_err(|error| error.to_string())?;
    let (addr, data_addr) = if let Some(target) = args.discover {
        discover_receiver(target).await?
    } else {
        (
            args.addr.ok_or_else(|| "missing --addr".to_string())?,
            args.data_addr
                .ok_or_else(|| "missing --data-addr".to_string())?,
        )
    };
    let runtime =
        NodeRuntime::start(RuntimeConfig::default()).map_err(|error| error.to_string())?;
    let context = runtime.context();
    let request = FileSendRequest {
        operation_id: format!("cli-file-send-{}", hex(&local_id(8))),
        caller,
        conversation_id: None,
        addr,
        data_addr,
        target_selector: selector_for_trust(&args.trust),
        transfer_id: args.transfer_id,
        path: args.file,
        trust_policy: TrustPolicy::RegisterPending,
        require_conversation: false,
        record_local_commit: false,
        activate_binding_after_success: true,
    };
    let result = app.send_file(&request, &context).await;
    runtime
        .shutdown(SystemTime::now())
        .await
        .map_err(|error| error.to_string())?;
    let echo = result.map_err(|error| error.to_string())?.value;
    if let Some(expected) = args.transfer_id {
        if echo.transfer_id != expected {
            return Err("transfer id mismatch".to_string());
        }
    }
    Ok(format!(
        "asend-send-file saved transfer_id={} manifest_id={} final_digest={} route_epoch={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch
    ))
}

async fn run_resume_send_file(args: ResumeSendFileArgs) -> Result<String, String> {
    let _data_dir_guard =
        DataDir::open_writable(&args.data_dir).map_err(|error| error.to_string())?;
    let app = crate::open_app(&_data_dir_guard)?;
    let sender = Subject::new(args.domain, args.peer);
    let caller = app
        .caller(CallerKind::Cli, sender)
        .map_err(|error| error.to_string())?;
    let (addr, data_addr) = if let Some(target) = args.discover {
        discover_receiver(target).await?
    } else {
        (
            args.addr.ok_or_else(|| "missing --addr".to_string())?,
            args.data_addr
                .ok_or_else(|| "missing --data-addr".to_string())?,
        )
    };
    let runtime =
        NodeRuntime::start(RuntimeConfig::default()).map_err(|error| error.to_string())?;
    let context = runtime.context();
    let request = FileResumeSendRequest {
        operation_id: format!("cli-file-resume-send-{}", hex(&local_id(8))),
        caller,
        conversation_id: None,
        addr,
        data_addr,
        target_selector: selector_for_trust(&args.trust),
        transfer_id: args.transfer_id,
        last_epoch: args.last_epoch,
        path: args.file,
        trust_policy: TrustPolicy::RegisterPending,
        require_conversation: false,
        record_local_commit: false,
        activate_binding_after_success: true,
    };
    let result = app.resume_file_send(&request, &context).await;
    runtime
        .shutdown(SystemTime::now())
        .await
        .map_err(|error| error.to_string())?;
    let echo = result.map_err(|error| error.to_string())?.value;
    Ok(format!(
        "asend-resume-file-send saved transfer_id={} manifest_id={} final_digest={} route_epoch={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch
    ))
}

async fn run_receive_file(args: ReceiveFileArgs) -> Result<String, String> {
    let _data_dir_guard =
        DataDir::open_writable(&args.data_dir).map_err(|error| error.to_string())?;
    let app = crate::open_app(&_data_dir_guard)?;
    let started = now();
    let local = Subject::new(args.domain, args.peer);
    let identity = app.identity().map_err(|error| error.to_string())?;
    let caller = CallerContext::new(CallerKind::Cli, local, identity.endpoint_id())
        .map_err(|error| error.to_string())?;
    let (mut bindings, target) = app
        .prepare_target_binding(
            &caller,
            selector_for_trust(&args.trust),
            TrustPolicy::RegisterPending,
            started,
        )
        .map_err(|error| error.to_string())?;
    let config = business_config(args.domain, args.peer)?;
    let runtime =
        NodeRuntime::start(RuntimeConfig::default()).map_err(|error| error.to_string())?;
    let control_addr = runtime
        .listen(args.control_listen)
        .await
        .map_err(|error| error.to_string())?;
    let data_addr = runtime
        .listen_data(args.data_listen)
        .await
        .map_err(|error| format!("bind data listener: {error}"))?;
    runtime
        .start_data_acceptor(
            Arc::new(identity.clone()),
            bindings.store.revoked().to_vec(),
        )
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
    let revoked = bindings.store.revoked().to_vec();
    let accept_deadline = started + DEFAULT_FILE_RECEIVE_WAIT;
    let mut connection = loop {
        match runtime
            .accept_one(
                &ProviderPolicy::default(),
                &identity,
                &config,
                Some(target.endpoint_id),
                &revoked,
                &mut bindings.store,
                SystemTime::now(),
            )
            .await
        {
            Ok(connection) => break connection,
            Err(error) => {
                if SystemTime::now() >= accept_deadline {
                    return Err(format!("receive wait timed out: {error}"));
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }
    };
    let endpoint_key: [u8; 16] = target.endpoint_id[..16].try_into().unwrap_or([0u8; 16]);
    let request = ReceiveFileRequest {
        caller,
        local_subject: local,
        endpoint_key,
        target: target.subject,
        expected_sender_pin: Some(target.endpoint_id),
        now_ms: now_ms(),
    };
    let result = app
        .receive_file(&identity, &mut connection, &runtime.context(), &request)
        .await;
    let _ = connection.shutdown().await;
    runtime
        .shutdown(SystemTime::now())
        .await
        .map_err(|error| error.to_string())?;
    let echo = result.map_err(|error| error.to_string())?;
    app.activate_target_binding(&mut bindings, &target, now())
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "asend-receive-file saved transfer_id={} manifest_id={} final_digest={} route_epoch={} output_dir={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch,
        args.data_dir.join(FILES_ROOT_DIR).join("output").display()
    ))
}
