use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "transfer")]
use asend_core::app::HostingLocalSaveRequest;
use asend_core::app::{
    CallerKind, HostingAssignmentCreateRequest, HostingAssignmentRevokeRequest,
    HostingCleanupRequest, HostingContributionEnableRequest, HostingContributionStopRequest,
    HostingContributionUploadRequest, HostingDeviceGrantRequest, HostingFileImportRequest,
    HostingGrantRevokeRequest, HostingGroupGrantRequest, HostingLeaseAcquireRequest,
    HostingNodeRegisterRequest, HostingPermitRequest, HostingPlatformAccessAction,
    HostingPlatformOpsSnapshot,
};
use asend_core::data_dir::DataDir;
use asend_kernel::config::{HostingPlatformConfig, HostingPlatformKey, HostingPlatformOverrides};
use asend_kernel::{HostingProviderKind, Subject};

use super::{hex, open_app, open_app_with_platform, parse_hex};

fn now_ms() -> u64 {
    SystemTime::now()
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

fn parse_hex_arg<const N: usize>(value: &str, flag: &str) -> Result<[u8; N], String> {
    parse_hex::<N>(value).ok_or_else(|| format!("invalid {flag}"))
}

fn parse_u64_arg(value: &str, flag: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(|| format!("invalid {flag}"))
}

fn parse_bool_arg(value: &str, flag: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("invalid {flag}")),
    }
}

fn child_operation(base: &str, suffix: &str) -> String {
    format!("{base}-{suffix}")
}

fn report_error(label: &str, error: asend_core::app::AppError) -> i32 {
    eprintln!(
        "asend-hosting {label} failed: {}: {}",
        error.code, error.message
    );
    1
}

struct SetupArgs {
    data_dir: PathBuf,
    operation_id: String,
    domain: [u8; 16],
    peer: [u8; 16],
    group_id: [u8; 16],
    endpoint_id: [u8; 32],
    service_domain: [u8; 16],
    service_peer: [u8; 16],
    storage_bytes: u64,
    retention_ms: u64,
    expires_at_ms: u64,
    device_generation: u64,
    instance_generation: u64,
    source_file: Option<PathBuf>,
    allow_contribute: bool,
    platform: HostingPlatformConfig,
}

fn parse_setup_args(args: &[String]) -> Result<SetupArgs, String> {
    let mut data_dir = None;
    let mut operation_id = None;
    let mut domain = None;
    let mut peer = None;
    let mut group_id = None;
    let mut endpoint_id = None;
    let mut service_domain = None;
    let mut service_peer = None;
    let mut storage_bytes = 4096u64;
    let mut retention_ms = 600_000u64;
    let mut expires_at_ms = None;
    let mut device_generation = 1u64;
    let mut instance_generation = 1u64;
    let mut source_file = None;
    let mut allow_contribute = false;
    let mut platform_enable = None;
    let mut platform_tenant = None;
    let mut platform_data_location = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = next_value(args, &mut index, flag)?;
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--operation-id" if !value.is_empty() => operation_id = Some(value.to_string()),
            "--domain" => domain = Some(parse_hex_arg::<16>(value, "--domain")?),
            "--peer" => peer = Some(parse_hex_arg::<16>(value, "--peer")?),
            "--group-id" => group_id = Some(parse_hex_arg::<16>(value, "--group-id")?),
            "--endpoint-id" => endpoint_id = Some(parse_hex_arg::<32>(value, "--endpoint-id")?),
            "--service-domain" => {
                service_domain = Some(parse_hex_arg::<16>(value, "--service-domain")?)
            }
            "--service-peer" => service_peer = Some(parse_hex_arg::<16>(value, "--service-peer")?),
            "--storage-bytes" => storage_bytes = parse_u64_arg(value, "--storage-bytes")?,
            "--retention-ms" => retention_ms = parse_u64_arg(value, "--retention-ms")?,
            "--expires-at-ms" => expires_at_ms = Some(parse_u64_arg(value, "--expires-at-ms")?),
            "--device-generation" => {
                device_generation = parse_u64_arg(value, "--device-generation")?
            }
            "--instance-generation" => {
                instance_generation = parse_u64_arg(value, "--instance-generation")?
            }
            "--file" if !value.is_empty() => source_file = Some(PathBuf::from(value)),
            "--allow-contribute" => allow_contribute = parse_bool_arg(value, "--allow-contribute")?,
            "--platform-enable" if !value.is_empty() => platform_enable = Some(value.to_string()),
            "--platform-tenant" if !value.is_empty() => platform_tenant = Some(value.to_string()),
            "--platform-data-location" if !value.is_empty() => {
                platform_data_location = Some(value.to_string())
            }
            _ => return Err(format!("invalid hosting-setup flag: {flag}")),
        }
    }
    let service_domain = service_domain.ok_or_else(|| "missing --service-domain".to_string())?;
    let service_peer = service_peer.ok_or_else(|| "missing --service-peer".to_string())?;
    let platform = if platform_enable.is_some()
        || platform_tenant.is_some()
        || platform_data_location.is_some()
    {
        let mut overrides = HostingPlatformOverrides::new();
        overrides
            .apply_cli_flag(
                "--platform-enable",
                platform_enable.as_deref().unwrap_or("false"),
            )
            .map_err(|error| error.to_string())?;
        if let Some(tenant) = platform_tenant {
            overrides
                .apply_cli_flag("--platform-tenant", &tenant)
                .map_err(|error| error.to_string())?;
        }
        if let Some(location) = platform_data_location {
            overrides
                .apply_cli_flag("--platform-data-location", &location)
                .map_err(|error| error.to_string())?;
        }
        overrides
            .apply_cli_flag("--platform-service-domain", &hex(&service_domain))
            .map_err(|error| error.to_string())?;
        overrides
            .apply_cli_flag("--platform-service-peer", &hex(&service_peer))
            .map_err(|error| error.to_string())?;
        overrides.resolve().map_err(|error| error.to_string())?
    } else {
        HostingPlatformConfig::default()
    };
    Ok(SetupArgs {
        data_dir: data_dir.ok_or_else(|| "missing --data-dir".to_string())?,
        operation_id: operation_id.unwrap_or_else(|| format!("cli-hosting-{}", now_ms())),
        domain: domain.ok_or_else(|| "missing --domain".to_string())?,
        peer: peer.ok_or_else(|| "missing --peer".to_string())?,
        group_id: group_id.ok_or_else(|| "missing --group-id".to_string())?,
        endpoint_id: endpoint_id.ok_or_else(|| "missing --endpoint-id".to_string())?,
        service_domain,
        service_peer,
        storage_bytes,
        retention_ms,
        expires_at_ms: expires_at_ms.ok_or_else(|| "missing --expires-at-ms".to_string())?,
        device_generation,
        instance_generation,
        source_file,
        allow_contribute,
        platform,
    })
}

