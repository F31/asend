use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_store_sqlite::MessageStore;

fn id(byte: u8) -> [u8; 16] {
    [byte; 16]
}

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
fn desktop_hosting_grants_enforce_security_double_authorization_and_idempotency() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-hosting-grants-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let group_id = id(0xcc);
    let operator = Subject::new(id(0x11), id(0x12));
    let member = Subject::new(id(0x21), id(0x22));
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
    let write_headers = |extra: &str| {
        format!("{token_header}Origin: {url}\r\nContent-Type: application/json\r\n{extra}")
    };
    let post = |path: &str, body: &str| {
        send_request(
            &host,
            "POST",
            path,
            &format!("{}Content-Length: {}\r\n", write_headers(""), body.len()),
            body,
        )
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;

    let node_body = serde_json::json!({
        "operation_id": "http-host-node-1",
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
    .to_string();
    let path = "/api/v1/hosting/nodes";
    assert!(send_request(
        &host,
        "POST",
        path,
        &format!(
            "Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            node_body.len()
        ),
        &node_body
    )
    .starts_with("HTTP/1.1 401"));
    assert!(send_request(
        &host,
        "POST",
        path,
        &format!(
            "{token_header}Content-Type: application/json\r\nContent-Length: {}\r\n",
            node_body.len()
        ),
        &node_body
    )
    .starts_with("HTTP/1.1 403"));
    let unknown = serde_json::json!({
        "operation_id": "http-host-node-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "endpoint_id": "91".repeat(32),
        "service_domain": "a1".repeat(16),
        "service_peer": "a2".repeat(16),
        "provider_kind": "self_hosted",
        "tenant_id": null,
        "instance_generation": 1,
        "capabilities": ["storage"],
        "extra": true
    })
    .to_string();
    let unknown_response = post(path, &unknown);
    assert!(
        unknown_response.starts_with("HTTP/1.1 400"),
        "{unknown_response}"
    );
    assert!(unknown_response.contains("INVALID_HOSTING_REQUEST"));

    let node_response = post(path, &node_body);
    assert!(
        node_response.starts_with("HTTP/1.1 200 OK"),
        "{node_response}"
    );
    let node = body_json(&node_response);
    assert_eq!(node["status"], "applied");
    assert_eq!(node["kind"], "node");
    assert_eq!(node["provider_kind"], "self_hosted");
    assert_eq!(node["state"], "registered");
    let node_id = node["node_id"].as_str().unwrap().to_string();
    assert_eq!(node_id.len(), 32);
    let replay_node = body_json(&post(path, &node_body));
    assert_eq!(replay_node["node_id"], node_id);

    let device_body = serde_json::json!({
        "operation_id": "http-host-device-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "node_id": node_id,
        "actions": ["storage", "retrieve"],
        "storage_limit_bytes": 1000,
        "bandwidth_limit_bps": 500,
        "retention_ms": 60000,
        "expires_at_ms": now_ms + 100_000,
        "device_generation": 2
    })
    .to_string();
    let device_response = post("/api/v1/hosting/grants/device", &device_body);
    assert!(
        device_response.starts_with("HTTP/1.1 200 OK"),
        "{device_response}"
    );
    let device = body_json(&device_response);
    assert_eq!(device["grant_kind"], "device_allow");
    assert_eq!(device["grant_id"].as_str().unwrap().len(), 32);
    let device_id = device["grant_id"].as_str().unwrap().to_string();
    let device_replay = body_json(&post("/api/v1/hosting/grants/device", &device_body));
    assert_eq!(device_replay["grant_id"], device_id);
    let changed_device = device_body.replace("1000", "2000");
    let conflict = post("/api/v1/hosting/grants/device", &changed_device);
    assert!(conflict.starts_with("HTTP/1.1 409"), "{conflict}");
    assert!(conflict.contains("OPERATION_CONFLICT"));

    let group_body = serde_json::json!({
        "operation_id": "http-host-group-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "group_id": "cc".repeat(16),
        "node_id": node_id,
        "actions": ["storage"],
        "storage_limit_bytes": 800,
        "bandwidth_limit_bps": 1000,
        "retention_ms": 90000,
        "expires_at_ms": now_ms + 80_000,
        "device_generation": 2
    })
    .to_string();
    let group_response = post("/api/v1/hosting/grants/group", &group_body);
    assert!(
        group_response.starts_with("HTTP/1.1 200 OK"),
        "{group_response}"
    );
    let group = body_json(&group_response);
    assert_eq!(group["grant_kind"], "group_delegation");
    assert_eq!(group["group_id"], "cc".repeat(16));
    let group_id_str = group["grant_id"].as_str().unwrap().to_string();
    let nonmember_body = serde_json::json!({
        "operation_id": "http-host-group-nonmember",
        "local_domain": "31".repeat(16),
        "local_peer": "32".repeat(16),
        "group_id": "cc".repeat(16),
        "node_id": node_id,
        "actions": ["storage"],
        "storage_limit_bytes": 800,
        "bandwidth_limit_bps": 1000,
        "retention_ms": 90000,
        "expires_at_ms": now_ms + 80_000,
        "device_generation": 2
    })
    .to_string();
    let nonmember = post("/api/v1/hosting/grants/group", &nonmember_body);
    assert!(nonmember.starts_with("HTTP/1.1 403"), "{nonmember}");
    assert!(nonmember.contains("HOSTING_NOT_AUTHORIZED"));

    let permit_body = serde_json::json!({
        "operation_id": "http-host-permit-1",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "node_id": node_id,
        "group_id": "cc".repeat(16),
        "device_grant_id": device_id,
        "group_grant_id": group_id_str,
        "expected_device_revision": 1,
        "expected_group_revision": 1,
        "expected_device_generation": 2,
        "expected_instance_generation": 1,
        "expires_at_ms": now_ms + 120_000
    })
    .to_string();
    let permit_response = post("/api/v1/hosting/permits", &permit_body);
    assert!(
        permit_response.starts_with("HTTP/1.1 200 OK"),
        "{permit_response}"
    );
    let permit = body_json(&permit_response);
    assert_eq!(permit["grant_kind"], "runtime_permit");
    assert_eq!(permit["actions"], serde_json::json!(["storage"]));
    assert_eq!(permit["storage_limit_bytes"], 800);
    assert_eq!(permit["bandwidth_limit_bps"], 500);
    assert_eq!(permit["parent_grant_id"], group_id_str);
    assert_eq!(permit["device_parent_grant_id"], device_id);
    let permit_id = permit["grant_id"].as_str().unwrap().to_string();
    let stale_permit_response = post(
        "/api/v1/hosting/permits",
        &permit_body.replace(
            "\"expected_device_revision\":1",
            "\"expected_device_revision\":9",
        ),
    );
    assert!(
        stale_permit_response.starts_with("HTTP/1.1 409"),
        "{stale_permit_response}"
    );
    assert!(stale_permit_response.contains("HOSTING_VERSION_CONFLICT"));

    let authorize_body = serde_json::json!({
        "permit_id": permit_id,
        "action": "storage"
    })
    .to_string();
    let authorize_response = post("/api/v1/hosting/authorize", &authorize_body);
    assert!(
        authorize_response.starts_with("HTTP/1.1 200 OK"),
        "{authorize_response}"
    );
    let authorized = body_json(&authorize_response);
    assert_eq!(authorized["status"], "authorized");
    assert_eq!(authorized["grant_id"], permit_id);
    assert_eq!(authorized["action"], "storage");
    let denied = post(
        "/api/v1/hosting/authorize",
        &serde_json::json!({"permit_id": permit_id, "action": "governance"}).to_string(),
    );
    assert!(denied.starts_with("HTTP/1.1 403"), "{denied}");
    assert!(denied.contains("HOSTING_NOT_AUTHORIZED"));

    let unauth_authorize = send_request(
        &host,
        "POST",
        "/api/v1/hosting/authorize",
        &format!(
            "Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            authorize_body.len()
        ),
        &authorize_body,
    );
    assert!(unauth_authorize.starts_with("HTTP/1.1 401"));
    let no_origin_authorize = send_request(
        &host,
        "POST",
        "/api/v1/hosting/authorize",
        &format!(
            "{token_header}Content-Type: application/json\r\nContent-Length: {}\r\n",
            authorize_body.len()
        ),
        &authorize_body,
    );
    assert!(no_origin_authorize.starts_with("HTTP/1.1 403"));

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
