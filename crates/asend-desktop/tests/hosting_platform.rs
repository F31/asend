use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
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

struct Server {
    child: std::process::Child,
    host: String,
    url: String,
    token_header: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_server(dir: &std::path::Path, extra: &[&str]) -> Server {
    let group_id = [0xcc; 16];
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(group_id, 1, &[(operator, [0x91; 32])])
        .unwrap();
    drop(store);
    let mut command = Command::new(env!("CARGO_BIN_EXE_asend-desktop"));
    command
        .arg("serve")
        .arg("--data-dir")
        .arg(dir)
        .arg("--bind")
        .arg("127.0.0.1:0");
    for item in extra {
        command.arg(item);
    }
    let mut child = command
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
    Server {
        child,
        host,
        url,
        token_header: format!("X-Asend-Token: {token}\r\n"),
    }
}

impl Server {
    fn post(&self, path: &str, body: &str) -> String {
        send_request(
            &self.host,
            "POST",
            path,
            &format!(
                "{}Origin: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                self.token_header,
                self.url,
                body.len()
            ),
            body,
        )
    }

    fn get(&self, path: &str) -> String {
        send_request(&self.host, "GET", path, &self.token_header, "")
    }
}

fn node_body(
    operation_id: &str,
    tenant_hex: &str,
    service_domain: &str,
    service_peer: &str,
) -> String {
    serde_json::json!({
        "operation_id": operation_id,
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "endpoint_id": "91".repeat(32),
        "service_domain": service_domain,
        "service_peer": service_peer,
        "provider_kind": "platform",
        "tenant_id": tenant_hex,
        "instance_generation": 1,
        "capabilities": ["storage", "retrieve"]
    })
    .to_string()
}

#[test]
fn desktop_platform_mode_is_disabled_by_default_and_requires_explicit_cli_opt_in() {
    let dir_default = temp_dir("desktop-hosting-platform-default");
    let default = start_server(&dir_default, &[]);
    let tenant_hex = "a1".repeat(16);
    let disabled_body = node_body(
        "http-platform-disabled",
        &tenant_hex,
        &"51".repeat(16),
        &"52".repeat(16),
    );
    let disabled = default.post("/api/v1/hosting/nodes", &disabled_body);
    assert!(disabled.starts_with("HTTP/1.1 403"), "{disabled}");
    assert!(disabled.contains("HOSTING_PLATFORM_DISABLED"), "{disabled}");
    drop(default);
    let _ = std::fs::remove_dir_all(&dir_default);

    let dir_opt_in = temp_dir("desktop-hosting-platform-opt-in");
    let opt_in = start_server(
        &dir_opt_in,
        &[
            "--platform-enable",
            "true",
            "--platform-tenant",
            &tenant_hex,
            "--platform-service-domain",
            &"51".repeat(16),
            "--platform-service-peer",
            &"52".repeat(16),
            "--platform-data-location",
            "local-loopback",
        ],
    );
    let wrong_tenant = opt_in.post(
        "/api/v1/hosting/nodes",
        &node_body(
            "http-platform-wrong-tenant",
            &"b2".repeat(16),
            &"51".repeat(16),
            &"52".repeat(16),
        ),
    );
    assert!(wrong_tenant.starts_with("HTTP/1.1 403"), "{wrong_tenant}");
    assert!(
        wrong_tenant.contains("HOSTING_TENANT_MISMATCH"),
        "{wrong_tenant}"
    );
    let wrong_subject = opt_in.post(
        "/api/v1/hosting/nodes",
        &node_body(
            "http-platform-wrong-subject",
            &tenant_hex,
            &"61".repeat(16),
            &"62".repeat(16),
        ),
    );
    assert!(wrong_subject.starts_with("HTTP/1.1 403"), "{wrong_subject}");
    assert!(
        wrong_subject.contains("HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH"),
        "{wrong_subject}"
    );
    let accepted = opt_in.post(
        "/api/v1/hosting/nodes",
        &node_body(
            "http-platform-opt-in",
            &tenant_hex,
            &"51".repeat(16),
            &"52".repeat(16),
        ),
    );
    assert!(accepted.starts_with("HTTP/1.1 200 OK"), "{accepted}");
    let node = body_json(&accepted);
    assert_eq!(node["provider_kind"], "platform");
    assert_eq!(node["tenant_id"], tenant_hex);
    let hosting = opt_in.get("/api/v1/hosting");
    assert!(hosting.starts_with("HTTP/1.1 200 OK"), "{hosting}");
    let projection = body_json(&hosting);
    assert_eq!(projection["items"].as_array().unwrap().len(), 0);
    assert_eq!(projection["grants"].as_array().unwrap().len(), 0);
    drop(opt_in);
    let _ = std::fs::remove_dir_all(&dir_opt_in);
}
