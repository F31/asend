#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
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

#[test]
fn node_revoke_persists_before_ready_and_survives_restart() {
    let dir = temp_dir("arc03-cli-revoke");
    let path = dir.join("bindings.json");
    let endpoint = [0x33; 32];
    let now = SystemTime::now();
    let mut store = BindingStore::new();
    store
        .register_pending(
            [0x11; 16],
            [0x22; 16],
            endpoint,
            now,
            now + Duration::from_secs(300),
        )
        .unwrap();
    store.activate_after_agree(endpoint, now, true).unwrap();
    let repo = JsonBindingRepository::from_path(&path);
    let revision = repo.save(repo.load().unwrap().revision, &store).unwrap();

    let mut node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg("61".repeat(16))
        .arg("--peer")
        .arg("62".repeat(16))
        .arg("--revoke")
        .arg("33".repeat(32))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(node.stdout.take().unwrap());
    let mut ready = String::new();
    reader.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("asend-node ready"), "ready={ready:?}");
    assert!(ready.contains("accept=on trusted=0"), "ready={ready:?}");

    // The revocation must already be durable while the node is still serving.
    let persisted = repo.load().unwrap();
    assert!(persisted.revision > revision);
    assert!(persisted.store.revoked().contains(&endpoint));
    assert_eq!(persisted.store.state(endpoint, SystemTime::now()), None);

    let status = Command::new("kill")
        .args(["-TERM", &node.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(node.wait().unwrap().code(), Some(143));
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");

    let reloaded = repo.load().unwrap();
    assert!(reloaded.store.revoked().contains(&endpoint));
    assert_eq!(
        reloaded.store.state(endpoint, SystemTime::now()),
        None::<BindingState>
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_send_fails_closed_on_corrupt_bindings_without_overwriting() {
    let dir = temp_dir("arc03-cli-corrupt-send");
    let path = dir.join("bindings.json");
    std::fs::write(&path, b"{broken").unwrap();
    let before = std::fs::read(&path).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--addr")
        .arg("127.0.0.1:1")
        .arg("--domain")
        .arg("61".repeat(16))
        .arg("--peer")
        .arg("62".repeat(16))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            "11".repeat(16),
            "22".repeat(16),
            "33".repeat(32)
        ))
        .arg("--to-domain")
        .arg("11".repeat(16))
        .arg("--to-peer")
        .arg("22".repeat(16))
        .arg("--text")
        .arg("hello")
        .arg("--retries")
        .arg("0")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("asend-send bindings failed"),
        "stderr={stderr}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn node_ready_trusted_count_excludes_expired_pending_binding() {
    let dir = temp_dir("host33-cli-expired-pending");
    let path = dir.join("bindings.json");
    let endpoint = [0x55; 32];
    let now = SystemTime::now();
    let past = now - Duration::from_secs(600);
    let mut store = BindingStore::new();
    store
        .register_pending(
            [0x11; 16],
            [0x22; 16],
            endpoint,
            past,
            past + Duration::from_secs(300),
        )
        .unwrap();
    let repo = JsonBindingRepository::from_path(&path);
    repo.save(0, &store).unwrap();

    let mut node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg("61".repeat(16))
        .arg("--peer")
        .arg("62".repeat(16))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(node.stdout.take().unwrap());
    let mut ready = String::new();
    reader.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("asend-node ready"), "ready={ready:?}");
    assert!(ready.contains("accept=on trusted=0"), "ready={ready:?}");
    let status = Command::new("kill")
        .args(["-TERM", &node.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let _ = node.wait().unwrap();
    let persisted = repo.load().unwrap();
    let entries = persisted.store.entries(now);
    assert_eq!(entries.len(), 1);
    assert!(entries[0].expired);
    assert_eq!(persisted.store.len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
