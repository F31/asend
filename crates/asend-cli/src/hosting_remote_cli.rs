use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(feature = "transfer")]
use asend_core::app::{CallerKind, HostingRemoteLocalSaveRequest};
use asend_core::data_dir::DataDir;
#[cfg(feature = "transfer")]
use asend_core::hosting_remote_ops::retrieve_hosting_member_object;
use asend_core::hosting_remote_ops::{
    send_hosting_remote_member_request, send_hosting_remote_ops_request,
    serve_hosting_remote_member, serve_hosting_remote_ops, HostingMemberServerConfig,
    HostingRemoteOpsClientConfig, HostingRemoteOpsServerConfig,
};
use asend_kernel::config::{
    HostingPlatformConfig, HostingPlatformKey, HostingPlatformOverrides,
    DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT,
};
use asend_kernel::{
    HostingRemoteAction, HostingRemoteChannel, HostingRemoteRequest, HostingRemoteResultClass,
    Subject, HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
};

use super::{hex, open_app, open_app_with_platform, parse_hex};

fn next_value<'a>(args: &'a [String], index: &mut usize, flag: &str) -> Result<&'a str, String> {
    let value = args
        .get(*index + 1)
        .ok_or_else(|| format!("missing value for {flag}"))?;
    *index += 2;
    Ok(value)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn subject_text(subject: Subject) -> String {
    format!("{}:{}", hex(&subject.domain_id), hex(&subject.peer_id))
}

fn derive_id(seed: &str) -> [u8; 16] {
    let digest = asend_kernel::blake3_32(seed.as_bytes());
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    if out.iter().all(|byte| *byte == 0) {
        out[0] = 1;
    }
    out
}

fn digest_from_seed(seed: &str) -> [u8; 32] {
    asend_kernel::blake3_32(seed.as_bytes())
}

struct RemoteServeArgs {
    data_dir: PathBuf,
    listen: SocketAddr,
    service_endpoint: [u8; 32],
    instance_generation: u64,
    limit: usize,
    platform: HostingPlatformConfig,
}