fn run_setup(args: &[String]) -> i32 {
    let parsed = match parse_setup_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("usage: asend-cli hosting-setup --data-dir DIR --operation-id ID --domain HEX --peer HEX --group-id HEX --endpoint-id HEX --service-domain HEX --service-peer HEX --expires-at-ms MS [--storage-bytes N] [--retention-ms N] [--file PATH] [--allow-contribute true|false] [--platform-enable true --platform-tenant HEX --platform-data-location LABEL]");
            return 2;
        }
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting setup failed: {error}");
            return 1;
        }
    };
    let app = match open_app_with_platform(&guard, parsed.platform.clone()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting setup failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, Subject::new(parsed.domain, parsed.peer)) {
        Ok(caller) => caller,
        Err(error) => return report_error("setup", error),
    };
    let mut actions = vec!["storage".to_string(), "retrieve".to_string()];
    if parsed.allow_contribute {
        actions.push("contribute".to_string());
    }
    let (provider_kind, tenant_id) = if parsed.platform.is_enabled() {
        (HostingProviderKind::Platform, parsed.platform.tenant_id())
    } else {
        (HostingProviderKind::SelfHosted, None)
    };
    let node = match app.register_hosting_node(&HostingNodeRegisterRequest {
        operation_id: child_operation(&parsed.operation_id, "node"),
        caller,
        endpoint_id: parsed.endpoint_id,
        service_subject: Subject::new(parsed.service_domain, parsed.service_peer),
        provider_kind,
        tenant_id,
        instance_generation: parsed.instance_generation,
        capabilities: actions.clone(),
    }) {
        Ok(node) => node,
        Err(error) => return report_error("setup", error),
    };
    let device = match app.create_hosting_device_grant(&HostingDeviceGrantRequest {
        operation_id: child_operation(&parsed.operation_id, "device"),
        caller,
        node_id: node.node_id,
        actions: actions.clone(),
        storage_limit_bytes: parsed.storage_bytes,
        bandwidth_limit_bps: 1_000_000,
        retention_ms: parsed.retention_ms,
        expires_at_ms: parsed.expires_at_ms,
        device_generation: parsed.device_generation,
    }) {
        Ok(grant) => grant,
        Err(error) => return report_error("setup", error),
    };
    let group = match app.create_hosting_group_grant(&HostingGroupGrantRequest {
        operation_id: child_operation(&parsed.operation_id, "group"),
        caller,
        node_id: node.node_id,
        group_id: parsed.group_id,
        actions: actions.clone(),
        storage_limit_bytes: parsed.storage_bytes,
        bandwidth_limit_bps: 1_000_000,
        retention_ms: parsed.retention_ms,
        expires_at_ms: parsed.expires_at_ms,
        device_generation: parsed.device_generation,
    }) {
        Ok(grant) => grant,
        Err(error) => return report_error("setup", error),
    };
    let permit = match app.issue_hosting_permit(&HostingPermitRequest {
        operation_id: child_operation(&parsed.operation_id, "permit"),
        caller,
        node_id: node.node_id,
        group_id: parsed.group_id,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        expected_device_revision: device.revision,
        expected_group_revision: group.revision,
        expected_device_generation: parsed.device_generation,
        expected_instance_generation: parsed.instance_generation,
        expires_at_ms: parsed.expires_at_ms,
    }) {
        Ok(permit) => permit,
        Err(error) => return report_error("setup", error),
    };
    let assignment = match app.create_hosting_assignment(&HostingAssignmentCreateRequest {
        operation_id: child_operation(&parsed.operation_id, "assignment"),
        caller,
        permit_id: permit.grant_id,
    }) {
        Ok(assignment) => assignment,
        Err(error) => return report_error("setup", error),
    };
    let lease = match app.acquire_hosting_lease(&HostingLeaseAcquireRequest {
        operation_id: child_operation(&parsed.operation_id, "lease"),
        caller,
        assignment_id: assignment.assignment_id,
        lease_until_ms: parsed.expires_at_ms,
    }) {
        Ok(outcome) => outcome,
        Err(error) => return report_error("setup", error),
    };
    let (object_id, state) = match &parsed.source_file {
        Some(path) => match app.import_hosting_file(&HostingFileImportRequest {
            operation_id: child_operation(&parsed.operation_id, "import"),
            caller,
            assignment_id: assignment.assignment_id,
            lease_id: lease.lease.lease_id,
            writer_generation: lease.assignment.writer_generation,
            source_path: path.clone(),
            retention_ms: parsed.retention_ms,
        }) {
            Ok(object) => (hex(&object.object_id), object.state.as_str().to_string()),
            Err(error) => return report_error("setup", error),
        },
        None => ("-".to_string(), "CONFIGURED".to_string()),
    };
    println!(
        "asend-hosting setup operation_id={} provider={} tenant={} group_id={} node_id={} device_grant_id={} group_grant_id={} permit_id={} assignment_id={} lease_id={} object_id={} state={}",
        parsed.operation_id,
        provider_kind.as_str(),
        tenant_id
            .map(|id| hex(&id))
            .unwrap_or_else(|| "-".to_string()),
        hex(&parsed.group_id),
        hex(&node.node_id),
        hex(&device.grant_id),
        hex(&group.grant_id),
        hex(&permit.grant_id),
        hex(&assignment.assignment_id),
        hex(&lease.lease.lease_id),
        object_id,
        state
    );
    0
}

