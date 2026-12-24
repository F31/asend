use std::collections::HashMap;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod file_cli;

use asend_core::business::{BusinessConfig, BusinessConnection, BusinessError, ProviderPolicy};
use asend_core::group::{
    dispatch_fixed_group_scheduled, FixedGroup, GroupEndpointKeys, GroupMember,
};
use asend_core::identity::{
    load_or_generate_in_dir, pairing_client_config, pairing_server_config, PAIR_ALPN,
};
use asend_core::load::LoadControl;
use asend_core::node::{
    handle_message, read_snapshot, send_envelope, NodeSendError, NodeSessionError,
    NodeSessionEvent, SendContext,
};
use asend_core::scheduler::TrafficScheduler;

use asend_core::pairing::{accept_pairing, connect_pairing, BindingStore, PairingOutcome};
use asend_core::protocol::Envelope;
use asend_core::runtime::{NodeRuntime, RuntimeConfig};
use asend_core::signals::ShutdownSignalWatcher;
use asend_core::storage::{DeliveryState, MessageStore, Subject};

#[derive(Debug, Clone)]
struct TrustedPeer {
    domain: [u8; 16],
    peer: [u8; 16],
    endpoint: [u8; 32],
}

struct NodeArgs {
    config: RuntimeConfig,
    data_dir: Option<PathBuf>,
    listen: Option<SocketAddr>,
    domain: Option<[u8; 16]>,
    peer: Option<[u8; 16]>,
    trusted: Vec<TrustedPeer>,
    revoked: Vec<[u8; 32]>,
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("console") {
        let rest = &args[1..];
        let data_dir = match rest {
            [flag, value] if flag == "--data-dir" && !value.is_empty() => PathBuf::from(value),
            _ => {
                eprintln!("usage: asend-cli console --data-dir DIR");
                std::process::exit(2);
            }
        };
        let code = run_console(&data_dir).await;
        std::process::exit(code);
    }
    if matches!(
        args.first().map(String::as_str),
        Some("group-save" | "group-show" | "group-revoke")
    ) {
        let code = run_group_command(&args).await;
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("send-group") {
        let group = match parse_group_send_args(&args[1..]) {
            Ok(group) => group,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli send-group --data-dir DIR --domain HEX --peer HEX --conversation-id HEX --member DOMAIN:PEER:ENDPOINT:ADDR:KEY [--member ...] --text TEXT");
                std::process::exit(2);
            }
        };
        let code = run_send_group(group).await;
        std::process::exit(code);
    }
    if matches!(
        args.first().map(String::as_str),
        Some("send-file" | "receive-file" | "discover")
    ) {
        let code = file_cli::run(&args).await;
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("pair") {
        let pair = match parse_pair_args(&args[1..]) {
            Ok(pair) => pair,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli pair --data-dir DIR --domain HEX --peer HEX (--listen ADDR | --addr ADDR)");
                std::process::exit(2);
            }
        };
        let code = run_pair(pair).await;
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("send") {
        let send = match parse_send_args(&args[1..]) {
            Ok(send) => send,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("usage: asend-cli send --data-dir DIR --addr ADDR --domain HEX --peer HEX --trust DOMAIN:PEER:ENDPOINT --to-domain HEX --to-peer HEX --text TEXT [--message-id HEX] [--conversation-id HEX] [--retries N] [--retry-delay-ms N] [--delivery 1|2|3]");
                std::process::exit(2);
            }
        };
        let code = run_send(send).await;
        std::process::exit(code);
    }
    if args.first().map(String::as_str) != Some("node") {
        eprintln!("usage: asend-cli node");
        std::process::exit(2);
    }
    let args = match parse_node_config(&args[1..]) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("usage: asend-cli node [--concurrency N] [--sample-ms N] [--shutdown-ms N] [--data-dir DIR] [--listen ADDR] [--domain HEX] [--peer HEX] [--trust DOMAIN:PEER:ENDPOINT] [--revoke ENDPOINT]");
            std::process::exit(2);
        }
    };
    let code = run_node(args).await;
    std::process::exit(code);
}