fn parse_remote_serve_args(args: &[String]) -> Result<RemoteServeArgs, i32> {
    const USAGE: &str = "usage: asend-cli hosting-platform-remote-serve --data-dir DIR --listen ADDR --service-endpoint HEX --instance-generation N --platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL [--limit N]";
    let mut data_dir = None;
    let mut listen = None;
    let mut service_endpoint = None;
    let mut instance_generation = 1u64;
    let mut limit = 100usize;
    let mut overrides = HostingPlatformOverrides::new();
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--listen" => match value.parse::<SocketAddr>() {
                Ok(value) => listen = Some(value),
                Err(_) => {
                    eprintln!("invalid --listen");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            "--service-endpoint" => match parse_hex::<32>(value) {
                Some(value) if value.iter().any(|byte| *byte != 0) => {
                    service_endpoint = Some(value)
                }
                _ => {
                    eprintln!("invalid --service-endpoint");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            "--instance-generation" => match value.parse::<u64>() {
                Ok(value) if value > 0 => instance_generation = value,
                _ => {
                    eprintln!("invalid --instance-generation");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            "--limit" => match value.parse::<usize>() {
                Ok(value) if (1..=200).contains(&value) => limit = value,
                _ => {
                    eprintln!("invalid --limit");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            _ if HostingPlatformKey::from_cli_flag(flag).is_some() => {
                if let Err(error) = overrides.apply_cli_flag(flag, value) {
                    eprintln!("{error}");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            }
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        }
    }
    let platform = match overrides.resolve() {
        Ok(platform) => platform,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("{USAGE}");
            return Err(2);
        }
    };
    if !platform.is_enabled()
        || platform.tenant_id().is_none()
        || platform.service_subject().is_none()
    {
        eprintln!("hosting platform remote serve requires explicit enabled platform configuration");
        eprintln!("{USAGE}");
        return Err(2);
    }
    let (Some(data_dir), Some(listen), Some(service_endpoint)) =
        (data_dir, listen, service_endpoint)
    else {
        eprintln!("missing --data-dir/--listen/--service-endpoint");
        eprintln!("{USAGE}");
        return Err(2);
    };
    Ok(RemoteServeArgs {
        data_dir,
        listen,
        service_endpoint,
        instance_generation,
        limit,
        platform,
    })
}

async fn run_remote_serve(args: &[String]) -> i32 {
    let parsed = match parse_remote_serve_args(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting remote-serve failed: {error}");
            return 1;
        }
    };
    let app = match open_app_with_platform(&guard, parsed.platform.clone()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting remote-serve failed: {error}");
            return 1;
        }
    };
    let identity = match app.identity() {
        Ok(identity) => Arc::new(identity),
        Err(error) => {
            eprintln!("asend-hosting remote-serve failed: {}", error.code);
            return 1;
        }
    };
    let (Some(tenant_id), Some(service_subject)) = (
        parsed.platform.tenant_id(),
        parsed.platform.service_subject(),
    ) else {
        eprintln!("asend-hosting remote-serve failed: platform configuration incomplete");
        return 1;
    };
    let server_config = HostingRemoteOpsServerConfig {
        tenant_id,
        service_subject,
        service_endpoint_id: parsed.service_endpoint,
        node_instance_generation: parsed.instance_generation,
        event_limit: parsed.limit,
    };
    if let Err(error) = server_config.validate() {
        eprintln!("asend-hosting remote-serve failed: {error}");
        return 1;
    }
    let listener = match tokio::net::TcpListener::bind(parsed.listen).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("asend-hosting remote-serve bind failed: {error}");
            return 1;
        }
    };
    let local_addr = match listener.local_addr() {
        Ok(addr) => addr,
        Err(error) => {
            eprintln!("asend-hosting remote-serve local addr failed: {error}");
            return 1;
        }
    };
    println!(
        "asend-hosting remote-serve ready listen={} endpoint={} tenant={} service={} instance_generation={} remote_control={} content_access=false",
        local_addr,
        hex(&identity.endpoint_id()),
        hex(&tenant_id),
        subject_text(service_subject),
        parsed.instance_generation,
        asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let (_stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    match serve_hosting_remote_ops(
        listener,
        Arc::new(app),
        identity,
        server_config,
        Vec::new(),
        stop_rx,
    )
    .await
    {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("asend-hosting remote-serve failed: {error}");
            1
        }
    }
}

struct RemoteQueryArgs {
    data_dir: PathBuf,
    addr: SocketAddr,
    service: Subject,
    tenant: [u8; 16],
    node_endpoint: [u8; 32],
    instance_generation: u64,
    operation_id: Option<String>,
    replay_nonce: Option<[u8; 16]>,
    deadline_ms: Option<u64>,
    expires_at_ms: Option<u64>,
    timeout_ms: Option<u64>,
}

fn parse_remote_query_args(args: &[String], usage: &str) -> Result<RemoteQueryArgs, i32> {
    let mut data_dir = None;
    let mut addr = None;
    let mut domain = None;
    let mut peer = None;
    let mut tenant = None;
    let mut node_endpoint = None;
    let mut instance_generation = 1u64;
    let mut operation_id = None;
    let mut replay_nonce = None;
    let mut deadline_ms = None;
    let mut expires_at_ms = None;
    let mut timeout_ms = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{usage}");
                return Err(2);
            }
        };
        let parse_fail = |usage: &str| {
            eprintln!("invalid {flag}");
            eprintln!("{usage}");
            2
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--addr" => match value.parse::<SocketAddr>() {
                Ok(value) => addr = Some(value),
                Err(_) => return Err(parse_fail(usage)),
            },
            "--domain" => match parse_hex::<16>(value) {
                Some(value) => domain = Some(value),
                None => return Err(parse_fail(usage)),
            },
            "--peer" => match parse_hex::<16>(value) {
                Some(value) => peer = Some(value),
                None => return Err(parse_fail(usage)),
            },
            "--tenant" => match parse_hex::<16>(value) {
                Some(value) if value.iter().any(|byte| *byte != 0) => tenant = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            "--node-endpoint" => match parse_hex::<32>(value) {
                Some(value) if value.iter().any(|byte| *byte != 0) => node_endpoint = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            "--instance-generation" => match value.parse::<u64>() {
                Ok(value) if value > 0 => instance_generation = value,
                _ => return Err(parse_fail(usage)),
            },
            "--operation-id" if !value.is_empty() => operation_id = Some(value.to_string()),
            "--replay-nonce" => match parse_hex::<16>(value) {
                Some(value) if value.iter().any(|byte| *byte != 0) => replay_nonce = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            "--deadline-ms" => match value.parse::<u64>() {
                Ok(value) if value > 0 => deadline_ms = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            "--expires-at-ms" => match value.parse::<u64>() {
                Ok(value) if value > 0 => expires_at_ms = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            "--timeout-ms" => match value.parse::<u64>() {
                Ok(value) if value > 0 => timeout_ms = Some(value),
                _ => return Err(parse_fail(usage)),
            },
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{usage}");
                return Err(2);
            }
        }
    }
    let (Some(data_dir), Some(addr), Some(domain), Some(peer), Some(tenant), Some(node_endpoint)) =
        (data_dir, addr, domain, peer, tenant, node_endpoint)
    else {
        eprintln!("missing required remote query arguments");
        eprintln!("{usage}");
        return Err(2);
    };
    Ok(RemoteQueryArgs {
        data_dir,
        addr,
        service: Subject::new(domain, peer),
        tenant,
        node_endpoint,
        instance_generation,
        operation_id,
        replay_nonce,
        deadline_ms,
        expires_at_ms,
        timeout_ms,
    })
}

async fn run_remote_query(args: &[String], action: HostingRemoteAction, label: &str) -> i32 {
    let usage = format!(
        "usage: asend-cli hosting-platform-remote-{label} --data-dir DIR --addr ADDR --domain HEX --peer HEX --tenant HEX --node-endpoint HEX --instance-generation N [--operation-id ID] [--replay-nonce HEX] [--deadline-ms MS] [--expires-at-ms MS] [--timeout-ms MS]"
    );
    let parsed = match parse_remote_query_args(args, &usage) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting remote-{label} failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting remote-{label} failed: {error}");
            return 1;
        }
    };
    let identity = match app.identity() {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-hosting remote-{label} failed: {}", error.code);
            return 1;
        }
    };
    let now = now_ms();
    let deadline_ms = parsed.deadline_ms.unwrap_or(now + 5_000);
    let expires_at_ms = parsed.expires_at_ms.unwrap_or(now + 60_000);
    let operation_id = parsed
        .operation_id
        .unwrap_or_else(|| format!("cli-remote-{label}-{now}"));
    let replay_nonce = parsed.replay_nonce.unwrap_or_else(|| {
        let digest = asend_kernel::blake3_32(
            format!(
                "{}:{}:{}:{}",
                label,
                hex(&parsed.tenant),
                subject_text(parsed.service),
                operation_id
            )
            .as_bytes(),
        );
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&digest[..16]);
        if nonce.iter().all(|byte| *byte == 0) {
            nonce[0] = 1;
        }
        nonce
    });
    let digest = asend_kernel::blake3_32(
        format!(
            "{}:{}:{}:{}:{}",
            label,
            hex(&parsed.tenant),
            subject_text(parsed.service),
            operation_id,
            hex(&replay_nonce)
        )
        .as_bytes(),
    );
    let mut request_id = [0u8; 16];
    request_id.copy_from_slice(&digest[..16]);
    if request_id.iter().all(|byte| *byte == 0) {
        request_id[0] = 1;
    }
    let request = HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::PlatformOps,
        request_id,
        operation_id,
        request_digest: digest,
        tenant_id: parsed.tenant,
        service_subject: Some(parsed.service),
        instance_generation: parsed.instance_generation,
        caller_subject: parsed.service,
        caller_endpoint_id: identity.endpoint_id(),
        caller_group_id: None,
        caller_group_epoch: None,
        action,
        target_object_id: None,
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        deadline_ms,
        expires_at_ms,
        replay_nonce,
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    };
    let config = HostingRemoteOpsClientConfig {
        expected_node_endpoint_id: parsed.node_endpoint,
        timeout: parsed
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT),
    };
    match send_hosting_remote_ops_request(&identity, parsed.addr, &config, &request).await {
        Ok(response) => {
            println!(
                "asend-hosting remote-{label} result={} code={} state={} revision={} authoritative_query_required={} requires_authoritative_query={} payload={}",
                response.result.as_str(),
                response.result_code,
                response.state.as_deref().unwrap_or("-"),
                response
                    .revision
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                response.authoritative_query_required,
                response.requires_authoritative_query(),
                response.public_payload.as_deref().unwrap_or("-"),
            );
            if response.result == HostingRemoteResultClass::Success {
                0
            } else {
                1
            }
        }
        Err(error) => {
            eprintln!("asend-hosting remote-{label} failed: {error}");
            1
        }
    }
}