fn parse_data_dir(args: &[String], usage: &str) -> Result<PathBuf, i32> {
    let mut data_dir = None;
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
        if flag == "--data-dir" && !value.is_empty() {
            data_dir = Some(PathBuf::from(value));
        } else {
            eprintln!("invalid flag: {flag}");
            eprintln!("{usage}");
            return Err(2);
        }
    }
    match data_dir {
        Some(dir) => Ok(dir),
        None => {
            eprintln!("missing --data-dir");
            eprintln!("{usage}");
            Err(2)
        }
    }
}

fn run_status(args: &[String]) -> i32 {
    let data_dir = match parse_data_dir(args, "usage: asend-cli hosting-status --data-dir DIR") {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let guard = match DataDir::open_read_only(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting status failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting status failed: {error}");
            return 1;
        }
    };
    let workspace = match app.hosting_workspace() {
        Ok(workspace) => workspace,
        Err(error) => return report_error("status", error),
    };
    let projection = &workspace.health;
    println!(
        "asend-hosting status available={} state={} reason_code={} items={} grants={} objects={} contributions={}",
        projection.available,
        projection.state.as_str(),
        projection.reason_code,
        projection.items.len(),
        projection.grants.len(),
        workspace.objects.len(),
        workspace.contributions.len()
    );
    for item in &projection.items {
        let mut line = format!(
            "asend-hosting item assignment_id={} group_id={} node_id={} state={} health={} quota_bytes={} used_bytes={} revision={} lease_id={}",
            hex(&item.assignment_id),
            hex(&item.group_id),
            hex(&item.node_id),
            item.assignment_state.as_str(),
            item.health.as_str(),
            item.quota_bytes,
            item.used_bytes,
            item.revision,
            item.lease_id.map(|id| hex(&id)).unwrap_or_else(|| "-".to_string()),
        );
        for (name, check) in &item.checks {
            line.push(' ');
            line.push_str(name);
            line.push('=');
            line.push_str(check.state.as_str());
            line.push('(');
            line.push_str(&check.reason_code);
            line.push(')');
        }
        println!("{line}");
    }
    for grant in &projection.grants {
        println!(
            "asend-hosting grant grant_id={} kind={} group_id={} state={} revision={} expires_at_ms={}",
            hex(&grant.grant_id),
            grant.kind.as_str(),
            grant
                .group_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
            grant.state.as_str(),
            grant.revision,
            grant.expires_at_ms
        );
    }
    for object in &workspace.objects {
        println!(
            "asend-hosting object object_id={} manifest_id={} final_digest={} group_id={} assignment_id={} state={} size_bytes={} retention_until_ms={} replica_count={} verified_at_ms={} revision={}",
            hex(&object.object_id),
            hex(&object.manifest_id),
            hex(&object.final_digest),
            hex(&object.group_id),
            hex(&object.assignment_id),
            object.state.as_str(),
            object.size_bytes,
            object.retention_until_ms,
            object.replica_count,
            object
                .verified_at_ms
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string()),
            object.revision
        );
    }
    for contribution in &workspace.contributions {
        println!(
            "asend-hosting contribution contribution_id={} object_id={} assignment_id={} group_id={} node_id={} member_domain={} member_peer={} state={} max_bandwidth_bps={} expires_at_ms={} uploaded_bytes={} revision={}",
            hex(&contribution.contribution_id),
            hex(&contribution.object_id),
            hex(&contribution.assignment_id),
            hex(&contribution.group_id),
            hex(&contribution.node_id),
            hex(&contribution.member.domain_id),
            hex(&contribution.member.peer_id),
            contribution.state.as_str(),
            contribution.max_bandwidth_bps,
            contribution.expires_at_ms,
            contribution.uploaded_bytes,
            contribution.revision
        );
    }
    0
}