fn parse_node_config(args: &[String]) -> Result<NodeArgs, String> {
    let mut config = RuntimeConfig::default();
    let mut data_dir = None;
    let mut listen = None;
    let mut domain = None;
    let mut peer = None;
    let mut trusted = Vec::new();
    let mut revoked = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--concurrency" => {
                config.concurrency = value
                    .parse::<usize>()
                    .ok()
                    .filter(|v| *v > 0 && *v <= 100_000)
                    .ok_or_else(|| "invalid --concurrency".to_string())?;
            }
            "--sample-ms" => {
                config.sample_interval = Duration::from_millis(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|v| *v > 0)
                        .ok_or_else(|| "invalid --sample-ms".to_string())?,
                );
            }
            "--shutdown-ms" => {
                config.shutdown_timeout = Duration::from_millis(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|v| *v > 0)
                        .ok_or_else(|| "invalid --shutdown-ms".to_string())?,
                );
            }
            "--data-dir" => {
                if value.is_empty() {
                    return Err("invalid --data-dir".to_string());
                }
                data_dir = Some(PathBuf::from(value));
            }
            "--listen" => {
                listen = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "invalid --listen".to_string())?,
                );
            }
            "--domain" => {
                domain =
                    Some(parse_hex::<16>(value).ok_or_else(|| "invalid --domain".to_string())?);
            }
            "--peer" => {
                peer = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --peer".to_string())?);
            }
            "--trust" => {
                let parts: Vec<&str> = value.split(':').collect();
                if parts.len() != 3 {
                    return Err("invalid --trust".to_string());
                }
                trusted.push(TrustedPeer {
                    domain: parse_hex::<16>(parts[0])
                        .ok_or_else(|| "invalid --trust".to_string())?,
                    peer: parse_hex::<16>(parts[1]).ok_or_else(|| "invalid --trust".to_string())?,
                    endpoint: parse_hex::<32>(parts[2])
                        .ok_or_else(|| "invalid --trust".to_string())?,
                });
            }
            "--revoke" => {
                revoked.push(parse_hex::<32>(value).ok_or_else(|| "invalid --revoke".to_string())?);
            }
            _ => return Err(format!("unknown node flag: {flag}")),
        }
        index += 2;
    }
    if domain.is_some() != peer.is_some() {
        return Err("--domain and --peer must be used together".to_string());
    }
    if domain.is_some() && (data_dir.is_none() || listen.is_none()) {
        return Err("--domain/--peer require --data-dir and --listen".to_string());
    }
    if !trusted.is_empty() && domain.is_none() {
        return Err("--trust requires --domain and --peer".to_string());
    }
    if !revoked.is_empty() && domain.is_none() {
        return Err("--revoke requires --domain and --peer".to_string());
    }
    Ok(NodeArgs {
        config,
        data_dir,
        listen,
        domain,
        peer,
        trusted,
        revoked,
    })
}

async fn run_console(data_dir: &Path) -> i32 {
    let db = data_dir.join("messages.db");
    if !db.exists() {
        eprintln!("asend-console failed: db not found");
        return 1;
    }
    let store = match MessageStore::open_read_only(&db) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("asend-console failed: {error}");
            return 1;
        }
    };
    let snapshot = match read_snapshot(&store) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("asend-console failed: {error}");
            return 1;
        }
    };
    println!(
        "console messages={} deliveries={} receipt_evidence={}",
        snapshot.counts.messages, snapshot.counts.deliveries, snapshot.counts.receipt_evidence
    );
    for delivery in snapshot.deliveries {
        println!(
            "delivery message={} state={:?} result={} endpoint={} target_domain={} target_peer={}",
            hex(&delivery.message_id),
            delivery.state,
            delivery
                .receipt_result
                .map(|value| value.to_string())
                .unwrap_or_else(|| "none".to_string()),
            hex(&delivery.endpoint_id),
            hex(&delivery.target.domain_id),
            hex(&delivery.target.peer_id)
        );
    }
    0
}

fn parse_group_member_pair(value: &str) -> Result<(Subject, [u8; 32]), String> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 {
        return Err("invalid --member".to_string());
    }
    Ok((
        Subject::new(
            parse_hex::<16>(parts[0]).ok_or_else(|| "invalid --member".to_string())?,
            parse_hex::<16>(parts[1]).ok_or_else(|| "invalid --member".to_string())?,
        ),
        parse_hex::<32>(parts[2]).ok_or_else(|| "invalid --member".to_string())?,
    ))
}