async fn run_remote_status(args: &[String]) -> i32 {
    run_remote_query(args, HostingRemoteAction::PlatformStatusRead, "status").await
}

async fn run_remote_events(args: &[String]) -> i32 {
    run_remote_query(args, HostingRemoteAction::PlatformEventsRead, "events").await
}

struct MemberServeArgs {
    data_dir: PathBuf,
    listen: SocketAddr,
    instance_generation: u64,
}

fn parse_member_serve_args(args: &[String]) -> Result<MemberServeArgs, i32> {
    const USAGE: &str = "usage: asend-cli hosting-member-serve --data-dir DIR --listen ADDR --instance-generation N";
    let mut data_dir = None;
    let mut listen = None;
    let mut instance_generation = 1u64;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--listen" => match value.parse::<SocketAddr>() {
                Ok(value) => listen = Some(value),
                Err(_) => {
                    eprintln!("invalid --listen");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            "--instance-generation" => match value.parse::<u64>() {
                Ok(value) if value > 0 => instance_generation = value,
                _ => {
                    eprintln!("invalid --instance-generation");
                    eprintln!("{USAGE}");
                    return Err(2);
                }
            },
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        }
    }
    let (Some(data_dir), Some(listen)) = (data_dir, listen) else {
        eprintln!("missing --data-dir/--listen");
        eprintln!("{USAGE}");
        return Err(2);
    };
    Ok(MemberServeArgs {
        data_dir,
        listen,
        instance_generation,
    })
}