fn run_events(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-events --data-dir DIR [--limit N]";
    let mut data_dir = None;
    let mut limit = 50usize;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = match next_value(args, &mut index, flag) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                eprintln!("{USAGE}");
                return 2;
            }
        };
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--limit" => match value.parse::<usize>() {
                Ok(value) if (1..=200).contains(&value) => limit = value,
                _ => {
                    eprintln!("invalid --limit");
                    return 2;
                }
            },
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let Some(data_dir) = data_dir else {
        eprintln!("missing --data-dir");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_read_only(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting events failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting events failed: {error}");
            return 1;
        }
    };
    let events = match app.hosting_events(limit) {
        Ok(events) => events,
        Err(error) => return report_error("events", error),
    };
    for event in events {
        println!(
            "asend-hosting event id={} kind={} result={} target_kind={} target={} revision={} at_ms={}",
            event.event_id,
            event.kind.as_str(),
            event.result_code,
            event.target_kind.as_str(),
            hex(&event.target_id),
            event.revision,
            event.at_ms
        );
    }
    0
}

type HostingActorArgs = (PathBuf, Subject, Vec<(String, String)>);

fn parse_actor_flags(args: &[String], usage: &str) -> Result<HostingActorArgs, i32> {
    let mut data_dir = None;
    let mut domain = None;
    let mut peer = None;
    let mut rest = Vec::new();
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
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--domain" => match parse_hex::<16>(value) {
                Some(value) => domain = Some(value),
                None => {
                    eprintln!("invalid --domain");
                    return Err(2);
                }
            },
            "--peer" => match parse_hex::<16>(value) {
                Some(value) => peer = Some(value),
                None => {
                    eprintln!("invalid --peer");
                    return Err(2);
                }
            },
            _ => rest.push((flag.to_string(), value.to_string())),
        }
    }
    let Some(data_dir) = data_dir else {
        eprintln!("missing --data-dir");
        eprintln!("{usage}");
        return Err(2);
    };
    let (Some(domain), Some(peer)) = (domain, peer) else {
        eprintln!("missing --domain or --peer");
        eprintln!("{usage}");
        return Err(2);
    };
    Ok((data_dir, Subject::new(domain, peer), rest))
}

fn run_revoke(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-revoke --data-dir DIR --domain HEX --peer HEX (--grant-id HEX --expected-revision N | --assignment-id HEX --expected-revision N)";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut grant_id = None;
    let mut assignment_id = None;
    let mut expected_revision = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--grant-id" => grant_id = parse_hex::<16>(&value),
            "--assignment-id" => assignment_id = parse_hex::<16>(&value),
            "--expected-revision" => {
                expected_revision = value.parse::<u64>().ok().filter(|v| *v > 0)
            }
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (Some(expected_revision), true) = (
        expected_revision,
        grant_id.is_some() ^ assignment_id.is_some(),
    ) else {
        eprintln!("invalid revoke target or --expected-revision");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting revoke failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting revoke failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("revoke", error),
    };
    if let Some(grant_id) = grant_id {
        match app.revoke_hosting_grant(&HostingGrantRevokeRequest {
            operation_id: format!("cli-revoke-{}", now_ms()),
            caller,
            grant_id,
            expected_revision,
        }) {
            Ok(grant) => {
                println!(
                    "asend-hosting revoke kind=grant id={} state={} revision={}",
                    hex(&grant.grant_id),
                    grant.state.as_str(),
                    grant.revision
                );
                0
            }
            Err(error) => report_error("revoke", error),
        }
    } else {
        let assignment_id = assignment_id.expect("checked target");
        match app.revoke_hosting_assignment(&HostingAssignmentRevokeRequest {
            operation_id: format!("cli-revoke-{}", now_ms()),
            caller,
            assignment_id,
            expected_revision,
        }) {
            Ok(assignment) => {
                println!(
                    "asend-hosting revoke kind=assignment id={} state={} revision={}",
                    hex(&assignment.assignment_id),
                    assignment.state.as_str(),
                    assignment.revision
                );
                0
            }
            Err(error) => report_error("revoke", error),
        }
    }
}