async fn run_group_command(args: &[String]) -> i32 {
    let command = args[0].as_str();
    let rest = &args[1..];
    let usage = || {
        eprintln!("usage: asend-cli {command} --data-dir DIR --conversation-id HEX [--epoch N] [--member DOMAIN:PEER:ENDPOINT] [--domain HEX --peer HEX]");
    };
    let mut data_dir: Option<PathBuf> = None;
    let mut conversation_id: Option<[u8; 16]> = None;
    let mut epoch = 1u64;
    let mut members = Vec::new();
    let mut domain: Option<[u8; 16]> = None;
    let mut peer: Option<[u8; 16]> = None;
    let mut index = 0;
    while index < rest.len() {
        let flag = rest[index].as_str();
        let Some(value) = rest.get(index + 1) else {
            eprintln!("missing value for {flag}");
            usage();
            return 2;
        };
        let parsed = match flag {
            "--data-dir" if !value.is_empty() => {
                data_dir = Some(PathBuf::from(value));
                Ok(())
            }
            "--conversation-id" => parse_hex::<16>(value)
                .map(|v| conversation_id = Some(v))
                .ok_or_else(|| "invalid --conversation-id".to_string()),
            "--epoch" => value
                .parse::<u64>()
                .ok()
                .filter(|v| *v > 0)
                .map(|v| epoch = v)
                .ok_or_else(|| "invalid --epoch".to_string()),
            "--member" => parse_group_member_pair(value).map(|member| members.push(member)),
            "--domain" => parse_hex::<16>(value)
                .map(|v| domain = Some(v))
                .ok_or_else(|| "invalid --domain".to_string()),
            "--peer" => parse_hex::<16>(value)
                .map(|v| peer = Some(v))
                .ok_or_else(|| "invalid --peer".to_string()),
            _ => Err(format!("invalid {command} flag: {flag}")),
        };
        if let Err(error) = parsed {
            eprintln!("{error}");
            usage();
            return 2;
        }
        index += 2;
    }
    let Some(data_dir) = data_dir else {
        eprintln!("missing --data-dir");
        usage();
        return 2;
    };
    let Some(conversation_id) = conversation_id else {
        eprintln!("missing --conversation-id");
        usage();
        return 2;
    };
    let db = data_dir.join("messages.db");
    if command == "group-save" {
        if members.is_empty() {
            eprintln!("missing --member");
            usage();
            return 2;
        }
        let store = match MessageStore::open(&db) {
            Ok(store) => store,
            Err(error) => {
                eprintln!("asend-group save failed: {error}");
                return 1;
            }
        };
        match store.save_group(conversation_id, epoch, &members) {
            Ok(()) => {
                println!("group saved epoch={} members={}", epoch, members.len());
                0
            }
            Err(error) => {
                eprintln!("asend-group save failed: {error}");
                1
            }
        }
    } else if command == "group-show" {
        if !db.exists() {
            eprintln!("group not found");
            return 1;
        }
        let store = match MessageStore::open(&db) {
            Ok(store) => store,
            Err(error) => {
                eprintln!("asend-group show failed: {error}");
                return 1;
            }
        };
        match store.load_group(conversation_id) {
            Ok(Some(group)) => {
                println!(
                    "group conversation={} epoch={} members={}",
                    hex(&group.conversation_id),
                    group.epoch,
                    group.members.len()
                );
                for member in group.members {
                    println!(
                        "member domain={} peer={} endpoint={} revoked={}",
                        hex(&member.subject.domain_id),
                        hex(&member.subject.peer_id),
                        hex(&member.endpoint_id),
                        member.revoked
                    );
                }
                0
            }
            Ok(None) => {
                eprintln!("group not found");
                1
            }
            Err(error) => {
                eprintln!("asend-group show failed: {error}");
                1
            }
        }
    } else {
        let (Some(domain), Some(peer)) = (domain, peer) else {
            eprintln!("missing --domain or --peer");
            usage();
            return 2;
        };
        if !db.exists() {
            eprintln!("group revoked=false");
            return 1;
        }
        let store = match MessageStore::open(&db) {
            Ok(store) => store,
            Err(error) => {
                eprintln!("asend-group revoke failed: {error}");
                return 1;
            }
        };
        match store.revoke_group_member(conversation_id, Subject::new(domain, peer)) {
            Ok(changed) => {
                println!("group revoked={changed}");
                if changed {
                    0
                } else {
                    1
                }
            }
            Err(error) => {
                eprintln!("asend-group revoke failed: {error}");
                1
            }
        }
    }
}

struct GroupMemberArg {
    domain: [u8; 16],
    peer: [u8; 16],
    endpoint: [u8; 32],
    addr: SocketAddr,
    key: [u8; 16],
}

struct GroupSendArgs {
    data_dir: PathBuf,
    domain: [u8; 16],
    peer: [u8; 16],
    conversation_id: [u8; 16],
    members: Vec<GroupMemberArg>,
    text: String,
}

fn parse_group_member(value: &str) -> Result<GroupMemberArg, String> {
    let mut parts = value.splitn(4, ':');
    let domain = parts.next().ok_or_else(|| "invalid --member".to_string())?;
    let peer = parts.next().ok_or_else(|| "invalid --member".to_string())?;
    let endpoint = parts.next().ok_or_else(|| "invalid --member".to_string())?;
    let rest = parts.next().ok_or_else(|| "invalid --member".to_string())?;
    let (addr, key) = rest
        .rsplit_once(':')
        .ok_or_else(|| "invalid --member".to_string())?;
    Ok(GroupMemberArg {
        domain: parse_hex::<16>(domain).ok_or_else(|| "invalid --member".to_string())?,
        peer: parse_hex::<16>(peer).ok_or_else(|| "invalid --member".to_string())?,
        endpoint: parse_hex::<32>(endpoint).ok_or_else(|| "invalid --member".to_string())?,
        addr: addr
            .parse::<SocketAddr>()
            .map_err(|_| "invalid --member".to_string())?,
        key: parse_hex::<16>(key).ok_or_else(|| "invalid --member".to_string())?,
    })
}

