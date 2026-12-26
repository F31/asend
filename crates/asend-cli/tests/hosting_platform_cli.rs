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
fn hosting_cli_platform_opt_in_is_explicit_and_self_hosted_views_stay_isolated() {
    let dir = temp_dir("hosting-platform-cli");
    let group_id = [0xcc; 16];
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let service = Subject::new([0x51; 16], [0x52; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(
            group_id,
            1,
            &[(operator, [0x91; 32]), (service, [0x92; 32])],
        )
        .unwrap();
    drop(store);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let dir_str = dir.to_str().unwrap();
    let domain = "11".repeat(16);
    let peer = "12".repeat(16);
    let group = "cc".repeat(16);
    let endpoint = "91".repeat(32);
    let service_domain = "51".repeat(16);
    let service_peer = "52".repeat(16);
    let tenant = "a1".repeat(16);
    let args = [
        "hosting-setup",
        "--data-dir",
        dir_str,
        "--operation-id",
        "cli-platform-setup-1",
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--group-id",
        group.as_str(),
        "--endpoint-id",
        endpoint.as_str(),
        "--service-domain",
        service_domain.as_str(),
        "--service-peer",
        service_peer.as_str(),
        "--storage-bytes",
        "4096",
        "--retention-ms",
        "600000",
        "--expires-at-ms",
        expires.as_str(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        tenant.as_str(),
        "--platform-data-location",
        "local-cli",
    ];
    let setup = run(&args);
    assert!(
        setup.status.success(),
        "setup stderr={}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setup_out = String::from_utf8_lossy(&setup.stdout).to_string();
    assert!(setup_out.contains("asend-hosting setup"), "{setup_out}");
    assert!(setup_out.contains("provider=platform"), "{setup_out}");
    assert!(
        setup_out.contains(&format!("tenant={tenant}")),
        "{setup_out}"
    );
    let field = |name: &str| {
        setup_out
            .split_whitespace()
            .find_map(|part| part.strip_prefix(&format!("{name}=")))
            .unwrap_or_else(|| panic!("missing {name} in {setup_out}"))
            .to_string()
    };
    let group_grant_id = field("group_grant_id");

    let status = run(&["hosting-status", "--data-dir", dir_str]);
    assert!(
        status.status.success(),
        "status stderr={}",
        String::from_utf8_lossy(&status.stderr)
    );
    let status_out = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(status_out.contains("items=0"), "{status_out}");
    assert!(status_out.contains("grants=0"), "{status_out}");

    let events = run(&["hosting-events", "--data-dir", dir_str, "--limit", "50"]);
    assert!(
        events.status.success(),
        "events stderr={}",
        String::from_utf8_lossy(&events.stderr)
    );
    let events_out = String::from_utf8_lossy(&events.stdout).to_string();
    assert!(events_out.trim().is_empty(), "{events_out}");

    let service_attempt = run(&[
        "hosting-revoke",
        "--data-dir",
        dir_str,
        "--domain",
        service_domain.as_str(),
        "--peer",
        service_peer.as_str(),
        "--grant-id",
        group_grant_id.as_str(),
        "--expected-revision",
        "1",
    ]);
    assert_eq!(service_attempt.status.code(), Some(1));
    let service_err = String::from_utf8_lossy(&service_attempt.stderr).to_string();
    assert!(
        service_err.contains("HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN"),
        "{service_err}"
    );

    let incomplete = run(&[
        "hosting-setup",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--group-id",
        group.as_str(),
        "--endpoint-id",
        endpoint.as_str(),
        "--service-domain",
        service_domain.as_str(),
        "--service-peer",
        service_peer.as_str(),
        "--expires-at-ms",
        expires.as_str(),
        "--platform-enable",
        "true",
    ]);
    assert_eq!(incomplete.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
