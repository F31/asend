#![cfg(feature = "messaging")]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::identity::{generate_identity_at, save_identity_to_dir};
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn remote_platform_ops_serve_client_status_events_and_readonly_fallback() {
    let base = temp_dir("hosting-remote-ops-cli");
    let server_dir = base.join("server");
    let client_dir = base.join("client");
    std::fs::create_dir_all(&server_dir).unwrap();
    std::fs::create_dir_all(&client_dir).unwrap();
    let now = SystemTime::now();
    let server_identity = generate_identity_at(now, 5001).unwrap();
    save_identity_to_dir(&server_identity, &server_dir).unwrap();
    let service_identity = generate_identity_at(now, 5002).unwrap();
    save_identity_to_dir(&service_identity, &client_dir).unwrap();
    let server_ep = hex(&server_identity.endpoint_id());
    let service_ep = hex(&service_identity.endpoint_id());

    let group = "cc".repeat(16);
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let store = MessageStore::open(&server_dir.join("messages.db")).unwrap();
    store
        .save_group([0xcc; 16], 1, &[(operator, [0x91; 32])])
        .unwrap();
    drop(store);
    let source = server_dir.join("remote-cli-secret.bin");
    let secret = "remote-cli-secret-source-bytes-must-not-leak";
    std::fs::write(&source, secret).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let server_str = server_dir.to_str().unwrap();
    let client_str = client_dir.to_str().unwrap();
    let domain = "11".repeat(16);
    let peer = "12".repeat(16);
    let service_domain = "51".repeat(16);
    let service_peer = "52".repeat(16);
    let tenant = "a1".repeat(16);
    let setup = run(&[
        "hosting-setup",
        "--data-dir",
        server_str,
        "--operation-id",
        "cli-remote-setup-1",
        "--domain",
        &domain,
        "--peer",
        &peer,
        "--group-id",
        &group,
        "--endpoint-id",
        &"91".repeat(32),
        "--service-domain",
        &service_domain,
        "--service-peer",
        &service_peer,
        "--storage-bytes",
        "4096",
        "--retention-ms",
        "600000",
        "--expires-at-ms",
        &expires,
        "--file",
        source.to_str().unwrap(),
        "--platform-enable",
        "true",
        "--platform-tenant",
        &tenant,
        "--platform-data-location",
        "remote-cli",
    ]);
    assert!(
        setup.status.success(),
        "setup stderr={}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setup_out = String::from_utf8_lossy(&setup.stdout).to_string();
    let object_id = setup_out
        .split_whitespace()
        .find_map(|part| part.strip_prefix("object_id="))
        .expect("object_id")
        .to_string();

    // Default/disabled server command must fail closed before binding.
    let disabled = run(&[
        "hosting-platform-remote-serve",
        "--data-dir",
        server_str,
        "--listen",
        "127.0.0.1:0",
        "--service-endpoint",
        &service_ep,
    ]);
    assert_eq!(disabled.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&disabled.stderr).contains("platform"));

    let mut server = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("hosting-platform-remote-serve")
        .arg("--data-dir")
        .arg(&server_dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--service-endpoint")
        .arg(&service_ep)
        .arg("--instance-generation")
        .arg("1")
        .arg("--limit")
        .arg("50")
        .arg("--platform-enable")
        .arg("true")
        .arg("--platform-tenant")
        .arg(&tenant)
        .arg("--platform-service-domain")
        .arg(&service_domain)
        .arg("--platform-service-peer")
        .arg(&service_peer)
        .arg("--platform-data-location")
        .arg("remote-cli")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = server.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut ready = String::new();
    reader.read_line(&mut ready).unwrap();
    assert!(
        ready.starts_with("asend-hosting remote-serve ready"),
        "ready={ready:?}"
    );
    assert!(
        ready.contains(&format!("endpoint={server_ep}")),
        "ready={ready:?}"
    );
    assert!(ready.contains("content_access=false"), "ready={ready:?}");
    let listen_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("listen="))
        .unwrap()
        .to_string();

    let status = run(&[
        "hosting-platform-remote-status",
        "--data-dir",
        client_str,
        "--addr",
        &listen_addr,
        "--domain",
        &service_domain,
        "--peer",
        &service_peer,
        "--tenant",
        &tenant,
        "--node-endpoint",
        &server_ep,
        "--instance-generation",
        "1",
        "--operation-id",
        "cli-remote-status-1",
    ]);
    assert!(
        status.status.success(),
        "status stderr={} stdout={}",
        String::from_utf8_lossy(&status.stderr),
        String::from_utf8_lossy(&status.stdout)
    );
    let status_out = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(status_out.contains("result=success"), "{status_out}");
    assert!(
        status_out.contains("code=HOSTING_REMOTE_OK"),
        "{status_out}"
    );
    assert!(status_out.contains(&object_id), "{status_out}");
    assert!(
        status_out.contains(&format!("\"tenant_id\":\"{tenant}\"")),
        "{status_out}"
    );
    assert!(!status_out.contains(secret), "{status_out}");
    assert!(!status_out.contains("storage_ref"), "{status_out}");
    assert!(
        !status_out.contains("remote-cli-secret.bin"),
        "{status_out}"
    );
    assert!(!status_out.contains(server_str), "{status_out}");

    let replay = run(&[
        "hosting-platform-remote-status",
        "--data-dir",
        client_str,
        "--addr",
        &listen_addr,
        "--domain",
        &service_domain,
        "--peer",
        &service_peer,
        "--tenant",
        &tenant,
        "--node-endpoint",
        &server_ep,
        "--instance-generation",
        "1",
        "--operation-id",
        "cli-remote-status-1",
    ]);
    assert!(
        replay.status.success(),
        "replay stderr={}",
        String::from_utf8_lossy(&replay.stderr)
    );
    let replay_out = String::from_utf8_lossy(&replay.stdout).to_string();
    assert!(replay_out.contains("result=success"), "{replay_out}");
    assert!(replay_out.contains("payload=-"), "{replay_out}");

    let events = run(&[
        "hosting-platform-remote-events",
        "--data-dir",
        client_str,
        "--addr",
        &listen_addr,
        "--domain",
        &service_domain,
        "--peer",
        &service_peer,
        "--tenant",
        &tenant,
        "--node-endpoint",
        &server_ep,
        "--instance-generation",
        "1",
        "--operation-id",
        "cli-remote-events-1",
    ]);
    assert!(
        events.status.success(),
        "events stderr={} stdout={}",
        String::from_utf8_lossy(&events.stderr),
        String::from_utf8_lossy(&events.stdout)
    );
    let events_out = String::from_utf8_lossy(&events.stdout).to_string();
    assert!(events_out.contains("PLATFORM_STATUS_READ"), "{events_out}");
    assert!(events_out.contains("\"kind\":\"events\""), "{events_out}");
    assert!(!events_out.contains(secret), "{events_out}");
    assert!(!events_out.contains("storage_ref"), "{events_out}");

    let wrong_tenant = "b2".repeat(16);
    let rejected = run(&[
        "hosting-platform-remote-status",
        "--data-dir",
        client_str,
        "--addr",
        &listen_addr,
        "--domain",
        &service_domain,
        "--peer",
        &service_peer,
        "--tenant",
        &wrong_tenant,
        "--node-endpoint",
        &server_ep,
        "--instance-generation",
        "1",
        "--operation-id",
        "cli-remote-wrong-tenant",
    ]);
    assert_eq!(rejected.status.code(), Some(1));
    let rejected_out = String::from_utf8_lossy(&rejected.stdout).to_string();
    assert!(rejected_out.contains("result=rejected"), "{rejected_out}");
    assert!(
        rejected_out.contains("code=HOSTING_TENANT_MISMATCH"),
        "{rejected_out}"
    );

    let _ = server.kill();
    let _ = server.wait();

    // After the remote listener stops, local read-only export still works and
    // does not modify the database bytes.
    let db_path = server_dir.join("hosting.sqlite");
    let before = std::fs::read(&db_path).unwrap();
    let export = run(&[
        "hosting-platform-export",
        "--data-dir",
        server_str,
        "--domain",
        &service_domain,
        "--peer",
        &service_peer,
        "--platform-enable",
        "true",
        "--platform-tenant",
        &tenant,
        "--platform-service-domain",
        &service_domain,
        "--platform-service-peer",
        &service_peer,
        "--platform-data-location",
        "remote-cli",
        "--limit",
        "50",
    ]);
    assert!(
        export.status.success(),
        "export stderr={}",
        String::from_utf8_lossy(&export.stderr)
    );
    let export_out = String::from_utf8_lossy(&export.stdout).to_string();
    assert!(export_out.contains("write_performed=false"), "{export_out}");
    assert!(export_out.contains("PLATFORM_STATUS_READ"), "{export_out}");
    assert_eq!(std::fs::read(&db_path).unwrap(), before);

    let _ = std::fs::remove_dir_all(&base);
}