fn run_cleanup(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-cleanup --data-dir DIR --domain HEX --peer HEX --assignment-id HEX [--operation-id ID]";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut assignment_id = None;
    let mut operation_id = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--assignment-id" => assignment_id = parse_hex::<16>(&value),
            "--operation-id" if !value.is_empty() => operation_id = Some(value),
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let Some(assignment_id) = assignment_id else {
        eprintln!("missing --assignment-id");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting cleanup failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting cleanup failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("cleanup", error),
    };
    match app.cleanup_hosting_assignment(&HostingCleanupRequest {
        operation_id: operation_id.unwrap_or_else(|| format!("cli-cleanup-{}", now_ms())),
        caller,
        assignment_id,
    }) {
        Ok(outcome) => {
            println!(
                "asend-hosting cleanup assignment_id={} objects_stopped={} replicas_marked_removed={} controlled_replicas_erased={} complete={} user_local_copies_removed={} obligations={}",
                hex(&outcome.assignment.assignment_id),
                outcome.objects_stopped,
                outcome.replicas_marked_removed,
                outcome.controlled_replicas_erased,
                outcome.complete,
                outcome.user_local_copies_removed,
                outcome.remaining_obligations.join(",")
            );
            0
        }
        Err(error) => report_error("cleanup", error),
    }
}

#[cfg(feature = "transfer")]
fn run_download(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-download --data-dir DIR --domain HEX --peer HEX --object-id HEX --file-name NAME [--operation-id ID] [--conversation-id HEX]";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut object_id = None;
    let mut file_name = None;
    let mut operation_id = None;
    let mut conversation_id = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--object-id" => object_id = parse_hex::<16>(&value),
            "--file-name" if !value.is_empty() => file_name = Some(value),
            "--operation-id" if !value.is_empty() => operation_id = Some(value),
            "--conversation-id" => conversation_id = parse_hex::<16>(&value),
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (Some(object_id), Some(file_name)) = (object_id, file_name) else {
        eprintln!("missing or invalid --object-id/--file-name");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting download failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting download failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("download", error),
    };
    match app.save_hosting_object_local(&HostingLocalSaveRequest {
        operation_id: operation_id.unwrap_or_else(|| format!("cli-download-{}", now_ms())),
        caller,
        object_id,
        file_name,
        conversation_id,
    }) {
        Ok(outcome) => {
            println!(
                "asend-hosting download object_id={} transfer_id={} manifest_id={} state={} member_saved={} saved_evidence={} saved_barrier={} delivered_bytes={}",
                hex(&outcome.object_id),
                hex(&outcome.transfer_id),
                hex(&outcome.manifest_id),
                outcome.state,
                outcome.member_saved,
                outcome.saved_evidence,
                outcome.saved_barrier,
                outcome.delivered_bytes
            );
            0
        }
        Err(error) => report_error("download", error),
    }
}

#[cfg(not(feature = "transfer"))]
fn run_download(_args: &[String]) -> i32 {
    eprintln!("hosting-download requires the transfer feature");
    1
}

fn run_contribute_enable(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-contribute-enable --data-dir DIR --domain HEX --peer HEX --object-id HEX --consent true|false --max-bandwidth-bps N --expires-at-ms MS [--operation-id ID]";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut object_id = None;
    let mut consent = None;
    let mut max_bandwidth_bps = None;
    let mut expires_at_ms = None;
    let mut operation_id = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--object-id" => object_id = parse_hex::<16>(&value),
            "--consent" => consent = parse_bool_arg(&value, "--consent").ok(),
            "--max-bandwidth-bps" => {
                max_bandwidth_bps = parse_u64_arg(&value, "--max-bandwidth-bps").ok()
            }
            "--expires-at-ms" => expires_at_ms = parse_u64_arg(&value, "--expires-at-ms").ok(),
            "--operation-id" if !value.is_empty() => operation_id = Some(value),
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (Some(object_id), Some(consent), Some(max_bandwidth_bps), Some(expires_at_ms)) =
        (object_id, consent, max_bandwidth_bps, expires_at_ms)
    else {
        eprintln!("missing or invalid contribution enable argument");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting contribute-enable failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting contribute-enable failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("contribute-enable", error),
    };
    match app.enable_hosting_contribution(&HostingContributionEnableRequest {
        operation_id: operation_id.unwrap_or_else(|| format!("cli-contribute-enable-{}", now_ms())),
        caller,
        object_id,
        device_owner_consent: consent,
        max_bandwidth_bps,
        expires_at_ms,
    }) {
        Ok(contribution) => {
            println!(
                "asend-hosting contribute-enable object_id={} contribution_id={} state={} uploaded_bytes={} max_bandwidth_bps={} expires_at_ms={} revision={}",
                hex(&contribution.object_id),
                hex(&contribution.contribution_id),
                contribution.state.as_str(),
                contribution.uploaded_bytes,
                contribution.max_bandwidth_bps,
                contribution.expires_at_ms,
                contribution.revision
            );
            0
        }
        Err(error) => report_error("contribute-enable", error),
    }
}