async fn run_member_serve(args: &[String]) -> i32 {
    let parsed = match parse_member_serve_args(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting member-serve failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting member-serve failed: {error}");
            return 1;
        }
    };
    let identity = match app.identity() {
        Ok(identity) => Arc::new(identity),
        Err(error) => {
            eprintln!("asend-hosting member-serve failed: {}", error.code);
            return 1;
        }
    };
    let config = HostingMemberServerConfig {
        node_instance_generation: parsed.instance_generation,
    };
    if let Err(error) = config.validate() {
        eprintln!("asend-hosting member-serve failed: {error}");
        return 1;
    }
    let listener = match tokio::net::TcpListener::bind(parsed.listen).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("asend-hosting member-serve bind failed: {error}");
            return 1;
        }
    };
    let local_addr = match listener.local_addr() {
        Ok(addr) => addr,
        Err(error) => {
            eprintln!("asend-hosting member-serve local addr failed: {error}");
            return 1;
        }
    };
    println!(
        "asend-hosting member-serve ready listen={} endpoint={} instance_generation={} remote_control={}",
        local_addr,
        hex(&identity.endpoint_id()),
        parsed.instance_generation,
        asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let (_stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    match serve_hosting_remote_member(
        listener,
        Arc::new(app),
        identity,
        config,
        Vec::new(),
        stop_rx,
    )
    .await
    {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("asend-hosting member-serve failed: {error}");
            1
        }
    }
}

#[cfg(feature = "transfer")]
struct MemberRetrieveArgs {
    data_dir: PathBuf,
    addr: SocketAddr,
    member: Subject,
    group_id: [u8; 16],
    group_epoch: u64,
    tenant: [u8; 16],
    node_endpoint: [u8; 32],
    instance_generation: u64,
    object_id: [u8; 16],
    file_name: String,
    operation_id: Option<String>,
    replay_nonce: Option<[u8; 16]>,
    deadline_ms: Option<u64>,
    expires_at_ms: Option<u64>,
    timeout_ms: Option<u64>,
}

