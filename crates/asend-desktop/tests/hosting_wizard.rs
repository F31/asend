use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_store_sqlite::MessageStore;

fn send_request(host: &str, method: &str, path: &str, headers: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n{body}"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn body_json(response: &str) -> serde_json::Value {
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[test]
fn desktop_hosting_wizard_endpoints_manage_real_assignment_lease_import_revoke_and_cleanup() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-hosting-wizard-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let group_id = [0xcc; 16];
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x21; 16], [0x22; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(group_id, 1, &[(operator, [0x91; 32]), (member, [0x92; 32])])
        .unwrap();
    drop(store);

    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("serve")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--bind")
        .arg("127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    out.read_line(&mut ready).unwrap();
    let url = ready
        .trim()
        .strip_prefix("asend-desktop listening addr=")
        .unwrap_or_else(|| panic!("ready={ready:?}"))
        .to_string();
    let host = url.strip_prefix("http://").unwrap().to_string();
    let index = send_request(&host, "GET", "/", "", "");
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let post = |path: &str, body: &str| {
        send_request(
            &host,
            "POST",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let get_hosting = || {
        let response = send_request(&host, "GET", "/api/v1/hosting", &token_header, "");
        assert!(
            response.starts_with("HTTP/1.1 200 OK"),
            "hosting={response}"
        );
        body_json(&response)
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;

    let node = body_json(&post(
        "/api/v1/hosting/nodes",
        &serde_json::json!({
            "operation_id": "wizard-node-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "endpoint_id": "91".repeat(32),
            "service_domain": "a1".repeat(16),
            "service_peer": "a2".repeat(16),
            "provider_kind": "self_hosted",
            "tenant_id": null,
            "instance_generation": 1,
            "capabilities": ["storage", "retrieve"]
        })
        .to_string(),
    ));
    let node_id = node["node_id"].as_str().unwrap().to_string();
    let device = body_json(&post(
        "/api/v1/hosting/grants/device",
        &serde_json::json!({
            "operation_id": "wizard-device-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "node_id": node_id,
            "actions": ["storage", "retrieve"],
            "storage_limit_bytes": 4096,
            "bandwidth_limit_bps": 1000,
            "retention_ms": 600000,
            "expires_at_ms": now_ms + 600000,
            "device_generation": 1
        })
        .to_string(),
    ));
    let device_id = device["grant_id"].as_str().unwrap().to_string();
    let group = body_json(&post(
        "/api/v1/hosting/grants/group",
        &serde_json::json!({
            "operation_id": "wizard-group-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "group_id": "cc".repeat(16),
            "node_id": node_id,
            "actions": ["storage", "retrieve"],
            "storage_limit_bytes": 4096,
            "bandwidth_limit_bps": 1000,
            "retention_ms": 600000,
            "expires_at_ms": now_ms + 600000,
            "device_generation": 1
        })
        .to_string(),
    ));
    let group_grant_id = group["grant_id"].as_str().unwrap().to_string();
    let permit = body_json(&post(
        "/api/v1/hosting/permits",
        &serde_json::json!({
            "operation_id": "wizard-permit-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "node_id": node_id,
            "group_id": "cc".repeat(16),
            "device_grant_id": device_id,
            "group_grant_id": group_grant_id,
            "expected_device_revision": 1,
            "expected_group_revision": 1,
            "expected_device_generation": 1,
            "expected_instance_generation": 1,
            "expires_at_ms": now_ms + 600000
        })
        .to_string(),
    ));
    let permit_id = permit["grant_id"].as_str().unwrap().to_string();

    let assignment_body = serde_json::json!({
        "operation_id": "wizard-assignment-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "permit_id": permit_id
    })
    .to_string();
    let unknown = post(
        "/api/v1/hosting/assignments",
        &assignment_body.replace("\"permit_id\":", "\"extra\":true,\"permit_id\":"),
    );
    assert!(unknown.starts_with("HTTP/1.1 400"), "{unknown}");
    assert!(unknown.contains("INVALID_HOSTING_REQUEST"));
    let assignment_response = post("/api/v1/hosting/assignments", &assignment_body);
    assert!(
        assignment_response.starts_with("HTTP/1.1 200 OK"),
        "{assignment_response}"
    );
    let assignment = body_json(&assignment_response);
    assert_eq!(assignment["kind"], "assignment");
    assert_eq!(assignment["state"], "PREPARING");
    assert_eq!(assignment["revision"], 1);
    let assignment_id = assignment["assignment_id"].as_str().unwrap().to_string();
    let assignment_replay = body_json(&post("/api/v1/hosting/assignments", &assignment_body));
    assert_eq!(assignment_replay["assignment_id"], assignment_id);

    let lease_response = post(
        "/api/v1/hosting/leases",
        &serde_json::json!({
            "operation_id": "wizard-lease-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "assignment_id": assignment_id,
            "lease_until_ms": now_ms + 300000
        })
        .to_string(),
    );
    assert!(
        lease_response.starts_with("HTTP/1.1 200 OK"),
        "{lease_response}"
    );
    let lease = body_json(&lease_response);
    assert_eq!(lease["kind"], "lease");
    assert_eq!(lease["assignment"]["state"], "ACTIVE");
    assert_eq!(lease["assignment"]["revision"], 2);
    assert_eq!(lease["lease"]["state"], "HELD");
    let lease_id = lease["lease"]["lease_id"].as_str().unwrap().to_string();

    let source_path = dir.join("wizard-source.bin");
    std::fs::write(&source_path, b"wizard hosted bytes").unwrap();
    let import_body = serde_json::json!({
        "operation_id": "wizard-import-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "assignment_id": assignment_id,
        "lease_id": lease_id,
        "writer_generation": 1,
        "source_path": source_path.to_string_lossy(),
        "retention_ms": 300000
    })
    .to_string();
    let import_response = post("/api/v1/hosting/objects/import", &import_body);
    assert!(
        import_response.starts_with("HTTP/1.1 200 OK"),
        "{import_response}"
    );
    let imported = body_json(&import_response);
    assert_eq!(imported["kind"], "object");
    assert_eq!(imported["state"], "PUBLISHED");
    assert_eq!(imported["replica_count"], 1);
    assert_eq!(imported["size_bytes"], 19);
    let object_id = imported["object_id"].as_str().unwrap().to_string();
    assert_eq!(object_id.len(), 32);

    let hosting = get_hosting();
    assert_eq!(hosting["api_version"], 1);
    assert_eq!(hosting["items"].as_array().unwrap().len(), 1);
    let item = &hosting["items"][0];
    assert_eq!(item["assignment_id"], assignment_id);
    assert_eq!(item["revision"], 2);
    assert_eq!(item["used_bytes"], 19);
    assert_eq!(item["assignment_state"], "ACTIVE");
    assert_eq!(item["checks"]["replica_verification"]["state"], "healthy");
    let grants = hosting["grants"].as_array().unwrap();
    assert!(grants
        .iter()
        .any(|grant| grant["grant_id"] == group_grant_id
            && grant["kind"] == "group_delegation"
            && grant["revision"] == 1));
    assert!(grants.iter().any(|grant| grant["grant_id"] == device_id));

    // Second assignment exercises explicit assignment revoke + cleanup.
    let assignment2 = body_json(&post(
        "/api/v1/hosting/assignments",
        &serde_json::json!({
            "operation_id": "wizard-assignment-2",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "permit_id": permit_id
        })
        .to_string(),
    ));
    let assignment2_id = assignment2["assignment_id"].as_str().unwrap().to_string();
    let lease2 = body_json(&post(
        "/api/v1/hosting/leases",
        &serde_json::json!({
            "operation_id": "wizard-lease-2",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "assignment_id": assignment2_id,
            "lease_until_ms": now_ms + 300000
        })
        .to_string(),
    ));
    let lease2_id = lease2["lease"]["lease_id"].as_str().unwrap().to_string();
    let revoke_assignment = post(
        "/api/v1/hosting/assignments/revoke",
        &serde_json::json!({
            "operation_id": "wizard-assignment-revoke-2",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "assignment_id": assignment2_id,
            "expected_revision": 2
        })
        .to_string(),
    );
    assert!(
        revoke_assignment.starts_with("HTTP/1.1 200 OK"),
        "{revoke_assignment}"
    );
    let revoked_assignment = body_json(&revoke_assignment);
    assert_eq!(revoked_assignment["kind"], "assignment");
    assert_eq!(revoked_assignment["state"], "REVOKED");
    let cleanup2 = post(
        "/api/v1/hosting/cleanup",
        &serde_json::json!({
            "operation_id": "wizard-cleanup-2",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "assignment_id": assignment2_id
        })
        .to_string(),
    );
    assert!(cleanup2.starts_with("HTTP/1.1 200 OK"), "{cleanup2}");
    let cleanup2 = body_json(&cleanup2);
    assert_eq!(cleanup2["complete"], false);
    assert_eq!(cleanup2["user_local_copies_removed"], false);
    let _ = lease2_id;

    // Revoke the group delegation through the wizard endpoint and clean up assignment 1.
    let revoke_grant = post(
        "/api/v1/hosting/grants/revoke",
        &serde_json::json!({
            "operation_id": "wizard-group-revoke",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "grant_id": group_grant_id,
            "expected_revision": 1
        })
        .to_string(),
    );
    assert!(
        revoke_grant.starts_with("HTTP/1.1 200 OK"),
        "{revoke_grant}"
    );
    let revoked_grant = body_json(&revoke_grant);
    assert_eq!(revoked_grant["grant_kind"], "group_delegation");
    assert_eq!(revoked_grant["state"], "revoked");
    assert_eq!(revoked_grant["revision"], 2);

    let cleanup = post(
        "/api/v1/hosting/cleanup",
        &serde_json::json!({
            "operation_id": "wizard-cleanup-1",
            "local_domain": "11".repeat(16),
            "local_peer": "12".repeat(16),
            "assignment_id": assignment_id
        })
        .to_string(),
    );
    assert!(cleanup.starts_with("HTTP/1.1 200 OK"), "{cleanup}");
    let cleanup = body_json(&cleanup);
    assert_eq!(cleanup["kind"], "cleanup");
    assert_eq!(cleanup["status"], "partial");
    assert_eq!(cleanup["objects_stopped"], 1);
    assert_eq!(cleanup["replicas_marked_removed"], 1);
    assert_eq!(cleanup["controlled_replicas_erased"], 1);
    assert_eq!(cleanup["complete"], false);
    assert_eq!(cleanup["user_local_copies_removed"], false);
    assert!(cleanup["remaining_obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "USER_LOCAL_COPIES_NOT_VERIFIED"));
    assert!(!cleanup["remaining_obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED"));
    let hosted_path = dir
        .join("hosting-objects")
        .join("objects")
        .join(format!("{object_id}.bin"));
    assert!(
        !hosted_path.exists(),
        "cleanup must erase controlled hosted bytes at {hosted_path:?}"
    );

    let after = get_hosting();
    let revoked_item = after["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["assignment_id"] == assignment_id)
        .unwrap();
    assert_eq!(revoked_item["assignment_state"], "REVOKED");
    assert_eq!(revoked_item["available"], false);

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
