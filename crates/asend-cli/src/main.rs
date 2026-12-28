use asend_kernel::config::{BuildProfile, RuntimeConfig, RuntimeOverrides};

#[cfg(feature = "transfer")]
mod file_cli;
#[cfg(feature = "messaging")]
mod hosting_cli;
#[cfg(feature = "messaging")]
mod hosting_remote_cli;

#[cfg(feature = "headless")]
const BUILD_PROFILE: BuildProfile = BuildProfile::Headless;
#[cfg(all(feature = "transfer", not(feature = "headless")))]
const BUILD_PROFILE: BuildProfile = BuildProfile::Transfer;
#[cfg(all(feature = "messaging", not(feature = "transfer")))]
const BUILD_PROFILE: BuildProfile = BuildProfile::Messaging;
#[cfg(not(feature = "messaging"))]
const BUILD_PROFILE: BuildProfile = BuildProfile::Minimal;

#[cfg(feature = "messaging")]
use std::io::{self, Write};
#[cfg(feature = "messaging")]
use std::net::SocketAddr;
#[cfg(feature = "messaging")]
use std::path::{Path, PathBuf};
#[cfg(feature = "messaging")]
use std::sync::Arc;
#[cfg(feature = "messaging")]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(feature = "messaging")]
use asend_core::app::{
    AppService, CallerKind, GroupMemberRequest, GroupSendRequest, MessageSendRequest, TrustPolicy,
    OPERATIONS_FILE,
};
#[cfg(feature = "messaging")]
use asend_core::binding_repository::JsonBindingRepository;
#[cfg(feature = "headless")]
use asend_core::business::{BusinessConfig, BusinessConnection, BusinessError, ProviderPolicy};
#[cfg(feature = "messaging")]
use asend_core::data_dir::DataDir;
#[cfg(feature = "messaging")]
use asend_core::identity::{load_or_generate_in_dir, pairing_client_config, pairing_server_config};
#[cfg(feature = "headless")]
use asend_core::node::{NodeSessionError, NodeSessionEvent};
#[cfg(feature = "messaging")]
use asend_core::operations::OperationRepository;
#[cfg(feature = "messaging")]
use asend_core::pairing::{accept_pairing, connect_pairing};
#[cfg(feature = "messaging")]
use asend_core::runtime::NodeRuntime;
#[cfg(feature = "headless")]
use asend_core::signals::ShutdownSignalWatcher;
#[cfg(feature = "headless")]
use asend_kernel::config::DEFAULT_CONNECTION_READ_TIMEOUT;
#[cfg(feature = "messaging")]
use asend_kernel::config::{
    HostingPlatformConfig, DEFAULT_PAIRING_WINDOW, DEFAULT_SEND_RETRY_DELAY, MESSAGES_DB_FILE,
};
#[cfg(feature = "headless")]
use asend_kernel::config::{CAPABILITY_GROUP, DEFAULT_TRUST_TTL};
#[cfg(feature = "messaging")]
use asend_kernel::HostingFactory;
#[cfg(feature = "headless")]
use asend_kernel::MessageStore;
#[cfg(feature = "messaging")]
use asend_kernel::SystemClock;
#[cfg(feature = "messaging")]
use asend_kernel::{DeliveryState, PairingOutcome, Subject, PAIR_ALPN};
#[cfg(feature = "messaging")]
use asend_store_sqlite::SqliteHostingFactory;
#[cfg(feature = "messaging")]
use asend_store_sqlite::SqliteMessageStoreFactory;
#[cfg(feature = "transfer")]
use asend_store_sqlite::SqliteTransferFactory;

#[cfg(feature = "messaging")]
fn open_hosting(data_dir: &DataDir) -> Result<Arc<dyn asend_kernel::HostingRepository>, String> {
    let factory = SqliteHostingFactory::new(data_dir.root());
    if data_dir.is_writable() {
        factory
            .open()
            .map_err(|error| format!("hosting storage failed: {error}"))
    } else if data_dir
        .root()
        .join(asend_kernel::config::HOSTING_DB_FILE)
        .exists()
    {
        factory
            .open_read_only()
            .map_err(|error| format!("hosting storage failed: {error}"))
    } else {
        Ok(Arc::new(asend_core::app::UnavailableHostingRepository))
    }
}

#[cfg(feature = "messaging")]
fn open_app(data_dir: &DataDir) -> Result<AppService, String> {
    open_app_with_platform(data_dir, HostingPlatformConfig::default())
}