#[cfg(feature = "transfer")]
fn parse_member_retrieve_args(args: &[String]) -> Result<MemberRetrieveArgs, i32> {
    const USAGE: &str = "usage: asend-cli hosting-member-retrieve --data-dir DIR --addr ADDR --domain HEX --peer HEX --group-id HEX --group-epoch N --tenant HEX --node-endpoint HEX --instance-generation N --object-id HEX --file-name NAME [--operation-id ID] [--replay-nonce HEX] [--deadline-ms MS] [--expires-at-ms MS] [--timeout-ms MS]";
    let mut data_dir = None;
    let mut addr = None;
    let mut domain = None;
    let mut peer = None;
    let mut group_id = None;
    let mut group_epoch = None;
    let mut tenant = None;
    let mut node_endpoint = None;
    let mut instance_generation = 1u64;
    let mut object_id = None;
    let mut file_name = None;
    let mut operation_id = None;
    let mut replay_nonce = None;
    let mut deadline_ms = None;
    let mut expires_at_ms = None;
    let mut timeout_ms = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        };
        let invalid = || {
            eprintln!("invalid {flag}");
            eprintln!("{USAGE}");
            2
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--addr" => addr = Some(value.parse::<SocketAddr>().map_err(|_| invalid())?),
            "--domain" => domain = Some(parse_hex::<16>(value).ok_or_else(invalid)?),
            "--peer" => peer = Some(parse_hex::<16>(value).ok_or_else(invalid)?),
            "--group-id" => {
                let id = parse_hex::<16>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                group_id = Some(id);
            }
            "--group-epoch" => {
                group_epoch = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--tenant" => {
                let id = parse_hex::<16>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                tenant = Some(id);
            }
            "--node-endpoint" => {
                let id = parse_hex::<32>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                node_endpoint = Some(id);
            }
            "--instance-generation" => {
                instance_generation = value
                    .parse::<u64>()
                    .ok()
                    .filter(|value| *value > 0)
                    .ok_or_else(invalid)?;
            }
            "--object-id" => {
                let id = parse_hex::<16>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                object_id = Some(id);
            }
            "--file-name" if !value.is_empty() => file_name = Some(value.to_string()),
            "--operation-id" if !value.is_empty() => operation_id = Some(value.to_string()),
            "--replay-nonce" => {
                let id = parse_hex::<16>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                replay_nonce = Some(id);
            }
            "--deadline-ms" => {
                deadline_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--expires-at-ms" => {
                expires_at_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--timeout-ms" => {
                timeout_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return Err(2);
            }
        }
    }
    let (
        Some(data_dir),
        Some(addr),
        Some(domain),
        Some(peer),
        Some(group_id),
        Some(group_epoch),
        Some(tenant),
        Some(node_endpoint),
        Some(object_id),
        Some(file_name),
    ) = (
        data_dir,
        addr,
        domain,
        peer,
        group_id,
        group_epoch,
        tenant,
        node_endpoint,
        object_id,
        file_name,
    )
    else {
        eprintln!("missing required member retrieve arguments");
        eprintln!("{USAGE}");
        return Err(2);
    };
    Ok(MemberRetrieveArgs {
        data_dir,
        addr,
        member: Subject::new(domain, peer),
        group_id,
        group_epoch,
        tenant,
        node_endpoint,
        instance_generation,
        object_id,
        file_name,
        operation_id,
        replay_nonce,
        deadline_ms,
        expires_at_ms,
        timeout_ms,
    })
}

#[cfg(feature = "transfer")]
async fn run_member_retrieve(args: &[String]) -> i32 {
    let parsed = match parse_member_retrieve_args(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting member-retrieve failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting member-retrieve failed: {error}");
            return 1;
        }
    };
    let identity = match app.identity() {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!("asend-hosting member-retrieve failed: {}", error.code);
            return 1;
        }
    };
    let now = now_ms();
    let deadline_ms = parsed.deadline_ms.unwrap_or(now + 5_000);
    let expires_at_ms = parsed.expires_at_ms.unwrap_or(now + 60_000);
    let operation_id = parsed
        .operation_id
        .unwrap_or_else(|| format!("cli-member-{now}"));
    let member_text = subject_text(parsed.member);
    let object_hex = hex(&parsed.object_id);
    let replay_nonce = parsed.replay_nonce.unwrap_or_else(|| {
        derive_id(&format!(
            "member-retrieve:{}:{}:{}:{}",
            member_text,
            hex(&parsed.group_id),
            object_hex,
            operation_id
        ))
    });
    let digest = digest_from_seed(&format!(
        "member-retrieve:{}:{}:{}:{}:{}",
        member_text,
        hex(&parsed.group_id),
        object_hex,
        operation_id,
        hex(&replay_nonce)
    ));
    let mut request_id = [0u8; 16];
    request_id.copy_from_slice(&digest[..16]);
    if request_id.iter().all(|byte| *byte == 0) {
        request_id[0] = 1;
    }
    let request = HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::MemberContent,
        request_id,
        operation_id: operation_id.clone(),
        request_digest: digest,
        tenant_id: parsed.tenant,
        service_subject: None,
        instance_generation: parsed.instance_generation,
        caller_subject: parsed.member,
        caller_endpoint_id: identity.endpoint_id(),
        caller_group_id: Some(parsed.group_id),
        caller_group_epoch: Some(parsed.group_epoch),
        action: HostingRemoteAction::MemberRetrieve,
        target_object_id: Some(parsed.object_id),
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        deadline_ms,
        expires_at_ms,
        replay_nonce,
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    };
    let config = HostingRemoteOpsClientConfig {
        expected_node_endpoint_id: parsed.node_endpoint,
        timeout: parsed
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT),
    };
    let retrieved =
        match retrieve_hosting_member_object(&identity, parsed.addr, &config, &request).await {
            Ok(retrieved) => retrieved,
            Err(error) => {
                eprintln!("asend-hosting member-retrieve failed: {error}");
                return 1;
            }
        };
    let caller = match app.caller(CallerKind::Cli, parsed.member) {
        Ok(caller) => caller,
        Err(error) => {
            eprintln!("asend-hosting member-retrieve failed: {}", error.code);
            return 1;
        }
    };
    let mut origin_domain = [0u8; 16];
    let mut origin_peer = [0u8; 16];
    origin_domain.copy_from_slice(&parsed.node_endpoint[..16]);
    origin_peer.copy_from_slice(&parsed.node_endpoint[16..]);
    if origin_domain.iter().all(|byte| *byte == 0) {
        origin_domain[0] = 1;
    }
    if origin_peer.iter().all(|byte| *byte == 0) {
        origin_peer[0] = 1;
    }
    let origin_subject = Subject::new(origin_domain, origin_peer);
    let save_request = HostingRemoteLocalSaveRequest {
        operation_id: format!("{operation_id}-save"),
        caller,
        object_id: retrieved.object_id,
        manifest_id: retrieved.manifest_id,
        hosted_final_digest: retrieved.final_digest,
        size_bytes: retrieved.size_bytes,
        file_name: parsed.file_name,
        origin_subject,
        origin_endpoint_id: parsed.node_endpoint,
        conversation_id: None,
        bytes: retrieved.bytes,
    };
    match app.save_hosting_object_remote_local(&save_request) {
        Ok(saved) => {
            println!(
                "asend-hosting member-retrieve object_id={} transfer_id={} manifest_id={} hosted_final_digest={} final_digest={} state={} member_saved={} saved_evidence={} saved_barrier={} delivered_bytes={}",
                hex(&saved.object_id),
                hex(&saved.transfer_id),
                hex(&saved.manifest_id),
                hex(&saved.hosted_final_digest),
                hex(&saved.final_digest),
                saved.state,
                saved.member_saved,
                saved.saved_evidence,
                saved.saved_barrier,
                saved.delivered_bytes,
            );
            0
        }
        Err(error) => {
            eprintln!(
                "asend-hosting member-retrieve failed: {}: {}",
                error.code, error.message
            );
            1
        }
    }
}

