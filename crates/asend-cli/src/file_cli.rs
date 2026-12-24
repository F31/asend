use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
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
    addr: SocketAddr,
    data_addr: SocketAddr,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: TrustedPeer,
    file: PathBuf,
    transfer_id: Option<[u8; 16]>,
}

struct ReceiveFileArgs {
    data_dir: PathBuf,
    control_listen: SocketAddr,
    data_listen: SocketAddr,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: TrustedPeer,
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
                eprintln!("usage: asend-cli send-file --data-dir DIR --addr ADDR --data-addr ADDR --domain HEX --peer HEX --trust DOMAIN:PEER:ENDPOINT --file PATH [--transfer-id HEX]");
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
                eprintln!("usage: asend-cli receive-file --data-dir DIR --control-listen ADDR --data-listen ADDR --domain HEX --peer HEX --trust DOMAIN:PEER:ENDPOINT");
                2
            }
        },
        _ => {
            eprintln!("usage: asend-cli send-file|receive-file");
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
            "--domain" => domain = Some(parse_hex_arg::<16>(value, "--domain")?),
            "--peer" => peer = Some(parse_hex_arg::<16>(value, "--peer")?),
            "--trust" => {
                if trust.is_some() {
                    return Err("duplicate --trust".to_string());
                }
                trust = Some(parse_trust(value)?);
            }
            "--file" if !value.is_empty() => file = Some(PathBuf::from(value)),
            "--transfer-id" => transfer_id = Some(parse_hex_arg::<16>(value, "--transfer-id")?),
            _ => return Err(format!("invalid send-file flag: {flag}")),
        }
    }
    Ok(SendFileArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        addr: addr.ok_or_else(|| "missing --addr".to_string())?,
        data_addr: data_addr.ok_or_else(|| "missing --data-addr".to_string())?,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust: trust.ok_or_else(|| "missing --trust".to_string())?,
        file: file.ok_or_else(|| "missing --file".to_string())?,
        transfer_id,
    })
}

fn parse_receive_file_args(args: &[String]) -> Result<ReceiveFileArgs, String> {
    let mut data_dir = None;
    let mut control_listen = None;
    let mut data_listen = None;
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
            "--domain" => domain = Some(parse_hex_arg::<16>(value, "--domain")?),
            "--peer" => peer = Some(parse_hex_arg::<16>(value, "--peer")?),
            "--trust" => {
                if trust.is_some() {
                    return Err("duplicate --trust".to_string());
                }
                trust = Some(parse_trust(value)?);
            }
            _ => return Err(format!("invalid receive-file flag: {flag}")),
        }
    }
    Ok(ReceiveFileArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        control_listen: control_listen.ok_or_else(|| "missing --control-listen".to_string())?,
        data_listen: data_listen.ok_or_else(|| "missing --data-listen".to_string())?,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust: trust.ok_or_else(|| "missing --trust".to_string())?,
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

async fn run_send_file(args: SendFileArgs) -> Result<String, String> {
    let identity = load_or_generate_in_dir(&args.data_dir).map_err(|error| error.to_string())?;
    let started = now();
    let transfer_id = args.transfer_id.unwrap_or_else(|| local_id(3));
    let (manifest, source_dir) = manifest_for_file(&args.file, transfer_id)?;
    let mut bindings = BindingStore::new();
    register_peer(&mut bindings, &args.trust, started)?;
    let config = business_config(args.domain, args.peer)?;
    let mut connection = connect_business(
        args.addr,
        &ProviderPolicy::default(),
        &identity,
        &config,
        args.trust.endpoint,
        &[],
        &mut bindings,
        started,
    )
    .await
    .map_err(|error| error.to_string())?;
    let echo = send_file_transfer(
        &mut connection,
        args.data_addr,
        &identity,
        args.trust.endpoint,
        &manifest,
        &source_dir,
        &[],
    )
    .await
    .map_err(|error| error.to_string())?;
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
    let mut bindings = BindingStore::new();
    register_peer(&mut bindings, &args.trust, started)?;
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
    println!("asend-receive-file ready control_addr={control_addr} data_addr={data_addr}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut connection = accept_business(
        &control_listener,
        &ProviderPolicy::default(),
        &identity,
        &config,
        Some(args.trust.endpoint),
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
        Some(args.trust.endpoint),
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
    Ok(format!(
        "asend-receive-file saved transfer_id={} manifest_id={} final_digest={} route_epoch={} output_dir={}",
        hex(&echo.transfer_id),
        hex(&echo.manifest_id),
        hex(&echo.final_digest),
        echo.route_epoch,
        args.data_dir.join("files").join("output").display()
    ))
}