fn parse_group_send_args(args: &[String]) -> Result<GroupSendArgs, String> {
    let mut data_dir = None;
    let mut domain = None;
    let mut peer = None;
    let mut conversation_id = None;
    let mut members = Vec::new();
    let mut text = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--domain" => {
                domain = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --domain".to_string())?)
            }
            "--peer" => {
                peer = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --peer".to_string())?)
            }
            "--conversation-id" => {
                conversation_id = Some(
                    parse_hex::<16>(value)
                        .ok_or_else(|| "invalid --conversation-id".to_string())?,
                )
            }
            "--member" => members.push(parse_group_member(value)?),
            "--text" => text = Some(value.clone()),
            _ => return Err(format!("invalid send-group flag: {flag}")),
        }
        index += 2;
    }
    if members.is_empty() {
        return Err("missing --member".to_string());
    }
    Ok(GroupSendArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        conversation_id: conversation_id.ok_or_else(|| "missing --conversation-id".to_string())?,
        members,
        text: text.ok_or_else(|| "missing --text".to_string())?,
    })
}

async fn run_send_group(args: GroupSendArgs) -> i32 {
    let identity = match load_or_generate_in_dir(&args.data_dir) {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-send-group identity failed: {error}");
            return 1;
        }
    };
    let store = match MessageStore::open(&args.data_dir.join("messages.db")) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("asend-send-group store failed: {error}");
            return 1;
        }
    };
    let now = SystemTime::now();
    let deadline = now + Duration::from_secs(120);
    let mut bindings = BindingStore::new();
    let sender = Subject::new(args.domain, args.peer);
    let mut members = vec![GroupMember::new(sender, identity.endpoint_id())];
    let mut addresses = HashMap::new();
    let mut keys = GroupEndpointKeys::default();
    for member in &args.members {
        let subject = Subject::new(member.domain, member.peer);
        members.push(GroupMember::new(subject, member.endpoint));
        addresses.insert(subject, member.addr);
        if let Err(error) = keys.insert(subject, member.key) {
            eprintln!("asend-send-group failed: {error}");
            return 1;
        }
        if let Err(error) =
            bindings.register_pending(member.domain, member.peer, member.endpoint, now, deadline)
        {
            eprintln!("asend-send-group bindings failed: {error}");
            return 1;
        }
    }
    let group = match FixedGroup::new(args.conversation_id, members) {
        Ok(group) => group,
        Err(error) => {
            eprintln!("asend-send-group failed: {error}");
            return 1;
        }
    };
    let config = match BusinessConfig::new(
        args.domain,
        args.peer,
        &["durable_receipt", "envelope", "group_v1"],
        &[],
        65_536,
    ) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("asend-send-group failed: {error}");
            return 1;
        }
    };
    let now_ms = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let template = Envelope {
        message_id: local_id(3).to_vec(),
        conversation_id: args.conversation_id.to_vec(),
        target: sender.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: args.text.into_bytes(),
        created_ms: now_ms,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: Some(1),
        required: vec![
            "durable_receipt".into(),
            "envelope".into(),
            "group_v1".into(),
        ],
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load);
    let policy = ProviderPolicy::default();
    let result = dispatch_fixed_group_scheduled(
        &policy,
        &identity,
        &config,
        &group,
        sender,
        &template,
        &addresses,
        &mut bindings,
        &store,
        64,
        now,
        &scheduler,
        &keys,
    )
    .await;
    match result {
        Ok(result) => {
            println!(
                "sent-group delivered={} offline={} failed={}",
                result.delivered.len(),
                result.offline.len(),
                result.failed.len()
            );
            if result.failed.is_empty() {
                0
            } else {
                1
            }
        }
        Err(error) => {
            eprintln!("asend-send-group failed: {error}");
            1
        }
    }
}

struct PairArgs {
    data_dir: PathBuf,
    domain: [u8; 16],
    peer: [u8; 16],
    listen: Option<SocketAddr>,
    addr: Option<SocketAddr>,
}

fn parse_pair_args(args: &[String]) -> Result<PairArgs, String> {
    let mut data_dir = None;
    let mut domain = None;
    let mut peer = None;
    let mut listen = None;
    let mut addr = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--domain" => {
                domain = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --domain".to_string())?)
            }
            "--peer" => {
                peer = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --peer".to_string())?)
            }
            "--listen" => {
                listen = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "invalid --listen".to_string())?,
                )
            }
            "--addr" => {
                addr = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "invalid --addr".to_string())?,
                )
            }
            _ => return Err(format!("invalid pair flag: {flag}")),
        }
        index += 2;
    }
    if listen.is_some() == addr.is_some() {
        return Err("pair requires exactly one of --listen or --addr".to_string());
    }
    Ok(PairArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        listen,
        addr,
    })
}