struct MemberControlArgs {
    data_dir: PathBuf,
    addr: SocketAddr,
    member: Subject,
    group_id: [u8; 16],
    group_epoch: u64,
    tenant: [u8; 16],
    node_endpoint: [u8; 32],
    instance_generation: u64,
    operation_id: Option<String>,
    replay_nonce: Option<[u8; 16]>,
    deadline_ms: Option<u64>,
    expires_at_ms: Option<u64>,
    timeout_ms: Option<u64>,
    object_id: Option<[u8; 16]>,
    contribution_id: Option<[u8; 16]>,
    expected_revision: Option<u64>,
    consent: Option<bool>,
    max_bandwidth_bps: Option<u64>,
    bytes: Option<u64>,
}

fn parse_member_control_args(args: &[String], usage: &str) -> Result<MemberControlArgs, i32> {
    let mut data_dir = None;
    let mut addr = None;
    let mut domain = None;
    let mut peer = None;
    let mut group_id = None;
    let mut group_epoch = None;
    let mut tenant = None;
    let mut node_endpoint = None;
    let mut instance_generation = 1u64;
    let mut operation_id = None;
    let mut replay_nonce = None;
    let mut deadline_ms = None;
    let mut expires_at_ms = None;
    let mut timeout_ms = None;
    let mut object_id = None;
    let mut contribution_id = None;
    let mut expected_revision = None;
    let mut consent = None;
    let mut max_bandwidth_bps = None;
    let mut bytes = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{usage}");
                return Err(2);
            }
        };
        let invalid = || {
            eprintln!("invalid {flag}");
            eprintln!("{usage}");
            2
        };
        let parse_id16 = |value: &str| -> Result<[u8; 16], i32> {
            let id = parse_hex::<16>(value).ok_or_else(invalid)?;
            if id.iter().all(|byte| *byte == 0) {
                return Err(invalid());
            }
            Ok(id)
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--addr" => addr = Some(value.parse::<SocketAddr>().map_err(|_| invalid())?),
            "--domain" => domain = Some(parse_hex::<16>(value).ok_or_else(invalid)?),
            "--peer" => peer = Some(parse_hex::<16>(value).ok_or_else(invalid)?),
            "--group-id" => group_id = Some(parse_id16(value)?),
            "--group-epoch" => {
                group_epoch = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--tenant" => tenant = Some(parse_id16(value)?),
            "--node-endpoint" => {
                let id = parse_hex::<32>(value).ok_or_else(invalid)?;
                if id.iter().all(|byte| *byte == 0) {
                    return Err(invalid());
                }
                node_endpoint = Some(id);
            }
            "--instance-generation" => {
                instance_generation = value
                    .parse::<u64>()
                    .ok()
                    .filter(|value| *value > 0)
                    .ok_or_else(invalid)?;
            }
            "--operation-id" if !value.is_empty() => operation_id = Some(value.to_string()),
            "--replay-nonce" => replay_nonce = Some(parse_id16(value)?),
            "--deadline-ms" => {
                deadline_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--expires-at-ms" => {
                expires_at_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--timeout-ms" => {
                timeout_ms = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--object-id" => object_id = Some(parse_id16(value)?),
            "--contribution-id" => contribution_id = Some(parse_id16(value)?),
            "--expected-revision" => {
                expected_revision = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--consent" => {
                consent = Some(match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(invalid()),
                })
            }
            "--max-bandwidth-bps" => {
                max_bandwidth_bps = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            "--bytes" => {
                bytes = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(invalid)?,
                )
            }
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{usage}");
                return Err(2);
            }
        }
    }
    let (
        Some(data_dir),
        Some(addr),
        Some(domain),
        Some(peer),
        Some(group_id),
        Some(group_epoch),
        Some(tenant),
        Some(node_endpoint),
    ) = (
        data_dir,
        addr,
        domain,
        peer,
        group_id,
        group_epoch,
        tenant,
        node_endpoint,
    )
    else {
        eprintln!("missing required member contribution arguments");
        eprintln!("{usage}");
        return Err(2);
    };
    Ok(MemberControlArgs {
        data_dir,
        addr,
        member: Subject::new(domain, peer),
        group_id,
        group_epoch,
        tenant,
        node_endpoint,
        instance_generation,
        operation_id,
        replay_nonce,
        deadline_ms,
        expires_at_ms,
        timeout_ms,
        object_id,
        contribution_id,
        expected_revision,
        consent,
        max_bandwidth_bps,
        bytes,
    })
}

