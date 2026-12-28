use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_store_sqlite::MessageStore;

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn platform_ops_cli_exports_only_public_audited_tenant_data_and_never_writes_on_export() {
    let dir = temp_dir("hosting-platform-ops-cli");
    let group_id = [0xcc; 16];
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(group_id, 1, &[(operator, [0x91; 32])])
        .unwrap();
    drop(store);
    let source_path = dir.join("platform-ops-secret.bin");
    let secret = "platform-ops-cli-secret-payload-must-not-export";
    std::fs::write(&source_path, secret).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let dir_str = dir.to_str().unwrap();
    let source_str = source_path.to_str().unwrap();
    let domain = "11".repeat(16);
    let peer = "12".repeat(16);
    let group = "cc".repeat(16);
    let endpoint = "91".repeat(32);
    let service = "51".repeat(16);
    let service_peer = "52".repeat(16);
    let tenant = "a1".repeat(16);
    let other_tenant = "b2".repeat(16);
    let setup = run(&[
        "hosting-setup",
        "--data-dir",
        dir_str,
        "--operation-id",
        "cli-ops-setup-1",
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--group-id",
        group.as_str(),
        "--endpoint-id",
        endpoint.as_str(),
        "--service-domain",
        service.as_str(),
        "--service-peer",
        service_peer.as_str(),
        "--storage-bytes",
        "4096",
        "--retention-ms",
        "600000",
        "--expires-at-ms",
        expires.as_str(),
        "--file",
        source_str,
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-data-location",
        "local-cli",
    ]);
    assert!(
        setup.status.success(),
        "setup stderr={}",
        String::from_utf8_lossy(&setup.stderr)
    );

    let status_args = [
        "hosting-platform-status",
        "--data-dir",
        dir_str,
        "--domain",
        service.as_str(),
        "--peer",
        service_peer.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-service-domain",
        service.as_str(),
        "--platform-service-peer",
        service_peer.as_str(),
        "--platform-data-location",
        "local-cli",
        "--limit",
        "100",
    ];
    let status = run(&status_args);
    assert!(
        status.status.success(),
        "status stderr={}",
        String::from_utf8_lossy(&status.stderr)
    );
    let status_out = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(
        status_out.contains("asend-hosting platform-status"),
        "{status_out}"
    );
    assert!(
        status_out.contains(&format!("tenant={tenant}")),
        "{status_out}"
    );
    assert!(
        status_out.contains(&format!("service={service}:{service_peer}")),
        "{status_out}"
    );
    assert!(
        status_out.contains("data_location=local-cli"),
        "{status_out}"
    );
    assert!(status_out.contains("items=1"), "{status_out}");
    assert!(status_out.contains("grants=3"), "{status_out}");
    assert!(status_out.contains("objects=1"), "{status_out}");
    assert!(status_out.contains("contributions=0"), "{status_out}");
    assert!(
        status_out.contains("platform-object object_id="),
        "{status_out}"
    );
    assert!(status_out.contains("leases=1"), "{status_out}");
    assert!(
        status_out.contains("remote_control=NOT_FROZEN"),
        "{status_out}"
    );
    assert!(
        status_out.contains("remote_control_enabled=false"),
        "{status_out}"
    );
    assert!(status_out.contains("content_access=false"), "{status_out}");
    assert!(
        status_out.contains("bypasses_user_grants=false"),
        "{status_out}"
    );
    assert!(status_out.contains("force_takeover=false"), "{status_out}");
    assert!(status_out.contains("platform-item"), "{status_out}");
    assert!(status_out.contains("lease_state=HELD"), "{status_out}");
    assert!(status_out.contains("platform-lease"), "{status_out}");
    assert!(status_out.contains("platform-grant"), "{status_out}");
    assert!(status_out.contains("PLATFORM_STATUS_READ"), "{status_out}");
    assert!(!status_out.contains(secret), "{status_out}");
    assert!(!status_out.contains("storage_ref"), "{status_out}");
    assert!(!status_out.contains(source_str), "{status_out}");

    let events = run(&[
        "hosting-platform-events",
        "--data-dir",
        dir_str,
        "--domain",
        service.as_str(),
        "--peer",
        service_peer.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-service-domain",
        service.as_str(),
        "--platform-service-peer",
        service_peer.as_str(),
        "--platform-data-location",
        "local-cli",
        "--limit",
        "100",
    ]);
    assert!(
        events.status.success(),
        "events stderr={}",
        String::from_utf8_lossy(&events.stderr)
    );
    let events_out = String::from_utf8_lossy(&events.stdout).to_string();
    assert!(
        events_out.contains("asend-hosting platform-events"),
        "{events_out}"
    );
    assert!(events_out.contains("PLATFORM_STATUS_READ"), "{events_out}");
    assert!(events_out.contains("PLATFORM_EVENTS_READ"), "{events_out}");
    assert!(events_out.contains("kind=platform_access"), "{events_out}");
    assert!(
        events_out.contains(&format!("service={service}:{service_peer}")),
        "{events_out}"
    );
    assert!(!events_out.contains(secret), "{events_out}");
    assert!(!events_out.contains("storage_ref"), "{events_out}");

    let db_path = dir.join("hosting.sqlite");
    let before_export = std::fs::read(&db_path).unwrap();
    let export = run(&[
        "hosting-platform-export",
        "--data-dir",
        dir_str,
        "--domain",
        service.as_str(),
        "--peer",
        service_peer.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-service-domain",
        service.as_str(),
        "--platform-service-peer",
        service_peer.as_str(),
        "--platform-data-location",
        "local-cli",
        "--limit",
        "100",
    ]);
    assert!(
        export.status.success(),
        "export stderr={}",
        String::from_utf8_lossy(&export.stderr)
    );
    let export_out = String::from_utf8_lossy(&export.stdout).to_string();
    assert!(
        export_out.contains("asend-hosting platform-export format=1"),
        "{export_out}"
    );
    assert!(export_out.contains("write_performed=false"), "{export_out}");
    assert!(
        export_out.contains(&format!("tenant={tenant}")),
        "{export_out}"
    );
    assert!(export_out.contains("items=1"), "{export_out}");
    assert!(export_out.contains("objects=1"), "{export_out}");
    assert!(export_out.contains("contributions=0"), "{export_out}");
    assert!(
        export_out.contains("platform-object object_id="),
        "{export_out}"
    );
    assert!(export_out.contains("leases=1"), "{export_out}");
    assert!(
        export_out.contains("remote_control=NOT_FROZEN"),
        "{export_out}"
    );
    assert!(export_out.contains("PLATFORM_STATUS_READ"), "{export_out}");
    assert!(export_out.contains("PLATFORM_EVENTS_READ"), "{export_out}");
    assert!(!export_out.contains(secret), "{export_out}");
    assert!(!export_out.contains("storage_ref"), "{export_out}");
    assert!(!export_out.contains(source_str), "{export_out}");
    assert_eq!(std::fs::read(&db_path).unwrap(), before_export);

    let wrong_operator = run(&[
        "hosting-platform-status",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-service-domain",
        service.as_str(),
        "--platform-service-peer",
        service_peer.as_str(),
        "--platform-data-location",
        "local-cli",
    ]);
    assert_eq!(wrong_operator.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&wrong_operator.stderr)
            .contains("HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED"),
        "{}",
        String::from_utf8_lossy(&wrong_operator.stderr)
    );

    let wrong_tenant = run(&[
        "hosting-platform-export",
        "--data-dir",
        dir_str,
        "--domain",
        service.as_str(),
        "--peer",
        service_peer.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        other_tenant.as_str(),
        "--platform-service-domain",
        service.as_str(),
        "--platform-service-peer",
        service_peer.as_str(),
        "--platform-data-location",
        "local-cli",
    ]);
    assert!(
        wrong_tenant.status.success(),
        "wrong tenant export stderr={}",
        String::from_utf8_lossy(&wrong_tenant.stderr)
    );
    let wrong_tenant_out = String::from_utf8_lossy(&wrong_tenant.stdout).to_string();
    assert!(
        wrong_tenant_out.contains(&format!("tenant={other_tenant}")),
        "{wrong_tenant_out}"
    );
    assert!(wrong_tenant_out.contains("items=0"), "{wrong_tenant_out}");
    assert!(wrong_tenant_out.contains("grants=0"), "{wrong_tenant_out}");
    assert!(wrong_tenant_out.contains("leases=0"), "{wrong_tenant_out}");
    assert!(
        !wrong_tenant_out.contains("PLATFORM_STATUS_READ"),
        "{wrong_tenant_out}"
    );
    assert!(!wrong_tenant_out.contains(secret), "{wrong_tenant_out}");

    let disabled = run(&[
        "hosting-platform-status",
        "--data-dir",
        dir_str,
        "--domain",
        service.as_str(),
        "--peer",
        service_peer.as_str(),
    ]);
    assert_eq!(disabled.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&disabled.stderr).contains("HOSTING_PLATFORM_DISABLED"),
        "{}",
        String::from_utf8_lossy(&disabled.stderr)
    );

    let bad = run(&["hosting-platform-status", "--unknown", "x"]);
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