fn run_contribute_upload(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-contribute-upload --data-dir DIR --domain HEX --peer HEX --contribution-id HEX --bytes N [--operation-id ID]";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut contribution_id = None;
    let mut bytes = None;
    let mut operation_id = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--contribution-id" => contribution_id = parse_hex::<16>(&value),
            "--bytes" => bytes = parse_u64_arg(&value, "--bytes").ok(),
            "--operation-id" if !value.is_empty() => operation_id = Some(value),
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (Some(contribution_id), Some(bytes)) = (contribution_id, bytes) else {
        eprintln!("missing or invalid contribution upload argument");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting contribute-upload failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting contribute-upload failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("contribute-upload", error),
    };
    match app.record_hosting_contribution_upload(&HostingContributionUploadRequest {
        operation_id: operation_id.unwrap_or_else(|| format!("cli-contribute-upload-{}", now_ms())),
        caller,
        contribution_id,
        bytes,
    }) {
        Ok(contribution) => {
            println!(
                "asend-hosting contribute-upload contribution_id={} state={} uploaded_bytes={} max_bandwidth_bps={} expires_at_ms={} revision={}",
                hex(&contribution.contribution_id),
                contribution.state.as_str(),
                contribution.uploaded_bytes,
                contribution.max_bandwidth_bps,
                contribution.expires_at_ms,
                contribution.revision
            );
            0
        }
        Err(error) => report_error("contribute-upload", error),
    }
}

fn run_contribute_stop(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-contribute-stop --data-dir DIR --domain HEX --peer HEX --contribution-id HEX --expected-revision N [--operation-id ID]";
    let (data_dir, actor, rest) = match parse_actor_flags(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut contribution_id = None;
    let mut expected_revision = None;
    let mut operation_id = None;
    for (flag, value) in rest {
        match flag.as_str() {
            "--contribution-id" => contribution_id = parse_hex::<16>(&value),
            "--expected-revision" => {
                expected_revision = value.parse::<u64>().ok().filter(|value| *value > 0)
            }
            "--operation-id" if !value.is_empty() => operation_id = Some(value),
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (Some(contribution_id), Some(expected_revision)) = (contribution_id, expected_revision)
    else {
        eprintln!("missing or invalid contribution stop argument");
        eprintln!("{USAGE}");
        return 2;
    };
    let guard = match DataDir::open_writable(&data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting contribute-stop failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting contribute-stop failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, actor) {
        Ok(caller) => caller,
        Err(error) => return report_error("contribute-stop", error),
    };
    match app.stop_hosting_contribution(&HostingContributionStopRequest {
        operation_id: operation_id.unwrap_or_else(|| format!("cli-contribute-stop-{}", now_ms())),
        caller,
        contribution_id,
        expected_revision,
    }) {
        Ok(contribution) => {
            println!(
                "asend-hosting contribute-stop contribution_id={} state={} uploaded_bytes={} max_bandwidth_bps={} expires_at_ms={} revision={}",
                hex(&contribution.contribution_id),
                contribution.state.as_str(),
                contribution.uploaded_bytes,
                contribution.max_bandwidth_bps,
                contribution.expires_at_ms,
                contribution.revision
            );
            0
        }
        Err(error) => report_error("contribute-stop", error),
    }
}

struct PlatformOpsArgs {
    data_dir: PathBuf,
    operator: Subject,
    platform: HostingPlatformConfig,
    limit: usize,
}

fn parse_platform_ops_args(args: &[String], usage: &str) -> Result<PlatformOpsArgs, i32> {
    let mut data_dir = None;
    let mut domain = None;
    let mut peer = None;
    let mut limit = 100usize;
    let mut overrides = HostingPlatformOverrides::new();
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
        match flag {
            "--data-dir" if !value.is_empty() => data_dir = Some(PathBuf::from(value)),
            "--domain" => match parse_hex::<16>(value) {
                Some(value) => domain = Some(value),
                None => {
                    eprintln!("invalid --domain");
                    eprintln!("{usage}");
                    return Err(2);
                }
            },
            "--peer" => match parse_hex::<16>(value) {
                Some(value) => peer = Some(value),
                None => {
                    eprintln!("invalid --peer");
                    eprintln!("{usage}");
                    return Err(2);
                }
            },
            "--limit" => match value.parse::<usize>() {
                Ok(value) if (1..=200).contains(&value) => limit = value,
                _ => {
                    eprintln!("invalid --limit");
                    eprintln!("{usage}");
                    return Err(2);
                }
            },
            _ if HostingPlatformKey::from_cli_flag(flag).is_some() => {
                if let Err(error) = overrides.apply_cli_flag(flag, value) {
                    eprintln!("{error}");
                    eprintln!("{usage}");
                    return Err(2);
                }
            }
            _ => {
                eprintln!("invalid flag: {flag}");
                eprintln!("{usage}");
                return Err(2);
            }
        }
    }
    let platform = match overrides.resolve() {
        Ok(platform) => platform,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("{usage}");
            return Err(2);
        }
    };
    let Some(data_dir) = data_dir else {
        eprintln!("missing --data-dir");
        eprintln!("{usage}");
        return Err(2);
    };
    let (Some(domain), Some(peer)) = (domain, peer) else {
        eprintln!("missing --domain or --peer");
        eprintln!("{usage}");
        return Err(2);
    };
    Ok(PlatformOpsArgs {
        data_dir,
        operator: Subject::new(domain, peer),
        platform,
        limit,
    })
}

fn subject_text(subject: Subject) -> String {
    format!("{}:{}", hex(&subject.domain_id), hex(&subject.peer_id))
}

fn optional_subject_text(subject: Option<Subject>) -> String {
    subject.map(subject_text).unwrap_or_else(|| "-".to_string())
}

fn print_platform_snapshot_items(snapshot: &HostingPlatformOpsSnapshot) {
    for object in &snapshot.objects {
        println!(
            "asend-hosting platform-object object_id={} assignment_id={} group_id={} state={} size_bytes={} retention_until_ms={} replica_count={} verified_at_ms={} revision={}",
            hex(&object.object_id),
            hex(&object.assignment_id),
            hex(&object.group_id),
            object.state.as_str(),
            object.size_bytes,
            object.retention_until_ms,
            object.replica_count,
            object
                .verified_at_ms
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string()),
            object.revision,
        );
    }
    for contribution in &snapshot.contributions {
        println!(
            "asend-hosting platform-contribution contribution_id={} object_id={} assignment_id={} group_id={} member_domain={} member_peer={} state={} max_bandwidth_bps={} expires_at_ms={} uploaded_bytes={} revision={}",
            hex(&contribution.contribution_id),
            hex(&contribution.object_id),
            hex(&contribution.assignment_id),
            hex(&contribution.group_id),
            hex(&contribution.member.domain_id),
            hex(&contribution.member.peer_id),
            contribution.state.as_str(),
            contribution.max_bandwidth_bps,
            contribution.expires_at_ms,
            contribution.uploaded_bytes,
            contribution.revision,
        );
    }
    for item in &snapshot.health.items {
        let lease_state = item
            .lease_id
            .and_then(|lease_id| {
                snapshot
                    .leases
                    .iter()
                    .find(|lease| lease.lease_id == lease_id)
            })
            .map(|lease| lease.state.as_str())
            .unwrap_or("-");
        println!(
            "asend-hosting platform-item assignment_id={} group_id={} node_id={} state={} health={} available={} quota_bytes={} used_bytes={} lease_id={} lease_state={} writer_generation={} revision={} reasons={}",
            hex(&item.assignment_id),
            hex(&item.group_id),
            hex(&item.node_id),
            item.assignment_state.as_str(),
            item.health.as_str(),
            item.available,
            item.quota_bytes,
            item.used_bytes,
            item.lease_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
            lease_state,
            item.writer_generation,
            item.revision,
            item.reason_codes.join(","),
        );
    }
    for lease in &snapshot.leases {
        println!(
            "asend-hosting platform-lease lease_id={} assignment_id={} owner_node_id={} state={} writer_generation={} expires_ms={} revision={} expired={}",
            hex(&lease.lease_id),
            hex(&lease.assignment_id),
            hex(&lease.owner_node_id),
            lease.state.as_str(),
            lease.writer_generation,
            lease.expires_ms,
            lease.revision,
            lease.expired,
        );
    }
    for grant in &snapshot.health.grants {
        println!(
            "asend-hosting platform-grant grant_id={} kind={} node_id={} group_id={} state={} revision={} expires_at_ms={}",
            hex(&grant.grant_id),
            grant.kind.as_str(),
            hex(&grant.subject_node),
            grant
                .group_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
            grant.state.as_str(),
            grant.revision,
            grant.expires_at_ms,
        );
    }
}