async fn run_pair(args: PairArgs) -> i32 {
    let identity = match load_or_generate_in_dir(&args.data_dir) {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-pair identity failed: {error}");
            return 1;
        }
    };
    let bindings_path = args.data_dir.join("bindings.json");
    let mut bindings = if bindings_path.exists() {
        match BindingStore::load(&bindings_path) {
            Ok(bindings) => bindings,
            Err(error) => {
                eprintln!("asend-pair bindings failed: {error}");
                return 1;
            }
        }
    } else {
        BindingStore::new()
    };
    let now = SystemTime::now();
    let deadline = now + Duration::from_secs(120);
    let channel = if let Some(listen_addr) = args.listen {
        let listener = match tokio::net::TcpListener::bind(listen_addr).await {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("asend-pair listen failed: {error}");
                return 1;
            }
        };
        let local = match listener.local_addr() {
            Ok(local) => local,
            Err(error) => {
                eprintln!("asend-pair listen failed: {error}");
                return 1;
            }
        };
        println!("asend-pair listening addr={local}");
        let _ = io::stdout().flush();
        let config = match pairing_server_config(&identity, None, &[], PAIR_ALPN) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("asend-pair config failed: {error}");
                return 1;
            }
        };
        accept_pairing(
            &listener,
            config,
            &identity,
            args.domain,
            args.peer,
            None,
            deadline,
            now,
        )
        .await
    } else if let Some(addr) = args.addr {
        let config = match pairing_client_config(&identity, None, &[], PAIR_ALPN) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("asend-pair config failed: {error}");
                return 1;
            }
        };
        connect_pairing(
            addr,
            config,
            &identity,
            args.domain,
            args.peer,
            None,
            deadline,
            now,
        )
        .await
    } else {
        eprintln!("asend-pair requires --listen or --addr");
        return 1;
    };
    let mut channel = match channel {
        Ok(channel) => channel,
        Err(error) => {
            eprintln!("asend-pair pairing failed: {error}");
            return 1;
        }
    };
    if let Err(error) = channel.start(now).await {
        eprintln!("asend-pair start failed: {error}");
        return 1;
    }
    println!(
        "asend-pair local_code={}",
        channel.session().local_pair_code()
    );
    let verification = channel.session().verification_code();
    if let Some(code) = &verification {
        println!("asend-pair verify_code={code}");
    }
    let _ = io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
        eprintln!("asend-pair remote code or yes required on stdin");
        return 1;
    }
    let input = line.trim();
    let remote_code = if input.eq_ignore_ascii_case("yes") {
        channel.remote_pair_code().unwrap_or_default()
    } else {
        input.to_string()
    };
    match channel
        .confirm(Some(&remote_code), 1, SystemTime::now())
        .await
    {
        Ok(PairingOutcome::Confirmed) => {}
        Ok(outcome) => {
            eprintln!("asend-pair not confirmed: {outcome:?}");
            return 1;
        }
        Err(error) => {
            eprintln!("asend-pair confirm failed: {error}");
            return 1;
        }
    }
    let bind_now = SystemTime::now();
    let binding_deadline = bind_now + Duration::from_secs(300);
    if let Err(error) =
        channel
            .session()
            .register_pending_if_confirmed(&mut bindings, bind_now, binding_deadline)
    {
        eprintln!("asend-pair bindings failed: {error}");
        return 1;
    }
    let Some(remote) = channel.session().remote_endpoint_id() else {
        eprintln!("asend-pair bindings failed: missing remote endpoint");
        return 1;
    };
    if let Err(error) = bindings.save(&bindings_path) {
        eprintln!("asend-pair bindings save failed: {error}");
        return 1;
    }
    println!(
        "asend-pair confirmed peer={} bindings={}",
        hex(&remote),
        bindings.len()
    );
    0
}

struct SendArgs {
    data_dir: PathBuf,
    addr: SocketAddr,
    domain: [u8; 16],
    peer: [u8; 16],
    trust: TrustedPeer,
    to_domain: [u8; 16],
    to_peer: [u8; 16],
    text: String,
    message_id: Option<[u8; 16]>,
    conversation_id: Option<[u8; 16]>,
    retries: usize,
    retry_delay: Duration,
    delivery: u32,
}

fn parse_trust(value: &str) -> Result<TrustedPeer, String> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 {
        return Err("invalid --trust".to_string());
    }
    Ok(TrustedPeer {
        domain: parse_hex::<16>(parts[0]).ok_or_else(|| "invalid --trust".to_string())?,
        peer: parse_hex::<16>(parts[1]).ok_or_else(|| "invalid --trust".to_string())?,
        endpoint: parse_hex::<32>(parts[2]).ok_or_else(|| "invalid --trust".to_string())?,
    })
}