#[cfg(all(feature = "messaging", not(feature = "transfer")))]
fn open_app_with_platform(
    data_dir: &DataDir,
    platform: HostingPlatformConfig,
) -> Result<AppService, String> {
    let hosting = open_hosting(data_dir)?;
    Ok(AppService::open_local(
        data_dir,
        Arc::new(JsonBindingRepository::from_data_dir(data_dir)),
        Arc::new(OperationRepository::from_data_dir(
            data_dir,
            OPERATIONS_FILE,
        )),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(data_dir.root())),
        hosting,
    )
    .with_hosting_platform_config(platform))
}

#[cfg(feature = "transfer")]
fn open_app_with_platform(
    data_dir: &DataDir,
    platform: HostingPlatformConfig,
) -> Result<AppService, String> {
    let hosting = open_hosting(data_dir)?;
    Ok(AppService::open(
        data_dir,
        Arc::new(JsonBindingRepository::from_data_dir(data_dir)),
        Arc::new(OperationRepository::from_data_dir(
            data_dir,
            OPERATIONS_FILE,
        )),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(data_dir.root())),
        Arc::new(SqliteTransferFactory::new(data_dir.root())),
        hosting,
    )
    .with_hosting_platform_config(platform))
}

#[derive(Debug, Clone)]
#[cfg(feature = "messaging")]
struct TrustedPeer {
    domain: [u8; 16],
    peer: [u8; 16],
    endpoint: [u8; 32],
}

#[cfg(feature = "headless")]
struct NodeArgs {
    config: RuntimeConfig,
    data_dir: Option<PathBuf>,
    listen: Option<SocketAddr>,
    domain: Option<[u8; 16]>,
    peer: Option<[u8; 16]>,
    trusted: Vec<TrustedPeer>,
    revoked: Vec<[u8; 32]>,
}

fn run_capabilities() -> i32 {
    println!("{}", BUILD_PROFILE.summary_line());
    0
}

fn run_config_check(args: &[String]) -> i32 {
    if !args.len().is_multiple_of(2) {
        eprintln!(
            "usage: asend-cli config-check [--concurrency N] [--sample-ms N] [--shutdown-ms N]"
        );
        return 2;
    }
    let mut overrides = RuntimeOverrides::new();
    let mut index = 0;
    while index < args.len() {
        if let Err(error) = overrides.apply_cli_flag(&args[index], &args[index + 1]) {
            eprintln!("{error}");
            eprintln!(
                "usage: asend-cli config-check [--concurrency N] [--sample-ms N] [--shutdown-ms N]"
            );
            return 2;
        }
        index += 2;
    }
    match overrides.resolve(RuntimeConfig::default()) {
        Ok(config) => {
            println!(
                "config ok concurrency={} sample_ms={} shutdown_ms={}",
                config.concurrency,
                config.sample_interval.as_millis(),
                config.shutdown_timeout.as_millis()
            );
            0
        }
        Err(error) => {
            eprintln!("{error}");
            2
        }
    }
}

#[cfg(not(feature = "messaging"))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("capabilities") => std::process::exit(run_capabilities()),
        Some("config-check") => std::process::exit(run_config_check(&args[1..])),
        _ => {
            eprintln!("usage: asend-cli node");
            std::process::exit(2);
        }
    }
}

#[cfg(feature = "messaging")]
fn main() {
    let worker = std::thread::Builder::new()
        .name("asend-cli-main".to_string())
        .stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
        .spawn(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
                .build()
                .expect("build asend-cli runtime");
            runtime.block_on(async_main());
        })
        .expect("spawn asend-cli main thread");
    if let Err(payload) = worker.join() {
        std::panic::resume_unwind(payload);
    }
}

