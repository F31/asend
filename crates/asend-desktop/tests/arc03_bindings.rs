use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_kernel::{BindingState, BindingStore};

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
    url: String,
    host: String,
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
        Self { child, url, host }
    }

    fn send(&self, method: &str, path: &str, headers: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {}\r\n{headers}Connection: close\r\n\r\n{body}",
            self.host
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn token(&self) -> String {
        let index = self.send("GET", "/", "", "");
        let marker = "name=\"asend-token\" content=\"";
        let start = index.find(marker).unwrap() + marker.len();
        let end = index[start..].find('"').unwrap() + start;
        index[start..end].to_string()
    }

    fn get(&self, token: &str, path: &str) -> String {
        self.send("GET", path, &format!("X-Asend-Token: {token}\r\n"), "")
    }

    fn post(&self, token: &str, path: &str, body: &str) -> String {
        self.send(
            "POST",
            path,
            &format!(
                "X-Asend-Token: {token}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                self.url,
                body.len()
            ),
            body,
        )
    }

    fn shut(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn desktop_runtime_exit_does_not_overwrite_newer_revoke() {
    let dir = temp_dir("arc03-desktop-runtime-exit");
    let desktop = Desktop::start(&dir);
    let token = desktop.token();
    let endpoint = "33".repeat(32);
    let trusted = desktop.post(
        &token,
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": "11".repeat(16),
            "peer": "22".repeat(16),
            "endpoint": endpoint,
        })
        .to_string(),
    );
    assert!(trusted.starts_with("HTTP/1.1 200 OK"), "trusted={trusted}");
    let started = desktop.post(
        &token,
        "/api/v1/runtime/start",
        &serde_json::json!({
            "listen": "127.0.0.1:0",
            "domain": "aa".repeat(16),
            "peer": "bb".repeat(16),
        })
        .to_string(),
    );
    assert!(started.starts_with("HTTP/1.1 200 OK"), "started={started}");

    let revoked = desktop.post(
        &token,
        "/api/v1/runtime/revoke",
        &serde_json::json!({"endpoint": endpoint}).to_string(),
    );
    assert!(revoked.starts_with("HTTP/1.1 200 OK"), "revoked={revoked}");
    let (_, body) = revoked.split_once("\r\n\r\n").unwrap();
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(value["revoked"], 1);

    let stopped = desktop.post(&token, "/api/v1/runtime/stop", "{}");
    assert!(
        !stopped.starts_with("HTTP/1.1 200"),
        "stale runtime commit must be reported, stopped={stopped}"
    );
    let info = desktop.get(&token, "/api/v1/runtime");
    assert!(info.starts_with("HTTP/1.1 200 OK"), "info={info}");
    let (_, info_body) = info.split_once("\r\n\r\n").unwrap();
    let info_value: serde_json::Value = serde_json::from_str(info_body).unwrap();
    assert_eq!(info_value["running"], false);
    assert!(info_value["last_error"].is_string(), "info={info_value}");
    desktop.shut();

    let repo = JsonBindingRepository::from_path(&dir.join("bindings.json"));
    let loaded = repo.load().unwrap();
    assert!(loaded.store.revoked().contains(&[0x33; 32]));
    assert_eq!(
        loaded.store.state([0x33; 32], SystemTime::now()),
        None::<BindingState>
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_revoke_reports_persistence_failure_without_success() {
    let dir = temp_dir("arc03-desktop-revoke-fail");
    let desktop = Desktop::start(&dir);
    let token = desktop.token();
    let endpoint = "44".repeat(32);
    let trusted = desktop.post(
        &token,
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": "11".repeat(16),
            "peer": "22".repeat(16),
            "endpoint": endpoint,
        })
        .to_string(),
    );
    assert!(trusted.starts_with("HTTP/1.1 200 OK"), "trusted={trusted}");
    let path = dir.join("bindings.json");
    let before = std::fs::read(&path).unwrap();
    let original_permissions = std::fs::metadata(&path).unwrap().permissions();
    let mut permissions = original_permissions.clone();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    let revoked = desktop.post(
        &token,
        "/api/v1/runtime/revoke",
        &serde_json::json!({"endpoint": endpoint}).to_string(),
    );
    assert!(
        !revoked.starts_with("HTTP/1.1 200"),
        "failed revoke must not report success: {revoked}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::set_permissions(&path, original_permissions).unwrap();
    desktop.shut();
    let loaded = JsonBindingRepository::from_path(&path).load().unwrap();
    assert!(loaded.store.revoked().is_empty());
    assert_eq!(
        loaded.store.state([0x44; 32], SystemTime::now()),
        Some(BindingState::Active)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_and_other_adapter_share_versioned_bindings_sequentially() {
    let dir = temp_dir("arc03-desktop-sequential");
    let path = dir.join("bindings.json");
    let endpoint = [0x55; 32];
    let now = SystemTime::now();
    let mut store = BindingStore::new();
    store
        .register_pending(
            [0x31; 16],
            [0x32; 16],
            endpoint,
            now,
            now + Duration::from_secs(300),
        )
        .unwrap();
    store.activate_after_agree(endpoint, now, true).unwrap();
    let repo = JsonBindingRepository::from_path(&path);
    repo.save(repo.load().unwrap().revision, &store).unwrap();

    let desktop = Desktop::start(&dir);
    let token = desktop.token();
    let initial = desktop.get(&token, "/api/v1/runtime");
    let (_, body) = initial.split_once("\r\n\r\n").unwrap();
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(value["bindings"]["trusted"], 1);
    let revoked = desktop.post(
        &token,
        "/api/v1/runtime/revoke",
        &serde_json::json!({"endpoint": "55".repeat(32)}).to_string(),
    );
    assert!(revoked.starts_with("HTTP/1.1 200 OK"), "revoked={revoked}");
    desktop.shut();

    let reloaded = JsonBindingRepository::from_path(&path).load().unwrap();
    assert!(reloaded.store.revoked().contains(&endpoint));
    assert_eq!(
        reloaded.store.state(endpoint, SystemTime::now()),
        None::<BindingState>
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_rejects_corrupt_bindings_without_overwriting() {
    let dir = temp_dir("arc03-desktop-corrupt");
    let path = dir.join("bindings.json");
    std::fs::write(&path, b"{broken").unwrap();
    let before = std::fs::read(&path).unwrap();
    let desktop = Desktop::start(&dir);
    let token = desktop.token();
    let trusted = desktop.post(
        &token,
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": "11".repeat(16),
            "peer": "22".repeat(16),
            "endpoint": "33".repeat(32),
        })
        .to_string(),
    );
    assert!(trusted.starts_with("HTTP/1.1 500"), "trusted={trusted}");
    assert!(trusted.contains("CORRUPT_BINDINGS"), "trusted={trusted}");
    desktop.shut();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn desktop_runtime_binding_counts_exclude_expired_pending_entries() {
    let dir = temp_dir("host33-desktop-expired-pending");
    let path = dir.join("bindings.json");
    let now = SystemTime::now();
    let past = now - Duration::from_secs(600);
    let mut store = BindingStore::new();
    store
        .register_pending(
            [0x11; 16],
            [0x22; 16],
            [0x55; 32],
            past,
            past + Duration::from_secs(300),
        )
        .unwrap();
    let repo = JsonBindingRepository::from_path(&path);
    let revision = repo.load().unwrap().revision;
    repo.save(revision, &store).unwrap();

    let desktop = Desktop::start(&dir);
    let token = desktop.token();
    let info = desktop.get(&token, "/api/v1/runtime");
    assert!(info.starts_with("HTTP/1.1 200 OK"), "info={info}");
    let (_, info_body) = info.split_once("\r\n\r\n").unwrap();
    let info_value: serde_json::Value = serde_json::from_str(info_body).unwrap();
    assert_eq!(info_value["bindings"]["trusted"], 0);

    let trusted = desktop.post(
        &token,
        "/api/v1/runtime/trust",
        &serde_json::json!({
            "domain": "51".repeat(16),
            "peer": "52".repeat(16),
            "endpoint": "44".repeat(32),
        })
        .to_string(),
    );
    assert!(trusted.starts_with("HTTP/1.1 200 OK"), "trusted={trusted}");
    let (_, trusted_body) = trusted.split_once("\r\n\r\n").unwrap();
    let trusted_value: serde_json::Value = serde_json::from_str(trusted_body).unwrap();
    assert_eq!(trusted_value["trusted"], 1);

    let revoked = desktop.post(
        &token,
        "/api/v1/runtime/revoke",
        &serde_json::json!({"endpoint": "44".repeat(32)}).to_string(),
    );
    assert!(revoked.starts_with("HTTP/1.1 200 OK"), "revoked={revoked}");
    let (_, revoked_body) = revoked.split_once("\r\n\r\n").unwrap();
    let revoked_value: serde_json::Value = serde_json::from_str(revoked_body).unwrap();
    assert_eq!(revoked_value["trusted"], 0);
    desktop.shut();
    std::fs::remove_dir_all(&dir).unwrap();
}
