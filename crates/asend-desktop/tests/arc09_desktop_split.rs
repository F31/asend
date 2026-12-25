use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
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
    url: String,
}

impl Desktop {
    fn start(dir: &Path) -> Self {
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
        let host = url
            .strip_prefix("http://")
            .unwrap_or_else(|| panic!("url={url:?}"))
            .to_string();
        let index = request(&host, "", "GET", "/", None, "");
        let marker = "name=\"asend-token\" content=\"";
        let start = index.find(marker).unwrap() + marker.len();
        let end = index[start..].find('"').unwrap() + start;
        Self {
            child,
            host,
            token: index[start..end].to_string(),
            url,
        }
    }

    fn request(&self, method: &str, path: &str, body: &str) -> String {
        let origin = format!("Origin: {}\r\n", self.url);
        request(&self.host, &self.token, method, path, Some(&origin), body)
    }

    fn get(&self, path: &str) -> String {
        request(&self.host, &self.token, "GET", path, None, "")
    }

    fn shut(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn request(
    host: &str,
    token: &str,
    method: &str,
    path: &str,
    extra_headers: Option<&str>,
    body: &str,
) -> String {
    raw_request(host, host, token, method, path, extra_headers, body)
}

fn raw_request(
    connect_host: &str,
    header_host: &str,
    token: &str,
    method: &str,
    path: &str,
    extra_headers: Option<&str>,
    body: &str,
) -> String {
    let mut stream = TcpStream::connect(connect_host).unwrap();
    let token_header = if token.is_empty() {
        String::new()
    } else {
        format!("X-Asend-Token: {token}\r\n")
    };
    let extra = extra_headers.unwrap_or("");
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {header_host}\r\n{token_header}{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn assert_security_headers(response: &str) {
    let (headers, _) = response
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("no response head: {response:?}"));
    for expected in [
        "Cache-Control: no-store",
        "X-Content-Type-Options: nosniff",
        "X-Frame-Options: DENY",
        "Referrer-Policy: no-referrer",
        "Cross-Origin-Opener-Policy: same-origin",
        "Cross-Origin-Resource-Policy: same-origin",
        "Content-Security-Policy: default-src 'self'",
        "object-src 'none'",
        "base-uri 'none'",
        "frame-ancestors 'none'",
        "form-action 'self'",
    ] {
        assert!(
            headers.contains(expected),
            "missing header {expected:?} in {headers}"
        );
    }
}

fn body_json(response: &str) -> serde_json::Value {
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[test]
fn desktop_security_loopback_auth_headers_and_all_api_routes_require_token() {
    let base = temp_dir("arc09-security");
    let dir = base.join("data");
    std::fs::create_dir_all(&dir).unwrap();

    // Non-loopback serve binding is rejected before any data directory work.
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
        String::from_utf8_lossy(&rejected.stderr).contains("requires a loopback"),
        "stderr={:?}",
        String::from_utf8_lossy(&rejected.stderr)
    );

    let desktop = Desktop::start(&dir);

    let index = request(&desktop.host, "", "GET", "/", None, "");
    assert!(index.starts_with("HTTP/1.1 200 OK"), "index={index}");
    assert_security_headers(&index);
    assert!(!index.contains("__ASEND_TOKEN__"));

    // Every API route, including file events, must authenticate first.
    for path in [
        "/api/v1/snapshot",
        "/api/v1/preferences",
        "/api/v1/runtime",
        "/api/v1/members",
        "/api/v1/inbox",
        "/api/v1/assistant",
        "/api/v1/files",
        "/api/v1/files/events",
        "/api/v1/directory",
        "/api/v1/relay/settings",
        "/api/v1/relay",
        "/api/v1/flows",
        "/api/v1/devices",
        "/api/v1/hosting",
        "/api/v1/recovery",
        "/api/v1/notices",
    ] {
        let response = request(&desktop.host, "", "GET", path, None, "");
        assert!(
            response.starts_with("HTTP/1.1 401"),
            "path={path} response={response}"
        );
        assert!(
            response.contains("UNAUTHORIZED"),
            "path={path} response={response}"
        );
        assert_security_headers(&response);
        assert!(!response.contains(&desktop.token));
    }

    let wrong_token = request(
        &desktop.host,
        "deadbeef",
        "GET",
        "/api/v1/snapshot",
        None,
        "",
    );
    assert!(wrong_token.starts_with("HTTP/1.1 401"));
    assert!(wrong_token.contains("UNAUTHORIZED"));
    assert_security_headers(&wrong_token);

    let bad_host = raw_request(&desktop.host, "evil.test", "", "GET", "/", None, "");
    assert!(bad_host.starts_with("HTTP/1.1 403"), "bad_host={bad_host}");
    assert!(bad_host.contains("INVALID_HOST"));
    assert_security_headers(&bad_host);

    let bad_origin = request(
        &desktop.host,
        &desktop.token,
        "GET",
        "/api/v1/snapshot",
        Some("Origin: http://evil.test\r\n"),
        "",
    );
    assert!(
        bad_origin.starts_with("HTTP/1.1 403"),
        "bad_origin={bad_origin}"
    );
    assert!(bad_origin.contains("INVALID_ORIGIN"));
    assert_security_headers(&bad_origin);

    let missing_origin = request(
        &desktop.host,
        &desktop.token,
        "POST",
        "/api/v1/snapshot",
        None,
        "",
    );
    assert!(missing_origin.starts_with("HTTP/1.1 403"));
    assert!(missing_origin.contains("INVALID_ORIGIN"));
    assert_security_headers(&missing_origin);

    let method_not_allowed = request(
        &desktop.host,
        &desktop.token,
        "POST",
        "/api/v1/snapshot",
        Some(&format!("Origin: {}\r\n", desktop.url)),
        "",
    );
    assert!(
        method_not_allowed.starts_with("HTTP/1.1 405"),
        "method={method_not_allowed}"
    );
    assert!(method_not_allowed.contains("METHOD_NOT_ALLOWED"));
    assert_security_headers(&method_not_allowed);

    let events = desktop.get("/api/v1/files/events");
    assert!(events.starts_with("HTTP/1.1 200 OK"), "events={events}");
    let events_json = body_json(&events);
    assert_eq!(events_json["api_version"], 1);
    assert_eq!(events_json["source"], "files.sqlite");
    assert!(events_json["events"].is_array());

    desktop.shut();
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn desktop_write_permission_is_rechecked_before_any_persisted_side_effect() {
    let base = temp_dir("arc09-write-permission");
    let desktop = Desktop::start(&base);
    let good_origin = format!("Origin: {}\r\n", desktop.url);
    let preferences = serde_json::json!({
        "alerts": {
            "notifications_enabled": true,
            "sound_enabled": true,
            "show_preview": true,
            "suppress_multi_device": true,
            "do_not_disturb": false,
            "taskbar_flash": false,
            "badge_enabled": true,
        },
        "audio": {
            "volume": 50,
            "tones": {
                "personal_message": "清泉",
                "group_message": "轻叩",
                "mention": "双铃",
                "announcement": "双铃",
                "file_request": "上扬",
                "device_relay": "星点",
                "file_saved": "静音",
                "task_complete": "回声",
                "task_error": "双铃",
                "pairing_request": "上扬",
            },
        },
    });
    let preferences_body = serde_json::json!({
        "base_revision": 0,
        "preferences": preferences,
    })
    .to_string();
    let notice_body = serde_json::json!({
        "operation_id": "arc09-notice",
        "notice_id": "arc09",
        "base_version": 0,
        "body": "must not persist"
    })
    .to_string();
    let relay_body = serde_json::json!({
        "base_revision": 0,
        "mode": "quick",
        "authorized_endpoints": [],
        "expires_at_ms": null,
    })
    .to_string();

    for response in [
        request(
            &desktop.host,
            &desktop.token,
            "PUT",
            "/api/v1/preferences",
            None,
            &preferences_body,
        ),
        request(
            &desktop.host,
            &desktop.token,
            "POST",
            "/api/v1/notices",
            None,
            &notice_body,
        ),
        request(
            &desktop.host,
            &desktop.token,
            "POST",
            "/api/v1/relay/settings",
            None,
            &relay_body,
        ),
    ] {
        assert!(response.starts_with("HTTP/1.1 403"), "response={response}");
        assert!(response.contains("INVALID_ORIGIN"));
        assert_security_headers(&response);
    }
    for response in [
        request(
            &desktop.host,
            "wrong",
            "PUT",
            "/api/v1/preferences",
            Some(&good_origin),
            &preferences_body,
        ),
        request(
            &desktop.host,
            "wrong",
            "POST",
            "/api/v1/notices",
            Some(&good_origin),
            &notice_body,
        ),
    ] {
        assert!(response.starts_with("HTTP/1.1 401"), "response={response}");
        assert!(response.contains("UNAUTHORIZED"));
    }
    let bad_origin = request(
        &desktop.host,
        &desktop.token,
        "PUT",
        "/api/v1/preferences",
        Some("Origin: http://evil.test\r\n"),
        &preferences_body,
    );
    assert!(bad_origin.starts_with("HTTP/1.1 403"));
    assert!(bad_origin.contains("INVALID_ORIGIN"));

    // Rejected permission checks must not create or mutate any state file.
    for name in [
        "desktop-preferences.json",
        "desktop-notices.json",
        "desktop-relay-settings.json",
        "desktop-assistant.json",
    ] {
        assert!(
            !base.join(name).exists(),
            "{name} must not be created before permission recheck"
        );
    }

    let saved = desktop.request("PUT", "/api/v1/preferences", &preferences_body);
    assert!(saved.starts_with("HTTP/1.1 200 OK"), "saved={saved}");
    let saved_json = body_json(&saved);
    assert_eq!(saved_json["revision"], 1);
    let stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(base.join("desktop-preferences.json")).unwrap())
            .unwrap();
    assert_eq!(stored["format_version"], 1);
    assert_eq!(stored["storage_revision"], 1);

    // Invalid body validation happens without creating files when not authorized
    // or when validation fails.
    let invalid = desktop.request("PUT", "/api/v1/preferences", "{}");
    assert!(invalid.starts_with("HTTP/1.1 400"), "invalid={invalid}");
    assert!(invalid.contains("INVALID_PREFERENCES"));

    desktop.shut();
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn desktop_typed_requests_reject_unknown_fields_and_do_not_echo_input_secrets() {
    let base = temp_dir("arc09-typed-requests");
    let desktop = Desktop::start(&base);
    let secret = "super-secret-input-value";
    let unknown = serde_json::json!({
        "operation_id": "typed-unknown",
        "local_domain": "11".repeat(16),
        "local_peer": "12".repeat(16),
        "conversation_id": "13".repeat(16),
        "addr": "127.0.0.1:1",
        "target_domain": "21".repeat(16),
        "target_peer": "22".repeat(16),
        "target_endpoint": "23".repeat(32),
        "delivery": 3,
        "text": "hello",
        "unexpected": secret,
    })
    .to_string();
    let response = desktop.request("POST", "/api/v1/messages/send", &unknown);
    assert!(response.starts_with("HTTP/1.1 400"), "response={response}");
    assert!(response.contains("INVALID_SEND"), "response={response}");
    assert!(
        response.contains("body fields invalid"),
        "response={response}"
    );
    assert!(!response.contains(secret), "secret leaked: {response}");

    let wrong_type = serde_json::json!({
        "operation_id": secret,
        "local_domain": 7,
    })
    .to_string();
    let response = desktop.request("POST", "/api/v1/relay/send", &wrong_type);
    assert!(response.starts_with("HTTP/1.1 400"), "response={response}");
    assert!(response.contains("INVALID_RELAY"), "response={response}");
    assert!(
        response.contains("body fields invalid"),
        "response={response}"
    );
    assert!(!response.contains(secret), "secret leaked: {response}");

    let malformed = format!("{{\"operation_id\": \"{secret}\"");
    let response = desktop.request("PUT", "/api/v1/preferences", &malformed);
    assert!(response.starts_with("HTTP/1.1 400"), "response={response}");
    assert!(
        response.contains("INVALID_PREFERENCES"),
        "response={response}"
    );
    assert!(!response.contains(secret), "secret leaked: {response}");

    // Removing the legacy route alias is explicit and non-compatible.
    let legacy = desktop.get("/api/snapshot");
    assert!(legacy.starts_with("HTTP/1.1 404"), "legacy={legacy}");
    assert!(legacy.contains("NOT_FOUND"));

    desktop.shut();
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn desktop_state_projections_and_validation_error_codes_remain_stable() {
    let base = temp_dir("arc09-projections");
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let store = MessageStore::open(&base.join("messages.db")).unwrap();
    let envelope = Envelope {
        message_id: vec![0xab; 16],
        conversation_id: vec![0xac; 16],
        target: Subject::new([6; 16], [7; 16]).target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"projection-secret".to_vec(),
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
    let desktop = Desktop::start(&base);

    let snapshot = desktop.get("/api/v1/snapshot");
    assert!(snapshot.starts_with("HTTP/1.1 200 OK"));
    let snapshot_json = body_json(&snapshot);
    assert_eq!(snapshot_json["api_version"], 1);
    assert_eq!(snapshot_json["read_only"], true);
    assert_eq!(snapshot_json["meta"]["service_state"], "unknown");
    assert_eq!(snapshot_json["counts"]["deliveries"], 1);
    assert_eq!(snapshot_json["deliveries"][0]["state"], "Queued");
    assert!(!snapshot.contains("projection-secret"));
    assert!(!snapshot.contains(&desktop.token));

    let inbox = desktop.get("/api/v1/inbox");
    assert!(inbox.starts_with("HTTP/1.1 200 OK"));
    let inbox_json = body_json(&inbox);
    assert_eq!(inbox_json["api_version"], 1);
    assert!(inbox_json["conversations"].is_array());
    assert!(inbox_json["has_more"].is_boolean());
    assert!(inbox_json["drafts"].is_array());
    assert!(inbox_json["filters"]["available"].is_array());

    let directory = desktop.get("/api/v1/directory");
    assert!(directory.starts_with("HTTP/1.1 200 OK"));
    let directory_json = body_json(&directory);
    assert_eq!(directory_json["api_version"], 1);
    assert!(directory_json["devices"].is_array());
    assert!(directory_json["revoked_endpoints"].is_array());
    assert_eq!(directory_json["capabilities"]["bindings"], true);

    for path in [
        "/api/v1/flows",
        "/api/v1/hosting",
        "/api/v1/recovery",
        "/api/v1/devices",
    ] {
        let response = desktop.get(path);
        assert!(
            response.starts_with("HTTP/1.1 200 OK"),
            "path={path} response={response}"
        );
        assert_security_headers(&response);
    }
    let preferences = desktop.get("/api/v1/preferences");
    assert!(preferences.starts_with("HTTP/1.1 200 OK"));
    let preferences_json = body_json(&preferences);
    assert_eq!(preferences_json["revision"], 0);
    assert_eq!(preferences_json["preferences"]["audio"]["volume"], 32);
    let notices = desktop.get("/api/v1/notices");
    assert!(notices.starts_with("HTTP/1.1 200 OK"));
    assert_eq!(body_json(&notices)["pending_acknowledgement"], 0);

    let validation_cases = [
        ("PUT", "/api/v1/preferences", "{}", "INVALID_PREFERENCES"),
        ("POST", "/api/v1/notices", "{}", "INVALID_NOTICE"),
        ("PUT", "/api/v1/members", "{}", "INVALID_MEMBER"),
        ("POST", "/api/v1/messages/send", "{}", "INVALID_SEND"),
        ("POST", "/api/v1/group/send", "{}", "INVALID_GROUP"),
        ("POST", "/api/v1/relay/send", "{}", "INVALID_RELAY"),
        ("POST", "/api/v1/files/pause", "{}", "INVALID_FILE_ACTION"),
        ("POST", "/api/v1/inbox/read", "{}", "INVALID_INBOX"),
        (
            "POST",
            "/api/v1/connect/invite",
            "{}",
            "INVALID_PAIRING_INVITE",
        ),
        ("POST", "/api/v1/runtime/start", "{}", "INVALID_RUNTIME"),
    ];
    for (method, path, body, code) in validation_cases {
        let response = desktop.request(method, path, body);
        assert!(
            response.starts_with("HTTP/1.1 400"),
            "path={path} response={response}"
        );
        assert!(
            response.contains(code),
            "path={path} expected {code}, response={response}"
        );
        assert_security_headers(&response);
    }
    for (path, code) in [
        ("/api/v1/snapshot?limit=0", "INVALID_LIMIT"),
        ("/api/v1/snapshot?cursor=zz", "INVALID_CURSOR"),
        ("/api/v1/inbox?filter=bad", "INVALID_FILTER"),
    ] {
        let response = desktop.get(path);
        assert!(
            response.starts_with("HTTP/1.1 400"),
            "path={path} response={response}"
        );
        assert!(
            response.contains(code),
            "path={path} expected {code}, response={response}"
        );
    }

    desktop.shut();
    std::fs::remove_dir_all(&base).unwrap();
}
