use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_store_sqlite::MessageStore;

fn send_request(host: &str, path: &str, headers: &str) -> String {
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn desktop_hosting_projection_is_authenticated_dynamic_and_honest_when_unconfigured() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-hosting-health-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    drop(MessageStore::open(&dir.join("messages.db")).unwrap());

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
    let index = send_request(&host, "/", "");
    let marker = "name=\"asend-token\" content=\"";
    let start = index.find(marker).unwrap() + marker.len();
    let end = index[start..].find('"').unwrap() + start;
    let token = index[start..end].to_string();

    let unauth = send_request(&host, "/api/v1/hosting", "");
    assert!(unauth.starts_with("HTTP/1.1 401"), "{unauth}");

    let response = send_request(
        &host,
        "/api/v1/hosting",
        &format!("X-Asend-Token: {token}\r\n"),
    );
    assert!(
        response.starts_with("HTTP/1.1 200 OK"),
        "response={response}"
    );
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(value["api_version"], 1);
    assert_eq!(value["available"], false);
    assert_eq!(value["state"], "unavailable");
    assert_eq!(value["reason_code"], "HOSTING_NOT_CONFIGURED");
    assert_eq!(value["promised_auto_takeover"], false);
    assert!(value["checked_at_ms"].as_u64().unwrap() > 0);
    assert!(value["items"].as_array().unwrap().is_empty());
    assert!(value["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "HOSTING_NOT_CONFIGURED"));
    for key in [
        "discovery",
        "reachability",
        "trust",
        "device_allow",
        "group_delegation",
        "capacity",
        "replica_verification",
        "retrieval_path",
    ] {
        assert_eq!(value["checks"][key]["state"], "unavailable", "check {key}");
        assert_eq!(
            value["checks"][key]["reason_code"], "HOSTING_NOT_CONFIGURED",
            "check {key}"
        );
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
