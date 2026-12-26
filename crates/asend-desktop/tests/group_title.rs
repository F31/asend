use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_protocol::Envelope;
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
fn desktop_group_title_is_local_persistent_and_validated() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-group-title-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let conversation = id(0xcc);
    let local = Subject::new(id(0x21), id(0x22));
    let origin = Subject::new(id(0x11), id(0x12));
    let local_endpoint = [0x23; 32];
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(conversation, 1, &[(origin, [0x11; 32])])
        .unwrap();
    store
        .receive_envelope(
            local,
            origin,
            local_endpoint,
            &Envelope {
                message_id: vec![0xab; 16],
                conversation_id: conversation.to_vec(),
                target: local.target_bytes().to_vec(),
                kind: 1,
                content_type: "text/plain".into(),
                content: b"group-title-seed".to_vec(),
                created_ms: now_ms,
                ttl_seconds: 3600,
                delivery: 3,
                correlation_id: None,
                group_epoch: Some(1),
                required: Vec::new(),
                hops_left: None,
                operation: None,
                reply_mode: None,
            },
            now_ms,
        )
        .unwrap();
    let direct = store
        .create_direct_conversation(local, origin, "direct-title-seed", now_ms)
        .unwrap();
    let direct_hex: String = direct
        .conversation_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    drop(store);

    let spawn = || {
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
        (child, url, host, token)
    };
    let stop = |mut child: std::process::Child| {
        #[cfg(windows)]
        child.kill().unwrap();
        #[cfg(not(windows))]
        let _ = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
        let _ = child.wait();
    };

    let (child, url, host, token) = spawn();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let title_path = format!("/api/v1/conversations/{}/title", "cc".repeat(16));
    let put = |path: &str, body: &str| {
        send_request(
            &host,
            "PUT",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let get = |path: &str| send_request(&host, "GET", path, &token_header, "");
    let snapshot_before = body_json(&get("/api/v1/snapshot"));
    let inbox_before = body_json(&get("/api/v1/inbox?filter=all"));
    let group_before = inbox_before["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["conversation_id"] == "cc".repeat(16))
        .unwrap();
    assert_eq!(group_before["title"], serde_json::Value::Null);
    assert_eq!(group_before["name_trusted"], false);

    let unauth = send_request(
        &host,
        "PUT",
        &title_path,
        &format!("Origin: {url}\r\nContent-Type: application/json\r\n"),
        "{}",
    );
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let no_origin = send_request(
        &host,
        "PUT",
        &title_path,
        &format!("{token_header}Content-Type: application/json\r\n"),
        "{}",
    );
    assert!(no_origin.starts_with("HTTP/1.1 403"));
    assert!(!dir.join("desktop-group-titles.json").exists());

    let body = serde_json::json!({
        "operation_id": "title-op-1",
        "title": " 真实本机群名称 ",
    })
    .to_string();
    let saved = put(&title_path, &body);
    assert!(saved.starts_with("HTTP/1.1 200 OK"), "saved={saved}");
    let saved_value = body_json(&saved);
    assert_eq!(saved_value["status"], "applied");
    assert_eq!(saved_value["kind"], "title");
    assert_eq!(saved_value["title"], "真实本机群名称");
    assert_eq!(saved_value["name_trusted"], false);
    let replay = put(&title_path, &body);
    assert!(replay.starts_with("HTTP/1.1 200 OK"));
    let conflict = put(
        &title_path,
        &serde_json::json!({"operation_id":"title-op-1","title":"另一名称"}).to_string(),
    );
    assert!(conflict.starts_with("HTTP/1.1 409"), "conflict={conflict}");
    assert!(conflict.contains("OPERATION_CONFLICT"));
    let empty = put(
        &title_path,
        &serde_json::json!({"operation_id":"title-op-empty","title":"   "}).to_string(),
    );
    assert!(empty.starts_with("HTTP/1.1 400"));
    assert!(empty.contains("INVALID_GROUP_TITLE"));
    let long = put(
        &title_path,
        &serde_json::json!({"operation_id":"title-op-long","title":"长".repeat(65)}).to_string(),
    );
    assert!(long.starts_with("HTTP/1.1 400"));
    let control = put(
        &title_path,
        &serde_json::json!({"operation_id":"title-op-control","title":"a\nb"}).to_string(),
    );
    assert!(control.starts_with("HTTP/1.1 400"));
    let missing = put(
        &format!("/api/v1/conversations/{}/title", "ee".repeat(16)),
        &serde_json::json!({"operation_id":"title-op-missing","title":"不存在"}).to_string(),
    );
    assert!(missing.starts_with("HTTP/1.1 404"));
    assert!(missing.contains("CONVERSATION_NOT_FOUND"));
    let direct = put(
        &format!("/api/v1/conversations/{direct_hex}/title"),
        &serde_json::json!({"operation_id":"title-op-direct","title":"直接会话"}).to_string(),
    );
    assert!(direct.starts_with("HTTP/1.1 400"));
    assert!(direct.contains("INVALID_GROUP_TITLE"));

    let inbox_after = body_json(&get("/api/v1/inbox?filter=all"));
    let group_after = inbox_after["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["conversation_id"] == "cc".repeat(16))
        .unwrap();
    assert_eq!(group_after["title"], "真实本机群名称");
    assert_eq!(group_after["name_trusted"], false);
    let detail = body_json(&get(&format!("/api/v1/conversations/{}", "cc".repeat(16))));
    assert_eq!(detail["conversation"]["title"], "真实本机群名称");
    assert_eq!(detail["conversation"]["name_trusted"], false);
    assert_eq!(detail["capabilities"]["group_title"], true);
    let snapshot_after = body_json(&get("/api/v1/snapshot"));
    assert_eq!(snapshot_after["counts"], snapshot_before["counts"]);
    let stored: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("desktop-group-titles.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(stored["format_version"], 1);
    assert_eq!(stored["titles"]["cc".repeat(16).as_str()], "真实本机群名称");
    stop(child);

    // Corrupt title storage must be rejected without overwriting the file.
    let corrupt_path = dir.join("desktop-group-titles.json");
    std::fs::write(&corrupt_path, b"{broken").unwrap();
    let before = std::fs::read(&corrupt_path).unwrap();
    let (child, _, host, token) = spawn();
    let response = send_request(
        &host,
        "GET",
        "/api/v1/inbox?filter=all",
        &format!("X-Asend-Token: {token}\r\n"),
        "",
    );
    assert!(response.starts_with("HTTP/1.1 500"), "response={response}");
    assert!(response.contains("CORRUPT_GROUP_TITLES"));
    assert_eq!(std::fs::read(&corrupt_path).unwrap(), before);
    stop(child);
    let _ = std::fs::remove_dir_all(&dir);
}
