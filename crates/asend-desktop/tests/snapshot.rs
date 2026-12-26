use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::business::{connect_business, BusinessConfig, ProviderPolicy};
use asend_core::discovery::{DiscoveryPacket, PacketKind};
use asend_core::identity::load_or_generate_in_dir;
use asend_core::node::{send_envelope, SendContext};
use asend_core::runtime::RuntimeContext;
use asend_core::transfer::{FileTransferService, TransferOptions};
use asend_kernel::BindingStore;
use asend_kernel::LoadControl;
use asend_kernel::PairCode;
use asend_kernel::Subject;
use asend_kernel::{FileManifest, ManifestEntry, TransferKey};
use asend_protocol::Envelope;
use asend_store_sqlite::FileManager;
use asend_store_sqlite::MessageStore;

fn decode_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[test]
fn desktop_helper_shows_read_only_snapshot_without_content() {
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let envelope = Envelope {
        message_id: vec![0xab; 16],
        conversation_id: vec![0xac; 16],
        target: Subject::new([6; 16], [7; 16]).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"desktop-secret".to_vec(),
        created_ms: now_ms,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    store
        .prepare_outbound(
            Subject::new([4; 16], [5; 16]),
            Subject::new([6; 16], [7; 16]),
            [8; 32],
            &envelope,
            now_ms,
        )
        .unwrap();
    drop(store);
    let output = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("asend-desktop snapshot messages=0 deliveries=1 receipt_evidence=0"),
        "out={stdout:?}"
    );
    assert!(
        stdout.contains(&format!(
            "delivery message={} state=Queued result=none endpoint={} target_domain={} target_peer={}",
            "ab".repeat(16),
            "08".repeat(32),
            "06".repeat(16),
            "07".repeat(16)
        )),
        "out={stdout:?}"
    );
    assert!(!stdout.contains("desktop-secret"));
    let bad = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("--unknown")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("--data-dir")
        .arg(&empty)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("db not found"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_serve_exposes_loopback_snapshot_api_and_static_ui() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-serve-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    let envelope = Envelope {
        message_id: vec![0xba; 16],
        conversation_id: vec![0xbb; 16],
        target: Subject::new([0x1b; 16], [0x1c; 16]).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"serve-secret".to_vec(),
        created_ms: now_ms,
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    store
        .prepare_outbound(
            Subject::new([0x1a; 16], [0x1d; 16]),
            Subject::new([0x1b; 16], [0x1c; 16]),
            [0x1e; 32],
            &envelope,
            now_ms,
        )
        .unwrap();
    let mut second = envelope.clone();
    second.message_id = vec![0xbe; 16];
    second.content = b"serve-secret-two".to_vec();
    store
        .prepare_outbound(
            Subject::new([0x1a; 16], [0x1d; 16]),
            Subject::new([0x1b; 16], [0x1c; 16]),
            [0x1e; 32],
            &second,
            now_ms,
        )
        .unwrap();
    drop(store);
    let now = SystemTime::now();
    let deadline = now + std::time::Duration::from_secs(60);
    let mut bindings = BindingStore::new();
    bindings
        .register_pending([0x21; 16], [0x22; 16], [0x23; 32], now, deadline)
        .unwrap();
    bindings
        .activate_after_agree([0x23; 32], now, true)
        .unwrap();
    bindings
        .register_pending([0x31; 16], [0x32; 16], [0x33; 32], now, deadline)
        .unwrap();
    bindings
        .register_pending([0x41; 16], [0x42; 16], [0x43; 32], now, deadline)
        .unwrap();
    bindings.revoke([0x43; 32]);
    asend_core::binding_repository::JsonBindingRepository::from_path(&dir.join("bindings.json"))
        .save(0, &bindings)
        .unwrap();
    let files = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
    let manifest = FileManifest::build(
        [0x51; 16],
        4096,
        vec![ManifestEntry::new(1, "secret-file.txt", 12, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x52; 16], [0x53; 16]),
        Subject::new([0x54; 16], [0x55; 16]),
        [0x56; 32],
        [0x51; 16],
    );
    files.create_offer(&key, &manifest, now_ms).unwrap();
    drop(files);
    let assistant_file = serde_json::json!({
        "format_version": 1,
        "storage_revision": 1,
        "drafts": [
            {
                "draft_id": "draft-valid-then-stale",
                "kind": "summary",
                "audience": "group-main",
                "claims": [{
                    "text": "摘要内容",
                    "citations": [{
                        "source_notice_id": "group-main",
                        "version": 1,
                        "locator": "chars:0-4",
                    }],
                }],
                "status": "draft",
                "updated_ms": now_ms,
            },
            {
                "draft_id": "draft-stale",
                "kind": "summary",
                "audience": "group-main",
                "claims": [{
                    "text": "隐藏内容",
                    "citations": [{
                        "source_notice_id": "group-main",
                        "version": 99,
                        "locator": "chars:0-4",
                    }],
                }],
                "status": "draft",
                "updated_ms": now_ms,
            }
        ]
    });
    std::fs::write(
        dir.join("desktop-assistant.json"),
        serde_json::to_vec(&assistant_file).unwrap(),
    )
    .unwrap();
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
        .unwrap_or_else(|| panic!("ready={ready:?}"));
    let host = url.strip_prefix("http://").unwrap();
    let send_body = |method: &str, path: &str, header_block: &str, body: &str| {
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\n{header_block}Connection: close\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let send =
        |method: &str, path: &str, header_block: &str| send_body(method, path, header_block, "");
    let with_host = |extra: &str| format!("Host: {host}\r\n{extra}");
    let get = |path: &str| send("GET", path, &with_host(""));
    let index = get("/");
    assert!(index.starts_with("HTTP/1.1 200 OK"), "index={index}");
    assert!(index.contains("/app.js"));
    assert!(index.contains("X-Frame-Options: DENY"));
    assert!(index.contains("Referrer-Policy: no-referrer"));
    assert!(index.contains("frame-ancestors 'none'"));
    assert!(index.contains("skip-link"));
    assert!(index.contains("id=\"quick-filter\""));
    assert!(index.contains("id=\"main\""));
    assert!(index.contains("base-uri 'none'"));
    assert!(index.contains("object-src 'none'"));
    assert!(index.contains("id=\"refresh\""));
    assert!(index.contains("id=\"add-device\""));
    assert!(index.contains("aria-label=\"新建与连接\""));
    assert!(index.contains("id=\"app-dialog\""));
    assert!(index.contains("aria-labelledby=\"app-dialog-title\""));
    assert!(index.contains("id=\"app-dialog-close\""));
    assert!(index.contains("aria-label=\"关闭\""));
    assert!(index.contains("id=\"open-files-tool\""));
    assert!(index.contains("aria-label=\"文件\""));
    assert!(index.contains("aria-label=\"更多\""));
    assert!(index.contains("id=\"inbox-load-more\""));
    assert!(index.contains("id=\"inbox-load-more-status\""));
    assert!(index.contains("id=\"inbox-search-scope\""));
    assert!(index.contains("id=\"notice-strip\""));
    assert!(index.contains("id=\"info-title\""));
    assert!(index.contains("id=\"info-close\""));
    assert!(index.contains("aria-label=\"收起资料栏\""));
    assert!(index.contains("id=\"participant\""));
    assert!(index.contains("class=\"directory-inner\""));
    assert!(index.contains("id=\"directory\""));
    assert!(index.contains("id=\"dir-devices\""));
    assert!(index.contains("id=\"dir-nearby\""));
    assert!(index.contains("id=\"nearby-scan\""));
    assert!(index.contains("id=\"dir-common\""));
    assert!(index.contains("class=\"devices-inner\""));
    assert!(index.contains("id=\"devices-quick-send\""));
    assert!(index.contains("id=\"devices-add-device\""));
    assert!(index.contains("id=\"tab-devices\""));
    assert!(index.contains("id=\"tab-records\""));
    assert!(index.contains("id=\"tab-files\""));
    assert!(index.contains("id=\"tab-sync\""));
    assert!(index.contains("id=\"devices-advanced\""));
    assert!(index.contains("id=\"adv-tab-runtime\""));
    assert!(index.contains("id=\"adv-tab-connect\""));
    assert!(index.contains("id=\"adv-tab-flows\""));
    assert!(index.contains("class=\"files-inner\""));
    assert!(
        index.contains("id=\"files-hero-card\"") || index.contains("class=\"files-hero-card\"")
    );
    assert!(index.contains("id=\"share-file-button\""));
    assert!(index.contains("id=\"files-secondary\""));
    assert!(index.contains("id=\"file-send-path\""));
    assert!(index.contains("class=\"notifications-inner\""));
    assert!(index.contains("id=\"notification-events\""));
    assert!(index.contains("id=\"notification-legacy\""));
    assert!(index.contains("id=\"profile-devices\""));
    assert!(index.contains("id=\"profile-notifications\""));
    assert!(index.contains("id=\"profile-settings\""));
    assert!(index.contains("class=\"profile-inner\""));
    assert!(!index.contains("__ASEND_TOKEN__"));
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    assert_eq!(token.len(), 64, "token={token}");
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let authed = |path: &str| send("GET", path, &with_host(&token_header));
    let no_token = get("/api/v1/snapshot");
    assert!(no_token.starts_with("HTTP/1.1 401"), "no_token={no_token}");
    assert!(no_token.contains("UNAUTHORIZED"));
    assert!(!no_token.contains(&token));
    assert!(!no_token.contains("serve-secret"));
    assert!(no_token.contains("X-Frame-Options: DENY"));
    let wrong_token = send(
        "GET",
        "/api/v1/snapshot",
        &with_host("X-Asend-Token: deadbeef\r\n"),
    );
    assert!(wrong_token.starts_with("HTTP/1.1 401"));
    let bad_host = send("GET", "/", "Host: evil.test\r\n");
    assert!(bad_host.starts_with("HTTP/1.1 403"), "bad_host={bad_host}");
    assert!(bad_host.contains("INVALID_HOST"));
    assert!(!bad_host.contains(&token));
    let bad_origin = send(
        "GET",
        "/api/v1/snapshot",
        &with_host(&format!("{token_header}Origin: http://evil.test\r\n")),
    );
    assert!(
        bad_origin.starts_with("HTTP/1.1 403"),
        "bad_origin={bad_origin}"
    );
    assert!(bad_origin.contains("INVALID_ORIGIN"));
    let good_origin = send(
        "GET",
        "/api/v1/snapshot",
        &with_host(&format!("{token_header}Origin: {url}\r\n")),
    );
    assert!(good_origin.starts_with("HTTP/1.1 200 OK"));
    let post_unauth = send("POST", "/api/v1/snapshot", &with_host(""));
    assert!(post_unauth.starts_with("HTTP/1.1 401"));
    let post_no_origin = send("POST", "/api/v1/snapshot", &with_host(&token_header));
    assert!(post_no_origin.starts_with("HTTP/1.1 403"));
    assert!(post_no_origin.contains("INVALID_ORIGIN"));
    let post_authed = send(
        "POST",
        "/api/v1/snapshot",
        &with_host(&format!("{token_header}Origin: {url}\r\n")),
    );
    assert!(
        post_authed.starts_with("HTTP/1.1 405"),
        "post={post_authed}"
    );
    assert!(post_authed.contains("METHOD_NOT_ALLOWED"));
    let api = authed("/api/v1/snapshot?limit=1");
    assert!(api.starts_with("HTTP/1.1 200 OK"), "api={api}");
    let (headers, body) = api.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("Content-Security-Policy: default-src 'self'"));
    assert!(!body.contains("serve-secret"));
    assert!(!body.contains(&token));
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(value["api_version"], 1);
    assert_eq!(value["read_only"], true);
    assert!(value["meta"]["service_state"] == "unknown");
    assert!(value["meta"]["policy_version"].is_null());
    assert_eq!(value["counts"]["deliveries"], 2);
    assert_eq!(value["deliveries"].as_array().unwrap().len(), 1);
    assert_eq!(value["deliveries"][0]["message"], "ba".repeat(16));
    assert_eq!(value["deliveries"][0]["state"], "Queued");
    assert_eq!(value["deliveries"][0]["target_peer"], "1c".repeat(16));
    assert!(value["deliveries"][0]["result"].is_null());
    assert_eq!(value["next_cursor"], "1");
    let page2 = authed("/api/v1/snapshot?limit=1&cursor=1");
    let (_, body2) = page2.split_once("\r\n\r\n").unwrap();
    let value2: serde_json::Value = serde_json::from_str(body2).unwrap();
    assert_eq!(value2["deliveries"][0]["message"], "be".repeat(16));
    assert!(value2["next_cursor"].is_null());
    let legacy = authed("/api/snapshot");
    assert!(legacy.starts_with("HTTP/1.1 404 Not Found"));
    assert!(legacy.contains("NOT_FOUND"));
    let bad_cursor = authed("/api/v1/snapshot?cursor=zz");
    assert!(bad_cursor.starts_with("HTTP/1.1 400"));
    assert!(bad_cursor.contains("INVALID_CURSOR"));
    let bad_limit = authed("/api/v1/snapshot?limit=101");
    assert!(bad_limit.starts_with("HTTP/1.1 400"));
    assert!(bad_limit.contains("INVALID_LIMIT"));
    let put = |body: &str| {
        let headers = with_host(&format!(
            "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
        send_body("PUT", "/api/v1/preferences", &headers, body)
    };
    let prefs_unauth = get("/api/v1/preferences");
    assert!(
        prefs_unauth.starts_with("HTTP/1.1 401"),
        "prefs={prefs_unauth}"
    );
    let prefs_before = authed("/api/v1/preferences");
    assert!(
        prefs_before.starts_with("HTTP/1.1 200 OK"),
        "prefs={prefs_before}"
    );
    let (_, prefs_body) = prefs_before.split_once("\r\n\r\n").unwrap();
    let prefs_value: serde_json::Value = serde_json::from_str(prefs_body).unwrap();
    assert_eq!(prefs_value["revision"], 0);
    assert_eq!(
        prefs_value["preferences"]["alerts"]["notifications_enabled"],
        true
    );
    assert_eq!(
        prefs_value["preferences"]["alerts"]["suppress_multi_device"],
        true
    );
    assert_eq!(
        prefs_value["preferences"]["alerts"]["do_not_disturb"],
        false
    );
    assert_eq!(prefs_value["preferences"]["audio"]["volume"], 32);
    assert_eq!(
        prefs_value["preferences"]["audio"]["tones"]["personal_message"],
        "清泉"
    );
    assert_eq!(
        prefs_value["preferences"]["audio"]["tones"]["announcement"],
        "双铃"
    );
    assert!(!dir.join("desktop-preferences.json").exists());
    let put_unauth = send_body(
        "PUT",
        "/api/v1/preferences",
        &with_host(&format!(
            "Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n"
        )),
        "{}",
    );
    assert!(
        put_unauth.starts_with("HTTP/1.1 401"),
        "put_unauth={put_unauth}"
    );
    let put_no_origin = send_body(
        "PUT",
        "/api/v1/preferences",
        &with_host(&format!(
            "{token_header}Content-Type: application/json\r\nContent-Length: 2\r\n"
        )),
        "{}",
    );
    assert!(
        put_no_origin.starts_with("HTTP/1.1 403"),
        "put_no_origin={put_no_origin}"
    );
    assert!(put_no_origin.contains("INVALID_ORIGIN"));
    let mut changed = prefs_value["preferences"].clone();
    changed["alerts"]["notifications_enabled"] = serde_json::json!(false);
    changed["audio"]["volume"] = serde_json::json!(40);
    changed["audio"]["tones"]["announcement"] = serde_json::json!("回声");
    let body = serde_json::json!({
        "base_revision": 0,
        "preferences": changed,
    })
    .to_string();
    let saved = put(&body);
    assert!(saved.starts_with("HTTP/1.1 200 OK"), "saved={saved}");
    let (_, saved_body) = saved.split_once("\r\n\r\n").unwrap();
    let saved_value: serde_json::Value = serde_json::from_str(saved_body).unwrap();
    assert_eq!(saved_value["revision"], 1);
    assert_eq!(
        saved_value["preferences"]["alerts"]["notifications_enabled"],
        false
    );
    assert_eq!(saved_value["preferences"]["audio"]["volume"], 40);
    let stored = std::fs::read_to_string(dir.join("desktop-preferences.json")).unwrap();
    let stored_value: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(stored_value["revision"], 1);
    assert!(!stored.contains("serve-secret"));
    let retry = put(&body);
    assert!(retry.starts_with("HTTP/1.1 200 OK"), "retry={retry}");
    let (_, retry_body) = retry.split_once("\r\n\r\n").unwrap();
    let retry_value: serde_json::Value = serde_json::from_str(retry_body).unwrap();
    assert_eq!(retry_value["revision"], 1);
    let mut stale = saved_value["preferences"].clone();
    stale["audio"]["volume"] = serde_json::json!(55);
    let stale_body = serde_json::json!({
        "base_revision": 0,
        "preferences": stale,
    })
    .to_string();
    let conflict = put(&stale_body);
    assert!(conflict.starts_with("HTTP/1.1 409"), "conflict={conflict}");
    assert!(conflict.contains("VERSION_CONFLICT"));
    let future_body = serde_json::json!({
        "base_revision": 2,
        "preferences": saved_value["preferences"],
    })
    .to_string();
    let future = put(&future_body);
    assert!(future.starts_with("HTTP/1.1 409"), "future={future}");
    let mut invalid = saved_value["preferences"].clone();
    invalid["audio"]["volume"] = serde_json::json!(101);
    let invalid_body = serde_json::json!({
        "base_revision": 1,
        "preferences": invalid,
    })
    .to_string();
    let invalid_response = put(&invalid_body);
    assert!(
        invalid_response.starts_with("HTTP/1.1 400"),
        "invalid={invalid_response}"
    );
    assert!(invalid_response.contains("INVALID_PREFERENCES"));
    let too_large_headers = with_host(&format!(
        "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: 20000\r\n"
    ));
    let too_large_response = send_body("PUT", "/api/v1/preferences", &too_large_headers, "");
    assert!(
        too_large_response.starts_with("HTTP/1.1 413"),
        "large={too_large_response}"
    );
    assert!(too_large_response.contains("PAYLOAD_TOO_LARGE"));
    let prefs_after = authed("/api/v1/preferences");
    let (_, after_body) = prefs_after.split_once("\r\n\r\n").unwrap();
    let after_value: serde_json::Value = serde_json::from_str(after_body).unwrap();
    assert_eq!(after_value["revision"], 1);
    assert_eq!(after_value["preferences"]["audio"]["volume"], 40);
    let snap_after = authed("/api/v1/snapshot");
    let (_, snap_body) = snap_after.split_once("\r\n\r\n").unwrap();
    let snap_value: serde_json::Value = serde_json::from_str(snap_body).unwrap();
    assert_eq!(snap_value["counts"], value["counts"]);
    let post = |path: &str, body: &str| {
        let headers = with_host(&format!(
            "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
        send_body("POST", path, &headers, body)
    };
    let notice_unauth = get("/api/v1/notices");
    assert!(notice_unauth.starts_with("HTTP/1.1 401"));
    let notices_empty = authed("/api/v1/notices");
    assert!(notices_empty.starts_with("HTTP/1.1 200 OK"));
    let (_, empty_body) = notices_empty.split_once("\r\n\r\n").unwrap();
    let empty_value: serde_json::Value = serde_json::from_str(empty_body).unwrap();
    assert_eq!(empty_value["notices"].as_array().unwrap().len(), 0);
    assert_eq!(empty_value["pending_acknowledgement"], 0);
    let publish_body = serde_json::json!({
        "operation_id": "pub-1",
        "notice_id": "group-main",
        "base_version": 0,
        "body": "冬季外拍安排：周六 08:00 集合",
    })
    .to_string();
    let published = post("/api/v1/notices", &publish_body);
    assert!(
        published.starts_with("HTTP/1.1 200 OK"),
        "published={published}"
    );
    let (_, published_body) = published.split_once("\r\n\r\n").unwrap();
    let published_value: serde_json::Value = serde_json::from_str(published_body).unwrap();
    assert_eq!(published_value["status"], "applied");
    assert_eq!(published_value["kind"], "publish");
    assert_eq!(published_value["notice_id"], "group-main");
    assert_eq!(published_value["version"], 1);
    let replay = post("/api/v1/notices", &publish_body);
    assert!(replay.starts_with("HTTP/1.1 200 OK"), "replay={replay}");
    let (_, replay_body) = replay.split_once("\r\n\r\n").unwrap();
    let replay_value: serde_json::Value = serde_json::from_str(replay_body).unwrap();
    assert_eq!(replay_value["version"], 1);
    let op_query = authed("/api/v1/notices/operations/pub-1");
    let (_, op_query_body) = op_query.split_once("\r\n\r\n").unwrap();
    let op_query_value: serde_json::Value = serde_json::from_str(op_query_body).unwrap();
    assert_eq!(op_query_value["status"], "applied");
    assert_eq!(op_query_value["version"], 1);
    let unknown_op = authed("/api/v1/notices/operations/not-seen");
    let (_, unknown_op_body) = unknown_op.split_once("\r\n\r\n").unwrap();
    let unknown_op_value: serde_json::Value = serde_json::from_str(unknown_op_body).unwrap();
    assert_eq!(unknown_op_value["status"], "unknown");
    let notices_one = authed("/api/v1/notices");
    let (_, one_body) = notices_one.split_once("\r\n\r\n").unwrap();
    let one_value: serde_json::Value = serde_json::from_str(one_body).unwrap();
    assert_eq!(one_value["pending_acknowledgement"], 1);
    assert_eq!(one_value["notices"][0]["notice_id"], "group-main");
    assert_eq!(one_value["notices"][0]["version"], 1);
    assert_eq!(one_value["notices"][0]["needs_acknowledgement"], true);
    assert!(one_value["notices"][0]["acknowledged_version"].is_null());
    assert_eq!(
        one_value["notices"][0]["body"],
        "冬季外拍安排：周六 08:00 集合"
    );
    let ack_body = serde_json::json!({
        "operation_id": "ack-1",
        "version": 1,
    })
    .to_string();
    let acked = post("/api/v1/notices/group-main/ack", &ack_body);
    assert!(acked.starts_with("HTTP/1.1 200 OK"), "acked={acked}");
    let (_, acked_body) = acked.split_once("\r\n\r\n").unwrap();
    let acked_value: serde_json::Value = serde_json::from_str(acked_body).unwrap();
    assert_eq!(acked_value["kind"], "ack");
    assert_eq!(acked_value["version"], 1);
    let ack_replay = post("/api/v1/notices/group-main/ack", &ack_body);
    assert!(ack_replay.starts_with("HTTP/1.1 200 OK"));
    let notices_acked = authed("/api/v1/notices");
    let (_, acked_list_body) = notices_acked.split_once("\r\n\r\n").unwrap();
    let acked_list: serde_json::Value = serde_json::from_str(acked_list_body).unwrap();
    assert_eq!(acked_list["pending_acknowledgement"], 0);
    assert_eq!(acked_list["notices"][0]["acknowledged_version"], 1);
    assert_eq!(acked_list["notices"][0]["needs_acknowledgement"], false);
    let assistant_current = authed("/api/v1/assistant");
    assert!(assistant_current.starts_with("HTTP/1.1 200 OK"));
    let (_, assistant_current_body) = assistant_current.split_once("\r\n\r\n").unwrap();
    let assistant_current_value: serde_json::Value =
        serde_json::from_str(assistant_current_body).unwrap();
    assert_eq!(
        assistant_current_value["drafts"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        assistant_current_value["drafts"][0]["draft_id"],
        "draft-valid-then-stale"
    );
    assert_eq!(assistant_current_value["hidden_drafts"], 1);
    assert!(assistant_current_body.contains("摘要内容"));
    assert!(!assistant_current_body.contains("隐藏内容"));
    let correction_body = serde_json::json!({
        "operation_id": "pub-2",
        "notice_id": "group-main",
        "base_version": 1,
        "body": "更正：集合时间改为 09:00",
    })
    .to_string();
    let corrected = post("/api/v1/notices", &correction_body);
    assert!(
        corrected.starts_with("HTTP/1.1 200 OK"),
        "corrected={corrected}"
    );
    let (_, corrected_body) = corrected.split_once("\r\n\r\n").unwrap();
    let corrected_value: serde_json::Value = serde_json::from_str(corrected_body).unwrap();
    assert_eq!(corrected_value["version"], 2);
    let notices_corrected = authed("/api/v1/notices");
    let (_, corrected_list_body) = notices_corrected.split_once("\r\n\r\n").unwrap();
    let corrected_list: serde_json::Value = serde_json::from_str(corrected_list_body).unwrap();
    assert_eq!(corrected_list["pending_acknowledgement"], 1);
    assert_eq!(corrected_list["notices"][0]["version"], 2);
    assert!(corrected_list["notices"][0]["acknowledged_version"].is_null());
    assert_eq!(corrected_list["notices"][0]["needs_acknowledgement"], true);
    let old_ack_body = serde_json::json!({
        "operation_id": "ack-old",
        "version": 1,
    })
    .to_string();
    let old_ack = post("/api/v1/notices/group-main/ack", &old_ack_body);
    assert!(old_ack.starts_with("HTTP/1.1 409"), "old_ack={old_ack}");
    assert!(old_ack.contains("VERSION_CONFLICT"));
    let new_ack_body = serde_json::json!({
        "operation_id": "ack-2",
        "version": 2,
    })
    .to_string();
    let new_ack = post("/api/v1/notices/group-main/ack", &new_ack_body);
    assert!(new_ack.starts_with("HTTP/1.1 200 OK"), "new_ack={new_ack}");
    let stale_publish_body = serde_json::json!({
        "operation_id": "pub-stale",
        "notice_id": "group-main",
        "base_version": 1,
        "body": "stale",
    })
    .to_string();
    let stale_publish = post("/api/v1/notices", &stale_publish_body);
    assert!(stale_publish.starts_with("HTTP/1.1 409"));
    assert!(stale_publish.contains("VERSION_CONFLICT"));
    let mut reused = serde_json::from_str::<serde_json::Value>(&publish_body).unwrap();
    reused["body"] = serde_json::json!("different");
    let reused_response = post("/api/v1/notices", &reused.to_string());
    assert!(reused_response.starts_with("HTTP/1.1 409"));
    assert!(reused_response.contains("OPERATION_CONFLICT"));
    let empty_notice = serde_json::json!({
        "operation_id": "pub-empty",
        "notice_id": "group-main",
        "base_version": 2,
        "body": "   ",
    })
    .to_string();
    let empty_notice_response = post("/api/v1/notices", &empty_notice);
    assert!(empty_notice_response.starts_with("HTTP/1.1 400"));
    assert!(empty_notice_response.contains("INVALID_NOTICE"));
    let long_notice = serde_json::json!({
        "operation_id": "pub-long",
        "notice_id": "group-main",
        "base_version": 2,
        "body": "x".repeat(4097),
    })
    .to_string();
    let long_notice_response = post("/api/v1/notices", &long_notice);
    assert!(long_notice_response.starts_with("HTTP/1.1 400"));
    let bad_notice_path = post("/api/v1/notices/bad$id/ack", &ack_body);
    assert!(bad_notice_path.starts_with("HTTP/1.1 400"));
    let missing_notice = post(
        "/api/v1/notices/no-such/ack",
        &serde_json::json!({"operation_id": "ack-missing", "version": 1}).to_string(),
    );
    assert!(missing_notice.starts_with("HTTP/1.1 404"));
    assert!(missing_notice.contains("NOTICE_NOT_FOUND"));
    let notice_file = std::fs::read_to_string(dir.join("desktop-notices.json")).unwrap();
    let notice_file_value: serde_json::Value = serde_json::from_str(&notice_file).unwrap();
    assert_eq!(notice_file_value["notices"]["group-main"]["version"], 2);
    assert_eq!(
        notice_file_value["notices"]["group-main"]["acknowledged_version"],
        2
    );
    assert!(!notice_file.contains("serve-secret"));
    let assistant_response = authed("/api/v1/assistant");
    assert!(assistant_response.starts_with("HTTP/1.1 200 OK"));
    let (_, assistant_body) = assistant_response.split_once("\r\n\r\n").unwrap();
    assert!(!assistant_body.contains("摘要内容"));
    assert!(!assistant_body.contains("隐藏内容"));
    let assistant: serde_json::Value = serde_json::from_str(assistant_body).unwrap();
    assert_eq!(assistant["drafts"].as_array().unwrap().len(), 0);
    assert_eq!(assistant["hidden_drafts"], 2);
    assert_eq!(
        assistant["provider_state"],
        "local_deterministic_core_assist"
    );
    assert_eq!(assistant["capabilities"]["generate"], true);
    assert_eq!(assistant["capabilities"]["confirm"], true);
    assert_eq!(assistant["capabilities"]["publish_notice"], true);
    assert_eq!(assistant["capabilities"]["cleanup"], true);
    let assistant_unauth = get("/api/v1/assistant");
    assert!(assistant_unauth.starts_with("HTTP/1.1 401"));
    let generate_body = serde_json::json!({
        "operation_id": "gen-1",
        "draft_id": "draft-generated",
        "kind": "summary",
        "audience": "group-main",
        "source_notice_ids": ["group-main"],
    })
    .to_string();
    let generated = post("/api/v1/assistant/drafts", &generate_body);
    assert!(
        generated.starts_with("HTTP/1.1 200 OK"),
        "generated={generated}"
    );
    let (_, generated_body) = generated.split_once("\r\n\r\n").unwrap();
    let generated_value: serde_json::Value = serde_json::from_str(generated_body).unwrap();
    assert_eq!(generated_value["kind"], "generate");
    assert_eq!(generated_value["draft_id"], "draft-generated");
    assert_eq!(generated_value["requires_confirmation"], true);
    let generate_replay = post("/api/v1/assistant/drafts", &generate_body);
    assert!(generate_replay.starts_with("HTTP/1.1 200 OK"));
    let duplicate_generate_body = serde_json::json!({
        "operation_id": "gen-dup",
        "draft_id": "draft-generated",
        "kind": "summary",
        "audience": "group-main",
        "source_notice_ids": ["group-main"],
    })
    .to_string();
    let duplicate_generate = post("/api/v1/assistant/drafts", &duplicate_generate_body);
    assert!(duplicate_generate.starts_with("HTTP/1.1 409"));
    assert!(duplicate_generate.contains("DRAFT_EXISTS"));
    let missing_source_body = serde_json::json!({
        "operation_id": "gen-missing",
        "draft_id": "draft-missing",
        "kind": "summary",
        "audience": "group-main",
        "source_notice_ids": ["no-such-notice"],
    })
    .to_string();
    let missing_source = post("/api/v1/assistant/drafts", &missing_source_body);
    assert!(missing_source.starts_with("HTTP/1.1 409"));
    assert!(missing_source.contains("SOURCE_CHANGED"));
    let assistant_after_generate = authed("/api/v1/assistant");
    let (_, after_generate_body) = assistant_after_generate.split_once("\r\n\r\n").unwrap();
    let after_generate: serde_json::Value = serde_json::from_str(after_generate_body).unwrap();
    assert_eq!(after_generate["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(after_generate["drafts"][0]["draft_id"], "draft-generated");
    assert_eq!(after_generate["drafts"][0]["status"], "draft");
    assert_eq!(after_generate["hidden_drafts"], 2);
    assert!(after_generate_body.contains("集合时间"));
    let bad_confirm_body = serde_json::json!({
        "operation_id": "conf-bad",
        "confirmed": false,
    })
    .to_string();
    let bad_confirm = post(
        "/api/v1/assistant/drafts/draft-generated/confirm",
        &bad_confirm_body,
    );
    assert!(bad_confirm.starts_with("HTTP/1.1 400"));
    assert!(bad_confirm.contains("CONFIRMATION_REQUIRED"));
    let confirm_body = serde_json::json!({
        "operation_id": "conf-1",
        "confirmed": true,
    })
    .to_string();
    let confirmed = post(
        "/api/v1/assistant/drafts/draft-generated/confirm",
        &confirm_body,
    );
    assert!(
        confirmed.starts_with("HTTP/1.1 200 OK"),
        "confirmed={confirmed}"
    );
    let confirm_replay = post(
        "/api/v1/assistant/drafts/draft-generated/confirm",
        &confirm_body,
    );
    assert!(confirm_replay.starts_with("HTTP/1.1 200 OK"));
    let confirm_conflict = post(
        "/api/v1/assistant/drafts/draft-stale/confirm",
        &confirm_body,
    );
    assert!(confirm_conflict.starts_with("HTTP/1.1 409"));
    assert!(confirm_conflict.contains("OPERATION_CONFLICT"));
    let publish_draft_body = serde_json::json!({
        "operation_id": "pub-draft-1",
        "notice_id": "assistant-notice",
        "base_version": 0,
    })
    .to_string();
    let published_draft = post(
        "/api/v1/assistant/drafts/draft-generated/publish-notice",
        &publish_draft_body,
    );
    assert!(
        published_draft.starts_with("HTTP/1.1 200 OK"),
        "published={published_draft}"
    );
    let (_, published_draft_body) = published_draft.split_once("\r\n\r\n").unwrap();
    let published_draft_value: serde_json::Value =
        serde_json::from_str(published_draft_body).unwrap();
    assert_eq!(published_draft_value["kind"], "publish_notice");
    assert_eq!(published_draft_value["notice_id"], "assistant-notice");
    assert_eq!(published_draft_value["version"], 1);
    let publish_replay = post(
        "/api/v1/assistant/drafts/draft-generated/publish-notice",
        &publish_draft_body,
    );
    assert!(publish_replay.starts_with("HTTP/1.1 200 OK"));
    let notices_with_assistant = authed("/api/v1/notices");
    let (_, notices_with_assistant_body) = notices_with_assistant.split_once("\r\n\r\n").unwrap();
    let notices_with_assistant_value: serde_json::Value =
        serde_json::from_str(notices_with_assistant_body).unwrap();
    assert!(notices_with_assistant_value["notices"]
        .as_array()
        .unwrap()
        .iter()
        .any(|notice| notice["notice_id"] == "assistant-notice" && notice["version"] == 1));
    let source_change_body = serde_json::json!({
        "operation_id": "pub-3",
        "notice_id": "group-main",
        "base_version": 2,
        "body": "再次更正：集合时间改为 10:00",
    })
    .to_string();
    let source_changed_notice = post("/api/v1/notices", &source_change_body);
    assert!(source_changed_notice.starts_with("HTTP/1.1 200 OK"));
    let confirm_stale_body = serde_json::json!({
        "operation_id": "conf-stale",
        "confirmed": true,
    })
    .to_string();
    let confirm_stale = post(
        "/api/v1/assistant/drafts/draft-generated/confirm",
        &confirm_stale_body,
    );
    assert!(
        confirm_stale.starts_with("HTTP/1.1 409"),
        "confirm_stale={confirm_stale}"
    );
    assert!(confirm_stale.contains("SOURCE_CHANGED"));
    let publish_stale_body = serde_json::json!({
        "operation_id": "pub-stale-draft",
        "notice_id": "assistant-notice",
        "base_version": 1,
    })
    .to_string();
    let publish_stale = post(
        "/api/v1/assistant/drafts/draft-generated/publish-notice",
        &publish_stale_body,
    );
    assert!(
        publish_stale.starts_with("HTTP/1.1 409"),
        "publish_stale={publish_stale}"
    );
    assert!(publish_stale.contains("SOURCE_CHANGED"));
    let assistant_hidden_after_change = authed("/api/v1/assistant");
    let (_, hidden_after_change_body) = assistant_hidden_after_change
        .split_once("\r\n\r\n")
        .unwrap();
    let hidden_after_change: serde_json::Value =
        serde_json::from_str(hidden_after_change_body).unwrap();
    assert_eq!(hidden_after_change["drafts"].as_array().unwrap().len(), 0);
    assert_eq!(hidden_after_change["hidden_drafts"], 3);
    assert!(!hidden_after_change_body.contains("集合时间"));
    let discard_body = serde_json::json!({"operation_id": "discard-1"}).to_string();
    let discarded = post(
        "/api/v1/assistant/drafts/draft-generated/discard",
        &discard_body,
    );
    assert!(
        discarded.starts_with("HTTP/1.1 200 OK"),
        "discarded={discarded}"
    );
    let discard_replay = post(
        "/api/v1/assistant/drafts/draft-generated/discard",
        &discard_body,
    );
    assert!(discard_replay.starts_with("HTTP/1.1 200 OK"));
    let discard_missing = post(
        "/api/v1/assistant/drafts/draft-generated/discard",
        &serde_json::json!({"operation_id": "discard-2"}).to_string(),
    );
    assert!(discard_missing.starts_with("HTTP/1.1 404"));
    assert!(discard_missing.contains("DRAFT_NOT_FOUND"));
    let assistant_path = dir.join("desktop-assistant.json");
    let assistant_backup = std::fs::read(&assistant_path).unwrap();
    std::fs::write(&assistant_path, b"{broken").unwrap();
    let corrupt_assistant = authed("/api/v1/assistant");
    assert!(
        corrupt_assistant.starts_with("HTTP/1.1 500"),
        "corrupt_assistant={corrupt_assistant}"
    );
    assert!(corrupt_assistant.contains("CORRUPT_ASSISTANT"));
    std::fs::write(&assistant_path, assistant_backup).unwrap();
    let snap_notice = authed("/api/v1/snapshot");
    let (_, snap_notice_body) = snap_notice.split_once("\r\n\r\n").unwrap();
    let snap_notice_value: serde_json::Value = serde_json::from_str(snap_notice_body).unwrap();
    assert_eq!(snap_notice_value["counts"], value["counts"]);
    let hosting_unauth = get("/api/v1/hosting");
    assert!(
        hosting_unauth.starts_with("HTTP/1.1 401"),
        "unauth={hosting_unauth}"
    );
    let hosting_response = authed("/api/v1/hosting");
    assert!(
        hosting_response.starts_with("HTTP/1.1 200 OK"),
        "response={hosting_response}"
    );
    let (_, hosting_body) = hosting_response.split_once("\r\n\r\n").unwrap();
    let hosting: serde_json::Value = serde_json::from_str(hosting_body).unwrap();
    assert_eq!(hosting["api_version"], 1);
    assert_eq!(hosting["available"], false);
    assert_eq!(hosting["state"], "unavailable");
    assert_eq!(hosting["reason_code"], "HOSTING_NOT_CONFIGURED");
    assert_eq!(hosting["promised_auto_takeover"], false);
    assert_eq!(hosting["items"].as_array().unwrap().len(), 0);
    assert!(hosting["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "HOSTING_NOT_CONFIGURED"));
    for check in [
        "discovery",
        "reachability",
        "trust",
        "device_allow",
        "group_delegation",
        "capacity",
        "replica_verification",
        "retrieval_path",
    ] {
        assert_eq!(hosting["checks"][check]["state"], "unavailable");
        assert_eq!(
            hosting["checks"][check]["reason_code"],
            "HOSTING_NOT_CONFIGURED"
        );
    }
    let recovery_unauth = get("/api/v1/recovery");
    assert!(
        recovery_unauth.starts_with("HTTP/1.1 401"),
        "unauth={recovery_unauth}"
    );
    let recovery_response = authed("/api/v1/recovery");
    assert!(
        recovery_response.starts_with("HTTP/1.1 200 OK"),
        "response={recovery_response}"
    );
    let (_, recovery_body) = recovery_response.split_once("\r\n\r\n").unwrap();
    let recovery: serde_json::Value = serde_json::from_str(recovery_body).unwrap();
    assert_eq!(recovery["available"], false);
    assert_eq!(recovery["state"], "unavailable");
    assert_eq!(recovery["reason_code"], "NOT_IMPLEMENTED");
    assert_eq!(recovery["promised_auto_takeover"], false);
    assert_eq!(recovery["items"].as_array().unwrap().len(), 0);
    assert!(recovery["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "governance_replica"));
    let directory_unauth = get("/api/v1/directory");
    assert!(directory_unauth.starts_with("HTTP/1.1 401"));
    let directory_response = authed("/api/v1/directory");
    assert!(directory_response.starts_with("HTTP/1.1 200 OK"));
    let (_, directory_body) = directory_response.split_once("\r\n\r\n").unwrap();
    assert!(!directory_body.contains("serve-secret"));
    let directory: serde_json::Value = serde_json::from_str(directory_body).unwrap();
    assert_eq!(directory["api_version"], 1);
    assert_eq!(directory["devices"].as_array().unwrap().len(), 2);
    assert_eq!(directory["devices"][0]["endpoint_id"], "23".repeat(32));
    assert_eq!(directory["devices"][0]["state"], "Active");
    assert_eq!(directory["devices"][1]["endpoint_id"], "33".repeat(32));
    assert_eq!(directory["devices"][1]["state"], "Pending");
    assert!(directory["devices"][0]["name"].is_null());
    assert_eq!(directory["devices"][0]["name_trusted"], false);
    assert_eq!(directory["revoked_endpoints"][0], "43".repeat(32));
    assert_eq!(directory["sections"]["groups"]["state"], "unavailable");
    let responder = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let responder_addr = responder.local_addr().unwrap();
    let responder_thread = std::thread::spawn(move || {
        let mut buf = [0u8; 1200];
        let (n, src) = responder.recv_from(&mut buf).unwrap();
        let probe = DiscoveryPacket::decode(&buf[..n]).unwrap();
        assert_eq!(probe.kind, PacketKind::Probe);
        let response = DiscoveryPacket::response(
            probe.probe.probe_id,
            [0x55; 16],
            49210,
            Some("nearby-laptop"),
        );
        responder.send_to(&response.encode().unwrap(), src).unwrap();
    });
    let nearby_unauth = send_body("POST", "/api/v1/nearby/scan", &with_host(""), "{}");
    assert!(nearby_unauth.starts_with("HTTP/1.1 401"));
    let nearby_body = format!("{{\"target\":\"{responder_addr}\"}}");
    let nearby_no_origin = send_body(
        "POST",
        "/api/v1/nearby/scan",
        &with_host(&token_header),
        &nearby_body,
    );
    assert!(nearby_no_origin.starts_with("HTTP/1.1 403"));
    assert!(nearby_no_origin.contains("INVALID_ORIGIN"));
    let nearby = send_body(
        "POST",
        "/api/v1/nearby/scan",
        &with_host(&format!(
            "{token_header}Origin: {url}\r\nContent-Type: application/json\r\n"
        )),
        &nearby_body,
    );
    assert!(nearby.starts_with("HTTP/1.1 200 OK"), "nearby={nearby}");
    let (_, nearby_response_body) = nearby.split_once("\r\n\r\n").unwrap();
    let nearby_value: serde_json::Value = serde_json::from_str(nearby_response_body).unwrap();
    assert_eq!(nearby_value["api_version"], 1);
    assert_eq!(nearby_value["auto_trusted"], false);
    assert_eq!(nearby_value["requires_explicit_trust"], true);
    assert_eq!(nearby_value["items"].as_array().unwrap().len(), 1);
    assert_eq!(nearby_value["items"][0]["address"], "127.0.0.1:49210");
    assert_eq!(nearby_value["items"][0]["alias"], "nearby-laptop");
    assert_eq!(nearby_value["items"][0]["instance_id"], "55".repeat(16));
    responder_thread.join().unwrap();
    assert_eq!(
        directory["sections"]["groups"]["reason_code"],
        "NOT_IMPLEMENTED"
    );
    assert_eq!(
        directory["sections"]["groups"]["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(directory["capabilities"]["bindings"], true);
    assert_eq!(directory["capabilities"]["contacts"], false);
    assert_eq!(directory["capabilities"]["presence"], false);
    let snap_directory = authed("/api/v1/snapshot");
    let (_, snap_directory_body) = snap_directory.split_once("\r\n\r\n").unwrap();
    let snap_directory_value: serde_json::Value =
        serde_json::from_str(snap_directory_body).unwrap();
    assert_eq!(snap_directory_value["counts"], value["counts"]);
    let files_unauth = get("/api/v1/files");
    assert!(files_unauth.starts_with("HTTP/1.1 401"));
    let files_response = authed("/api/v1/files");
    assert!(files_response.starts_with("HTTP/1.1 200 OK"));
    let (_, files_body) = files_response.split_once("\r\n\r\n").unwrap();
    assert!(!files_body.contains("secret-file"));
    let files_value: serde_json::Value = serde_json::from_str(files_body).unwrap();
    assert_eq!(files_value["items"].as_array().unwrap().len(), 1);
    assert_eq!(files_value["items"][0]["transfer_id"], "51".repeat(16));
    assert_eq!(files_value["items"][0]["state"], "LIST");
    assert_eq!(files_value["items"][0]["epoch"], 0);
    assert_eq!(files_value["items"][0]["file_count"], 1);
    assert_eq!(files_value["items"][0]["total_bytes"], 12);
    assert_eq!(files_value["items"][0]["final_digest_present"], false);
    assert_eq!(files_value["items"][0]["saved_evidence"], false);
    assert_eq!(files_value["items"][0]["checkpoint_present"], false);
    assert_eq!(files_value["capabilities"]["pause"], true);
    assert_eq!(files_value["capabilities"]["resume"], true);
    assert_eq!(files_value["capabilities"]["resume_send"], true);
    let snap_files = authed("/api/v1/snapshot");
    let (_, snap_files_body) = snap_files.split_once("\r\n\r\n").unwrap();
    let snap_files_value: serde_json::Value = serde_json::from_str(snap_files_body).unwrap();
    assert_eq!(snap_files_value["counts"], value["counts"]);
    let connect_unauth = send("POST", "/api/v1/connect/preview", &with_host(""));
    assert!(connect_unauth.starts_with("HTTP/1.1 401"));
    let invite_body = serde_json::json!({
        "domain": "aa".repeat(16),
        "peer": "bb".repeat(16),
    })
    .to_string();
    let invite = post("/api/v1/connect/invite", &invite_body);
    assert!(invite.starts_with("HTTP/1.1 200 OK"), "invite={invite}");
    let (_, invite_response_body) = invite.split_once("\r\n\r\n").unwrap();
    let invite_value: serde_json::Value = serde_json::from_str(invite_response_body).unwrap();
    let invite_code = invite_value["code"].as_str().unwrap();
    let parsed = PairCode::parse(invite_code).unwrap();
    assert_eq!(parsed.domain_id, [0xaa; 16]);
    assert_eq!(parsed.peer_id, [0xbb; 16]);
    assert_eq!(invite_value["preview_only"], true);
    assert_eq!(invite_value["network_pairing"], false);
    assert_eq!(invite_value["requires_remote_code_verification"], true);
    let preview_body = serde_json::json!({"code": invite_code}).to_string();
    let preview = post("/api/v1/connect/preview", &preview_body);
    assert!(preview.starts_with("HTTP/1.1 200 OK"), "preview={preview}");
    let (_, preview_response_body) = preview.split_once("\r\n\r\n").unwrap();
    let preview_value: serde_json::Value = serde_json::from_str(preview_response_body).unwrap();
    assert_eq!(preview_value["valid"], true);
    assert_eq!(preview_value["domain_id"], "aa".repeat(16));
    assert_eq!(preview_value["endpoint_id"], invite_value["endpoint_id"]);
    assert_eq!(preview_value["preview_only"], true);
    let bad_preview = post("/api/v1/connect/preview", r#"{"code":"not-a-code"}"#);
    assert!(bad_preview.starts_with("HTTP/1.1 400"));
    assert!(bad_preview.contains("INVALID_PAIR_CODE"));
    let bad_invite = post(
        "/api/v1/connect/invite",
        &serde_json::json!({"domain": "00".repeat(16), "peer": "bb".repeat(16)}).to_string(),
    );
    assert!(bad_invite.starts_with("HTTP/1.1 400"));
    assert!(bad_invite.contains("INVALID_PAIRING_INVITE"));
    let flows_unauth = get("/api/v1/flows");
    assert!(flows_unauth.starts_with("HTTP/1.1 401"));
    let flows_response = authed("/api/v1/flows");
    assert!(flows_response.starts_with("HTTP/1.1 200 OK"));
    let (_, flows_body) = flows_response.split_once("\r\n\r\n").unwrap();
    let flows: serde_json::Value = serde_json::from_str(flows_body).unwrap();
    assert_eq!(flows["rules"]["does_not_claim_dual_machine"], true);
    assert_eq!(flows["flows"]["send"]["loopback_verified"], true);
    assert_eq!(flows["flows"]["send"]["dual_machine_verified"], false);
    assert_eq!(flows["flows"]["relay"]["loopback_verified"], true);
    assert_eq!(flows["flows"]["files"]["loopback_verified"], false);
    assert_eq!(flows["flows"]["files"]["local_verified"], true);
    assert_eq!(flows["flows"]["group"]["dual_machine_verified"], false);
    assert_eq!(flows["flows"]["assistant"]["local_verified"], true);
    assert_eq!(flows["flows"]["hosting"]["dual_machine_verified"], false);
    assert!(flows["flows"]["hosting"]["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "hosting_content_flow"));
    assert_eq!(flows["flows"]["platform"]["local_verified"], true);
    let devices_unauth = get("/api/v1/devices");
    assert!(devices_unauth.starts_with("HTTP/1.1 401"));
    let devices_response = authed("/api/v1/devices");
    assert!(devices_response.starts_with("HTTP/1.1 200 OK"));
    let (_, devices_body) = devices_response.split_once("\r\n\r\n").unwrap();
    let devices: serde_json::Value = serde_json::from_str(devices_body).unwrap();
    assert_eq!(devices["relay"]["state"], "unavailable");
    assert_eq!(devices["relay"]["reason_code"], "NOT_IMPLEMENTED");
    assert_eq!(devices["relay"]["items"].as_array().unwrap().len(), 0);
    assert!(devices["relay"]["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "relay_store"));
    assert_eq!(devices["sync"]["state"], "unavailable");
    assert_eq!(devices["sync"]["items"].as_array().unwrap().len(), 0);
    assert_eq!(devices["capabilities"]["relay_send"], false);
    assert_eq!(devices["capabilities"]["clipboard_sync"], false);
    let app = get("/app.js");
    assert!(app.contains("/api/v1/snapshot?limit=100"));
    assert!(app.contains("/api/v1/preferences"));
    assert!(app.contains("/api/v1/notices"));
    assert!(app.contains("/api/v1/files"));
    assert!(app.contains("/api/v1/devices"));
    assert!(app.contains("/api/v1/flows"));
    assert!(app.contains("/api/v1/assistant"));
    assert!(app.contains("/api/v1/members"));
    assert!(app.contains("/api/v1/runtime"));
    assert!(app.contains("/api/v1/connect/preview"));
    assert!(app.contains("/api/v1/messages/send"));
    assert!(app.contains("/api/v1/group/send"));
    assert!(app.contains("/api/v1/relay"));
    assert!(app.contains("/api/v1/connect/invite"));
    assert!(app.contains("/api/v1/assistant/drafts/"));
    assert!(app.contains("/publish-notice"));
    assert!(app.contains("/api/v1/directory"));
    assert!(app.contains("/api/v1/hosting"));
    assert!(app.contains("/api/v1/recovery"));
    assert!(app.contains("X-Asend-Token"));
    assert!(app.contains("showModal"));
    assert!(app.contains("新建与连接"));
    assert!(app.contains("dialogAction"));
    assert!(app.contains("未实现"));
    assert!(app.contains("object-avatar"));
    assert!(app.contains("message-row"));
    assert!(app.contains("delivery-requirement"));
    assert!(app.contains("file-card"));
    assert!(app.contains("file-diagnostics"));
    assert!(app.contains("message-actions"));
    assert!(app.contains("captureTimelineAnchor"));
    assert!(app.contains("inboxStates"));
    assert!(app.contains("validInboxCursor"));
    assert!(app.contains("loadMoreInbox"));
    assert!(app.contains("before_ms="));
    assert!(app.contains("搜索范围："));
    assert!(app.contains("renderInfoPanel"));
    assert!(app.contains("renderNoticeStrip"));
    assert!(app.contains("openMembersDialog"));
    assert!(app.contains("openMemberPermissionDialog"));
    assert!(app.contains("openGroupManageDialog"));
    assert!(app.contains("openNoticeDialog"));
    assert!(app.contains("ackNoticeFromDialog"));
    assert!(app.contains("openFileTask"));
    assert!(app.contains("群聊信息"));
    assert!(app.contains("个人偏好"));
    assert!(app.contains("待我确认"));
    assert!(app.contains("已撤销"));
    assert!(app.contains("联系人资料未开放"));
    assert!(app.contains("该会话暂无共享文件"));
    assert!(app.contains("renderDirectoryOverview"));
    assert!(app.contains("initDirectoryCategories"));
    assert!(app.contains("scanNearby"));
    assert!(app.contains("renderNearbyItems"));
    assert!(app.contains("renderDevicesWorkspace"));
    assert!(app.contains("openQuickSend"));
    assert!(app.contains("confirmQuickSend"));
    assert!(app.contains("openRelayReceiveDialog"));
    assert!(app.contains("relayReceiveCopy"));
    assert!(app.contains("relayReceiveIgnore"));
    assert!(app.contains("完整联系人目录未接入"));
    assert!(app.contains("不会自动信任"));
    assert!(app.contains("目标已失效或已撤销"));
    assert!(app.contains("未标记为已复制"));
    assert!(app.contains("设备接力"));
    assert!(app.contains("renderFileTasks"));
    assert!(app.contains("openShareFileDialog"));
    assert!(app.contains("renderNotificationEvents"));
    assert!(app.contains("openPreferencesDialog"));
    assert!(app.contains("openNoticeEditorDialog"));
    assert!(app.contains("暂无待处理事项"));
    assert!(app.contains("文件名待获取：当前接口未提供文件名与字节进度字段"));
    assert!(app.contains("发布新版会清空已有确认"));
    let style = get("/style.css");
    assert!(style.contains("#5858df"));
    assert!(style.contains("dialog.app-dialog"));
    assert!(style.contains("max-height:91%"));
    assert!(style.contains(".app-dialog .tile"));
    assert!(style.contains(".object-avatar"));
    assert!(style.contains(".message-body"));
    assert!(style.contains(".file-card"));
    assert!(style.contains("max-width:345px"));
    assert!(style.contains("max-width:347px"));
    assert!(style.contains("#inbox-load-more"));
    assert!(style.contains("#inbox-search-scope"));
    assert!(style.contains(".notice-strip"));
    assert!(style.contains(".member-grid"));
    assert!(style.contains(".member-perm-form"));
    assert!(style.contains(".file-task.selected"));
    assert!(style.contains(".directory-inner"));
    assert!(style.contains(".devices-inner"));
    assert!(style.contains(".device-launch"));
    assert!(style.contains(".quick-send-dialog-state"));
    assert!(style.contains(".nearby-item"));
    assert!(style.contains(".files-inner"));
    assert!(style.contains(".files-hero-card"));
    assert!(style.contains(".notification-event-row"));
    assert!(style.contains(".profile-inner"));
    assert!(style.contains(".settings-prefs-grid"));
    assert!(style.contains(":focus-visible"));
    assert!(style.contains("max-width:1100px"));
    assert!(style.contains("prefers-reduced-motion"));
    assert!(style.contains("prefers-contrast"));
    let missing = get("/missing");
    assert!(missing.starts_with("HTTP/1.1 404"));
    assert!(missing.contains("NOT_FOUND"));
    let rejected = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("serve")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--bind")
        .arg("0.0.0.0:0")
        .output()
        .unwrap();
    assert_eq!(rejected.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("loopback"),
        "stderr={:?}",
        String::from_utf8_lossy(&rejected.stderr)
    );
    #[cfg(windows)]
    child.kill().unwrap();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_inbox_projects_conversations_drafts_and_local_read_state() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-inbox-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let local = Subject::new([0x71; 16], [0x72; 16]);
    let remote = Subject::new([0x73; 16], [0x74; 16]);
    let conversation = [0x91u8; 16];
    let outbound = Envelope {
        message_id: vec![0x82; 16],
        conversation_id: conversation.to_vec(),
        target: remote.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"inbox-secret-out".to_vec(),
        created_ms: now_ms,
        ttl_seconds: 600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let incoming = Envelope {
        message_id: vec![0x81; 16],
        conversation_id: conversation.to_vec(),
        target: local.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"inbox-secret-in".to_vec(),
        created_ms: now_ms,
        ttl_seconds: 600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .prepare_outbound(local, remote, [0x75; 32], &outbound, now_ms)
        .unwrap();
    store
        .receive_envelope(local, remote, [0x76; 32], &incoming, now_ms)
        .unwrap();
    store
        .set_conversation_draft(conversation, "draft-text-secret", now_ms)
        .unwrap();
    drop(store);
    let mgr = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
    let manifest = FileManifest::build(
        [0x51; 16],
        4096,
        vec![ManifestEntry::new(1, "note.txt", 12, 1).unwrap()],
    )
    .unwrap();
    let transfer_key = TransferKey::new(local, remote, [0x75; 32], [0x51; 16]);
    mgr.create_offer(&transfer_key, &manifest, now_ms).unwrap();
    drop(mgr);
    let draft_file = serde_json::json!({
        "format_version": 1,
        "storage_revision": 1,
        "read_messages": [],
        "drafts": [],
        "operations": {},
    });
    std::fs::write(
        dir.join("desktop-inbox.json"),
        serde_json::to_vec(&draft_file).unwrap(),
    )
    .unwrap();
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
        .unwrap_or_else(|| panic!("ready={ready:?}"));
    let host = url.strip_prefix("http://").unwrap();
    let send = |method: &str, path: &str, headers: &str, body: &str| {
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let index = send("GET", "/", "", "");
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let get = |path: &str| send("GET", path, &token_header, "");
    let post = |path: &str, body: &str| {
        send(
            "POST",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let put = |path: &str, body: &str| {
        send(
            "PUT",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let unauth = send("GET", "/api/v1/inbox", "", "");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let contact_path = format!("/api/v1/contacts/{}/{}", "73".repeat(16), "74".repeat(16));
    let saved_contact = put(
        &contact_path,
        &serde_json::json!({"display_name": "张三"}).to_string(),
    );
    assert!(
        saved_contact.starts_with("HTTP/1.1 200 OK"),
        "saved_contact={saved_contact}"
    );
    assert!(
        saved_contact.contains("\"display_name\":\"张三\""),
        "saved_contact={saved_contact}"
    );
    assert!(
        saved_contact.contains("\"name_trusted\":false"),
        "saved_contact={saved_contact}"
    );
    let bad_contact = put(
        &contact_path,
        &serde_json::json!({"display_name": "   "}).to_string(),
    );
    assert!(
        bad_contact.starts_with("HTTP/1.1 400"),
        "bad_contact={bad_contact}"
    );
    let bind_file = post(
        "/api/v1/files/conversation",
        &serde_json::json!({
            "transfer_id": "51".repeat(16),
            "conversation_id": "91".repeat(16),
        })
        .to_string(),
    );
    assert!(
        bind_file.starts_with("HTTP/1.1 200 OK"),
        "bind_file={bind_file}"
    );
    let missing_file = post(
        "/api/v1/files/conversation",
        &serde_json::json!({
            "transfer_id": "52".repeat(16),
            "conversation_id": "91".repeat(16),
        })
        .to_string(),
    );
    assert!(
        missing_file.starts_with("HTTP/1.1 404"),
        "missing_file={missing_file}"
    );
    let response = get("/api/v1/inbox");
    assert!(response.starts_with("HTTP/1.1 200 OK"), "inbox={response}");
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(body.contains("\"display_name\":\"张三\""), "inbox={body}");
    let inbox: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(inbox["counts"]["conversations"], 1);
    assert_eq!(inbox["counts"]["total_messages"], 2);
    assert_eq!(inbox["counts"]["unread_messages"], 1);
    assert_eq!(
        inbox["conversations"][0]["conversation_id"],
        "91".repeat(16)
    );
    assert_eq!(inbox["conversations"][0]["title"], serde_json::Value::Null);
    assert_eq!(inbox["conversations"][0]["name_trusted"], false);
    assert_eq!(inbox["conversations"][0]["unread_count"], 1);
    assert_eq!(inbox["conversations"][0]["kind"], "direct");
    assert_eq!(
        inbox["conversations"][0]["participants"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        inbox["conversations"][0]["last_message"]["message_id"],
        "81".repeat(16)
    );
    assert_eq!(
        inbox["conversations"][0]["last_message"]["direction"],
        "incoming"
    );
    assert_eq!(
        inbox["conversations"][0]["last_message"]["preview"],
        "inbox-secret-in"
    );
    let prefs_response = get("/api/v1/preferences");
    assert!(
        prefs_response.starts_with("HTTP/1.1 200 OK"),
        "prefs={prefs_response}"
    );
    let (_, prefs_body) = prefs_response.split_once("\r\n\r\n").unwrap();
    let prefs_value: serde_json::Value = serde_json::from_str(prefs_body).unwrap();
    let mut private_prefs = prefs_value["preferences"].clone();
    private_prefs["alerts"]["show_preview"] = serde_json::json!(false);
    let private_saved = put(
        "/api/v1/preferences",
        &serde_json::json!({"base_revision": 0, "preferences": private_prefs}).to_string(),
    );
    assert!(
        private_saved.starts_with("HTTP/1.1 200 OK"),
        "private_saved={private_saved}"
    );
    let private_inbox = get("/api/v1/inbox");
    assert!(private_inbox.starts_with("HTTP/1.1 200 OK"));
    let (_, private_body) = private_inbox.split_once("\r\n\r\n").unwrap();
    assert!(
        !private_body.contains("inbox-secret"),
        "private_body={private_body}"
    );
    let private_value: serde_json::Value = serde_json::from_str(private_body).unwrap();
    assert_eq!(
        private_value["conversations"][0]["last_message"]["direction"],
        "incoming"
    );
    assert_eq!(
        private_value["conversations"][0]["last_message"]["preview"],
        serde_json::Value::Null
    );
    let detail_response = get(&format!("/api/v1/conversations/{}", "91".repeat(16)));
    assert!(
        detail_response.starts_with("HTTP/1.1 200 OK"),
        "detail={detail_response}"
    );
    let (_, detail_body) = detail_response.split_once("\r\n\r\n").unwrap();
    let detail: serde_json::Value = serde_json::from_str(detail_body).unwrap();
    assert_eq!(detail["participants"].as_array().unwrap().len(), 2);
    assert_eq!(detail["files"]["state"], "available");
    assert_eq!(detail["files"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(detail["files"]["items"][0]["transfer_id"], "51".repeat(16));
    assert_eq!(detail["files"]["items"][0]["state"], "LIST");
    assert_eq!(detail["capabilities"]["contact_profiles"], true);
    let remote_participant = detail["participants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|participant| participant["peer_id"] == "74".repeat(16))
        .unwrap();
    assert_eq!(remote_participant["display_name"], "张三");
    assert_eq!(remote_participant["avatar"]["initials"], "张三");
    assert_eq!(detail["capabilities"]["conversation_history"], true);
    assert_eq!(detail["capabilities"]["conversation_files"], true);
    let unknown_detail = get(&format!("/api/v1/conversations/{}", "ff".repeat(16)));
    assert!(
        unknown_detail.starts_with("HTTP/1.1 404"),
        "unknown_detail={unknown_detail}"
    );
    let history_response = get(&format!(
        "/api/v1/conversations/{}/messages?limit=50",
        "91".repeat(16)
    ));
    assert!(
        history_response.starts_with("HTTP/1.1 200 OK"),
        "history={history_response}"
    );
    let (_, history_body) = history_response.split_once("\r\n\r\n").unwrap();
    assert!(history_body.contains("inbox-secret-in"));
    assert!(history_body.contains("inbox-secret-out"));
    let history: serde_json::Value = serde_json::from_str(history_body).unwrap();
    assert_eq!(history["messages"].as_array().unwrap().len(), 2);
    assert_eq!(history["messages"][0]["direction"], "incoming");
    assert_eq!(history["messages"][0]["message_id"], "81".repeat(16));
    assert_eq!(history["messages"][0]["text"], "inbox-secret-in");
    assert_eq!(history["messages"][0]["unread"], true);
    assert_eq!(history["messages"][1]["direction"], "outgoing");
    assert_eq!(history["messages"][1]["unread"], false);
    assert_eq!(history["messages"][1]["text"], "inbox-secret-out");
    assert_eq!(
        inbox["drafts"][0]["draft_id"],
        format!("draft-{}", "91".repeat(16))
    );
    assert_eq!(inbox["drafts"][0]["text"], "draft-text-secret");
    let unread_response = get("/api/v1/inbox?filter=unread");
    let (_, unread_body) = unread_response.split_once("\r\n\r\n").unwrap();
    let unread: serde_json::Value = serde_json::from_str(unread_body).unwrap();
    assert_eq!(unread["conversations"].as_array().unwrap().len(), 1);
    assert_eq!(
        unread["drafts"][0]["draft_id"],
        format!("draft-{}", "91".repeat(16))
    );
    let bad_filter = get("/api/v1/inbox?filter=groups");
    assert!(bad_filter.starts_with("HTTP/1.1 400"));
    assert!(bad_filter.contains("INVALID_FILTER"));
    let snapshot_before = get("/api/v1/snapshot");
    let (_, before_body) = snapshot_before.split_once("\r\n\r\n").unwrap();
    let before_value: serde_json::Value = serde_json::from_str(before_body).unwrap();
    let read_body = serde_json::json!({
        "operation_id": "read-1",
        "conversation_id": "91".repeat(16),
        "message_ids": ["81".repeat(16)],
    })
    .to_string();
    let read_response = post("/api/v1/inbox/read", &read_body);
    assert!(
        read_response.starts_with("HTTP/1.1 200 OK"),
        "read={read_response}"
    );
    let (_, read_result_body) = read_response.split_once("\r\n\r\n").unwrap();
    let read_result: serde_json::Value = serde_json::from_str(read_result_body).unwrap();
    assert_eq!(read_result["status"], "applied");
    assert_eq!(read_result["marked"], 1);
    let replay = post("/api/v1/inbox/read", &read_body);
    assert!(replay.starts_with("HTTP/1.1 200 OK"));
    let conflict_body = serde_json::json!({
        "operation_id": "read-1",
        "conversation_id": "91".repeat(16),
        "message_ids": ["82".repeat(16)],
    })
    .to_string();
    let conflict = post("/api/v1/inbox/read", &conflict_body);
    assert!(conflict.starts_with("HTTP/1.1 409"));
    assert!(conflict.contains("OPERATION_CONFLICT"));
    let outgoing_read_body = serde_json::json!({
        "operation_id": "read-outgoing",
        "conversation_id": "91".repeat(16),
        "message_ids": ["82".repeat(16)],
    })
    .to_string();
    let outgoing_read = post("/api/v1/inbox/read", &outgoing_read_body);
    assert!(outgoing_read.starts_with("HTTP/1.1 400"));
    assert!(outgoing_read.contains("INVALID_INBOX"));
    let filtered = get("/api/v1/inbox?filter=unread");
    let (_, filtered_body) = filtered.split_once("\r\n\r\n").unwrap();
    let filtered: serde_json::Value = serde_json::from_str(filtered_body).unwrap();
    assert_eq!(filtered["conversations"].as_array().unwrap().len(), 0);
    assert_eq!(
        filtered["drafts"][0]["draft_id"],
        format!("draft-{}", "91".repeat(16))
    );
    let after_response = get("/api/v1/inbox");
    let (_, after_body) = after_response.split_once("\r\n\r\n").unwrap();
    let after: serde_json::Value = serde_json::from_str(after_body).unwrap();
    assert_eq!(after["counts"]["unread_messages"], 0);
    assert_eq!(
        after["drafts"][0]["draft_id"],
        format!("draft-{}", "91".repeat(16))
    );
    let after_history = get(&format!(
        "/api/v1/conversations/{}/messages?limit=50",
        "91".repeat(16)
    ));
    let (_, after_history_body) = after_history.split_once("\r\n\r\n").unwrap();
    let after_history_value: serde_json::Value = serde_json::from_str(after_history_body).unwrap();
    assert_eq!(after_history_value["messages"][0]["unread"], false);
    let inbox_file = std::fs::read_to_string(dir.join("desktop-inbox.json")).unwrap();
    let inbox_file_value: serde_json::Value = serde_json::from_str(&inbox_file).unwrap();
    assert_eq!(
        inbox_file_value["read_messages"].as_array().unwrap().len(),
        0
    );
    assert!(inbox_file_value["drafts"].as_array().unwrap().is_empty());
    let draft_path = format!("/api/v1/conversations/{}/draft", "91".repeat(16));
    let saved_draft = put(
        &draft_path,
        &serde_json::json!({"text": "updated draft"}).to_string(),
    );
    assert!(
        saved_draft.starts_with("HTTP/1.1 200 OK"),
        "saved_draft={saved_draft}"
    );
    assert!(
        saved_draft.contains("\"text\":\"updated draft\""),
        "saved_draft={saved_draft}"
    );
    let large_draft = put(
        &draft_path,
        &serde_json::json!({"text": "x".repeat(4097)}).to_string(),
    );
    assert!(
        large_draft.starts_with("HTTP/1.1 400"),
        "large_draft={large_draft}"
    );
    let missing_draft = put(
        &format!("/api/v1/conversations/{}/draft", "ff".repeat(16)),
        &serde_json::json!({"text": "orphan"}).to_string(),
    );
    assert!(
        missing_draft.starts_with("HTTP/1.1 404"),
        "missing_draft={missing_draft}"
    );
    let cleared_draft = put(&draft_path, &serde_json::json!({"text": ""}).to_string());
    assert!(
        cleared_draft.starts_with("HTTP/1.1 200 OK"),
        "cleared_draft={cleared_draft}"
    );
    assert!(
        cleared_draft.contains("\"draft\":null"),
        "cleared_draft={cleared_draft}"
    );
    let inbox_cleared = get("/api/v1/inbox");
    assert!(
        inbox_cleared.contains("\"drafts\":[]"),
        "inbox_cleared={inbox_cleared}"
    );
    let snapshot_after = get("/api/v1/snapshot");
    let (_, after_snapshot_body) = snapshot_after.split_once("\r\n\r\n").unwrap();
    let after_snapshot: serde_json::Value = serde_json::from_str(after_snapshot_body).unwrap();
    assert_eq!(after_snapshot["counts"], before_value["counts"]);
    #[cfg(windows)]
    child.kill().unwrap();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_members_enforces_permissions_revocation_expiry_and_versions() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-members-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let conversation = [0xb1u8; 16];
    let member1 = Subject::new([0xa1; 16], [0xa2; 16]);
    let member2 = Subject::new([0xb1; 16], [0xb2; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(
            conversation,
            1,
            &[(member1, [0xa3; 32]), (member2, [0xb3; 32])],
        )
        .unwrap();
    store.revoke_group_member(conversation, member2).unwrap();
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
        .unwrap_or_else(|| panic!("ready={ready:?}"));
    let host = url.strip_prefix("http://").unwrap();
    let send = |method: &str, path: &str, headers: &str, body: &str| {
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let index = send("GET", "/", "", "");
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let get = |path: &str| send("GET", path, &token_header, "");
    let put = |body: &str| {
        send(
            "PUT",
            "/api/v1/members",
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let unauth = send("GET", "/api/v1/members", "", "");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let response = get("/api/v1/members");
    assert!(
        response.starts_with("HTTP/1.1 200 OK"),
        "members={response}"
    );
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let members: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(members["groups"].as_array().unwrap().len(), 1);
    assert_eq!(members["groups"][0]["conversation_id"], "b1".repeat(16));
    assert_eq!(members["groups"][0]["version"], 0);
    assert_eq!(
        members["groups"][0]["members"][0]["effective"]["effective"],
        "inherit"
    );
    assert_eq!(
        members["groups"][0]["members"][0]["effective"]["reason"],
        "no_rule"
    );
    assert_eq!(members["groups"][0]["members"][1]["revoked"], true);
    assert_eq!(
        members["groups"][0]["members"][1]["effective"]["effective"],
        "deny"
    );
    assert_eq!(
        members["groups"][0]["members"][1]["effective"]["reason"],
        "member_revoked"
    );
    let snapshot_before = get("/api/v1/snapshot");
    let (_, before_body) = snapshot_before.split_once("\r\n\r\n").unwrap();
    let before: serde_json::Value = serde_json::from_str(before_body).unwrap();
    let member_key = format!("{}:{}", "a1".repeat(16), "a2".repeat(16));
    let allow_body = serde_json::json!({
        "operation_id": "perm-1",
        "conversation_id": "b1".repeat(16),
        "member_domain": "a1".repeat(16),
        "member_peer": "a2".repeat(16),
        "base_version": 0,
        "permission": "allow",
        "scope": "messages",
        "expires_at_ms": null,
    })
    .to_string();
    let allowed = put(&allow_body);
    assert!(allowed.starts_with("HTTP/1.1 200 OK"), "allowed={allowed}");
    let (_, allowed_body) = allowed.split_once("\r\n\r\n").unwrap();
    let allowed_value: serde_json::Value = serde_json::from_str(allowed_body).unwrap();
    assert_eq!(allowed_value["version"], 1);
    let replay = put(&allow_body);
    assert!(replay.starts_with("HTTP/1.1 200 OK"));
    let after_allow = get("/api/v1/members");
    let (_, after_allow_body) = after_allow.split_once("\r\n\r\n").unwrap();
    let after_allow: serde_json::Value = serde_json::from_str(after_allow_body).unwrap();
    assert_eq!(after_allow["groups"][0]["version"], 1);
    assert_eq!(
        after_allow["groups"][0]["members"][0]["effective"]["effective"],
        "allow"
    );
    assert_eq!(
        after_allow["groups"][0]["members"][0]["effective"]["reason"],
        "explicit"
    );
    assert_eq!(
        after_allow["groups"][0]["members"][0]["rule"]["scope"],
        "messages"
    );
    let mut stale = serde_json::from_str::<serde_json::Value>(&allow_body).unwrap();
    stale["operation_id"] = serde_json::json!("perm-stale");
    stale["permission"] = serde_json::json!("deny");
    let stale_response = put(&stale.to_string());
    assert!(
        stale_response.starts_with("HTTP/1.1 409"),
        "stale={stale_response}"
    );
    assert!(stale_response.contains("VERSION_CONFLICT"));
    let conflict = serde_json::json!({
        "operation_id": "perm-1",
        "conversation_id": "b1".repeat(16),
        "member_domain": "a1".repeat(16),
        "member_peer": "a2".repeat(16),
        "base_version": 0,
        "permission": "deny",
        "scope": "messages",
        "expires_at_ms": null,
    })
    .to_string();
    let conflict_response = put(&conflict);
    assert!(
        conflict_response.starts_with("HTTP/1.1 409"),
        "conflict={conflict_response}"
    );
    assert!(conflict_response.contains("OPERATION_CONFLICT"));
    let revoked_body = serde_json::json!({
        "operation_id": "perm-revoked",
        "conversation_id": "b1".repeat(16),
        "member_domain": "b1".repeat(16),
        "member_peer": "b2".repeat(16),
        "base_version": 1,
        "permission": "allow",
        "scope": "all",
        "expires_at_ms": null,
    })
    .to_string();
    let revoked_response = put(&revoked_body);
    assert!(
        revoked_response.starts_with("HTTP/1.1 409"),
        "revoked={revoked_response}"
    );
    assert!(revoked_response.contains("MEMBER_REVOKED"));
    let missing_member = serde_json::json!({
        "operation_id": "perm-missing",
        "conversation_id": "b1".repeat(16),
        "member_domain": "c1".repeat(16),
        "member_peer": "c2".repeat(16),
        "base_version": 1,
        "permission": "allow",
        "scope": "all",
        "expires_at_ms": null,
    })
    .to_string();
    let missing_response = put(&missing_member);
    assert!(missing_response.starts_with("HTTP/1.1 404"));
    assert!(missing_response.contains("MEMBER_NOT_FOUND"));
    let expired_body = serde_json::json!({
        "operation_id": "perm-expired",
        "conversation_id": "b1".repeat(16),
        "member_domain": "a1".repeat(16),
        "member_peer": "a2".repeat(16),
        "base_version": 1,
        "permission": "allow",
        "scope": "files",
        "expires_at_ms": 1,
    })
    .to_string();
    let expired_response = put(&expired_body);
    assert!(
        expired_response.starts_with("HTTP/1.1 200 OK"),
        "expired={expired_response}"
    );
    let after_expired = get("/api/v1/members");
    let (_, after_expired_body) = after_expired.split_once("\r\n\r\n").unwrap();
    let after_expired: serde_json::Value = serde_json::from_str(after_expired_body).unwrap();
    assert_eq!(after_expired["groups"][0]["version"], 2);
    assert_eq!(
        after_expired["groups"][0]["members"][0]["effective"]["effective"],
        "inherit"
    );
    assert_eq!(
        after_expired["groups"][0]["members"][0]["effective"]["reason"],
        "expired"
    );
    assert_eq!(
        after_expired["groups"][0]["members"][0]["effective"]["expired"],
        true
    );
    let inherit_body = serde_json::json!({
        "operation_id": "perm-inherit",
        "conversation_id": "b1".repeat(16),
        "member_domain": "a1".repeat(16),
        "member_peer": "a2".repeat(16),
        "base_version": 2,
        "permission": "inherit",
        "scope": "all",
        "expires_at_ms": null,
    })
    .to_string();
    let inherit_response = put(&inherit_body);
    assert!(inherit_response.starts_with("HTTP/1.1 200 OK"));
    let invalid_body = serde_json::json!({
        "operation_id": "perm-invalid",
        "conversation_id": "b1".repeat(16),
        "member_domain": "a1".repeat(16),
        "member_peer": "a2".repeat(16),
        "base_version": 3,
        "permission": "grant",
        "scope": "all",
        "expires_at_ms": null,
    })
    .to_string();
    let invalid_response = put(&invalid_body);
    assert!(invalid_response.starts_with("HTTP/1.1 400"));
    assert!(invalid_response.contains("INVALID_MEMBER"));
    let members_file = std::fs::read_to_string(dir.join("desktop-members.json")).unwrap();
    let members_file_value: serde_json::Value = serde_json::from_str(&members_file).unwrap();
    assert_eq!(members_file_value["groups"][&"b1".repeat(16)]["version"], 3);
    assert!(members_file_value["groups"][&"b1".repeat(16)]["members"]
        .get(&member_key)
        .is_none());
    let snapshot_after = get("/api/v1/snapshot");
    let (_, after_snapshot_body) = snapshot_after.split_once("\r\n\r\n").unwrap();
    let after: serde_json::Value = serde_json::from_str(after_snapshot_body).unwrap();
    assert_eq!(after["counts"], before["counts"]);
    #[cfg(windows)]
    child.kill().unwrap();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_runtime_hosts_node_runtime_start_stop_trust_revoke() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-runtime-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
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
        .unwrap_or_else(|| panic!("ready={ready:?}"));
    let host = url.strip_prefix("http://").unwrap();
    let send = |method: &str, path: &str, headers: &str, body: &str| {
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let index = send("GET", "/", "", "");
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let get = |path: &str| send("GET", path, &token_header, "");
    let post = |path: &str, body: &str| {
        send(
            "POST",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let unauth = send("GET", "/api/v1/runtime", "", "");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let initial = get("/api/v1/runtime");
    assert!(initial.starts_with("HTTP/1.1 200 OK"), "initial={initial}");
    let (_, initial_body) = initial.split_once("\r\n\r\n").unwrap();
    let initial_value: serde_json::Value = serde_json::from_str(initial_body).unwrap();
    assert_eq!(initial_value["state"], "stopped");
    assert_eq!(initial_value["running"], false);
    assert!(initial_value["listen_addr"].is_null());
    assert_eq!(initial_value["identity_present"], false);
    assert_eq!(initial_value["bindings"]["trusted"], 0);
    let trusted_body = serde_json::json!({
        "domain": "11".repeat(16),
        "peer": "22".repeat(16),
        "endpoint": "33".repeat(32),
    })
    .to_string();
    let trusted = post("/api/v1/runtime/trust", &trusted_body);
    assert!(trusted.starts_with("HTTP/1.1 200 OK"), "trusted={trusted}");
    let (_, trusted_response_body) = trusted.split_once("\r\n\r\n").unwrap();
    let trusted_value: serde_json::Value = serde_json::from_str(trusted_response_body).unwrap();
    assert_eq!(trusted_value["trusted"], 1);
    let revoked_body = serde_json::json!({"endpoint": "44".repeat(32)}).to_string();
    let revoked = post("/api/v1/runtime/revoke", &revoked_body);
    assert!(revoked.starts_with("HTTP/1.1 200 OK"), "revoked={revoked}");
    let (_, revoked_response_body) = revoked.split_once("\r\n\r\n").unwrap();
    let revoked_value: serde_json::Value = serde_json::from_str(revoked_response_body).unwrap();
    assert_eq!(revoked_value["revoked"], 1);
    let start_body = serde_json::json!({
        "listen": "127.0.0.1:0",
        "domain": "aa".repeat(16),
        "peer": "bb".repeat(16),
    })
    .to_string();
    let started = post("/api/v1/runtime/start", &start_body);
    assert!(started.starts_with("HTTP/1.1 200 OK"), "started={started}");
    let (_, started_body) = started.split_once("\r\n\r\n").unwrap();
    let started_value: serde_json::Value = serde_json::from_str(started_body).unwrap();
    assert_eq!(started_value["state"], "running");
    assert_eq!(started_value["running"], true);
    assert_eq!(started_value["identity_present"], true);
    assert_eq!(started_value["domain_id"], "aa".repeat(16));
    assert_eq!(started_value["peer_id"], "bb".repeat(16));
    let endpoint_id = started_value["endpoint_id"].as_str().unwrap().to_string();
    assert_eq!(endpoint_id.len(), 64);
    let listen_addr = started_value["listen_addr"].as_str().unwrap().to_string();
    assert!(
        listen_addr.starts_with("127.0.0.1:"),
        "listen={listen_addr}"
    );
    let listener_probe = TcpStream::connect(&listen_addr).unwrap();
    drop(listener_probe);
    let data_listen_addr = started_value["data_listen_addr"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        data_listen_addr.starts_with("127.0.0.1:"),
        "data_listen={data_listen_addr}"
    );
    let data_probe = TcpStream::connect(&data_listen_addr).unwrap();
    drop(data_probe);
    assert!(dir.join("cert.der").exists());
    assert!(dir.join("key.pk8").exists());
    assert!(dir.join("bindings.json").exists());
    let second_start = post("/api/v1/runtime/start", &start_body);
    assert!(
        second_start.starts_with("HTTP/1.1 409"),
        "second={second_start}"
    );
    assert!(second_start.contains("RUNTIME_RUNNING"));
    let trust_running = post("/api/v1/runtime/trust", &trusted_body);
    assert!(
        trust_running.starts_with("HTTP/1.1 409"),
        "trust_running={trust_running}"
    );
    assert!(trust_running.contains("RUNTIME_RUNNING"));
    let bad_start = post(
        "/api/v1/runtime/start",
        &serde_json::json!({"listen": "127.0.0.1:0", "domain": "x", "peer": "bb".repeat(16)})
            .to_string(),
    );
    assert!(bad_start.starts_with("HTTP/1.1 400"));
    assert!(bad_start.contains("INVALID_RUNTIME"));
    let bad_data_bind = post(
        "/api/v1/runtime/start",
        &serde_json::json!({
            "listen": "127.0.0.1:0", "data_listen": "not-an-address",
            "domain": "aa".repeat(16), "peer": "bb".repeat(16)
        })
        .to_string(),
    );
    assert!(bad_data_bind.starts_with("HTTP/1.1 400"));
    assert!(bad_data_bind.contains("INVALID_RUNTIME"));
    let unknown_start_key = post(
        "/api/v1/runtime/start",
        &serde_json::json!({
            "listen": "127.0.0.1:0", "unexpected": true,
            "domain": "aa".repeat(16), "peer": "bb".repeat(16)
        })
        .to_string(),
    );
    assert!(unknown_start_key.starts_with("HTTP/1.1 400"));
    assert!(unknown_start_key.contains("INVALID_RUNTIME"));
    let stopped = post("/api/v1/runtime/stop", "{}");
    assert!(stopped.starts_with("HTTP/1.1 200 OK"), "stopped={stopped}");
    let (_, stopped_body) = stopped.split_once("\r\n\r\n").unwrap();
    let stopped_value: serde_json::Value = serde_json::from_str(stopped_body).unwrap();
    assert_eq!(stopped_value["state"], "stopped");
    assert_eq!(stopped_value["running"], false);
    assert!(stopped_value["listen_addr"].is_null());
    let stopped_again = post("/api/v1/runtime/stop", "{}");
    assert!(stopped_again.starts_with("HTTP/1.1 200 OK"));
    let mut consecutive = None;
    for _ in 0..200 {
        let first = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = first.local_addr().unwrap().port();
        if port == u16::MAX {
            continue;
        }
        if let Ok(second) = std::net::TcpListener::bind(("127.0.0.1", port + 1)) {
            drop(second);
            drop(first);
            consecutive = Some(port);
            break;
        }
    }
    let control_port = consecutive.expect("consecutive ports");
    let disc_socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let disc_addr = disc_socket.local_addr().unwrap();
    drop(disc_socket);
    let mismatched_data = post(
        "/api/v1/runtime/start",
        &serde_json::json!({
            "listen": format!("127.0.0.1:{control_port}"),
            "data_listen": format!("127.0.0.1:{}", control_port + 2),
            "discover_listen": disc_addr.to_string(),
            "domain": "aa".repeat(16), "peer": "bb".repeat(16)
        })
        .to_string(),
    );
    assert!(
        mismatched_data.starts_with("HTTP/1.1 400"),
        "mismatched={mismatched_data}"
    );
    assert!(mismatched_data.contains("RUNTIME_LISTEN"));
    let explicit_data_start = post(
        "/api/v1/runtime/start",
        &serde_json::json!({
            "listen": format!("127.0.0.1:{control_port}"),
            "discover_listen": disc_addr.to_string(),
            "domain": "aa".repeat(16), "peer": "bb".repeat(16)
        })
        .to_string(),
    );
    assert!(
        explicit_data_start.starts_with("HTTP/1.1 200 OK"),
        "explicit_data_start={explicit_data_start}"
    );
    let (_, explicit_body) = explicit_data_start.split_once("\r\n\r\n").unwrap();
    let explicit_value: serde_json::Value = serde_json::from_str(explicit_body).unwrap();
    let explicit_data = explicit_value["data_listen_addr"].as_str().unwrap();
    assert_eq!(explicit_data, format!("127.0.0.1:{}", control_port + 1));
    drop(TcpStream::connect(explicit_data).unwrap());
    let explicit_control = explicit_value["listen_addr"].as_str().unwrap();
    assert_eq!(explicit_control, format!("127.0.0.1:{control_port}"));
    let probe_socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    probe_socket
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let probe = DiscoveryPacket::probe([0x91; 16], [0x92; 16], None);
    probe_socket
        .send_to(&probe.encode().unwrap(), disc_addr)
        .unwrap();
    let mut probe_buf = [0u8; 1200];
    let (probe_len, _) = probe_socket.recv_from(&mut probe_buf).unwrap();
    let probe_response = DiscoveryPacket::decode(&probe_buf[..probe_len]).unwrap();
    assert_eq!(probe_response.kind, PacketKind::Response);
    assert_eq!(probe_response.probe.port, Some(control_port));
    assert_eq!(probe_response.probe.alias.as_deref(), Some("asend-desktop"));
    let snapshot = get("/api/v1/snapshot");
    assert!(
        snapshot.starts_with("HTTP/1.1 200 OK"),
        "snapshot={snapshot}"
    );
    let app = get("/app.js");
    assert!(app.contains("/api/v1/runtime"));
    assert!(app.contains("/api/v1/connect/preview"));
    assert!(app.contains("/api/v1/messages/send"));
    assert!(app.contains("/api/v1/group/send"));
    assert!(app.contains("/api/v1/relay"));
    assert!(app.contains("/api/v1/connect/invite"));
    let _ = send("POST", "/api/v1/runtime/stop", "", "{}");
    #[cfg(windows)]
    child.kill().unwrap();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
    // Ensure the runtime task is stopped before removing the directory.
    std::thread::sleep(std::time::Duration::from_millis(100));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn desktop_file_actions_pause_resume_with_recheck_and_idempotency() {
    use asend_kernel::{FileManifest, ManifestEntry, TransferKey, TransferState};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-files-actions-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let manager = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
    let manifest = FileManifest::build(
        [0x51; 16],
        4096,
        vec![ManifestEntry::new(1, "a.txt", 4, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x52; 16], [0x53; 16]),
        Subject::new([0x54; 16], [0x55; 16]),
        [0x56; 32],
        [0x51; 16],
    );
    manager.create_offer(&key, &manifest, now_ms).unwrap();
    manager.accept(&key, now_ms).unwrap();
    manager.open_data(&key).unwrap();
    assert_eq!(manager.status(&key).unwrap().state, TransferState::Writing);
    drop(manager);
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
        .unwrap_or_else(|| panic!("ready={ready:?}"));
    let host = url.strip_prefix("http://").unwrap();
    let send = |method: &str, path: &str, headers: &str, body: &str| {
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let index = send("GET", "/", "", "");
    let marker = "name=\"asend-token\" content=\"";
    let token_start = index.find(marker).unwrap() + marker.len();
    let token_end = index[token_start..].find('"').unwrap() + token_start;
    let token = index[token_start..token_end].to_string();
    let token_header = format!("X-Asend-Token: {token}\r\n");
    let get = |path: &str| send("GET", path, &token_header, "");
    let post = |path: &str, body: &str| {
        send(
            "POST",
            path,
            &format!(
                "{token_header}Origin: {url}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ),
            body,
        )
    };
    let unauth = send("POST", "/api/v1/files/pause", "", "{}");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let pause_body = serde_json::json!({
        "operation_id": "pause-1",
        "transfer_id": "51".repeat(16),
    })
    .to_string();
    let paused = post("/api/v1/files/pause", &pause_body);
    assert!(paused.starts_with("HTTP/1.1 200 OK"), "paused={paused}");
    let (_, paused_result_body) = paused.split_once("\r\n\r\n").unwrap();
    let paused_result: serde_json::Value = serde_json::from_str(paused_result_body).unwrap();
    assert_eq!(paused_result["state"], "PAUSED");
    let pause_replay = post("/api/v1/files/pause", &pause_body);
    assert!(pause_replay.starts_with("HTTP/1.1 200 OK"));
    let pause_conflict = post(
        "/api/v1/files/pause",
        &serde_json::json!({
            "operation_id": "pause-1",
            "transfer_id": "52".repeat(16),
        })
        .to_string(),
    );
    assert!(pause_conflict.starts_with("HTTP/1.1 409"));
    assert!(pause_conflict.contains("OPERATION_CONFLICT"));
    let resume_body = serde_json::json!({
        "operation_id": "resume-1",
        "transfer_id": "51".repeat(16),
    })
    .to_string();
    let resumed = post("/api/v1/files/resume", &resume_body);
    assert!(resumed.starts_with("HTTP/1.1 200 OK"), "resumed={resumed}");
    let (_, resumed_result_body) = resumed.split_once("\r\n\r\n").unwrap();
    let resumed_result: serde_json::Value = serde_json::from_str(resumed_result_body).unwrap();
    assert_eq!(resumed_result["state"], "ARMED");
    assert!(resumed_result["epoch"].as_u64().unwrap() >= 1);
    assert!(resumed_result["ranges"].is_array());
    let resume_replay = post("/api/v1/files/resume", &resume_body);
    assert!(resume_replay.starts_with("HTTP/1.1 200 OK"));
    let resume_again = post(
        "/api/v1/files/resume",
        &serde_json::json!({
            "operation_id": "resume-2",
            "transfer_id": "51".repeat(16),
        })
        .to_string(),
    );
    assert!(
        resume_again.starts_with("HTTP/1.1 409"),
        "resume_again={resume_again}"
    );
    assert!(resume_again.contains("INVALID_FILE_STATE"));
    let missing = post(
        "/api/v1/files/pause",
        &serde_json::json!({
            "operation_id": "pause-missing",
            "transfer_id": "99".repeat(16),
        })
        .to_string(),
    );
    assert!(missing.starts_with("HTTP/1.1 404"));
    assert!(missing.contains("TRANSFER_NOT_FOUND"));
    let invalid = post(
        "/api/v1/files/pause",
        &serde_json::json!({"operation_id": "bad", "transfer_id": "xyz"}).to_string(),
    );
    assert!(invalid.starts_with("HTTP/1.1 400"));
    assert!(invalid.contains("INVALID_FILE_ACTION"));
    let files_after = get("/api/v1/files");
    let (_, files_after_body) = files_after.split_once("\r\n\r\n").unwrap();
    let files_after_value: serde_json::Value = serde_json::from_str(files_after_body).unwrap();
    assert_eq!(files_after_value["items"][0]["state"], "ARMED");
    assert!(dir.join("desktop-operations.json").exists());
    let app = get("/app.js");
    assert!(app.contains("/api/v1/files/"));
    #[cfg(windows)]
    child.kill().unwrap();
    #[cfg(not(windows))]
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_pairing_session_exchanges_codes_confirms_and_persists_pending_bindings() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};
    use std::thread;

    fn start(dir: &std::path::Path) -> (std::process::Child, String, String) {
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
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let url = line
            .trim()
            .strip_prefix("asend-desktop listening addr=")
            .unwrap()
            .to_string();
        let host = url.strip_prefix("http://").unwrap().to_string();
        let mut stream = TcpStream::connect(&host).unwrap();
        write!(
            stream,
            "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut index = String::new();
        stream.read_to_string(&mut index).unwrap();
        let marker = "name=\"asend-token\" content=\"";
        let start = index.find(marker).unwrap() + marker.len();
        let end = index[start..].find('"').unwrap() + start;
        (child, host, index[start..end].to_string())
    }

    fn post(host: &str, token: &str, path: &str, body: &str) -> String {
        let origin = format!("http://{host}");
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nX-Asend-Token: {token}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    let base = std::env::temp_dir().join(format!(
        "asend-desktop-pair-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let (child_a, host_a, token_a) = start(&dir_a);
    let (child_b, host_b, token_b) = start(&dir_b);
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let unauth = post(&host_a, "", "/api/v1/connect/session/start", "{}");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let bad_mode = post(
        &host_a,
        &token_a,
        "/api/v1/connect/session/start",
        &serde_json::json!({"mode":"other","domain":"aa".repeat(16),"peer":"aa".repeat(16)})
            .to_string(),
    );
    assert!(bad_mode.starts_with("HTTP/1.1 400"));
    let missing = post(
        &host_a,
        &token_a,
        "/api/v1/connect/session/00000000000000000000000000000000/confirm",
        r#"{"remote_code":"x"}"#,
    );
    assert!(missing.starts_with("HTTP/1.1 404"));
    let listen_body = serde_json::json!({
        "mode": "listen",
        "listen": format!("127.0.0.1:{port}"),
        "domain": "aa".repeat(16),
        "peer": "aa".repeat(16),
    })
    .to_string();
    let connect_body = serde_json::json!({
        "mode": "connect",
        "addr": format!("127.0.0.1:{port}"),
        "domain": "bb".repeat(16),
        "peer": "bb".repeat(16),
    })
    .to_string();
    let host_a_clone = host_a.clone();
    let token_a_clone = token_a.clone();
    let thread_a = thread::spawn(move || {
        post(
            &host_a_clone,
            &token_a_clone,
            "/api/v1/connect/session/start",
            &listen_body,
        )
    });
    thread::sleep(std::time::Duration::from_millis(120));
    let response_b = post(
        &host_b,
        &token_b,
        "/api/v1/connect/session/start",
        &connect_body,
    );
    let response_a = thread_a.join().unwrap();
    assert!(
        response_a.starts_with("HTTP/1.1 200 OK"),
        "response_a={response_a}"
    );
    assert!(
        response_b.starts_with("HTTP/1.1 200 OK"),
        "response_b={response_b}"
    );
    let (_, body_a) = response_a.split_once("\r\n\r\n").unwrap();
    let (_, body_b) = response_b.split_once("\r\n\r\n").unwrap();
    let value_a: serde_json::Value = serde_json::from_str(body_a).unwrap();
    let value_b: serde_json::Value = serde_json::from_str(body_b).unwrap();
    assert_eq!(value_a["state"], "awaiting_confirmation");
    assert_eq!(value_b["state"], "awaiting_confirmation");
    let local_a = value_a["local_code"].as_str().unwrap().to_string();
    let remote_a = value_a["remote_code_preview"].as_str().unwrap().to_string();
    let local_b = value_b["local_code"].as_str().unwrap().to_string();
    let remote_b = value_b["remote_code_preview"].as_str().unwrap().to_string();
    assert_eq!(local_a, remote_b);
    assert_eq!(local_b, remote_a);
    let verify_a = value_a["verification_code"].as_str().unwrap();
    let verify_b = value_b["verification_code"].as_str().unwrap();
    assert_eq!(verify_a, verify_b);
    assert_eq!(verify_a.len(), 6);
    assert!(verify_a.bytes().all(|byte| byte.is_ascii_digit()));
    let endpoint_a = value_a["remote_endpoint_id"].as_str().unwrap().to_string();
    let endpoint_b = value_b["remote_endpoint_id"].as_str().unwrap().to_string();
    assert_eq!(endpoint_a.len(), 64);
    assert_eq!(endpoint_b.len(), 64);
    let session_a = value_a["session_id"].as_str().unwrap().to_string();
    let session_b = value_b["session_id"].as_str().unwrap().to_string();
    let confirm_a_body = serde_json::json!({"remote_code": local_b}).to_string();
    let confirm_b_body = serde_json::json!({"remote_code": local_a}).to_string();
    let host_a2 = host_a.clone();
    let token_a2 = token_a.clone();
    let session_a2 = session_a.clone();
    let thread_confirm_a = thread::spawn(move || {
        post(
            &host_a2,
            &token_a2,
            &format!("/api/v1/connect/session/{session_a2}/confirm"),
            &confirm_a_body,
        )
    });
    let confirm_b = post(
        &host_b,
        &token_b,
        &format!("/api/v1/connect/session/{session_b}/confirm"),
        &confirm_b_body,
    );
    let confirm_a = thread_confirm_a.join().unwrap();
    assert!(
        confirm_a.starts_with("HTTP/1.1 200 OK"),
        "confirm_a={confirm_a}"
    );
    assert!(
        confirm_b.starts_with("HTTP/1.1 200 OK"),
        "confirm_b={confirm_b}"
    );
    let (_, confirm_body_a) = confirm_a.split_once("\r\n\r\n").unwrap();
    let confirm_value_a: serde_json::Value = serde_json::from_str(confirm_body_a).unwrap();
    assert_eq!(confirm_value_a["state"], "confirmed");
    assert_eq!(confirm_value_a["bindings"], 1);
    let bindings_a = asend_core::binding_repository::JsonBindingRepository::from_path(
        &dir_a.join("bindings.json"),
    )
    .load()
    .unwrap()
    .store;
    let bindings_b = asend_core::binding_repository::JsonBindingRepository::from_path(
        &dir_b.join("bindings.json"),
    )
    .load()
    .unwrap()
    .store;
    assert_eq!(bindings_a.len(), 1);
    assert_eq!(bindings_b.len(), 1);
    assert!(bindings_a.entries(SystemTime::now())[0].endpoint_id == hex_bytes(&endpoint_a));
    assert!(bindings_b.entries(SystemTime::now())[0].endpoint_id == hex_bytes(&endpoint_b));
    let cancel_missing = post(
        &host_a,
        &token_a,
        "/api/v1/connect/session/00000000000000000000000000000000/cancel",
        "{}",
    );
    assert!(cancel_missing.starts_with("HTTP/1.1 404"));
    let app = {
        let mut stream = TcpStream::connect(&host_a).unwrap();
        write!(
            stream,
            "GET /app.js HTTP/1.1\r\nHost: {host_a}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut body = String::new();
        stream.read_to_string(&mut body).unwrap();
        body
    };
    assert!(app.contains("/api/v1/connect/session/start"));
    for child in [child_a, child_b] {
        let mut child = child;
        #[cfg(windows)]
        child.kill().unwrap();
        #[cfg(not(windows))]
        let _ = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
        let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(&base);
}

fn hex_bytes(text: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap();
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_send_message_over_loopback_runtimes_with_trust_and_idempotency() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Command, Stdio};
    use std::thread;

    fn start(dir: &std::path::Path) -> (std::process::Child, String, String) {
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
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let url = line
            .trim()
            .strip_prefix("asend-desktop listening addr=")
            .unwrap()
            .to_string();
        let host = url.strip_prefix("http://").unwrap().to_string();
        let mut stream = TcpStream::connect(&host).unwrap();
        write!(
            stream,
            "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut index = String::new();
        stream.read_to_string(&mut index).unwrap();
        let marker = "name=\"asend-token\" content=\"";
        let start = index.find(marker).unwrap() + marker.len();
        let end = index[start..].find('"').unwrap() + start;
        (child, host, index[start..end].to_string())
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

    let base = std::env::temp_dir().join(format!(
        "asend-desktop-send-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let (child_a, host_a, token_a) = start(&dir_a);
    let (child_b, host_b, token_b) = start(&dir_b);
    let domain_a = "11".repeat(16);
    let peer_a = "12".repeat(16);
    let domain_b = "21".repeat(16);
    let peer_b = "22".repeat(16);
    let invite_a = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/connect/invite",
        &serde_json::json!({"domain": domain_a, "peer": peer_a}).to_string(),
    );
    assert!(
        invite_a.starts_with("HTTP/1.1 200 OK"),
        "invite_a={invite_a}"
    );
    let (_, invite_a_body) = invite_a.split_once("\r\n\r\n").unwrap();
    let invite_a_value: serde_json::Value = serde_json::from_str(invite_a_body).unwrap();
    let endpoint_a = invite_a_value["endpoint_id"].as_str().unwrap().to_string();
    let invite_b = request(
        &host_b,
        &token_b,
        "POST",
        "/api/v1/connect/invite",
        &serde_json::json!({"domain": domain_b, "peer": peer_b}).to_string(),
    );
    assert!(
        invite_b.starts_with("HTTP/1.1 200 OK"),
        "invite_b={invite_b}"
    );
    let (_, invite_b_body) = invite_b.split_once("\r\n\r\n").unwrap();
    let invite_b_value: serde_json::Value = serde_json::from_str(invite_b_body).unwrap();
    let endpoint_b = invite_b_value["endpoint_id"].as_str().unwrap().to_string();
    let trust_a = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": domain_b, "peer": peer_b, "endpoint": endpoint_b
        })
        .to_string(),
    );
    assert!(trust_a.starts_with("HTTP/1.1 200 OK"), "trust_a={trust_a}");
    let trust_b = request(
        &host_b,
        &token_b,
        "POST",
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": domain_a, "peer": peer_a, "endpoint": endpoint_a
        })
        .to_string(),
    );
    assert!(trust_b.starts_with("HTTP/1.1 200 OK"), "trust_b={trust_b}");
    let start_a = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/runtime/start",
        &serde_json::json!({"listen":"127.0.0.1:0","domain":domain_a,"peer":peer_a}).to_string(),
    );
    assert!(start_a.starts_with("HTTP/1.1 200 OK"), "start_a={start_a}");
    let start_b = request(
        &host_b,
        &token_b,
        "POST",
        "/api/v1/runtime/start",
        &serde_json::json!({"listen":"127.0.0.1:0","domain":domain_b,"peer":peer_b}).to_string(),
    );
    assert!(start_b.starts_with("HTTP/1.1 200 OK"), "start_b={start_b}");
    let (_, start_b_body) = start_b.split_once("\r\n\r\n").unwrap();
    let start_b_value: serde_json::Value = serde_json::from_str(start_b_body).unwrap();
    let addr_b = start_b_value["listen_addr"].as_str().unwrap().to_string();
    let data_addr_b = start_b_value["data_listen_addr"]
        .as_str()
        .unwrap()
        .parse::<std::net::SocketAddr>()
        .unwrap();
    let source_dir = base.join("runtime-file-source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let source_content = b"desktop-runtime-file-content";
    std::fs::write(source_dir.join("runtime.txt"), source_content).unwrap();
    let manifest = FileManifest::build(
        [0x44; 16],
        65_536,
        vec![ManifestEntry::new(1, "runtime.txt", source_content.len() as u64, 1).unwrap()],
    )
    .unwrap();
    let sender_identity = load_or_generate_in_dir(&dir_a).unwrap();
    let sender_subject = Subject::new(
        decode_hex::<16>(&domain_a).unwrap(),
        decode_hex::<16>(&peer_a).unwrap(),
    );
    let receiver_subject = Subject::new(
        decode_hex::<16>(&domain_b).unwrap(),
        decode_hex::<16>(&peer_b).unwrap(),
    );
    let receiver_pin = decode_hex::<32>(&endpoint_b).unwrap();
    let mut file_bindings = BindingStore::new();
    let now = SystemTime::now();
    file_bindings
        .register_pending(
            receiver_subject.domain_id,
            receiver_subject.peer_id,
            receiver_pin,
            now,
            now + std::time::Duration::from_secs(120),
        )
        .unwrap();
    let file_config = BusinessConfig::new(
        sender_subject.domain_id,
        sender_subject.peer_id,
        &[
            "durable_receipt",
            "envelope",
            "file_v1",
            "route_epoch",
            "resource_ref_v1",
        ],
        &["file_v1"],
        65_536,
    )
    .unwrap();
    let mut file_connection = connect_business(
        addr_b.parse().unwrap(),
        &ProviderPolicy::default(),
        &sender_identity,
        &file_config,
        receiver_pin,
        &[],
        &mut file_bindings,
        now,
    )
    .await
    .unwrap();
    let file_context = RuntimeContext::new(std::sync::Arc::new(LoadControl::new(8)));
    let file_service = FileTransferService::new(file_context);
    let file_echo = file_service
        .send(
            &mut file_connection,
            [0x11; 16],
            receiver_subject,
            data_addr_b,
            &sender_identity,
            receiver_pin,
            &manifest,
            &source_dir,
            &[],
            TransferOptions::default(),
        )
        .await
        .unwrap();
    assert_eq!(file_echo.transfer_id, [0x44; 16]);
    assert_eq!(
        std::fs::read(dir_b.join("files").join("output").join("runtime.txt")).unwrap(),
        source_content
    );
    let files_after = request(&host_b, &token_b, "GET", "/api/v1/files", "");
    assert!(
        files_after.starts_with("HTTP/1.1 200 OK"),
        "files_after={files_after}"
    );
    let (_, files_after_body) = files_after.split_once("\r\n\r\n").unwrap();
    let files_after_value: serde_json::Value = serde_json::from_str(files_after_body).unwrap();
    assert_eq!(files_after_value["items"][0]["state"], "SAVED");
    assert_eq!(
        files_after_value["items"][0]["transfer_id"],
        "44".repeat(16)
    );
    let create_conversation = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/conversations",
        &serde_json::json!({
            "operation_id": "create-conv-1",
            "local_domain": domain_a,
            "local_peer": peer_a,
            "target_domain": domain_b,
            "target_peer": peer_b,
            "target_endpoint": endpoint_b,
        })
        .to_string(),
    );
    assert!(
        create_conversation.starts_with("HTTP/1.1 200 OK"),
        "create_conversation={create_conversation}"
    );
    let (_, create_conversation_body) = create_conversation.split_once("\r\n\r\n").unwrap();
    let create_conversation_value: serde_json::Value =
        serde_json::from_str(create_conversation_body).unwrap();
    let conversation_id = create_conversation_value["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(conversation_id.len(), 32);
    let resource_transfer_id = [0x45; 16];
    let resource_now = SystemTime::now();
    let resource_now_ms = resource_now.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let resource_envelope = Envelope {
        message_id: vec![0x91; 16],
        conversation_id: decode_hex::<16>(&conversation_id).unwrap().to_vec(),
        target: receiver_subject.target_bytes().to_vec(),
        kind: 5,
        content_type: "application/vnd.asend.resource".into(),
        content: resource_transfer_id.to_vec(),
        created_ms: resource_now_ms,
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: vec!["file_v1".into(), "resource_ref_v1".into()],
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let sender_store = MessageStore::open(&dir_a.join("messages.db")).unwrap();
    sender_store
        .prepare_outbound(
            sender_subject,
            receiver_subject,
            receiver_pin,
            &resource_envelope,
            resource_now_ms,
        )
        .unwrap();
    let resource_config = BusinessConfig::new(
        sender_subject.domain_id,
        sender_subject.peer_id,
        &[
            "durable_receipt",
            "envelope",
            "file_v1",
            "route_epoch",
            "resource_ref_v1",
        ],
        &["file_v1", "resource_ref_v1"],
        65_536,
    )
    .unwrap();
    let mut resource_bindings = BindingStore::new();
    resource_bindings
        .register_pending(
            receiver_subject.domain_id,
            receiver_subject.peer_id,
            receiver_pin,
            resource_now,
            resource_now + std::time::Duration::from_secs(120),
        )
        .unwrap();
    let resource_context = RuntimeContext::new(std::sync::Arc::new(LoadControl::new(8)));
    let resource_outcome = send_envelope(
        SendContext {
            addr: addr_b.parse().unwrap(),
            policy: &ProviderPolicy::default(),
            identity: &sender_identity,
            config: &resource_config,
            peer_pin: receiver_pin,
            revoked: &[],
            bindings: &mut resource_bindings,
            store: &sender_store,
            sender: sender_subject,
            target: receiver_subject,
            target_endpoint: receiver_pin,
            now: resource_now,
            context: &resource_context,
        },
        &resource_envelope,
    )
    .await
    .unwrap();
    assert_eq!(resource_outcome.result, Some(2));
    let resource_source_dir = base.join("runtime-resource-source");
    std::fs::create_dir_all(&resource_source_dir).unwrap();
    let resource_content = b"resource-reference-linked-file";
    std::fs::write(resource_source_dir.join("linked.txt"), resource_content).unwrap();
    let resource_manifest = FileManifest::build(
        resource_transfer_id,
        65_536,
        vec![ManifestEntry::new(1, "linked.txt", resource_content.len() as u64, 1).unwrap()],
    )
    .unwrap();
    let mut resource_file_bindings = BindingStore::new();
    resource_file_bindings
        .register_pending(
            receiver_subject.domain_id,
            receiver_subject.peer_id,
            receiver_pin,
            resource_now,
            resource_now + std::time::Duration::from_secs(120),
        )
        .unwrap();
    let mut resource_connection = match connect_business(
        addr_b.parse().unwrap(),
        &ProviderPolicy::default(),
        &sender_identity,
        &file_config,
        receiver_pin,
        &[],
        &mut resource_file_bindings,
        resource_now,
    )
    .await
    {
        Ok(connection) => connection,
        Err(error) => {
            let runtime_b = request(&host_b, &token_b, "GET", "/api/v1/runtime", "");
            panic!("resource file connect failed: {error}; runtime_b={runtime_b}");
        }
    };
    let resource_file_context = RuntimeContext::new(std::sync::Arc::new(LoadControl::new(8)));
    FileTransferService::new(resource_file_context)
        .send(
            &mut resource_connection,
            [0x12; 16],
            receiver_subject,
            data_addr_b,
            &sender_identity,
            receiver_pin,
            &resource_manifest,
            &resource_source_dir,
            &[],
            TransferOptions::default(),
        )
        .await
        .unwrap();
    let linked_detail = request(
        &host_b,
        &token_b,
        "GET",
        &format!("/api/v1/conversations/{conversation_id}"),
        "",
    );
    assert!(
        linked_detail.starts_with("HTTP/1.1 200 OK"),
        "linked_detail={linked_detail}"
    );
    let (_, linked_detail_body) = linked_detail.split_once("\r\n\r\n").unwrap();
    let linked_detail_value: serde_json::Value = serde_json::from_str(linked_detail_body).unwrap();
    assert!(
        linked_detail_value["files"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["transfer_id"] == "45".repeat(16)),
        "linked_detail={linked_detail_value}"
    );
    let api_send_source = base.join("api-send.txt");
    let api_send_content = b"desktop-api-send-file-content";
    std::fs::write(&api_send_source, api_send_content).unwrap();
    let api_send_body = serde_json::json!({
        "operation_id": "send-file-op-1",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "data_addr": data_addr_b.to_string(),
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "path": api_send_source.to_str().unwrap(),
    })
    .to_string();
    let api_send = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &api_send_body,
    );
    assert!(
        api_send.starts_with("HTTP/1.1 200 OK"),
        "api_send={api_send}"
    );
    let (_, api_send_response_body) = api_send.split_once("\r\n\r\n").unwrap();
    let api_send_value: serde_json::Value = serde_json::from_str(api_send_response_body).unwrap();
    assert_eq!(api_send_value["state"], "SAVED");
    assert_eq!(api_send_value["final_digest"].as_str().unwrap().len(), 64);
    assert_eq!(
        std::fs::read(dir_b.join("files").join("output").join("api-send.txt")).unwrap(),
        api_send_content
    );
    let sender_files = request(&host_a, &token_a, "GET", "/api/v1/files", "");
    assert!(
        sender_files.starts_with("HTTP/1.1 200 OK"),
        "sender_files={sender_files}"
    );
    let (_, sender_files_body) = sender_files.split_once("\r\n\r\n").unwrap();
    let sender_files_value: serde_json::Value = serde_json::from_str(sender_files_body).unwrap();
    assert!(
        sender_files_value["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| {
                item["transfer_id"] == api_send_value["transfer_id"]
                    && item["state"] == "SAVED"
                    && item["direction"] == "outgoing"
                    && item["conversation_id"] == conversation_id
                    && item["saved_evidence"] == true
            }),
        "sender_files={sender_files_value}"
    );
    let sender_events = request(&host_a, &token_a, "GET", "/api/v1/files/events", "");
    assert!(
        sender_events.starts_with("HTTP/1.1 200 OK"),
        "sender_events={sender_events}"
    );
    let (_, sender_events_body) = sender_events.split_once("\r\n\r\n").unwrap();
    let sender_events_value: serde_json::Value = serde_json::from_str(sender_events_body).unwrap();
    assert!(
        sender_events_value["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| {
                event["transfer_id"] == api_send_value["transfer_id"]
                    && event["direction"] == "outgoing"
                    && event["state"] == "SAVED"
                    && event["conversation_id"] == conversation_id
            }),
        "sender_events={sender_events_value}"
    );
    let mut untrusted_file: serde_json::Value = serde_json::from_str(&api_send_body).unwrap();
    untrusted_file["operation_id"] = serde_json::json!("send-file-untrusted");
    untrusted_file["target_endpoint"] = serde_json::json!("cc".repeat(32));
    let untrusted_file = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &untrusted_file.to_string(),
    );
    assert!(
        untrusted_file.starts_with("HTTP/1.1 403"),
        "untrusted_file={untrusted_file}"
    );
    assert!(untrusted_file.contains("NOT_TRUSTED"));
    let mut missing_path: serde_json::Value = serde_json::from_str(&api_send_body).unwrap();
    missing_path["operation_id"] = serde_json::json!("send-file-missing-path");
    missing_path["path"] = serde_json::json!(base.join("missing.bin").to_string_lossy());
    let missing_path = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &missing_path.to_string(),
    );
    assert!(
        missing_path.starts_with("HTTP/1.1 400"),
        "missing_path={missing_path}"
    );
    assert!(missing_path.contains("INVALID_FILE_SEND"));
    let mut missing_conversation: serde_json::Value = serde_json::from_str(&api_send_body).unwrap();
    missing_conversation["operation_id"] = serde_json::json!("send-file-missing-conversation");
    missing_conversation["conversation_id"] = serde_json::json!("fe".repeat(16));
    let missing_conversation = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &missing_conversation.to_string(),
    );
    assert!(
        missing_conversation.starts_with("HTTP/1.1 404"),
        "missing_conversation={missing_conversation}"
    );
    let api_send_replay = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &api_send_body,
    );
    assert!(
        api_send_replay.starts_with("HTTP/1.1 200 OK"),
        "replay={api_send_replay}"
    );
    assert!(api_send_replay.contains(&api_send_value["transfer_id"].as_str().unwrap().to_string()));
    let mut api_send_conflict: serde_json::Value = serde_json::from_str(&api_send_body).unwrap();
    api_send_conflict["path"] = serde_json::json!(base.join("other.txt").to_string_lossy());
    let api_send_conflict = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send",
        &api_send_conflict.to_string(),
    );
    assert!(
        api_send_conflict.starts_with("HTTP/1.1 409"),
        "conflict={api_send_conflict}"
    );
    assert!(api_send_conflict.contains("OPERATION_CONFLICT"));
    let unauth_resume = request(&host_a, "", "POST", "/api/v1/files/send/resume", "{}");
    assert!(unauth_resume.starts_with("HTTP/1.1 401"));
    let mut resume_body: serde_json::Value = serde_json::from_str(&api_send_body).unwrap();
    resume_body["operation_id"] = serde_json::json!("send-file-resume-invalid");
    resume_body["transfer_id"] = serde_json::json!("44".repeat(16));
    resume_body["last_epoch"] = serde_json::json!(0);
    let invalid_resume = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send/resume",
        &resume_body.to_string(),
    );
    assert!(
        invalid_resume.starts_with("HTTP/1.1 400"),
        "invalid_resume={invalid_resume}"
    );
    assert!(invalid_resume.contains("INVALID_FILE_SEND"));
    resume_body["last_epoch"] = serde_json::json!(1);
    resume_body["target_endpoint"] = serde_json::json!("cc".repeat(32));
    let untrusted_resume = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/files/send/resume",
        &resume_body.to_string(),
    );
    assert!(
        untrusted_resume.starts_with("HTTP/1.1 403"),
        "untrusted_resume={untrusted_resume}"
    );
    assert!(untrusted_resume.contains("NOT_TRUSTED"));
    let send_body = serde_json::json!({
        "operation_id": "send-1",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "desktop-send-loopback",
    })
    .to_string();
    let unauth = request(&host_a, "", "POST", "/api/v1/messages/send", "{}");
    assert!(unauth.starts_with("HTTP/1.1 401"));
    let sent = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &send_body,
    );
    assert!(sent.starts_with("HTTP/1.1 200 OK"), "sent={sent}");
    let (_, sent_body) = sent.split_once("\r\n\r\n").unwrap();
    let sent_value: serde_json::Value = serde_json::from_str(sent_body).unwrap();
    let message_id = sent_value["message_id"].as_str().unwrap().to_string();
    assert_eq!(message_id.len(), 32);
    assert_eq!(sent_value["endpoint_id"], endpoint_b);
    assert_eq!(sent_value["conversation_id"], conversation_id);
    assert_eq!(sent_value["result"], 2);
    assert!(
        sent_value["state"] == "Delivered",
        "state={}",
        sent_value["state"]
    );
    let replay = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &send_body,
    );
    assert!(replay.starts_with("HTTP/1.1 200 OK"));
    let (_, replay_body) = replay.split_once("\r\n\r\n").unwrap();
    let replay_value: serde_json::Value = serde_json::from_str(replay_body).unwrap();
    assert_eq!(replay_value["message_id"], message_id);
    let mut conflict = serde_json::from_str::<serde_json::Value>(&send_body).unwrap();
    conflict["text"] = serde_json::json!("different");
    let conflict_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &conflict.to_string(),
    );
    assert!(
        conflict_response.starts_with("HTTP/1.1 409"),
        "conflict={conflict_response}"
    );
    assert!(conflict_response.contains("OPERATION_CONFLICT"));
    thread::sleep(std::time::Duration::from_millis(150));
    let snapshot_b = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    assert!(
        snapshot_b.starts_with("HTTP/1.1 200 OK"),
        "snapshot_b={snapshot_b}"
    );
    let (_, snapshot_b_body) = snapshot_b.split_once("\r\n\r\n").unwrap();
    let snapshot_b_value: serde_json::Value = serde_json::from_str(snapshot_b_body).unwrap();
    assert_eq!(snapshot_b_value["counts"]["deliveries"], 2);
    assert!(snapshot_b_value["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|delivery| delivery["message"] == message_id && delivery["result"] == 2));
    assert!(dir_a.join("desktop-operations.json").exists());

    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_addr = silent.local_addr().unwrap().to_string();
    let silent_thread = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = silent.accept() {
            let mut buf = [0u8; 512];
            loop {
                match std::io::Read::read(&mut stream, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        }
    });
    let timeout_body = serde_json::json!({
        "operation_id": "send-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": silent_addr,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "desktop-send-timeout",
    })
    .to_string();
    let timeout = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &timeout_body,
    );
    assert!(timeout.starts_with("HTTP/1.1 409"), "timeout={timeout}");
    assert!(timeout.contains("SEND_TIMEOUT"), "timeout={timeout}");
    let _ = silent_thread.join();
    let retry_body = serde_json::json!({
        "operation_id": "send-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "desktop-send-timeout",
    })
    .to_string();
    let retry = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &retry_body,
    );
    assert!(retry.starts_with("HTTP/1.1 200 OK"), "retry={retry}");
    let (_, retry_body) = retry.split_once("\r\n\r\n").unwrap();
    let retry_value: serde_json::Value = serde_json::from_str(retry_body).unwrap();
    assert_eq!(retry_value["state"], "Delivered");
    thread::sleep(std::time::Duration::from_millis(150));
    let snapshot_after_timeout = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    let (_, snapshot_after_timeout_body) = snapshot_after_timeout.split_once("\r\n\r\n").unwrap();
    let snapshot_after_timeout_value: serde_json::Value =
        serde_json::from_str(snapshot_after_timeout_body).unwrap();
    assert!(
        snapshot_after_timeout_value["deliveries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|delivery| delivery["message"] == retry_value["message_id"]
                && delivery["result"] == 2),
        "retry after timeout should deliver: {snapshot_after_timeout_value}"
    );
    let relay_body = serde_json::json!({
        "operation_id": "relay-1",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "command",
        "text": "echo relay-demo",
    })
    .to_string();
    let relay_sent = request(&host_a, &token_a, "POST", "/api/v1/relay/send", &relay_body);
    assert!(
        relay_sent.starts_with("HTTP/1.1 200 OK"),
        "relay_sent={relay_sent}"
    );
    let (_, relay_sent_body) = relay_sent.split_once("\r\n\r\n").unwrap();
    let relay_sent_value: serde_json::Value = serde_json::from_str(relay_sent_body).unwrap();
    let relay_id = relay_sent_value["record"]["message_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(relay_sent_value["record"]["direction"], "outgoing");
    assert_eq!(relay_sent_value["record"]["relay_kind"], "command");
    assert_eq!(relay_sent_value["record"]["state"], "delivered");
    assert_eq!(relay_sent_value["record"]["executable"], false);
    let relay_replay = request(&host_a, &token_a, "POST", "/api/v1/relay/send", &relay_body);
    assert!(relay_replay.starts_with("HTTP/1.1 200 OK"));
    let (_, relay_replay_body) = relay_replay.split_once("\r\n\r\n").unwrap();
    let relay_replay_value: serde_json::Value = serde_json::from_str(relay_replay_body).unwrap();
    assert_eq!(relay_replay_value["record"]["message_id"], relay_id);
    let mut relay_conflict = serde_json::from_str::<serde_json::Value>(&relay_body).unwrap();
    relay_conflict["text"] = serde_json::json!("echo other");
    let relay_conflict_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_conflict.to_string(),
    );
    assert!(relay_conflict_response.starts_with("HTTP/1.1 409"));
    thread::sleep(std::time::Duration::from_millis(150));
    let relay_list_b = request(&host_b, &token_b, "GET", "/api/v1/relay", "");
    assert!(
        relay_list_b.starts_with("HTTP/1.1 200 OK"),
        "relay_list_b={relay_list_b}"
    );
    let (_, relay_list_b_body) = relay_list_b.split_once("\r\n\r\n").unwrap();
    let relay_list_b_value: serde_json::Value = serde_json::from_str(relay_list_b_body).unwrap();
    let incoming = relay_list_b_value["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["message_id"] == relay_id)
        .unwrap();
    assert_eq!(incoming["direction"], "incoming");
    assert_eq!(incoming["state"], "pending_confirmation");
    assert_eq!(incoming["confirmation"], "none");
    assert_eq!(incoming["requires_explicit_action"], true);
    assert_eq!(incoming["executable"], false);
    assert_eq!(incoming["relay_kind"], "command");
    assert_eq!(relay_list_b_value["rules"]["auto_copy"], false);
    assert_eq!(relay_list_b_value["rules"]["auto_execute"], false);
    assert_eq!(relay_list_b_value["rules"]["auto_open_link"], false);
    let ignored = request(
        &host_b,
        &token_b,
        "POST",
        &format!("/api/v1/relay/{relay_id}/ignore"),
        "{}",
    );
    assert!(ignored.starts_with("HTTP/1.1 200 OK"), "ignored={ignored}");
    let (_, ignored_body) = ignored.split_once("\r\n\r\n").unwrap();
    let ignored_value: serde_json::Value = serde_json::from_str(ignored_body).unwrap();
    assert_eq!(ignored_value["state"], "ignored");
    let ignore_replay = request(
        &host_b,
        &token_b,
        "POST",
        &format!("/api/v1/relay/{relay_id}/ignore"),
        "{}",
    );
    assert!(ignore_replay.starts_with("HTTP/1.1 200 OK"));
    let copy_after_ignore = request(
        &host_b,
        &token_b,
        "POST",
        &format!("/api/v1/relay/{relay_id}/copy"),
        "{}",
    );
    assert!(
        copy_after_ignore.starts_with("HTTP/1.1 409"),
        "copy={copy_after_ignore}"
    );
    assert!(copy_after_ignore.contains("INVALID_RELAY_STATE"));
    let relay_list_a = request(&host_a, &token_a, "GET", "/api/v1/relay", "");
    let (_, relay_list_a_body) = relay_list_a.split_once("\r\n\r\n").unwrap();
    let relay_list_a_value: serde_json::Value = serde_json::from_str(relay_list_a_body).unwrap();
    assert_eq!(relay_list_a_value["records"][0]["message_id"], relay_id);
    assert_eq!(relay_list_a_value["records"][0]["state"], "delivered");
    assert!(dir_b.join("desktop-relay.json").exists());
    let settings_get = request(&host_a, &token_a, "GET", "/api/v1/relay/settings", "");
    assert!(
        settings_get.starts_with("HTTP/1.1 200 OK"),
        "settings={settings_get}"
    );
    let (_, settings_get_body) = settings_get.split_once("\r\n\r\n").unwrap();
    let settings_get_value: serde_json::Value = serde_json::from_str(settings_get_body).unwrap();
    assert_eq!(settings_get_value["revision"], 0);
    assert_eq!(settings_get_value["settings"]["mode"], "manual");
    assert_eq!(settings_get_value["auto_clipboard_listen"], false);
    let settings_body = serde_json::json!({
        "base_revision": 0,
        "mode": "auto",
        "authorized_endpoints": [endpoint_b],
        "expires_at_ms": null,
    })
    .to_string();
    let settings_update = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/settings",
        &settings_body,
    );
    assert!(
        settings_update.starts_with("HTTP/1.1 200 OK"),
        "settings_update={settings_update}"
    );
    let (_, settings_update_body) = settings_update.split_once("\r\n\r\n").unwrap();
    let settings_update_value: serde_json::Value =
        serde_json::from_str(settings_update_body).unwrap();
    assert_eq!(settings_update_value["revision"], 1);
    assert_eq!(settings_update_value["settings"]["mode"], "auto");
    assert_eq!(settings_update_value["automatic_only_authorized"], true);
    let settings_replay = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/settings",
        &settings_body,
    );
    assert!(settings_replay.starts_with("HTTP/1.1 200 OK"));
    let (_, settings_replay_body) = settings_replay.split_once("\r\n\r\n").unwrap();
    let settings_replay_value: serde_json::Value =
        serde_json::from_str(settings_replay_body).unwrap();
    assert_eq!(settings_replay_value["revision"], 1);
    let mut settings_stale = serde_json::from_str::<serde_json::Value>(&settings_body).unwrap();
    settings_stale["mode"] = serde_json::json!("manual");
    let stale_settings = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/settings",
        &settings_stale.to_string(),
    );
    assert!(
        stale_settings.starts_with("HTTP/1.1 409"),
        "stale={stale_settings}"
    );
    assert!(stale_settings.contains("VERSION_CONFLICT"));
    let auto_empty = serde_json::json!({
        "base_revision": 1, "mode": "auto", "authorized_endpoints": [], "expires_at_ms": null,
    })
    .to_string();
    let auto_empty_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/settings",
        &auto_empty,
    );
    assert!(auto_empty_response.starts_with("HTTP/1.1 400"));
    assert!(auto_empty_response.contains("INVALID_RELAY_SETTINGS"));
    assert!(dir_a.join("desktop-relay-settings.json").exists());
    let cleared = request(&host_a, &token_a, "POST", "/api/v1/relay/clear", "{}");
    assert!(cleared.starts_with("HTTP/1.1 200 OK"), "cleared={cleared}");
    let (_, cleared_body) = cleared.split_once("\r\n\r\n").unwrap();
    let cleared_value: serde_json::Value = serde_json::from_str(cleared_body).unwrap();
    assert_eq!(cleared_value["peer_content_preserved"], true);
    assert!(cleared_value["cleared"].as_u64().unwrap() >= 1);
    let relay_a_after_clear = request(&host_a, &token_a, "GET", "/api/v1/relay", "");
    let (_, relay_a_after_body) = relay_a_after_clear.split_once("\r\n\r\n").unwrap();
    let relay_a_after: serde_json::Value = serde_json::from_str(relay_a_after_body).unwrap();
    assert_eq!(relay_a_after["records"].as_array().unwrap().len(), 0);
    let relay_b_after_clear = request(&host_b, &token_b, "GET", "/api/v1/relay", "");
    let (_, relay_b_after_body) = relay_b_after_clear.split_once("\r\n\r\n").unwrap();
    let relay_b_after: serde_json::Value = serde_json::from_str(relay_b_after_body).unwrap();
    assert!(relay_b_after["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|record| record["message_id"] == relay_id && record["state"] == "ignored"));
    let group_body = serde_json::json!({
        "operation_id": "group-1",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cc".repeat(16),
        "members": [{
            "domain": domain_b,
            "peer": peer_b,
            "endpoint": endpoint_b,
            "addr": addr_b,
            "key": "dd".repeat(16),
        }],
        "text": "group hello over loopback",
    })
    .to_string();
    let snapshot_before_group_negative = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    let (_, snapshot_before_group_negative_body) = snapshot_before_group_negative
        .split_once("\r\n\r\n")
        .unwrap();
    let snapshot_before_group_negative_value: serde_json::Value =
        serde_json::from_str(snapshot_before_group_negative_body).unwrap();
    let group_dup_sender = serde_json::json!({
        "operation_id": "group-dup-sender",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cc".repeat(16),
        "members": [{
            "domain": domain_a,
            "peer": peer_a,
            "endpoint": endpoint_a,
            "addr": addr_b,
            "key": "dd".repeat(16),
        }],
        "text": "dup sender",
    })
    .to_string();
    let group_dup_sender_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_dup_sender,
    );
    assert!(
        group_dup_sender_response.starts_with("HTTP/1.1 400"),
        "dup_sender={group_dup_sender_response}"
    );
    assert!(group_dup_sender_response.contains("INVALID_GROUP"));
    let group_untrusted = serde_json::json!({
        "operation_id": "group-untrusted",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cc".repeat(16),
        "members": [{
            "domain": "99".repeat(16),
            "peer": "98".repeat(16),
            "endpoint": "97".repeat(32),
            "addr": addr_b,
            "key": "dd".repeat(16),
        }],
        "text": "untrusted member",
    })
    .to_string();
    let group_untrusted_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_untrusted,
    );
    assert!(
        group_untrusted_response.starts_with("HTTP/1.1 403"),
        "untrusted={group_untrusted_response}"
    );
    assert!(group_untrusted_response.contains("NOT_TRUSTED"));
    let group_zero_key = serde_json::json!({
        "operation_id": "group-zero-key",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cc".repeat(16),
        "members": [{
            "domain": domain_b,
            "peer": peer_b,
            "endpoint": endpoint_b,
            "addr": addr_b,
            "key": "00".repeat(16),
        }],
        "text": "zero key",
    })
    .to_string();
    let group_zero_key_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_zero_key,
    );
    assert!(
        group_zero_key_response.starts_with("HTTP/1.1 400"),
        "zero_key={group_zero_key_response}"
    );
    assert!(group_zero_key_response.contains("INVALID_GROUP"));
    let group_too_many = serde_json::json!({
        "operation_id": "group-too-many",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cc".repeat(16),
        "members": (0..33).map(|_| serde_json::json!({
            "domain": domain_b,
            "peer": peer_b,
            "endpoint": endpoint_b,
            "addr": addr_b,
            "key": "dd".repeat(16),
        })).collect::<Vec<_>>(),
        "text": "too many",
    })
    .to_string();
    let group_too_many_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_too_many,
    );
    assert!(
        group_too_many_response.starts_with("HTTP/1.1 400"),
        "too_many={group_too_many_response}"
    );
    assert!(group_too_many_response.contains("INVALID_GROUP"));
    let group_ops_text =
        std::fs::read_to_string(dir_a.join("desktop-operations.json")).unwrap_or_default();
    assert!(!group_ops_text.contains("\"group-too-many\""));
    for (operation, body) in [
        (
            "group-zero-members",
            serde_json::json!({
                "operation_id": "group-zero-members",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [],
                "text": "zero members",
            }),
        ),
        (
            "group-dup-member",
            serde_json::json!({
                "operation_id": "group-dup-member",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [
                    {"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b, "key": "dd".repeat(16)},
                    {"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b, "key": "ee".repeat(16)},
                ],
                "text": "dup member",
            }),
        ),
        (
            "group-invalid-addr",
            serde_json::json!({
                "operation_id": "group-invalid-addr",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [{"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": "not-an-addr", "key": "dd".repeat(16)}],
                "text": "bad addr",
            }),
        ),
        (
            "group-short-key",
            serde_json::json!({
                "operation_id": "group-short-key",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [{"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b, "key": "dd"}],
                "text": "short key",
            }),
        ),
        (
            "group-extra-field",
            serde_json::json!({
                "operation_id": "group-extra-field",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [{"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b, "key": "dd".repeat(16), "extra": true}],
                "text": "extra field",
            }),
        ),
    ] {
        let response = request(
            &host_a,
            &token_a,
            "POST",
            "/api/v1/group/send",
            &body.to_string(),
        );
        assert!(
            response.starts_with("HTTP/1.1 400"),
            "{operation}={response}"
        );
        assert!(response.contains("INVALID_GROUP"), "{operation}={response}");
    }
    let group_ops_text =
        std::fs::read_to_string(dir_a.join("desktop-operations.json")).unwrap_or_default();
    assert!(!group_ops_text.contains("\"group-too-many\""));
    for (operation, body) in [
        (
            "group-missing-key",
            serde_json::json!({
                "operation_id": "group-missing-key",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [{"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b}],
                "text": "missing key",
            }),
        ),
        (
            "group-invalid-hex-key",
            serde_json::json!({
                "operation_id": "group-invalid-hex-key",
                "local_domain": domain_a,
                "local_peer": peer_a,
                "conversation_id": "cc".repeat(16),
                "members": [{"domain": domain_b, "peer": peer_b, "endpoint": endpoint_b, "addr": addr_b, "key": "zz".repeat(16)}],
                "text": "invalid hex key",
            }),
        ),
        (
            "group-non-object",
            serde_json::json!(["not", "an", "object"]),
        ),
    ] {
        let response = request(
            &host_a,
            &token_a,
            "POST",
            "/api/v1/group/send",
            &body.to_string(),
        );
        assert!(
            response.starts_with("HTTP/1.1 400"),
            "{operation}={response}"
        );
        assert!(response.contains("INVALID_GROUP"), "{operation}={response}");
    }
    let malformed_group = request(&host_a, &token_a, "POST", "/api/v1/group/send", "{");
    assert!(malformed_group.starts_with("HTTP/1.1 400"));
    assert!(malformed_group.contains("INVALID_GROUP"));
    let group_ops_text =
        std::fs::read_to_string(dir_a.join("desktop-operations.json")).unwrap_or_default();
    for absent in [
        "group-zero-members",
        "group-dup-member",
        "group-invalid-addr",
        "group-short-key",
        "group-extra-field",
        "group-missing-key",
        "group-invalid-hex-key",
    ] {
        assert!(
            !group_ops_text.contains(&format!("\"{absent}\"")),
            "unexpected {absent}"
        );
    }
    let snapshot_after_group_negative = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    let (_, snapshot_after_group_negative_body) = snapshot_after_group_negative
        .split_once("\r\n\r\n")
        .unwrap();
    let snapshot_after_group_negative_value: serde_json::Value =
        serde_json::from_str(snapshot_after_group_negative_body).unwrap();
    assert_eq!(
        snapshot_after_group_negative_value["counts"]["deliveries"],
        snapshot_before_group_negative_value["counts"]["deliveries"]
    );
    let group_sent = request(&host_a, &token_a, "POST", "/api/v1/group/send", &group_body);
    assert!(
        group_sent.starts_with("HTTP/1.1 200 OK"),
        "group_sent={group_sent}"
    );
    let (_, group_sent_body) = group_sent.split_once("\r\n\r\n").unwrap();
    let group_sent_value: serde_json::Value = serde_json::from_str(group_sent_body).unwrap();
    assert_eq!(group_sent_value["delivered"], 1);
    assert_eq!(group_sent_value["offline"], 0);
    assert_eq!(group_sent_value["failed"], 0);
    let group_message_id = group_sent_value["message_id"].as_str().unwrap().to_string();
    assert_eq!(group_message_id.len(), 32);
    let group_replay = request(&host_a, &token_a, "POST", "/api/v1/group/send", &group_body);
    assert!(group_replay.starts_with("HTTP/1.1 200 OK"));
    let (_, group_replay_body) = group_replay.split_once("\r\n\r\n").unwrap();
    let group_replay_value: serde_json::Value = serde_json::from_str(group_replay_body).unwrap();
    assert_eq!(group_replay_value["message_id"], group_message_id);
    let mut group_conflict = serde_json::from_str::<serde_json::Value>(&group_body).unwrap();
    group_conflict["text"] = serde_json::json!("different group");
    let group_conflict_response = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_conflict.to_string(),
    );
    assert!(group_conflict_response.starts_with("HTTP/1.1 409"));
    assert!(group_conflict_response.contains("OPERATION_CONFLICT"));
    thread::sleep(std::time::Duration::from_millis(150));
    let snapshot_group = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    let (_, snapshot_group_body) = snapshot_group.split_once("\r\n\r\n").unwrap();
    let snapshot_group_value: serde_json::Value =
        serde_json::from_str(snapshot_group_body).unwrap();
    assert!(snapshot_group_value["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|delivery| delivery["message"] == group_message_id));
    assert!(dir_a.join("desktop-operations.json").exists());

    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_addr = silent.local_addr().unwrap().to_string();
    let silent_thread = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = silent.accept() {
            let mut buf = [0u8; 512];
            loop {
                match std::io::Read::read(&mut stream, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        }
    });
    let group_timeout_body = serde_json::json!({
        "operation_id": "group-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cb".repeat(16),
        "members": [{
            "domain": domain_b,
            "peer": peer_b,
            "endpoint": endpoint_b,
            "addr": silent_addr,
            "key": "dd".repeat(16),
        }],
        "text": "group timeout retry",
    })
    .to_string();
    let group_timeout = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_timeout_body,
    );
    assert!(
        group_timeout.starts_with("HTTP/1.1 409"),
        "group_timeout={group_timeout}"
    );
    assert!(
        group_timeout.contains("GROUP_TIMEOUT"),
        "group_timeout={group_timeout}"
    );
    let _ = silent_thread.join();
    let group_retry_body = serde_json::json!({
        "operation_id": "group-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": "cb".repeat(16),
        "members": [{
            "domain": domain_b,
            "peer": peer_b,
            "endpoint": endpoint_b,
            "addr": addr_b,
            "key": "dd".repeat(16),
        }],
        "text": "group timeout retry",
    })
    .to_string();
    let group_retry = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/group/send",
        &group_retry_body,
    );
    assert!(
        group_retry.starts_with("HTTP/1.1 200 OK"),
        "group_retry={group_retry}"
    );
    let (_, group_retry_body) = group_retry.split_once("\r\n\r\n").unwrap();
    let group_retry_value: serde_json::Value = serde_json::from_str(group_retry_body).unwrap();
    assert_eq!(group_retry_value["delivered"], 1);
    thread::sleep(std::time::Duration::from_millis(150));
    let snapshot_group_retry = request(&host_b, &token_b, "GET", "/api/v1/snapshot", "");
    let (_, snapshot_group_retry_body) = snapshot_group_retry.split_once("\r\n\r\n").unwrap();
    let snapshot_group_retry_value: serde_json::Value =
        serde_json::from_str(snapshot_group_retry_body).unwrap();
    assert!(
        snapshot_group_retry_value["deliveries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|delivery| delivery["message"] == group_retry_value["message_id"]),
        "group retry should deliver: {snapshot_group_retry_value}"
    );
    let relay_expire_body = serde_json::json!({
        "operation_id": "relay-expire",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "text",
        "text": "relay-expire-me",
    })
    .to_string();
    let relay_expire_sent = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_expire_body,
    );
    assert!(
        relay_expire_sent.starts_with("HTTP/1.1 200 OK"),
        "expire_sent={relay_expire_sent}"
    );
    let (_, relay_expire_sent_body) = relay_expire_sent.split_once("\r\n\r\n").unwrap();
    let relay_expire_sent_value: serde_json::Value =
        serde_json::from_str(relay_expire_sent_body).unwrap();
    let relay_expire_id = relay_expire_sent_value["record"]["message_id"]
        .as_str()
        .unwrap()
        .to_string();
    thread::sleep(std::time::Duration::from_millis(150));
    let relay_file = dir_b.join("desktop-relay.json");
    let mut relay_db: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&relay_file).unwrap()).unwrap();
    relay_db["records"][&relay_expire_id]["expires_at_ms"] = serde_json::json!(1);
    std::fs::write(&relay_file, serde_json::to_vec(&relay_db).unwrap()).unwrap();
    let relay_expired_view = request(&host_b, &token_b, "GET", "/api/v1/relay", "");
    let (_, relay_expired_view_body) = relay_expired_view.split_once("\r\n\r\n").unwrap();
    let relay_expired_view_value: serde_json::Value =
        serde_json::from_str(relay_expired_view_body).unwrap();
    let expired_record = relay_expired_view_value["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["message_id"] == relay_expire_id)
        .unwrap();
    assert_eq!(expired_record["state"], "expired");
    assert_eq!(expired_record["expired"], true);
    assert_eq!(expired_record["requires_explicit_action"], false);
    let expired_copy = request(
        &host_b,
        &token_b,
        "POST",
        &format!("/api/v1/relay/{relay_expire_id}/copy"),
        "{}",
    );
    assert!(
        expired_copy.starts_with("HTTP/1.1 409"),
        "expired_copy={expired_copy}"
    );
    assert!(expired_copy.contains("RELAY_EXPIRED"));
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_addr = silent.local_addr().unwrap().to_string();
    let silent_thread = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = silent.accept() {
            let mut buf = [0u8; 512];
            loop {
                match std::io::Read::read(&mut stream, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        }
    });
    let relay_timeout_body = serde_json::json!({
        "operation_id": "relay-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": silent_addr,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "text",
        "text": "relay-timeout-fail",
    })
    .to_string();
    let relay_timeout = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_timeout_body,
    );
    assert!(
        relay_timeout.starts_with("HTTP/1.1 409"),
        "timeout={relay_timeout}"
    );
    assert!(relay_timeout.contains("RELAY_FAILED"));
    let relay_timeout_list = request(&host_a, &token_a, "GET", "/api/v1/relay", "");
    let (_, relay_timeout_list_body) = relay_timeout_list.split_once("\r\n\r\n").unwrap();
    let relay_timeout_list_value: serde_json::Value =
        serde_json::from_str(relay_timeout_list_body).unwrap();
    let timeout_record = relay_timeout_list_value["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["text"] == "relay-timeout-fail")
        .unwrap();
    assert_eq!(timeout_record["state"], "failed");
    assert_eq!(timeout_record["failed_reason"], "TIMEOUT");
    let _ = silent_thread.join();
    let relay_timeout_retry_body = serde_json::json!({
        "operation_id": "relay-timeout",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "text",
        "text": "relay-timeout-fail",
    })
    .to_string();
    let relay_timeout_retry = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_timeout_retry_body,
    );
    assert!(
        relay_timeout_retry.starts_with("HTTP/1.1 200 OK"),
        "timeout_retry={relay_timeout_retry}"
    );
    thread::sleep(std::time::Duration::from_millis(150));
    let relay_timeout_view = request(&host_b, &token_b, "GET", "/api/v1/relay", "");
    let (_, relay_timeout_view_body) = relay_timeout_view.split_once("\r\n\r\n").unwrap();
    let relay_timeout_view_value: serde_json::Value =
        serde_json::from_str(relay_timeout_view_body).unwrap();
    assert!(
        relay_timeout_view_value["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| record["text"] == "relay-timeout-fail"
                && record["state"] == "pending_confirmation"),
        "same operation retry should deliver to B: {relay_timeout_view_value}"
    );
    let stopped_b = request(&host_b, &token_b, "POST", "/api/v1/runtime/stop", "{}");
    assert!(
        stopped_b.starts_with("HTTP/1.1 200 OK"),
        "stopped_b={stopped_b}"
    );
    let relay_offline_body = serde_json::json!({
        "operation_id": "relay-offline",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "text",
        "text": "relay-offline-fail",
    })
    .to_string();
    let relay_offline = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_offline_body,
    );
    assert!(
        relay_offline.starts_with("HTTP/1.1 409"),
        "offline={relay_offline}"
    );
    assert!(relay_offline.contains("RELAY_FAILED"));
    let relay_failed_list = request(&host_a, &token_a, "GET", "/api/v1/relay", "");
    let (_, relay_failed_list_body) = relay_failed_list.split_once("\r\n\r\n").unwrap();
    let relay_failed_list_value: serde_json::Value =
        serde_json::from_str(relay_failed_list_body).unwrap();
    let failed_record = relay_failed_list_value["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["state"] == "failed")
        .unwrap();
    assert_eq!(failed_record["direction"], "outgoing");
    assert_eq!(failed_record["failed_reason"], "CONNECT_FAILED");
    let retry_host = host_b.clone();
    let retry_token = token_b.clone();
    let retry_domain = domain_b.clone();
    let retry_peer = peer_b.clone();
    let retry_addr = addr_b.clone();
    let restarted_b = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        request(
            &retry_host,
            &retry_token,
            "POST",
            "/api/v1/runtime/start",
            &serde_json::json!({"listen": retry_addr, "domain": retry_domain, "peer": retry_peer})
                .to_string(),
        )
    });
    let relay_autoretry_body = serde_json::json!({
        "operation_id": "relay-autoretry",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "relay_kind": "text",
        "text": "relay-autoretry-ok",
    })
    .to_string();
    let relay_autoretry = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/relay/send",
        &relay_autoretry_body,
    );
    let restarted_b = restarted_b.join().unwrap();
    assert!(
        restarted_b.starts_with("HTTP/1.1 200 OK"),
        "restarted_b={restarted_b}"
    );
    assert!(
        relay_autoretry.starts_with("HTTP/1.1 200 OK"),
        "autoretry={relay_autoretry}"
    );
    let relay_autoretry_list = request(&host_b, &token_b, "GET", "/api/v1/relay", "");
    let (_, relay_autoretry_list_body) = relay_autoretry_list.split_once("\r\n\r\n").unwrap();
    let relay_autoretry_list_value: serde_json::Value =
        serde_json::from_str(relay_autoretry_list_body).unwrap();
    assert!(
        relay_autoretry_list_value["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| record["text"] == "relay-autoretry-ok"
                && record["state"] == "pending_confirmation"),
        "auto retry should deliver to restarted B: {relay_autoretry_list_value}"
    );

    let stop_again = request(&host_b, &token_b, "POST", "/api/v1/runtime/stop", "{}");
    assert!(
        stop_again.starts_with("HTTP/1.1 200 OK"),
        "stop_again={stop_again}"
    );
    let retry_host2 = host_b.clone();
    let retry_token2 = token_b.clone();
    let retry_domain2 = domain_b.clone();
    let retry_peer2 = peer_b.clone();
    let retry_addr2 = addr_b.clone();
    let restarted_b2 = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        request(
            &retry_host2,
            &retry_token2,
            "POST",
            "/api/v1/runtime/start",
            &serde_json::json!({"listen": retry_addr2, "domain": retry_domain2, "peer": retry_peer2}).to_string(),
        )
    });
    let send_autoretry_body = serde_json::json!({
        "operation_id": "send-autoretry",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "desktop-send-autoretry-ok",
    })
    .to_string();
    let send_autoretry = request(
        &host_a,
        &token_a,
        "POST",
        "/api/v1/messages/send",
        &send_autoretry_body,
    );
    let restarted_b2 = restarted_b2.join().unwrap();
    assert!(
        restarted_b2.starts_with("HTTP/1.1 200 OK"),
        "restarted_b2={restarted_b2}"
    );
    assert!(
        send_autoretry.starts_with("HTTP/1.1 200 OK"),
        "send_autoretry={send_autoretry}"
    );

    let stopped_a = request(&host_a, &token_a, "POST", "/api/v1/runtime/stop", "{}");
    assert!(
        stopped_a.starts_with("HTTP/1.1 200 OK"),
        "stopped_a={stopped_a}"
    );
    for child in [child_a, child_b] {
        let mut child = child;
        #[cfg(windows)]
        child.kill().unwrap();
        #[cfg(not(windows))]
        let _ = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
        let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn desktop_serve_ctrl_c_exits_130() {
    use std::io::BufRead;
    use std::process::{Command as StdCommand, Stdio};
    let dir = std::env::temp_dir().join(format!(
        "asend-desktop-serve-signal-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut child = StdCommand::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("serve")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--bind")
        .arg("127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = std::io::BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.contains("asend-desktop listening"), "line={line:?}");
    let pid = child.id().to_string();
    let status = StdCommand::new("kill")
        .arg("-INT")
        .arg(pid)
        .status()
        .unwrap();
    assert!(status.success());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("asend-desktop shutting down"),
        "stderr={stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