fn parse_send_args(args: &[String]) -> Result<SendArgs, String> {
    let mut data_dir = None;
    let mut addr = None;
    let mut domain = None;
    let mut peer = None;
    let mut trust = None;
    let mut to_domain = None;
    let mut to_peer = None;
    let mut text = None;
    let mut message_id = None;
    let mut conversation_id = None;
    let mut retries = 0usize;
    let mut retry_delay = Duration::from_millis(100);
    let mut delivery = 3u32;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--addr" => {
                addr = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "invalid --addr".to_string())?,
                )
            }
            "--domain" => {
                domain = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --domain".to_string())?)
            }
            "--peer" => {
                peer = Some(parse_hex::<16>(value).ok_or_else(|| "invalid --peer".to_string())?)
            }
            "--trust" => {
                if trust.is_some() {
                    return Err("duplicate --trust".to_string());
                }
                trust = Some(parse_trust(value)?);
            }
            "--to-domain" => {
                to_domain =
                    Some(parse_hex::<16>(value).ok_or_else(|| "invalid --to-domain".to_string())?)
            }
            "--to-peer" => {
                to_peer =
                    Some(parse_hex::<16>(value).ok_or_else(|| "invalid --to-peer".to_string())?)
            }
            "--text" => text = Some(value.clone()),
            "--delivery" => {
                delivery = value
                    .parse::<u32>()
                    .ok()
                    .filter(|v| (1..=3).contains(v))
                    .ok_or_else(|| "invalid --delivery".to_string())?;
            }
            "--message-id" => {
                message_id =
                    Some(parse_hex::<16>(value).ok_or_else(|| "invalid --message-id".to_string())?)
            }
            "--conversation-id" => {
                conversation_id = Some(
                    parse_hex::<16>(value)
                        .ok_or_else(|| "invalid --conversation-id".to_string())?,
                )
            }
            "--retries" => {
                retries = value
                    .parse::<usize>()
                    .ok()
                    .filter(|v| *v <= 100)
                    .ok_or_else(|| "invalid --retries".to_string())?;
            }
            "--retry-delay-ms" => {
                retry_delay = Duration::from_millis(
                    value
                        .parse::<u64>()
                        .map_err(|_| "invalid --retry-delay-ms".to_string())?,
                );
            }
            _ => return Err(format!("invalid send flag: {flag}")),
        }
        index += 2;
    }
    Ok(SendArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        addr: addr.ok_or_else(|| "missing --addr".to_string())?,
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        trust: trust.ok_or_else(|| "missing --trust".to_string())?,
        to_domain: to_domain.ok_or_else(|| "missing --to-domain".to_string())?,
        to_peer: to_peer.ok_or_else(|| "missing --to-peer".to_string())?,
        text: text.ok_or_else(|| "missing --text".to_string())?,
        message_id,
        conversation_id,
        retries,
        retry_delay,
        delivery,
    })
}

fn local_id(tag: u8) -> [u8; 16] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut out =
        (nanos ^ (u128::from(std::process::id()) << 64) ^ (u128::from(tag) << 120)).to_be_bytes();
    if out.iter().all(|b| *b == 0) {
        out[15] = tag.max(1);
    }
    out
}

async fn run_send(args: SendArgs) -> i32 {
    let identity = match load_or_generate_in_dir(&args.data_dir) {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-send identity failed: {error}");
            return 1;
        }
    };
    let now = SystemTime::now();
    let now_ms = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let message_id = args.message_id.unwrap_or_else(|| local_id(1));
    let conversation_id = args.conversation_id.unwrap_or_else(|| local_id(2));
    let sender = Subject::new(args.domain, args.peer);
    let target = Subject::new(args.to_domain, args.to_peer);
    let envelope = Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: args.text.into_bytes(),
        created_ms: now_ms,
        ttl_seconds: 60,
        delivery: args.delivery,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let store = match MessageStore::open(&args.data_dir.join("messages.db")) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("asend-send store failed: {error}");
            return 1;
        }
    };
    if let Err(error) =
        store.prepare_outbound(sender, target, args.trust.endpoint, &envelope, now_ms)
    {
        eprintln!("asend-send store failed: {error}");
        return 1;
    }
    let deadline = now + Duration::from_secs(120);
    let mut bindings = BindingStore::new();
    if let Err(error) = bindings.register_pending(
        args.trust.domain,
        args.trust.peer,
        args.trust.endpoint,
        now,
        deadline,
    ) {
        eprintln!("asend-send bindings failed: {error}");
        return 1;
    }
    let config = match BusinessConfig::new(
        args.domain,
        args.peer,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    ) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("asend-send subject failed: {error}");
            return 1;
        }
    };
    let attempts = args.retries + 1;
    let mut outcome: Option<asend_core::node::SendOutcome> = None;
    for attempt in 1..=attempts {
        let result = send_envelope(
            SendContext {
                addr: args.addr,
                policy: &ProviderPolicy::default(),
                identity: &identity,
                config: &config,
                peer_pin: args.trust.endpoint,
                revoked: &[],
                bindings: &mut bindings,
                store: &store,
                sender,
                target,
                target_endpoint: args.trust.endpoint,
                now,
            },
            &envelope,
        )
        .await;
        match result {
            Ok(value) => {
                outcome = Some(value);
                break;
            }
            Err(error) => {
                let message = match error {
                    NodeSendError::Connect(m) => format!("asend-send connect failed: {m}"),
                    NodeSendError::Send(m) => format!("asend-send envelope failed: {m}"),
                    NodeSendError::Receipt(m) => format!("asend-send receipt failed: {m}"),
                    NodeSendError::Store(m) => format!("asend-send store failed: {m}"),
                };
                eprintln!("{message} attempt={attempt}/{attempts}");
                if attempt < attempts {
                    tokio::time::sleep(args.retry_delay).await;
                }
            }
        }
    }
    let Some(outcome) = outcome else {
        return 1;
    };
    if args.delivery == 1 {
        if outcome.state != DeliveryState::LocalWrite {
            eprintln!(
                "asend-send local write store failed: state {:?}",
                outcome.state
            );
            return 1;
        }
        println!(
            "sent message={} result=none endpoint={} state=local_write",
            hex(&message_id),
            hex(&outcome.endpoint_id)
        );
        return 0;
    }
    let expected_state = if args.delivery == 2 {
        DeliveryState::Accepted
    } else {
        DeliveryState::Delivered
    };
    if outcome.state != expected_state {
        eprintln!("asend-send receipt store failed: state {:?}", outcome.state);
        return 1;
    }
    let state = if args.delivery == 2 {
        "accepted"
    } else {
        "delivered"
    };
    println!(
        "sent message={} result={} endpoint={} state={}",
        hex(&message_id),
        outcome.result.unwrap_or(0),
        hex(&outcome.endpoint_id),
        state
    );
    0
}

