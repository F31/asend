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
fn desktop_hosting_projection_exposes_public_files101_objects_and_contributions_only() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-hosting-workspace-{}-{}",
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
    let expires = now_ms + 600_000;
    let operator_domain = "11".repeat(16);
    let operator_peer = "12".repeat(16);
    let member_domain = "21".repeat(16);
    let member_peer = "22".repeat(16);
    let group_hex = "cc".repeat(16);
    let actions = serde_json::json!(["storage", "retrieve", "contribute"]);

    let node = body_json(&post(
        "/api/v1/hosting/nodes",
        &serde_json::json!({
            "operation_id": "workspace-node-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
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
            "operation_id": "workspace-device-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "node_id": node_id,
            "actions": actions,
            "storage_limit_bytes": 4096,
            "bandwidth_limit_bps": 1000000,
            "retention_ms": 600000,
            "expires_at_ms": expires,
            "device_generation": 1
        })
        .to_string(),
    ));
    let device_id = device["grant_id"].as_str().unwrap().to_string();
    let group = body_json(&post(
        "/api/v1/hosting/grants/group",
        &serde_json::json!({
            "operation_id": "workspace-group-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "group_id": group_hex,
            "node_id": node_id,
            "actions": actions,
            "storage_limit_bytes": 4096,
            "bandwidth_limit_bps": 1000000,
            "retention_ms": 600000,
            "expires_at_ms": expires,
            "device_generation": 1
        })
        .to_string(),
    ));
    let group_grant_id = group["grant_id"].as_str().unwrap().to_string();
    let permit = body_json(&post(
        "/api/v1/hosting/permits",
        &serde_json::json!({
            "operation_id": "workspace-permit-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "node_id": node_id,
            "group_id": group_hex,
            "device_grant_id": device_id,
            "group_grant_id": group_grant_id,
            "expected_device_revision": 1,
            "expected_group_revision": 1,
            "expected_device_generation": 1,
            "expected_instance_generation": 1,
            "expires_at_ms": expires
        })
        .to_string(),
    ));
    let permit_id = permit["grant_id"].as_str().unwrap().to_string();
    let assignment = body_json(&post(
        "/api/v1/hosting/assignments",
        &serde_json::json!({
            "operation_id": "workspace-assignment-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "permit_id": permit_id
        })
        .to_string(),
    ));
    let assignment_id = assignment["assignment_id"].as_str().unwrap().to_string();
    let lease = body_json(&post(
        "/api/v1/hosting/leases",
        &serde_json::json!({
            "operation_id": "workspace-lease-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "assignment_id": assignment_id,
            "lease_until_ms": expires
        })
        .to_string(),
    ));
    let lease_id = lease["lease"]["lease_id"].as_str().unwrap().to_string();
    let source_path = dir.join("workspace-source.bin");
    let bytes = b"workspace projection hosted bytes";
    std::fs::write(&source_path, bytes).unwrap();
    let imported = body_json(&post(
        "/api/v1/hosting/objects/import",
        &serde_json::json!({
            "operation_id": "workspace-import-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "assignment_id": assignment_id,
            "lease_id": lease_id,
            "writer_generation": 1,
            "source_path": source_path.to_string_lossy(),
            "retention_ms": 600000
        })
        .to_string(),
    ));
    let object_id = imported["object_id"].as_str().unwrap().to_string();
    let retention_until_ms = imported["retention_until_ms"].as_u64().unwrap();
    assert_eq!(imported["state"], "PUBLISHED");
    std::fs::remove_file(&source_path).unwrap();

    // The real projection exposes only public summaries for UI rendering.
    let projection = get_hosting();
    let objects = projection["objects"]
        .as_array()
        .unwrap_or_else(|| panic!("objects projection missing: {projection}"));
    assert_eq!(objects.len(), 1, "{projection}");
    assert_eq!(objects[0]["object_id"], object_id);
    assert_eq!(objects[0]["group_id"], group_hex);
    assert_eq!(objects[0]["assignment_id"], assignment_id);
    assert_eq!(objects[0]["state"], "PUBLISHED");
    assert_eq!(objects[0]["size_bytes"], bytes.len());
    assert_eq!(objects[0]["retention_until_ms"], retention_until_ms);
    assert_eq!(objects[0]["replica_count"], 1);
    assert!(objects[0].get("storage_ref").is_none());
    assert!(objects[0].get("source_path").is_none());
    assert!(objects[0].get("operation_id").is_none());
    let contributions = projection["contributions"]
        .as_array()
        .unwrap_or_else(|| panic!("contributions projection missing: {projection}"));
    assert!(contributions.is_empty(), "{projection}");

    // Saving locally must not imply contribution consent.
    let save_response = post(
        "/api/v1/hosting/objects/save",
        &serde_json::json!({
            "operation_id": "workspace-save-1",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "object_id": object_id,
            "file_name": "workspace-saved.bin"
        })
        .to_string(),
    );
    assert!(
        save_response.starts_with("HTTP/1.1 200 OK"),
        "{save_response}"
    );
    let save = body_json(&save_response);
    assert_eq!(save["state"], "SAVED");
    assert_eq!(save["saved_evidence"], true);
    let projection_after_save = get_hosting();
    assert_eq!(
        projection_after_save["contributions"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "{projection_after_save}"
    );

    let enabled = body_json(&post(
        "/api/v1/hosting/contributions",
        &serde_json::json!({
            "operation_id": "workspace-contribution-1",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "object_id": object_id,
            "device_owner_consent": true,
            "max_bandwidth_bps": 100000,
            "expires_at_ms": retention_until_ms
        })
        .to_string(),
    ));
    let contribution_id = enabled["contribution_id"].as_str().unwrap().to_string();
    let uploaded = body_json(&post(
        "/api/v1/hosting/contributions/upload",
        &serde_json::json!({
            "operation_id": "workspace-contribution-upload-1",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "contribution_id": contribution_id,
            "bytes": 64
        })
        .to_string(),
    ));
    assert_eq!(uploaded["uploaded_bytes"], 64);
    let projection_active = get_hosting();
    let active = projection_active["contributions"]
        .as_array()
        .unwrap_or_else(|| panic!("contributions projection missing: {projection_active}"));
    assert_eq!(active.len(), 1, "{projection_active}");
    assert_eq!(active[0]["contribution_id"], contribution_id);
    assert_eq!(active[0]["object_id"], object_id);
    assert_eq!(active[0]["group_id"], group_hex);
    assert_eq!(active[0]["member_domain"], member_domain);
    assert_eq!(active[0]["member_peer"], member_peer);
    assert_eq!(active[0]["max_bandwidth_bps"], 100000);
    assert_eq!(active[0]["expires_at_ms"], retention_until_ms);
    assert_eq!(active[0]["uploaded_bytes"], 64);
    assert_eq!(active[0]["state"], "ACTIVE");
    assert_eq!(active[0]["revision"], 2);
    assert!(active[0].get("storage_ref").is_none());
    assert!(active[0].get("source_path").is_none());

    let stopped = body_json(&post(
        "/api/v1/hosting/contributions/stop",
        &serde_json::json!({
            "operation_id": "workspace-contribution-stop-1",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "contribution_id": contribution_id,
            "expected_revision": 2
        })
        .to_string(),
    ));
    assert_eq!(stopped["state"], "STOPPED");
    let projection_stopped = get_hosting();
    let final_contribution = &projection_stopped["contributions"][0];
    assert_eq!(final_contribution["state"], "STOPPED");
    assert_eq!(final_contribution["uploaded_bytes"], 64);
    assert_eq!(final_contribution["revision"], 3);
    assert_eq!(
        std::fs::read(dir.join("files").join("output").join("workspace-saved.bin")).unwrap(),
        bytes
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