fn print_platform_events(events: &[asend_kernel::HostingEvent], prefix: &str) {
    for event in events {
        println!(
            "asend-hosting {prefix} id={} kind={} result={} actor={} service={} target_kind={} target={} revision={} tenant={} at_ms={}",
            event.event_id,
            event.kind.as_str(),
            event.result_code,
            subject_text(event.actor),
            optional_subject_text(event.service_subject),
            event.target_kind.as_str(),
            hex(&event.target_id),
            event.revision,
            event
                .tenant_id
                .map(|id| hex(&id))
                .unwrap_or_else(|| "-".to_string()),
            event.at_ms,
        );
    }
}

fn run_platform_status(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-platform-status --data-dir DIR --domain HEX --peer HEX --platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL [--limit N]";
    let parsed = match parse_platform_ops_args(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting platform-status failed: {error}");
            return 1;
        }
    };
    let app = match open_app_with_platform(&guard, parsed.platform.clone()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting platform-status failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, parsed.operator) {
        Ok(caller) => caller,
        Err(error) => return report_error("platform-status", error),
    };
    let tenant = parsed.platform.tenant_id().unwrap_or([0; 16]);
    if let Err(error) = app.record_platform_operator_access(
        &caller,
        tenant,
        HostingPlatformAccessAction::StatusRead,
    ) {
        return report_error("platform-status", error);
    }
    let snapshot = match app.hosting_platform_ops_snapshot(&caller, tenant, parsed.limit) {
        Ok(snapshot) => snapshot,
        Err(error) => return report_error("platform-status", error),
    };
    println!(
        "asend-hosting platform-status tenant={} service={} data_location={} state={} available={} items={} grants={} objects={} contributions={} leases={} audit_events={} result_codes={} remote_control={} remote_control_enabled=false content_access=false bypasses_user_grants=false force_takeover=false",
        hex(&snapshot.tenant_id),
        subject_text(snapshot.service_subject),
        snapshot.data_location,
        snapshot.health.state.as_str(),
        snapshot.health.available,
        snapshot.health.items.len(),
        snapshot.health.grants.len(),
        snapshot.objects.len(),
        snapshot.contributions.len(),
        snapshot.leases.len(),
        snapshot.audit.events_included,
        snapshot.audit.result_codes.join(","),
        snapshot.remote_control_contract,
    );
    print_platform_snapshot_items(&snapshot);
    0
}