async fn run_member_contribute(args: &[String], action: HostingRemoteAction, label: &str) -> i32 {
    let usage = format!(
        "usage: asend-cli hosting-member-contribute-{label} --data-dir DIR --addr ADDR --domain HEX --peer HEX --group-id HEX --group-epoch N --tenant HEX --node-endpoint HEX --instance-generation N [--operation-id ID] [--object-id HEX] [--consent true|false] [--max-bandwidth-bps N] [--contribution-id HEX] [--bytes N] [--expected-revision N] [--replay-nonce HEX] [--deadline-ms MS] [--expires-at-ms MS] [--timeout-ms MS]"
    );
    let parsed = match parse_member_control_args(args, &usage) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let (target_object_id, target_contribution_id, consent, max_bps, byte_count, expected_rev) =
        match action {
            HostingRemoteAction::ContributionEnable => {
                let Some(object_id) = parsed.object_id else {
                    eprintln!("missing --object-id");
                    return 2;
                };
                let Some(consent) = parsed.consent else {
                    eprintln!("missing --consent");
                    return 2;
                };
                let Some(max_bps) = parsed.max_bandwidth_bps else {
                    eprintln!("missing --max-bandwidth-bps");
                    return 2;
                };
                (
                    Some(object_id),
                    None,
                    Some(consent),
                    Some(max_bps),
                    None,
                    None,
                )
            }
            HostingRemoteAction::ContributionUpload => {
                let Some(contribution_id) = parsed.contribution_id else {
                    eprintln!("missing --contribution-id");
                    return 2;
                };
                let Some(bytes) = parsed.bytes else {
                    eprintln!("missing --bytes");
                    return 2;
                };
                (None, Some(contribution_id), None, None, Some(bytes), None)
            }
            HostingRemoteAction::ContributionStop => {
                let Some(contribution_id) = parsed.contribution_id else {
                    eprintln!("missing --contribution-id");
                    return 2;
                };
                let Some(expected_revision) = parsed.expected_revision else {
                    eprintln!("missing --expected-revision");
                    return 2;
                };
                (
                    None,
                    Some(contribution_id),
                    None,
                    None,
                    None,
                    Some(expected_revision),
                )
            }
            _ => return 2,
        };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting member-contribute-{label} failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting member-contribute-{label} failed: {error}");
            return 1;
        }
    };
    let identity = match app.identity() {
        Ok(identity) => identity,
        Err(error) => {
            eprintln!(
                "asend-hosting member-contribute-{label} failed: {}",
                error.code
            );
            return 1;
        }
    };
    let now = now_ms();
    let expires_at_ms = parsed.expires_at_ms.unwrap_or(now + 60_000);
    let deadline_ms = parsed.deadline_ms.unwrap_or(now + 5_000);
    let operation_id = parsed
        .operation_id
        .unwrap_or_else(|| format!("cli-member-contribute-{label}-{now}"));
    let replay_nonce = parsed.replay_nonce.unwrap_or_else(|| {
        derive_id(&format!(
            "member-contribute-{label}:{}:{}:{}:{}:{}",
            subject_text(parsed.member),
            hex(&parsed.group_id),
            operation_id,
            target_object_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
            target_contribution_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
        ))
    });
    let digest = digest_from_seed(&format!(
        "member-contribute-{label}:{}:{}:{}:{}:{}",
        subject_text(parsed.member),
        hex(&parsed.group_id),
        operation_id,
        hex(&replay_nonce),
        target_object_id
            .map(|id| hex(&id))
            .unwrap_or_else(|| "-".to_string())
    ));
    let mut request_id = [0u8; 16];
    request_id.copy_from_slice(&digest[..16]);
    if request_id.iter().all(|byte| *byte == 0) {
        request_id[0] = 1;
    }
    let request = HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::MemberContent,
        request_id,
        operation_id,
        request_digest: digest,
        tenant_id: parsed.tenant,
        service_subject: None,
        instance_generation: parsed.instance_generation,
        caller_subject: parsed.member,
        caller_endpoint_id: identity.endpoint_id(),
        caller_group_id: Some(parsed.group_id),
        caller_group_epoch: Some(parsed.group_epoch),
        action,
        target_object_id,
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id,
        expected_revision: expected_rev,
        writer_generation: None,
        deadline_ms,
        expires_at_ms,
        replay_nonce,
        old_writer_isolated: None,
        device_owner_consent: consent,
        byte_count,
        max_bandwidth_bps: max_bps,
    };
    let config = HostingRemoteOpsClientConfig {
        expected_node_endpoint_id: parsed.node_endpoint,
        timeout: parsed
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT),
    };
    match send_hosting_remote_member_request(&identity, parsed.addr, &config, &request).await {
        Ok(response) => {
            println!(
                "asend-hosting member-contribute-{label} result={} code={} state={} revision={} authoritative_query_required={} payload={}",
                response.result.as_str(),
                response.result_code,
                response.state.as_deref().unwrap_or("-"),
                response
                    .revision
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                response.authoritative_query_required,
                response.public_payload.as_deref().unwrap_or("-"),
            );
            if response.result == HostingRemoteResultClass::Success {
                0
            } else {
                1
            }
        }
        Err(error) => {
            eprintln!("asend-hosting member-contribute-{label} failed: {error}");
            1
        }
    }
}

