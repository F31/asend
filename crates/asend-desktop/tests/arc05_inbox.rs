use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::Subject;
use asend_protocol::Envelope;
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

struct Desktop {
    child: Child,
    host: String,
    token: String,
}

impl Desktop {
    fn start(dir: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
            .arg("serve")
            .arg("--data-dir")
            .arg(dir)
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
        let index = request(&host, "", "GET", "/", "");
        let marker = "name=\"asend-token\" content=\"";
        let start = index.find(marker).unwrap() + marker.len();
        let end = index[start..].find('"').unwrap() + start;
        Self {
            child,
            host,
            token: index[start..end].to_string(),
        }
    }

    fn get(&self, path: &str) -> serde_json::Value {
        let response = request(&self.host, &self.token, "GET", path, "");
        let (_, body) = response.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap_or_else(|_| panic!("response={response}"))
    }

    fn shut(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn request(host: &str, token: &str, method: &str, path: &str, body: &str) -> String {
    let origin = format!("http://{host}");
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Asend-Token: {token}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn desktop_inbox_pages_filter_and_totals_are_database_backed() {
    let dir = temp_dir("arc05-inbox");
    let local = Subject::new([0x71; 16], [0x72; 16]);
    let timestamp = 7_000u64;
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let mut conversations = Vec::new();
    let mut message_ids = Vec::new();
    for index in 0..4u8 {
        let remote = Subject::new([0x80 + index; 16], [0x90 + index; 16]);
        let conv = store
            .create_direct_conversation(local, remote, &format!("arc05-conv-{index}"), 1_000)
            .unwrap();
        let message_id = [0x40 + index; 16];
        let envelope = Envelope {
            message_id: message_id.to_vec(),
            conversation_id: conv.conversation_id.to_vec(),
            target: local.target_bytes().to_vec(),
            kind: 1,
            content_type: "text/plain".into(),
            content: b"arc05 inbox".to_vec(),
            created_ms: timestamp,
            ttl_seconds: 3600,
            delivery: 3,
            correlation_id: None,
            group_epoch: None,
            required: Vec::new(),
            hops_left: None,
            operation: None,
            reply_mode: None,
        };
        store
            .receive_envelope(local, remote, [0x77; 32], &envelope, timestamp)
            .unwrap();
        conversations.push(conv.conversation_id);
        message_ids.push(message_id);
    }
    store
        .mark_conversation_read(conversations[0], &[message_ids[0]], timestamp + 1)
        .unwrap();
    store
        .set_conversation_draft(conversations[1], "arc05 draft", timestamp + 2)
        .unwrap();
    drop(store);

    let desktop = Desktop::start(&dir);
    let first = desktop.get("/api/v1/inbox?limit=2");
    assert_eq!(first["conversations"].as_array().unwrap().len(), 2);
    assert_eq!(first["has_more"], true);
    assert_eq!(first["counts"]["conversations"], 4);
    assert_eq!(first["counts"]["total_messages"], 4);
    assert_eq!(first["counts"]["unread_messages"], 3);
    assert_eq!(first["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(first["drafts"][0]["text"], "arc05 draft");
    let cursor = &first["next_cursor"];
    let before_ms = cursor["before_ms"].as_u64().unwrap();
    let before_id = cursor["before_id"].as_str().unwrap().to_string();
    let second = desktop.get(&format!(
        "/api/v1/inbox?limit=2&before_ms={before_ms}&before_id={before_id}"
    ));
    assert_eq!(second["conversations"].as_array().unwrap().len(), 2);
    assert_eq!(second["has_more"], false);
    assert!(second["next_cursor"].is_null());
    let mut seen: Vec<String> = first["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .chain(second["conversations"].as_array().unwrap().iter())
        .map(|item| item["conversation_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(seen.len(), 4);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 4);
    let unread = desktop.get("/api/v1/inbox?filter=unread");
    assert_eq!(unread["conversations"].as_array().unwrap().len(), 3);
    assert_eq!(unread["counts"]["conversations"], 3);
    let devices = desktop.get("/api/v1/inbox?filter=devices");
    assert_eq!(devices["conversations"].as_array().unwrap().len(), 4);
    let bad = request(
        &desktop.host,
        &desktop.token,
        "GET",
        "/api/v1/inbox?before_ms=1",
        "",
    );
    assert!(bad.starts_with("HTTP/1.1 400"), "bad={bad}");
    desktop.shut();
    std::fs::remove_dir_all(&dir).unwrap();
}