fn run_platform_events(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-platform-events --data-dir DIR --domain HEX --peer HEX --platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL [--limit N]";
    let parsed = match parse_platform_ops_args(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_writable(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting platform-events failed: {error}");
            return 1;
        }
    };
    let app = match open_app_with_platform(&guard, parsed.platform.clone()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting platform-events failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, parsed.operator) {
        Ok(caller) => caller,
        Err(error) => return report_error("platform-events", error),
    };
    let tenant = parsed.platform.tenant_id().unwrap_or([0; 16]);
    if let Err(error) = app.record_platform_operator_access(
        &caller,
        tenant,
        HostingPlatformAccessAction::EventsRead,
    ) {
        return report_error("platform-events", error);
    }
    let events = match app.hosting_platform_events(&caller, tenant, parsed.limit) {
        Ok(events) => events,
        Err(error) => return report_error("platform-events", error),
    };
    println!(
        "asend-hosting platform-events tenant={} service={} count={} limit={} remote_control={}",
        hex(&tenant),
        subject_text(parsed.operator),
        events.len(),
        parsed.limit,
        asend_kernel::config::HOSTING_REMOTE_CONTROL_STATE,
    );
    print_platform_events(&events, "platform-event");
    0
}

fn run_platform_export(args: &[String]) -> i32 {
    const USAGE: &str = "usage: asend-cli hosting-platform-export --data-dir DIR --domain HEX --peer HEX --platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL [--limit N]";
    let parsed = match parse_platform_ops_args(args, USAGE) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let guard = match DataDir::open_read_only(&parsed.data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-hosting platform-export failed: {error}");
            return 1;
        }
    };
    let app = match open_app_with_platform(&guard, parsed.platform.clone()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-hosting platform-export failed: {error}");
            return 1;
        }
    };
    let caller = match app.caller(CallerKind::Cli, parsed.operator) {
        Ok(caller) => caller,
        Err(error) => return report_error("platform-export", error),
    };
    let tenant = parsed.platform.tenant_id().unwrap_or([0; 16]);
    let snapshot = match app.hosting_platform_ops_snapshot(&caller, tenant, parsed.limit) {
        Ok(snapshot) => snapshot,
        Err(error) => return report_error("platform-export", error),
    };
    println!(
        "asend-hosting platform-export format=1 write_performed=false tenant={} service={} data_location={} checked_at_ms={} state={} available={} items={} grants={} objects={} contributions={} leases={} audit_events={} result_codes={} remote_control={} remote_control_enabled=false content_access=false bypasses_user_grants=false force_takeover=false",
        hex(&snapshot.tenant_id),
        subject_text(snapshot.service_subject),
        snapshot.data_location,
        snapshot.checked_at_ms,
        snapshot.health.state.as_str(),
        snapshot.health.available,
        snapshot.health.items.len(),
        snapshot.health.grants.len(),
        snapshot.objects.len(),
        snapshot.contributions.len(),
        snapshot.leases.len(),
        snapshot.audit.events_included,
        snapshot.audit.result_codes.join(","),
        snapshot.remote_control_contract,
    );
    print_platform_snapshot_items(&snapshot);
    print_platform_events(&snapshot.audit_events, "platform-export-event");
    0
}

pub async fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("hosting-setup") => run_setup(&args[1..]),
        Some("hosting-status") => run_status(&args[1..]),
        Some("hosting-events") => run_events(&args[1..]),
        Some("hosting-revoke") => run_revoke(&args[1..]),
        Some("hosting-cleanup") => run_cleanup(&args[1..]),
        Some("hosting-download") => run_download(&args[1..]),
        Some("hosting-contribute-enable") => run_contribute_enable(&args[1..]),
        Some("hosting-contribute-upload") => run_contribute_upload(&args[1..]),
        Some("hosting-contribute-stop") => run_contribute_stop(&args[1..]),
        Some("hosting-platform-status") => run_platform_status(&args[1..]),
        Some("hosting-platform-events") => run_platform_events(&args[1..]),
        Some("hosting-platform-export") => run_platform_export(&args[1..]),
        _ => {
            eprintln!(
                "usage: asend-cli hosting-setup|hosting-status|hosting-events|hosting-revoke|hosting-cleanup|hosting-download|hosting-contribute-enable|hosting-contribute-upload|hosting-contribute-stop|hosting-platform-status|hosting-platform-events|hosting-platform-export ..."
            );
            2
        }
    }
}