async fn run_node(args: NodeArgs) -> i32 {
    let NodeArgs {
        config,
        data_dir,
        listen,
        domain,
        peer,
        trusted,
        revoked,
    } = args;
    let identity = match &data_dir {
        Some(dir) => match load_or_generate_in_dir(dir) {
            Ok(identity) => Some(identity),
            Err(error) => {
                eprintln!("asend-node identity failed: {error}");
                return 1;
            }
        },
        None => None,
    };
    let endpoint_id = identity.as_ref().map(|id| hex(&id.endpoint_id()));
    let mut runtime = match NodeRuntime::start(config.clone()) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("asend-node start failed: {error}");
            return 1;
        }
    };
    let listen_addr = match listen {
        Some(addr) => match runtime.listen(addr).await {
            Ok(addr) => Some(addr),
            Err(error) => {
                eprintln!("asend-node listen failed: {error}");
                return 1;
            }
        },
        None => None,
    };
    let accept_state = match (domain, peer) {
        (Some(domain), Some(peer)) => {
            let config = match BusinessConfig::new(
                domain,
                peer,
                &["envelope", "durable_receipt", "group_v1"],
                &[],
                65_536,
            ) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("asend-node subject failed: {error}");
                    return 1;
                }
            };
            let bindings_path = data_dir
                .as_ref()
                .expect("accept mode requires data dir")
                .join("bindings.json");
            let mut bindings = if bindings_path.exists() {
                match BindingStore::load(&bindings_path) {
                    Ok(bindings) => bindings,
                    Err(error) => {
                        eprintln!("asend-node bindings failed: {error}");
                        return 1;
                    }
                }
            } else {
                BindingStore::new()
            };
            let now = SystemTime::now();
            let deadline = now + Duration::from_secs(3600);
            for item in trusted {
                if let Err(error) = bindings
                    .register_pending(item.domain, item.peer, item.endpoint, now, deadline)
                    .and_then(|_| bindings.activate_after_agree(item.endpoint, now, true))
                {
                    eprintln!("asend-node bindings failed: {error}");
                    return 1;
                }
            }
            for endpoint in revoked {
                bindings.revoke(endpoint);
            }
            let store_path = data_dir
                .as_ref()
                .expect("accept mode requires data dir")
                .join("messages.db");
            let store = match MessageStore::open(&store_path) {
                Ok(store) => Arc::new(store),
                Err(error) => {
                    eprintln!("asend-node store failed: {error}");
                    return 1;
                }
            };
            Some((config, bindings, bindings_path, store))
        }
        _ => None,
    };
    let timeout = runtime.config().shutdown_timeout;
    let watcher = match ShutdownSignalWatcher::install(runtime.load(), timeout) {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("asend-node signal install failed: {error}");
            return 1;
        }
    };
    let endpoint_field = endpoint_id
        .as_ref()
        .map(|id| format!(" endpoint={id}"))
        .unwrap_or_default();
    let listen_field = listen_addr
        .map(|addr| format!(" listen={addr}"))
        .unwrap_or_default();
    let accept_field = accept_state
        .as_ref()
        .map(|(_, bindings, _, _)| format!(" accept=on trusted={}", bindings.len()))
        .unwrap_or_default();
    println!(
        "asend-node ready concurrency={} sample_ms={} shutdown_ms={} extensions={} public={} uploads={}{endpoint_field}{listen_field}{accept_field}",
        config.concurrency,
        config.sample_interval.as_millis(),
        config.shutdown_timeout.as_millis(),
        config.extensions_enabled,
        config.auto_public,
        config.contribute_uploads
    );
    let _ = io::stdout().flush();
    let mut bindings_to_save = None;
    let cause = if let Some((config, mut bindings, bindings_path, store)) = accept_state {
        let identity = identity.as_ref().expect("identity required in accept mode");
        let local_endpoint = identity.endpoint_id();
        let local_subject = Subject::new(
            domain.expect("domain required in accept mode"),
            peer.expect("peer required in accept mode"),
        );
        let policy = ProviderPolicy::default();
        let revoked = bindings.revoked().to_vec();
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let signal = watcher.wait_with_exit();
        tokio::pin!(signal);
        let mut connections = tokio::task::JoinSet::new();
        let result = loop {
            tokio::select! {
                result = &mut signal => break result,
                finished = connections.join_next(), if !connections.is_empty() => {
                    if let Some(Err(error)) = finished {
                        if !error.is_cancelled() {
                            eprintln!("asend-node connection task failed: {error}");
                        }
                    }
                }
                result = runtime.accept_one(
                    &policy,
                    identity,
                    &config,
                    None,
                    &revoked,
                    &mut bindings,
                    SystemTime::now(),
                ) => match result {
                    Ok(connection) => {
                        let hello = connection.peer_hello();
                        let origin = match (
                            hello.domain_id.as_slice().try_into(),
                            hello.peer_id.as_slice().try_into(),
                        ) {
                            (Ok(domain), Ok(peer)) => Subject::new(domain, peer),
                            _ => {
                                eprintln!("asend-node accept failed: invalid peer subject");
                                continue;
                            }
                        };
                        println!("asend-node accepted peer={}", hex(&connection.peer_endpoint_id()));
                        let _ = io::stdout().flush();
                        connections.spawn(serve_connection(
                            connection,
                            shutdown_rx.clone(),
                            store.clone(),
                            local_subject,
                            local_endpoint,
                            origin,
                        ));
                    }
                    Err(BusinessError::HandshakeTimeout) => continue,
                    Err(error) => {
                        eprintln!("asend-node accept failed: {error}");
                        let _ = io::stderr().flush();
                    }
                }
            }
        };
        let _ = shutdown_tx.send(true);
        println!("asend-node draining connections");
        let _ = io::stdout().flush();
        let drain = async { while connections.join_next().await.is_some() {} };
        if tokio::time::timeout(timeout, drain).await.is_err() {
            connections.abort_all();
            while connections.join_next().await.is_some() {}
        }
        bindings_to_save = Some((bindings, bindings_path));
        result
    } else {
        watcher.wait_with_exit().await
    };
    let cause = match cause {
        Ok(cause) => cause,
        Err(error) => {
            eprintln!("asend-node signal wait failed: {error}");
            return 1;
        }
    };
    match runtime.shutdown(SystemTime::now()).await {
        Ok(report) => {
            if let Some((bindings, path)) = bindings_to_save {
                if let Err(error) = bindings.save(&path) {
                    eprintln!("asend-node bindings save failed: {error}");
                    return 1;
                }
            }
            println!(
                "asend-node stopped paused_unfinished={} checkpoint_saved={} timed_out={}",
                report.paused_unfinished, report.checkpoint_saved, report.timed_out
            );
            let _ = io::stdout().flush();
            cause.code()
        }
        Err(error) => {
            eprintln!("asend-node shutdown failed: {error}");
            1
        }
    }
}

