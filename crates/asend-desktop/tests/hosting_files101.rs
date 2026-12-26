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
fn desktop_files101_local_save_and_contribution_routes_are_strict_and_real() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-files101-{}-{}",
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
            "operation_id": "files101-node-1",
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
            "operation_id": "files101-device-1",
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
            "operation_id": "files101-group-1",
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
            "operation_id": "files101-permit-1",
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
            "operation_id": "files101-assignment-1",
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
            "operation_id": "files101-lease-1",
            "local_domain": operator_domain,
            "local_peer": operator_peer,
            "assignment_id": assignment_id,
            "lease_until_ms": expires
        })
        .to_string(),
    ));
    let lease_id = lease["lease"]["lease_id"].as_str().unwrap().to_string();
    let source_path = dir.join("files101-source.bin");
    let bytes = b"desktop files101 hosted bytes";
    std::fs::write(&source_path, bytes).unwrap();
    let imported = body_json(&post(
        "/api/v1/hosting/objects/import",
        &serde_json::json!({
            "operation_id": "files101-import-1",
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
    assert_eq!(imported["state"], "PUBLISHED");
    std::fs::remove_file(&source_path).unwrap();

    // ND45: member local save route commits a real local SAVED file record.
    let save_body = serde_json::json!({
        "operation_id": "files101-save-1",
        "local_domain": member_domain,
        "local_peer": member_peer,
        "object_id": object_id,
        "file_name": "member-saved.bin"
    })
    .to_string();
    let save = post("/api/v1/hosting/objects/save", &save_body);
    assert!(save.starts_with("HTTP/1.1 200 OK"), "{save}");
    let saved = body_json(&save);
    assert_eq!(saved["kind"], "local_save");
    assert_eq!(saved["state"], "SAVED");
    assert_eq!(saved["member_saved"], true);
    assert_eq!(saved["saved_evidence"], true);
    assert_eq!(saved["saved_barrier"], "FILE_COMMIT_BARRIER_COMPLETED");
    assert_eq!(saved["delivered_bytes"], bytes.len());
    let local_saved = dir.join("files").join("output").join("member-saved.bin");
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);
    let replay = body_json(&post("/api/v1/hosting/objects/save", &save_body));
    assert_eq!(replay["transfer_id"], saved["transfer_id"]);
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);
    let unknown = post(
        "/api/v1/hosting/objects/save",
        &save_body.replace("\"file_name\":", "\"extra\":true,\"file_name\":"),
    );
    assert!(unknown.starts_with("HTTP/1.1 400"), "{unknown}");
    assert!(unknown.contains("INVALID_HOSTING_REQUEST"));

    // ND46: consent is required; download alone did not create a contribution.
    let no_consent = post(
        "/api/v1/hosting/contributions",
        &serde_json::json!({
            "operation_id": "files101-contribution-no-consent",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "object_id": object_id,
            "device_owner_consent": false,
            "max_bandwidth_bps": 100000,
            "expires_at_ms": expires
        })
        .to_string(),
    );
    assert!(no_consent.starts_with("HTTP/1.1 403"), "{no_consent}");
    assert!(
        no_consent.contains("HOSTING_CONTRIBUTION_CONSENT_REQUIRED"),
        "{no_consent}"
    );

    // ND47: enable, upload, stop; new uploads fail, files stay intact.
    let enable_body = serde_json::json!({
        "operation_id": "files101-contribution-1",
        "local_domain": member_domain,
        "local_peer": member_peer,
        "object_id": object_id,
        "device_owner_consent": true,
        "max_bandwidth_bps": 100000,
        "expires_at_ms": expires
    });
    let enabled_response = post("/api/v1/hosting/contributions", &enable_body.to_string());
    assert!(
        enabled_response.starts_with("HTTP/1.1 200 OK"),
        "{enabled_response}"
    );
    let enabled = body_json(&enabled_response);
    assert_eq!(enabled["kind"], "contribution");
    assert_eq!(enabled["state"], "ACTIVE");
    assert_eq!(enabled["uploaded_bytes"], 0);
    assert_eq!(enabled["revision"], 1);
    let contribution_id = enabled["contribution_id"].as_str().unwrap().to_string();
    let upload_body = serde_json::json!({
        "operation_id": "files101-contribution-upload-1",
        "local_domain": member_domain,
        "local_peer": member_peer,
        "contribution_id": contribution_id,
        "bytes": 64
    });
    let uploaded_response = post(
        "/api/v1/hosting/contributions/upload",
        &upload_body.to_string(),
    );
    assert!(
        uploaded_response.starts_with("HTTP/1.1 200 OK"),
        "{uploaded_response}"
    );
    let uploaded = body_json(&uploaded_response);
    assert_eq!(uploaded["uploaded_bytes"], 64);
    assert_eq!(uploaded["revision"], 2);
    let stop_response = post(
        "/api/v1/hosting/contributions/stop",
        &serde_json::json!({
            "operation_id": "files101-contribution-stop-1",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "contribution_id": contribution_id,
            "expected_revision": 2
        })
        .to_string(),
    );
    assert!(
        stop_response.starts_with("HTTP/1.1 200 OK"),
        "{stop_response}"
    );
    let stopped = body_json(&stop_response);
    assert_eq!(stopped["state"], "STOPPED");
    assert_eq!(stopped["uploaded_bytes"], 64);
    assert_eq!(stopped["revision"], 3);
    let after_stop = post(
        "/api/v1/hosting/contributions/upload",
        &serde_json::json!({
            "operation_id": "files101-contribution-upload-after-stop",
            "local_domain": member_domain,
            "local_peer": member_peer,
            "contribution_id": contribution_id,
            "bytes": 32
        })
        .to_string(),
    );
    assert!(after_stop.starts_with("HTTP/1.1 409"), "{after_stop}");
    assert!(
        after_stop.contains("HOSTING_CONTRIBUTION_STOPPED"),
        "{after_stop}"
    );
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
