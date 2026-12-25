use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asend_core::operations::OperationRepository;
use asend_kernel::Subject;
use asend_kernel::{BeginOutcome, NewOperation, OperationState};
use asend_kernel::{FileManifest, ManifestEntry, TransferKey};
use asend_store_sqlite::FileManager;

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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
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

    fn get(&self, path: &str) -> String {
        request(&self.host, &self.token, "GET", path, "")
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

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn response_json(response: &str) -> serde_json::Value {
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

fn slow_closing_listener(delay: Duration) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            thread::sleep(delay);
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    });
    (addr, handle)
}

#[test]
fn desktop_operations_are_persisted_recovered_and_conflict_safe() {
    let base = temp_dir("arc04-operations");
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    let source_dir = base.join("source");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    std::fs::create_dir_all(&source_dir).unwrap();

    // Precreate a WRITING transfer so file pause can interleave with a file send.
    let paused_manifest = FileManifest::build(
        [0x51; 16],
        65_536,
        vec![ManifestEntry::new(1, "paused.bin", 4, 1).unwrap()],
    )
    .unwrap();
    let paused_key = TransferKey::new(
        Subject::new([0x52; 16], [0x53; 16]),
        Subject::new([0x54; 16], [0x55; 16]),
        [0x56; 32],
        [0x51; 16],
    );
    {
        let manager = FileManager::open(&dir_a.join("files.sqlite"), &dir_a.join("files")).unwrap();
        manager
            .create_offer(&paused_key, &paused_manifest, now_ms())
            .unwrap();
        manager.accept(&paused_key, now_ms()).unwrap();
        manager.open_data(&paused_key).unwrap();
    }

    let desktop_a = Desktop::start(&dir_a);
    let desktop_b = Desktop::start(&dir_b);
    let domain_a = "11".repeat(16);
    let peer_a = "12".repeat(16);
    let domain_b = "21".repeat(16);
    let peer_b = "22".repeat(16);
    let invite_a = response_json(&desktop_a.post(
        "/api/v1/connect/invite",
        &serde_json::json!({"domain": domain_a, "peer": peer_a}).to_string(),
    ));
    let endpoint_a = invite_a["endpoint_id"].as_str().unwrap().to_string();
    let invite_b = response_json(&desktop_b.post(
        "/api/v1/connect/invite",
        &serde_json::json!({"domain": domain_b, "peer": peer_b}).to_string(),
    ));
    let endpoint_b = invite_b["endpoint_id"].as_str().unwrap().to_string();
    assert!(desktop_a
        .post(
            "/api/v1/runtime/trust",
            &serde_json::json!({
                "domain": domain_b, "peer": peer_b, "endpoint": endpoint_b
            })
            .to_string(),
        )
        .starts_with("HTTP/1.1 200 OK"));
    assert!(desktop_b
        .post(
            "/api/v1/runtime/trust",
            &serde_json::json!({
                "domain": domain_a, "peer": peer_a, "endpoint": endpoint_a
            })
            .to_string(),
        )
        .starts_with("HTTP/1.1 200 OK"));
    assert!(desktop_a
        .post(
            "/api/v1/runtime/start",
            &serde_json::json!({"listen":"127.0.0.1:0","domain":domain_a,"peer":peer_a})
                .to_string(),
        )
        .starts_with("HTTP/1.1 200 OK"));
    let start_b = desktop_b.post(
        "/api/v1/runtime/start",
        &serde_json::json!({"listen":"127.0.0.1:0","domain":domain_b,"peer":peer_b}).to_string(),
    );
    assert!(start_b.starts_with("HTTP/1.1 200 OK"), "start_b={start_b}");
    let start_b_value = response_json(&start_b);
    let addr_b = start_b_value["listen_addr"].as_str().unwrap().to_string();
    let data_addr_b = start_b_value["data_listen_addr"]
        .as_str()
        .unwrap()
        .to_string();
    let create_conversation = desktop_a.post(
        "/api/v1/conversations",
        &serde_json::json!({
            "operation_id": "arc04-conv",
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
        "conversation={create_conversation}"
    );
    let conversation_id = response_json(&create_conversation)["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Same operation concurrently through a delayed proxy: only one request runs,
    // the other reports in-progress, and the receiver saves exactly one delivery.
    let (before_receiver, _) = {
        let response = desktop_b.get("/api/v1/snapshot");
        (
            response_json(&response)["counts"]["deliveries"]
                .as_u64()
                .unwrap(),
            (),
        )
    };
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_addr = proxy.local_addr().unwrap().to_string();
    let upstream = addr_b.clone();
    let proxy_thread = thread::spawn(move || {
        if let Ok((client, _)) = proxy.accept() {
            thread::sleep(Duration::from_millis(500));
            if let Ok(upstream_stream) = TcpStream::connect(&upstream) {
                let _ = client.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = upstream_stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut client_read = client.try_clone().unwrap();
                let mut upstream_write = upstream_stream.try_clone().unwrap();
                let forward = thread::spawn(move || {
                    let mut buffer = [0u8; 4096];
                    loop {
                        match client_read.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => {
                                if upstream_write.write_all(&buffer[..read]).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
                let mut upstream_read = upstream_stream;
                let mut client_write = client;
                let mut buffer = [0u8; 4096];
                loop {
                    match upstream_read.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            if client_write.write_all(&buffer[..read]).is_err() {
                                break;
                            }
                        }
                    }
                }
                let _ = forward.join();
            }
        }
    });
    let concurrent_body = serde_json::json!({
        "operation_id": "arc04-concurrent-send",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": proxy_addr,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "arc04-concurrent-delivery",
    })
    .to_string();
    let host_a = desktop_a.host.clone();
    let token_a = desktop_a.token.clone();
    let first_body = concurrent_body.clone();
    let first = thread::spawn(move || {
        request(
            &host_a,
            &token_a,
            "POST",
            "/api/v1/messages/send",
            &first_body,
        )
    });
    thread::sleep(Duration::from_millis(100));
    let second_started = Instant::now();
    let second = desktop_a.post("/api/v1/messages/send", &concurrent_body);
    let second_elapsed = second_started.elapsed();
    assert!(
        second.starts_with("HTTP/1.1 409") && second.contains("OPERATION_IN_PROGRESS"),
        "second={second}"
    );
    assert!(
        second_elapsed < Duration::from_millis(300),
        "second_elapsed={second_elapsed:?}"
    );
    let first_response = first.join().unwrap();
    assert!(
        first_response.starts_with("HTTP/1.1 200 OK"),
        "first={first_response}"
    );
    proxy_thread.join().unwrap();
    let concurrent_value = response_json(&first_response);
    let concurrent_message_id = concurrent_value["message_id"].as_str().unwrap().to_string();
    thread::sleep(Duration::from_millis(150));
    let after_receiver = response_json(&desktop_b.get("/api/v1/snapshot"));
    assert_eq!(
        after_receiver["counts"]["deliveries"].as_u64().unwrap(),
        before_receiver + 1
    );
    assert!(after_receiver["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|delivery| delivery["message"] == concurrent_message_id));

    // A slow send must not hold a global lock while another send completes.
    let (slow_addr, slow_thread) = slow_closing_listener(Duration::from_millis(800));
    let slow_done = Arc::new(AtomicBool::new(false));
    let slow_done_thread = Arc::clone(&slow_done);
    let slow_body = serde_json::json!({
        "operation_id": "arc04-slow-send",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": slow_addr.to_string(),
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "arc04-slow-send",
    })
    .to_string();
    let slow_host = desktop_a.host.clone();
    let slow_token = desktop_a.token.clone();
    let slow = thread::spawn(move || {
        let response = request(
            &slow_host,
            &slow_token,
            "POST",
            "/api/v1/messages/send",
            &slow_body,
        );
        slow_done_thread.store(true, Ordering::SeqCst);
        response
    });
    thread::sleep(Duration::from_millis(100));
    let fast_body = serde_json::json!({
        "operation_id": "arc04-fast-during-slow",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "delivery": 3,
        "text": "arc04-fast-during-slow",
    })
    .to_string();
    let fast_started = Instant::now();
    let fast = desktop_a.post("/api/v1/messages/send", &fast_body);
    let fast_elapsed = fast_started.elapsed();
    assert!(fast.starts_with("HTTP/1.1 200 OK"), "fast={fast}");
    assert!(
        fast_elapsed < Duration::from_millis(400),
        "fast_elapsed={fast_elapsed:?}"
    );
    assert!(
        !slow_done.load(Ordering::SeqCst),
        "slow send should still be waiting while fast send completed"
    );
    let slow_response = slow.join().unwrap();
    assert!(
        slow_response.starts_with("HTTP/1.1 409"),
        "slow={slow_response}"
    );
    slow_thread.join().unwrap();

    // File send A and pause B interleave without losing either operation record.
    let interleave_source = source_dir.join("interleave.txt");
    std::fs::write(&interleave_source, b"interleave-content").unwrap();
    let (interleave_addr, interleave_listener) = slow_closing_listener(Duration::from_millis(800));
    let interleave_body = serde_json::json!({
        "operation_id": "arc04-file-send-interleave",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": interleave_addr.to_string(),
        "data_addr": interleave_addr.to_string(),
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "path": interleave_source.to_str().unwrap(),
    })
    .to_string();
    let interleave_host = desktop_a.host.clone();
    let interleave_token = desktop_a.token.clone();
    let interleave_send = thread::spawn(move || {
        request(
            &interleave_host,
            &interleave_token,
            "POST",
            "/api/v1/files/send",
            &interleave_body,
        )
    });
    let operations_path = dir_a.join("desktop-operations.json");
    let operations_repo = OperationRepository::from_path(&operations_path);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Ok(Some(record)) = operations_repo.get("arc04-file-send-interleave") {
            assert!(matches!(
                record.state,
                OperationState::Prepared | OperationState::Running
            ));
            break;
        }
        assert!(
            Instant::now() < deadline,
            "file send operation not persisted before network"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let pause_started = Instant::now();
    let paused = desktop_a.post(
        "/api/v1/files/pause",
        &serde_json::json!({
            "operation_id": "arc04-file-pause-interleave",
            "transfer_id": "51".repeat(16),
        })
        .to_string(),
    );
    assert!(paused.starts_with("HTTP/1.1 200 OK"), "paused={paused}");
    assert!(pause_started.elapsed() < Duration::from_millis(300));
    let interleave_response = interleave_send.join().unwrap();
    assert!(
        interleave_response.starts_with("HTTP/1.1 409"),
        "interleave_response={interleave_response}"
    );
    interleave_listener.join().unwrap();
    let stored = operations_repo.load().unwrap();
    let pause_record = stored
        .operations
        .get("arc04-file-pause-interleave")
        .unwrap();
    assert_eq!(pause_record.state, OperationState::Saved);
    let send_record = stored.operations.get("arc04-file-send-interleave").unwrap();
    assert!(matches!(
        send_record.state,
        OperationState::Failed | OperationState::Unknown
    ));
    assert_eq!(send_record.stable_id.len(), 32);

    // Remote file save succeeds but local files.sqlite commit fails: operation is
    // Unknown with remote evidence, retry recovers same transfer without resending.
    let commit_source = source_dir.join("commit-fail.txt");
    std::fs::write(&commit_source, b"commit-fail-content").unwrap();
    let files_db = dir_a.join("files.sqlite");
    let files_backup = dir_a.join("files.sqlite.arc04-backup");
    std::fs::rename(&files_db, &files_backup).unwrap();
    std::fs::create_dir(&files_db).unwrap();
    let commit_body = serde_json::json!({
        "operation_id": "arc04-file-commit-fail",
        "local_domain": domain_a,
        "local_peer": peer_a,
        "conversation_id": conversation_id,
        "addr": addr_b,
        "data_addr": data_addr_b,
        "target_domain": domain_b,
        "target_peer": peer_b,
        "target_endpoint": endpoint_b,
        "path": commit_source.to_str().unwrap(),
    })
    .to_string();
    let commit_failed = desktop_a.post("/api/v1/files/send", &commit_body);
    assert!(
        commit_failed.starts_with("HTTP/1.1 409") && commit_failed.contains("FILE_COMMIT_UNKNOWN"),
        "commit_failed={commit_failed}"
    );
    let unknown_record = operations_repo
        .get("arc04-file-commit-fail")
        .unwrap()
        .unwrap();
    assert_eq!(unknown_record.state, OperationState::Unknown);
    assert_eq!(unknown_record.remote_evidence["saved"], true);
    let stable_transfer_id = unknown_record.stable_id.clone();
    let files_before_retry = response_json(&desktop_b.get("/api/v1/files"));
    std::fs::remove_dir(&files_db).unwrap();
    std::fs::rename(&files_backup, &files_db).unwrap();
    let retried = desktop_a.post("/api/v1/files/send", &commit_body);
    assert!(retried.starts_with("HTTP/1.1 200 OK"), "retried={retried}");
    let retried_value = response_json(&retried);
    assert_eq!(retried_value["transfer_id"], stable_transfer_id);
    assert_eq!(retried_value["state"], "SAVED");
    assert_eq!(
        response_json(&desktop_b.get("/api/v1/files"))["items"]
            .as_array()
            .unwrap()
            .len(),
        files_before_retry["items"].as_array().unwrap().len()
    );
    let recovered = operations_repo
        .get("arc04-file-commit-fail")
        .unwrap()
        .unwrap();
    assert_eq!(recovered.state, OperationState::Saved);

    // Both named operation files are unified and old per-domain files are not created.
    assert!(dir_a.join("desktop-operations.json").exists());
    assert!(!dir_a.join("desktop-files.json").exists());
    assert!(!dir_a.join("desktop-send.json").exists());
    assert!(!dir_a.join("desktop-group.json").exists());
    desktop_a.shut();
    desktop_b.shut();
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn desktop_startup_recovers_running_file_operation_and_rejects_corrupt_or_legacy_state() {
    let dir = temp_dir("arc04-startup-recovery");
    let transfer_id = [0x61; 16];
    let manifest = FileManifest::build(
        transfer_id,
        65_536,
        vec![ManifestEntry::new(1, "recovered.txt", 5, 1).unwrap()],
    )
    .unwrap();
    let key = TransferKey::new(
        Subject::new([0x62; 16], [0x63; 16]),
        Subject::new([0x64; 16], [0x65; 16]),
        [0x66; 32],
        transfer_id,
    );
    {
        let manager = FileManager::open(&dir.join("files.sqlite"), &dir.join("files")).unwrap();
        manager
            .record_outgoing_saved(&key, &manifest, [0x67; 32], now_ms(), Some([0x68; 16]))
            .unwrap();
    }
    let repo = OperationRepository::from_path(&dir.join("desktop-operations.json"));
    for (id, stable_id) in [
        ("arc04-recover-saved", "61".repeat(16)),
        ("arc04-recover-unknown", "69".repeat(16)),
        ("arc04-recover-remote-evidence", "6a".repeat(16)),
    ] {
        let BeginOutcome::Created(record) = repo
            .begin(NewOperation {
                operation_id: id.to_string(),
                kind: "file_send".to_string(),
                request_hash: format!("{:064x}", id.len()),
                target: serde_json::json!({
                    "local_domain": "62".repeat(16),
                    "local_peer": "63".repeat(16),
                    "conversation_id": "68".repeat(16),
                    "target_domain": "64".repeat(16),
                    "target_peer": "65".repeat(16),
                    "target_endpoint": "66".repeat(32),
                    "file_name": "recovered.txt",
                    "file_size": 5,
                }),
                stable_id,
                updated_ms: now_ms(),
            })
            .unwrap()
        else {
            panic!("expected created");
        };
        let running = repo
            .update(id, record.version, |record| {
                record.state = OperationState::Running;
            })
            .unwrap();
        if id == "arc04-recover-remote-evidence" {
            repo.update(id, running.version, |record| {
                record.remote_evidence = serde_json::json!({
                    "saved": true,
                    "digest": "6b".repeat(32),
                    "epoch": 1,
                });
            })
            .unwrap();
        }
    }
    let desktop = Desktop::start(&dir);
    desktop.shut();

    let recovered = repo.load().unwrap();
    let saved = &recovered.operations["arc04-recover-saved"];
    assert_eq!(saved.state, OperationState::Saved);
    assert_eq!(saved.remote_evidence["digest"], "67".repeat(32));
    assert_eq!(saved.result["transfer_id"], "61".repeat(16));
    let unknown = &recovered.operations["arc04-recover-unknown"];
    assert_eq!(unknown.state, OperationState::Unknown);
    let remote_evidence = &recovered.operations["arc04-recover-remote-evidence"];
    assert_eq!(remote_evidence.state, OperationState::Saved);
    assert_eq!(remote_evidence.result["state"], "SAVED");
    let transfers = FileManager::sanitized_transfers(&dir.join("files.sqlite")).unwrap();
    assert!(transfers.iter().any(|transfer| {
        hex_bytes(&transfer.transfer_id) == "6a".repeat(16)
            && transfer.saved_evidence
            && transfer.final_digest == Some([0x6b; 32])
    }));

    // A corrupt new-format operations file is rejected at startup without rewrite.
    let corrupt_dir = temp_dir("arc04-corrupt-startup");
    let corrupt_path = corrupt_dir.join("desktop-operations.json");
    std::fs::write(&corrupt_path, b"{broken").unwrap();
    let before = std::fs::read(&corrupt_path).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("serve")
        .arg("--data-dir")
        .arg(&corrupt_dir)
        .arg("--bind")
        .arg("127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut exited = None;
    for _ in 0..100 {
        if let Some(status) = child.try_wait().unwrap() {
            exited = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    if exited.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("desktop should reject corrupt operations file at startup");
    }
    assert_eq!(exited.unwrap().code(), Some(1));
    assert_eq!(std::fs::read(&corrupt_path).unwrap(), before);

    // Old per-domain operation files must be explicitly rejected, not ignored.
    let legacy_dir = temp_dir("arc04-legacy-startup");
    std::fs::write(
        legacy_dir.join("desktop-send.json"),
        br#"{"format_version":1,"storage_revision":1,"operations":{}}"#,
    )
    .unwrap();
    let legacy_before = std::fs::read(legacy_dir.join("desktop-send.json")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
        .arg("serve")
        .arg("--data-dir")
        .arg(&legacy_dir)
        .arg("--bind")
        .arg("127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut exited = None;
    for _ in 0..100 {
        if let Some(status) = child.try_wait().unwrap() {
            exited = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    if exited.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("desktop should reject legacy operations file at startup");
    }
    assert_eq!(exited.unwrap().code(), Some(1));
    assert_eq!(
        std::fs::read(legacy_dir.join("desktop-send.json")).unwrap(),
        legacy_before
    );
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&corrupt_dir).unwrap();
    std::fs::remove_dir_all(&legacy_dir).unwrap();
}