async fn serve_connection(
    mut connection: BusinessConnection,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    store: Arc<MessageStore>,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    origin: Subject,
) {
    connection.set_read_timeout(Duration::from_secs(30));
    loop {
        let received = tokio::select! {
            _ = shutdown.changed() => break,
            message = connection.receive() => message,
        };
        let message = match received {
            Ok(message) => message,
            Err(BusinessError::Io(message)) if message == "connection closed" => break,
            Err(error) => {
                eprintln!("asend-node connection failed: {error}");
                break;
            }
        };
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        match handle_message(
            &mut connection,
            message,
            &store,
            local_subject,
            local_endpoint,
            origin,
            now_ms,
        )
        .await
        {
            Ok(NodeSessionEvent::Ping(nonce)) => {
                println!("asend-node ping nonce={nonce}");
                let _ = io::stdout().flush();
            }
            Ok(NodeSessionEvent::Pong) => {}
            Ok(NodeSessionEvent::Envelope {
                duplicate,
                count,
                receipt,
                ..
            }) => {
                println!(
                    "asend-node envelope duplicate={duplicate} count={count} receipt={receipt}"
                );
                let _ = io::stdout().flush();
            }
            Ok(NodeSessionEvent::Rejected { kind, result }) => {
                println!("asend-node envelope rejected kind={kind} result={result}");
                let _ = io::stdout().flush();
            }
            Ok(NodeSessionEvent::Unsupported(_)) => {
                eprintln!("asend-node unsupported message");
                break;
            }
            Err(NodeSessionError::Envelope(error)) => {
                eprintln!("asend-node envelope rejected: {error}");
                break;
            }
            Err(NodeSessionError::Connection(error)) => {
                eprintln!("asend-node connection failed: {error}");
                break;
            }
        }
    }
}

fn parse_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