#[cfg(feature = "messaging")]
async fn async_main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("capabilities") => std::process::exit(run_capabilities()),
        Some("config-check") => std::process::exit(run_config_check(&args[1..])),
        _ => {}
    }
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
        Some(
            "hosting-platform-remote-serve"
                | "hosting-platform-remote-status"
                | "hosting-platform-remote-events"
                | "hosting-member-serve"
                | "hosting-member-retrieve"
                | "hosting-member-contribute-enable"
                | "hosting-member-contribute-upload"
                | "hosting-member-contribute-stop"
        )
    ) {
        #[cfg(feature = "messaging")]
        {
            let code = hosting_remote_cli::run(&args).await;
            std::process::exit(code);
        }
        #[cfg(not(feature = "messaging"))]
        {
            eprintln!("hosting-platform-remote requires the messaging feature");
            std::process::exit(1);
        }
    }
    if matches!(
        args.first().map(String::as_str),
        Some(
            "hosting-setup"
                | "hosting-status"
                | "hosting-events"
                | "hosting-revoke"
                | "hosting-cleanup"
                | "hosting-download"
                | "hosting-contribute-enable"
                | "hosting-contribute-upload"
                | "hosting-contribute-stop"
                | "hosting-platform-status"
                | "hosting-platform-events"
                | "hosting-platform-export"
        )
    ) {
        let code = hosting_cli::run(&args).await;
        std::process::exit(code);
    }
    #[cfg(feature = "transfer")]
    if matches!(
        args.first().map(String::as_str),
        Some("send-file" | "resume-file-send" | "receive-file" | "discover")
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
    #[cfg(feature = "headless")]
    {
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
    #[cfg(not(feature = "headless"))]
    {
        eprintln!("usage: asend-cli node");
        std::process::exit(2);
    }
}

#[cfg(feature = "headless")]
fn parse_node_config(args: &[String]) -> Result<NodeArgs, String> {
    let mut runtime_overrides = RuntimeOverrides::new();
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
            "--concurrency" | "--sample-ms" | "--shutdown-ms" => {
                runtime_overrides
                    .apply_cli_flag(flag, value)
                    .map_err(|error| error.to_string())?;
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
    let config = runtime_overrides
        .resolve(RuntimeConfig::default())
        .map_err(|error| error.to_string())?;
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

#[cfg(feature = "messaging")]
async fn run_console(data_dir: &Path) -> i32 {
    let db = data_dir.join(MESSAGES_DB_FILE);
    if !db.exists() {
        eprintln!("asend-console failed: db not found");
        return 1;
    }
    let _data_dir_guard = match DataDir::open_read_only(data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-console failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&_data_dir_guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend app failed: {error}");
            return 1;
        }
    };
    let snapshot = match app.snapshot() {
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

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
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
    let db = data_dir.join(MESSAGES_DB_FILE);
    if command == "group-save" {
        if members.is_empty() {
            eprintln!("missing --member");
            usage();
            return 2;
        }
        let _data_dir_guard = match DataDir::open_writable(&data_dir) {
            Ok(guard) => guard,
            Err(error) => {
                eprintln!("asend-group save failed: {error}");
                return 1;
            }
        };
        let app = match open_app(&_data_dir_guard) {
            Ok(app) => app,
            Err(error) => {
                eprintln!("asend app failed: {error}");
                return 1;
            }
        };
        match app.save_group(conversation_id, epoch, &members) {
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
        let _data_dir_guard = match DataDir::open_read_only(&data_dir) {
            Ok(guard) => guard,
            Err(error) => {
                eprintln!("asend-group show failed: {error}");
                return 1;
            }
        };
        let app = match open_app(&_data_dir_guard) {
            Ok(app) => app,
            Err(error) => {
                eprintln!("asend app failed: {error}");
                return 1;
            }
        };
        match app.load_group(conversation_id) {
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
        let _data_dir_guard = match DataDir::open_writable(&data_dir) {
            Ok(guard) => guard,
            Err(error) => {
                eprintln!("asend-group revoke failed: {error}");
                return 1;
            }
        };
        let app = match open_app(&_data_dir_guard) {
            Ok(app) => app,
            Err(error) => {
                eprintln!("asend app failed: {error}");
                return 1;
            }
        };
        match app.revoke_group_member(conversation_id, Subject::new(domain, peer)) {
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

#[cfg(feature = "messaging")]
struct GroupMemberArg {
    domain: [u8; 16],
    peer: [u8; 16],
    endpoint: [u8; 32],
    addr: SocketAddr,
    key: [u8; 16],
}

#[cfg(feature = "messaging")]
struct GroupSendArgs {
    data_dir: PathBuf,
    domain: [u8; 16],
    peer: [u8; 16],
    conversation_id: [u8; 16],
    members: Vec<GroupMemberArg>,
    text: String,
}

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
async fn run_send_group(args: GroupSendArgs) -> i32 {
    let data_dir_guard = match DataDir::open_writable(&args.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-send-group data dir failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&data_dir_guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend app failed: {error}");
            return 1;
        }
    };
    let sender = Subject::new(args.domain, args.peer);
    let caller = match app.caller(CallerKind::Cli, sender) {
        Ok(caller) => caller,
        Err(error) => {
            eprintln!("asend-send-group identity failed: {error}");
            return 1;
        }
    };
    let members = args
        .members
        .iter()
        .map(|member| GroupMemberRequest {
            domain: member.domain,
            peer: member.peer,
            endpoint: member.endpoint,
            addr: member.addr,
            key: member.key,
        })
        .collect();
    let request = GroupSendRequest {
        operation_id: format!("cli-group-{}", hex(&local_id(8))),
        caller,
        conversation_id: args.conversation_id,
        members,
        text: args.text,
        trust_policy: TrustPolicy::RegisterPending,
        timeout: None,
        quota: 64,
        save_bindings: true,
    };
    let runtime = match NodeRuntime::start(RuntimeConfig::default()) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("asend-send-group runtime failed: {error}");
            return 1;
        }
    };
    let context = runtime.context();
    let result = app.send_group(&request, &context).await;
    let shutdown = runtime.shutdown(SystemTime::now()).await;
    if let Err(error) = shutdown {
        eprintln!("asend-send-group shutdown failed: {error}");
        return 1;
    }
    match result {
        Ok(outcome) => {
            println!(
                "sent-group delivered={} offline={} failed={}",
                outcome.value.delivered, outcome.value.offline, outcome.value.failed
            );
            if outcome.value.failed == 0 {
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

#[cfg(feature = "messaging")]
struct PairArgs {
    data_dir: PathBuf,
    domain: [u8; 16],
    peer: [u8; 16],
    listen: Option<SocketAddr>,
    addr: Option<SocketAddr>,
}

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
async fn run_pair(args: PairArgs) -> i32 {
    let data_dir_guard = match DataDir::open_writable(&args.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-pair data dir failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&data_dir_guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend app failed: {error}");
            return 1;
        }
    };
    let identity = match load_or_generate_in_dir(&args.data_dir) {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-pair identity failed: {error}");
            return 1;
        }
    };
    let now = SystemTime::now();
    let deadline = now + DEFAULT_PAIRING_WINDOW;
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
    let remote = match app.confirm_pairing(channel.session(), bind_now) {
        Ok(remote) => remote,
        Err(error) => {
            eprintln!("asend-pair bindings failed: {error}");
            return 1;
        }
    };
    let bindings = match app.binding_counts(bind_now) {
        Ok(counts) => counts.trusted,
        Err(error) => {
            eprintln!("asend-pair bindings failed: {error}");
            return 1;
        }
    };
    println!(
        "asend-pair confirmed peer={} bindings={bindings}",
        hex(&remote)
    );
    0
}

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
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
    let mut retry_delay = DEFAULT_SEND_RETRY_DELAY;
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

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
async fn run_send(args: SendArgs) -> i32 {
    let data_dir_guard = match DataDir::open_writable(&args.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-send data dir failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&data_dir_guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend app failed: {error}");
            return 1;
        }
    };
    let sender = Subject::new(args.domain, args.peer);
    let caller = match app.caller(CallerKind::Cli, sender) {
        Ok(caller) => caller,
        Err(error) => {
            eprintln!("asend-send identity failed: {error}");
            return 1;
        }
    };
    let target = Subject::new(args.to_domain, args.to_peer);
    let message_id = args.message_id.unwrap_or_else(|| local_id(1));
    let conversation_id = args.conversation_id.unwrap_or_else(|| local_id(2));
    let request = MessageSendRequest {
        operation_id: format!("cli-send-{}", hex(&message_id)),
        caller,
        conversation_id,
        addr: args.addr,
        target,
        trust_subject: Subject::new(args.trust.domain, args.trust.peer),
        target_endpoint: args.trust.endpoint,
        text: args.text,
        delivery: args.delivery,
        message_id: Some(message_id),
        trust_policy: TrustPolicy::RegisterPending,
        validate_conversation: false,
        attempts: args.retries + 1,
        retry_delay: args.retry_delay,
        retry_connect_only: false,
        timeout: None,
        save_binding_on_success: true,
    };
    let runtime = match NodeRuntime::start(RuntimeConfig::default()) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("asend-send runtime failed: {error}");
            return 1;
        }
    };
    let context = runtime.context();
    let result = app.send_message(&request, &context).await;
    if let Err(error) = runtime.shutdown(SystemTime::now()).await {
        eprintln!("asend-send shutdown failed: {error}");
        return 1;
    }
    let outcome = match result {
        Ok(outcome) => outcome.value,
        Err(error) => {
            eprintln!("asend-send {error}");
            return 1;
        }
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
            hex(&outcome.message_id),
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
        "sent message={} result={} endpoint={} state={state}",
        hex(&outcome.message_id),
        outcome.result.unwrap_or(0),
        hex(&outcome.endpoint_id)
    );
    0
}

#[cfg(feature = "headless")]
async fn shutdown_node_runtime(runtime: NodeRuntime, code: i32) -> i32 {
    if let Err(error) = runtime.shutdown(SystemTime::now()).await {
        eprintln!("asend-node shutdown failed: {error}");
    }
    code
}

#[cfg(feature = "headless")]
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
    let data_dir_guard = match &data_dir {
        Some(dir) => match DataDir::open_writable(dir) {
            Ok(guard) => Some(guard),
            Err(error) => {
                eprintln!("asend-node data dir failed: {error}");
                return 1;
            }
        },
        None => None,
    };
    let app = match data_dir_guard.as_ref() {
        Some(guard) => match open_app(guard) {
            Ok(app) => Some(app),
            Err(error) => {
                eprintln!("asend-node app failed: {error}");
                return 1;
            }
        },
        None => None,
    };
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
    let runtime = match NodeRuntime::start(config.clone()) {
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
                return shutdown_node_runtime(runtime, 1).await;
            }
        },
        None => None,
    };
    let accept_state = match (domain, peer) {
        (Some(domain), Some(peer)) => {
            let config = match BusinessConfig::from_profile(domain, peer, CAPABILITY_GROUP) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("asend-node subject failed: {error}");
                    return shutdown_node_runtime(runtime, 1).await;
                }
            };
            let app = app.as_ref().expect("accept mode requires data dir");
            let trusted_pairs: Vec<([u8; 16], [u8; 16], [u8; 32])> = trusted
                .iter()
                .map(|item| (item.domain, item.peer, item.endpoint))
                .collect();
            let snapshot = match app.provision_bindings(
                &trusted_pairs,
                &revoked,
                SystemTime::now(),
                DEFAULT_TRUST_TTL,
            ) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    eprintln!("asend-node bindings failed: {error}");
                    return shutdown_node_runtime(runtime, 1).await;
                }
            };
            let store = match app.message_store() {
                Ok(store) => store,
                Err(error) => {
                    eprintln!("asend-node store failed: {error}");
                    return shutdown_node_runtime(runtime, 1).await;
                }
            };
            Some((config, snapshot, store))
        }
        _ => None,
    };
    let timeout = runtime.config().shutdown_timeout;
    let watcher = match ShutdownSignalWatcher::install(runtime.load(), timeout) {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("asend-node signal install failed: {error}");
            return shutdown_node_runtime(runtime, 1).await;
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
        .map(|(_, snapshot, _)| {
            format!(
                " accept=on trusted={}",
                snapshot.store.live_len(SystemTime::now())
            )
        })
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
    let (cause_result, bindings_to_save) = if let Some((config, mut snapshot, store)) = accept_state
    {
        let identity = identity.as_ref().expect("identity required in accept mode");
        let local_endpoint = identity.endpoint_id();
        let local_subject = Subject::new(
            domain.expect("domain required in accept mode"),
            peer.expect("peer required in accept mode"),
        );
        let policy = ProviderPolicy::default();
        let revoked = snapshot.store.revoked().to_vec();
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
                    &mut snapshot.store,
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
                            app.as_ref().expect("app in accept mode").clone(),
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
        (result, Some(snapshot))
    } else {
        (watcher.wait_with_exit().await, None)
    };
    let mut exit_failed = false;
    if let Some(mut snapshot) = bindings_to_save {
        if let Some(app) = app.as_ref() {
            if let Err(error) = app.save_bindings(&mut snapshot) {
                eprintln!("asend-node bindings save failed: {error}");
                exit_failed = true;
            }
        }
    }
    let report = match runtime.shutdown(SystemTime::now()).await {
        Ok(report) => report,
        Err(error) => {
            eprintln!("asend-node shutdown failed: {error}");
            return 1;
        }
    };
    let cause = match cause_result {
        Ok(cause) => cause,
        Err(error) => {
            eprintln!("asend-node signal wait failed: {error}");
            return 1;
        }
    };
    if exit_failed {
        return 1;
    }
    println!(
        "asend-node stopped paused_unfinished={} checkpoint_saved={} timed_out={}",
        report.paused_unfinished, report.checkpoint_saved, report.timed_out
    );
    let _ = io::stdout().flush();
    cause.code()
}

#[cfg(feature = "headless")]
async fn serve_connection(
    mut connection: BusinessConnection,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    store: Arc<dyn MessageStore>,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    origin: Subject,
    app: AppService,
) {
    connection.set_read_timeout(DEFAULT_CONNECTION_READ_TIMEOUT);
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
        match app
            .handle_session_message(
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

#[cfg(feature = "messaging")]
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

#[cfg(feature = "messaging")]
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
