use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

    fn post(&self, path: &str, body: &str) -> String {
        request(&self.host, &self.token, "POST", path, body)
    }

    fn shut(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn request(host: &str, token: &str, method: &str, path: &str, body: &str) -> String {
    let origin = format!("http://{host}");
    let mut stream = TcpStream::connect(host).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Asend-Token: {token}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

#[test]
fn http_connection_limit_request_limit_body_limit_and_timeout() {
    let dir = temp_dir("arc07-http-limits");
    let desktop = Desktop::start(&dir);
    // Hold connection permits with idle connections (no request sent).
    let mut idle = Vec::new();
    for _ in 0..32 {
        idle.push(TcpStream::connect(&desktop.host).unwrap());
    }
    thread::sleep(Duration::from_millis(100));
    let over_connection = {
        let mut stream = TcpStream::connect(&desktop.host).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let _ = write!(
            stream,
            "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            desktop.host
        );
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response
    };
    assert!(
        over_connection.contains("503") || over_connection.is_empty(),
        "over_connection={over_connection:?}"
    );
    assert!(
        !over_connection.contains("200 OK"),
        "over_connection={over_connection:?}"
    );
    drop(idle);
    thread::sleep(Duration::from_millis(150));

    let started = Instant::now();
    let mut slow = TcpStream::connect(&desktop.host).unwrap();
    slow.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    slow.write_all(b"GET / HTTP/1.1\r\nHost: ").unwrap();
    let mut slow_response = String::new();
    let _ = slow.read_to_string(&mut slow_response);
    let elapsed = started.elapsed();
    assert!(
        slow_response.contains("408") || slow_response.contains("REQUEST_TIMEOUT"),
        "slow_response={slow_response:?}"
    );
    assert!(
        elapsed >= Duration::from_millis(1500) && elapsed < Duration::from_secs(4),
        "elapsed={elapsed:?}"
    );

    let too_large = request(
        &desktop.host,
        &desktop.token,
        "PUT",
        "/api/v1/preferences",
        &"x".repeat(20_000),
    );
    assert!(
        too_large.contains("413") && too_large.contains("PAYLOAD_TOO_LARGE"),
        "too_large={too_large}"
    );
    thread::sleep(Duration::from_millis(100));

    // 16 long-running nearby scans occupy all request slots; the next request is rejected.
    let host = Arc::new(desktop.host.clone());
    let token = Arc::new(desktop.token.clone());
    let mut slow_requests = Vec::new();
    for _ in 0..16 {
        let host = Arc::clone(&host);
        let token = Arc::clone(&token);
        slow_requests.push(thread::spawn(move || {
            request(
                &host,
                &token,
                "POST",
                "/api/v1/nearby/scan",
                r#"{"target":"127.0.0.1:9"}"#,
            )
        }));
    }
    thread::sleep(Duration::from_millis(250));
    let busy = request(&desktop.host, &desktop.token, "GET", "/api/v1/runtime", "");
    assert!(
        busy.contains("503") && busy.contains("SERVER_BUSY"),
        "busy={busy}"
    );
    for task in slow_requests {
        let response = task.join().unwrap();
        assert!(response.contains("200 OK"), "response={response}");
    }
    desktop.shut();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn concurrent_runtime_start_has_one_winner_and_runtime_stop_is_clean() {
    let dir = temp_dir("arc07-runtime-conflict");
    let desktop = Desktop::start(&dir);
    let host = Arc::new(desktop.host.clone());
    let token = Arc::new(desktop.token.clone());
    let body = serde_json::json!({
        "listen": "127.0.0.1:0",
        "domain": "aa".repeat(16),
        "peer": "bb".repeat(16),
    })
    .to_string();
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let host = Arc::clone(&host);
            let token = Arc::clone(&token);
            let body = body.clone();
            thread::spawn(move || request(&host, &token, "POST", "/api/v1/runtime/start", &body))
        })
        .collect();
    let responses: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        responses.iter().filter(|r| r.contains("200 OK")).count(),
        1,
        "responses={responses:?}"
    );
    assert_eq!(
        responses
            .iter()
            .filter(|r| r.contains("409")
                && (r.contains("RUNTIME_RUNNING") || r.contains("RUNTIME_STARTING")))
            .count(),
        1,
        "responses={responses:?}"
    );
    let stopped = desktop.post("/api/v1/runtime/stop", "{}");
    assert!(stopped.contains("200 OK"), "stopped={stopped}");
    desktop.shut();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn shutdown_drops_listener_drains_with_force_timeout_and_releases_port() {
    let dir = temp_dir("arc07-shutdown");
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
    let host = ready
        .trim()
        .strip_prefix("asend-desktop listening addr=http://")
        .unwrap()
        .to_string();
    let mut slow = TcpStream::connect(&host).unwrap();
    slow.write_all(b"GET / HTTP/1.1\r\nHost: ").unwrap();
    thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let output = child.wait_with_output().unwrap();
    let elapsed = started.elapsed();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        elapsed < Duration::from_secs(3),
        "forced drain should stop promptly, elapsed={elapsed:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("HTTP drain timed out"), "stderr={stderr}");
    let probe = std::net::TcpListener::bind(&host);
    assert!(probe.is_ok(), "port not released: {probe:?}");
    drop(probe);
    drop(slow);
    std::fs::remove_dir_all(&dir).unwrap();
}