async fn run_member_contribute_enable(args: &[String]) -> i32 {
    run_member_contribute(args, HostingRemoteAction::ContributionEnable, "enable").await
}

async fn run_member_contribute_upload(args: &[String]) -> i32 {
    run_member_contribute(args, HostingRemoteAction::ContributionUpload, "upload").await
}

async fn run_member_contribute_stop(args: &[String]) -> i32 {
    run_member_contribute(args, HostingRemoteAction::ContributionStop, "stop").await
}

pub async fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("hosting-platform-remote-serve") => run_remote_serve(&args[1..]).await,
        Some("hosting-platform-remote-status") => run_remote_status(&args[1..]).await,
        Some("hosting-platform-remote-events") => run_remote_events(&args[1..]).await,
        Some("hosting-member-serve") => run_member_serve(&args[1..]).await,
        #[cfg(feature = "transfer")]
        Some("hosting-member-retrieve") => run_member_retrieve(&args[1..]).await,
        #[cfg(not(feature = "transfer"))]
        Some("hosting-member-retrieve") => {
            eprintln!("hosting-member-retrieve requires the transfer feature");
            1
        }
        Some("hosting-member-contribute-enable") => run_member_contribute_enable(&args[1..]).await,
        Some("hosting-member-contribute-upload") => run_member_contribute_upload(&args[1..]).await,
        Some("hosting-member-contribute-stop") => run_member_contribute_stop(&args[1..]).await,
        _ => {
            eprintln!("usage: asend-cli hosting-platform-remote-serve|hosting-platform-remote-status|hosting-platform-remote-events ...");
            2
        }
    }
}
