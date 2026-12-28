use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;

use asend_core::identity::load_or_generate_in_dir;
use asend_kernel::{BindingState, BindingStore};
use asend_store_sqlite::FileManager;

fn uniq(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-file-cli-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hex16(tag: u8) -> String {
    format!("{tag:02x}").repeat(16)
}

#[test]
fn send_file_and_receive_file_transfer_loopback_with_saved_evidence() {
    let base = uniq("loopback");
    let sender_dir = base.join("sender");
    let receiver_dir = base.join("receiver");
    std::fs::create_dir_all(&sender_dir).unwrap();
    std::fs::create_dir_all(&receiver_dir).unwrap();
    let sender_identity = load_or_generate_in_dir(&sender_dir).unwrap();
    let receiver_identity = load_or_generate_in_dir(&receiver_dir).unwrap();
    let sender_domain = hex16(0x11);
    let sender_peer = hex16(0x12);
    let receiver_domain = hex16(0x21);
    let receiver_peer = hex16(0x22);
    let source_dir = base.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let content: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    let source_file = source_dir.join("hello.bin");
    std::fs::write(&source_file, &content).unwrap();

    let mut receiver = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            receiver_dir.to_str().unwrap(),
            "--control-listen",
            "127.0.0.1:0",
            "--data-listen",
            "127.0.0.1:0",
            "--domain",
            &receiver_domain,
            "--peer",
            &receiver_peer,
            "--trust",
            &format!(
                "{sender_domain}:{sender_peer}:{}",
                hex(&sender_identity.endpoint_id())
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut receiver_out = BufReader::new(receiver.stdout.take().unwrap());
    let mut ready = String::new();
    receiver_out.read_line(&mut ready).unwrap();
    assert!(
        ready.starts_with("asend-receive-file ready "),
        "ready={ready:?}"
    );
    let control_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("control_addr="))
        .unwrap()
        .to_string();
    let data_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("data_addr="))
        .unwrap()
        .to_string();

    let sender = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "send-file",
            "--data-dir",
            sender_dir.to_str().unwrap(),
            "--addr",
            &control_addr,
            "--data-addr",
            &data_addr,
            "--domain",
            &sender_domain,
            "--peer",
            &sender_peer,
            "--trust",
            &format!(
                "{receiver_domain}:{receiver_peer}:{}",
                hex(&receiver_identity.endpoint_id())
            ),
            "--file",
            source_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sender.status.success(),
        "sender stderr={}",
        String::from_utf8_lossy(&sender.stderr)
    );
    let sender_stdout = String::from_utf8_lossy(&sender.stdout);
    assert!(
        sender_stdout.contains("asend-send-file saved transfer_id="),
        "stdout={sender_stdout}"
    );
    let transfer_id = sender_stdout
        .split_whitespace()
        .find_map(|part| part.strip_prefix("transfer_id="))
        .unwrap()
        .to_string();

    let receiver_status = receiver.wait().unwrap();
    assert!(
        receiver_status.success(),
        "receiver status={receiver_status:?}"
    );
    let mut receiver_rest = String::new();
    receiver_out.read_to_string(&mut receiver_rest).unwrap();
    assert!(
        receiver_rest.contains(&format!("transfer_id={transfer_id}")),
        "receiver stdout={receiver_rest}"
    );
    let saved = receiver_dir.join("files").join("output").join("hello.bin");
    assert_eq!(std::fs::read(&saved).unwrap(), content);
    let summaries = FileManager::sanitized_transfers(&receiver_dir.join("files.sqlite")).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].state.as_str(), "SAVED");
    assert!(summaries[0].saved_evidence);
    assert!(summaries[0].final_digest_present);
    let sender_bindings = JsonBindingRepository::from_path(&sender_dir.join("bindings.json"))
        .load()
        .unwrap()
        .store;
    assert_eq!(
        sender_bindings.state(receiver_identity.endpoint_id(), SystemTime::now()),
        Some(BindingState::Active)
    );
    let receiver_bindings = JsonBindingRepository::from_path(&receiver_dir.join("bindings.json"))
        .load()
        .unwrap()
        .store;
    assert_eq!(
        receiver_bindings.state(sender_identity.endpoint_id(), SystemTime::now()),
        Some(BindingState::Active)
    );

    let second_file = source_dir.join("second.bin");
    std::fs::write(&second_file, b"remembered-device-second-transfer").unwrap();
    let mut receiver2 = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            receiver_dir.to_str().unwrap(),
            "--control-listen",
            "127.0.0.1:0",
            "--data-listen",
            "127.0.0.1:0",
            "--domain",
            &receiver_domain,
            "--peer",
            &receiver_peer,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut receiver2_out = BufReader::new(receiver2.stdout.take().unwrap());
    let mut ready2 = String::new();
    receiver2_out.read_line(&mut ready2).unwrap();
    assert!(
        ready2.starts_with("asend-receive-file ready "),
        "ready2={ready2:?}"
    );
    let control2 = ready2
        .split_whitespace()
        .find_map(|part| part.strip_prefix("control_addr="))
        .unwrap()
        .to_string();
    let data2 = ready2
        .split_whitespace()
        .find_map(|part| part.strip_prefix("data_addr="))
        .unwrap()
        .to_string();
    let sender2 = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "send-file",
            "--data-dir",
            sender_dir.to_str().unwrap(),
            "--addr",
            &control2,
            "--data-addr",
            &data2,
            "--domain",
            &sender_domain,
            "--peer",
            &sender_peer,
            "--file",
            second_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sender2.status.success(),
        "sender2 stderr={}",
        String::from_utf8_lossy(&sender2.stderr)
    );
    assert!(receiver2.wait().unwrap().success());
    assert_eq!(
        std::fs::read(receiver_dir.join("files").join("output").join("second.bin")).unwrap(),
        b"remembered-device-second-transfer"
    );
    let _ = std::fs::remove_dir_all(base);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn saved_trust_rejects_missing_binding() {
    let base = uniq("missing-trust");
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            base.to_str().unwrap(),
            "--control-listen",
            "127.0.0.1:0",
            "--data-listen",
            "127.0.0.1:0",
            "--domain",
            &hex16(0x21),
            "--peer",
            &hex16(0x22),
            "--trust",
            &format!("{}:{}", hex16(0x11), hex16(0x12)),
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no saved trusted binding"),
        "stderr={stderr}"
    );
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn auto_trust_rejects_multiple_saved_bindings() {
    let base = uniq("multiple-trust");
    let now = SystemTime::now();
    let mut bindings = BindingStore::new();
    for tag in [0x31u8, 0x32u8] {
        let endpoint = [tag; 32];
        bindings
            .register_pending(
                [tag; 16],
                [tag.wrapping_add(1); 16],
                endpoint,
                now,
                now + Duration::from_secs(300),
            )
            .unwrap();
        bindings.activate_after_agree(endpoint, now, true).unwrap();
    }
    JsonBindingRepository::from_path(&base.join("bindings.json"))
        .save(0, &bindings)
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            base.to_str().unwrap(),
            "--control-listen",
            "127.0.0.1:0",
            "--data-listen",
            "127.0.0.1:0",
            "--domain",
            &hex16(0x21),
            "--peer",
            &hex16(0x22),
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("multiple saved trusted bindings"),
        "stderr={stderr}"
    );
    let _ = std::fs::remove_dir_all(base);
}

fn free_consecutive_ports() -> (u16, u16) {
    for _ in 0..200 {
        let first = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = first.local_addr().unwrap().port();
        if port == u16::MAX {
            continue;
        }
        if let Ok(second) = std::net::TcpListener::bind(("127.0.0.1", port + 1)) {
            drop(second);
            drop(first);
            return (port, port + 1);
        }
    }
    panic!("no consecutive ports");
}

#[test]
fn send_file_discovers_receiver_and_uses_explicit_trust() {
    let base = uniq("discover");
    let sender_dir = base.join("sender");
    let receiver_dir = base.join("receiver");
    std::fs::create_dir_all(&sender_dir).unwrap();
    std::fs::create_dir_all(&receiver_dir).unwrap();
    let sender_identity = load_or_generate_in_dir(&sender_dir).unwrap();
    let receiver_identity = load_or_generate_in_dir(&receiver_dir).unwrap();
    let sender_domain = hex16(0x11);
    let sender_peer = hex16(0x12);
    let receiver_domain = hex16(0x21);
    let receiver_peer = hex16(0x22);
    let source_dir = base.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let source_file = source_dir.join("discover.txt");
    std::fs::write(&source_file, b"discovery-file-content").unwrap();
    let (control_port, data_port) = free_consecutive_ports();
    let udp_probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let udp_addr = udp_probe.local_addr().unwrap();
    drop(udp_probe);
    let mut receiver = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            receiver_dir.to_str().unwrap(),
            "--control-listen",
            &format!("127.0.0.1:{control_port}"),
            "--data-listen",
            &format!("127.0.0.1:{data_port}"),
            "--discover",
            &udp_addr.to_string(),
            "--alias",
            "discover-test",
            "--domain",
            &receiver_domain,
            "--peer",
            &receiver_peer,
            "--trust",
            &format!(
                "{sender_domain}:{sender_peer}:{}",
                hex(&sender_identity.endpoint_id())
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut receiver_out = BufReader::new(receiver.stdout.take().unwrap());
    let mut ready = String::new();
    receiver_out.read_line(&mut ready).unwrap();
    assert!(
        ready.starts_with("asend-receive-file ready "),
        "ready={ready:?}"
    );
    let discovered = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(["discover", "--addr", &udp_addr.to_string()])
        .output()
        .unwrap();
    assert!(
        discovered.status.success(),
        "discover stderr={}",
        String::from_utf8_lossy(&discovered.stderr)
    );
    let discovered_stdout = String::from_utf8_lossy(&discovered.stdout);
    assert!(
        discovered_stdout.contains(&format!(
            "nearby addr=127.0.0.1:{control_port} alias=discover-test instance="
        )),
        "discover stdout={discovered_stdout}"
    );
    let sender = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "send-file",
            "--data-dir",
            sender_dir.to_str().unwrap(),
            "--discover",
            &udp_addr.to_string(),
            "--domain",
            &sender_domain,
            "--peer",
            &sender_peer,
            "--trust",
            &format!(
                "{receiver_domain}:{receiver_peer}:{}",
                hex(&receiver_identity.endpoint_id())
            ),
            "--file",
            source_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sender.status.success(),
        "sender stderr={}",
        String::from_utf8_lossy(&sender.stderr)
    );
    assert!(receiver.wait().unwrap().success());
    assert_eq!(
        std::fs::read(
            receiver_dir
                .join("files")
                .join("output")
                .join("discover.txt")
        )
        .unwrap(),
        b"discovery-file-content"
    );
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn send_file_discovery_reports_no_receiver() {
    let base = uniq("discover-missing");
    let sender_dir = base.join("sender");
    std::fs::create_dir_all(&sender_dir).unwrap();
    let source_file = base.join("missing.txt");
    std::fs::write(&source_file, b"no-receiver").unwrap();
    let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let probe_addr = probe.local_addr().unwrap();
    drop(probe);
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "send-file",
            "--data-dir",
            sender_dir.to_str().unwrap(),
            "--discover",
            &probe_addr.to_string(),
            "--domain",
            &hex16(0x11),
            "--peer",
            &hex16(0x12),
            "--trust",
            &format!("{}:{}:{}", hex16(0x21), hex16(0x22), hex(&[0x44; 32])),
            "--file",
            source_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no nearby receiver"), "stderr={stderr}");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn resume_file_send_cli_resumes_seeded_paused_transfer_over_new_connection() {
    use asend_kernel::config::DEFAULT_FILE_BLOCK_BYTES;
    use asend_kernel::{blake3_32, FileManifest, ManifestEntry, TransferKey};
    use asend_store_sqlite::FileManager;

    let base = uniq("resume-cli");
    let sender_dir = base.join("sender");
    let receiver_dir = base.join("receiver");
    std::fs::create_dir_all(&sender_dir).unwrap();
    std::fs::create_dir_all(&receiver_dir).unwrap();
    let sender_identity = load_or_generate_in_dir(&sender_dir).unwrap();
    let receiver_identity = load_or_generate_in_dir(&receiver_dir).unwrap();
    let sender_domain = hex16(0x11);
    let sender_peer = hex16(0x12);
    let receiver_domain = hex16(0x21);
    let receiver_peer = hex16(0x22);
    let transfer_id = [0x5au8; 16];
    let content: Vec<u8> = (0..(DEFAULT_FILE_BLOCK_BYTES as usize * 3 + 123))
        .map(|i| (i % 251) as u8)
        .collect();
    let source_dir = base.join("source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let source_file = source_dir.join("resume.bin");
    std::fs::write(&source_file, &content).unwrap();
    let manifest = FileManifest::build(
        transfer_id,
        DEFAULT_FILE_BLOCK_BYTES,
        vec![ManifestEntry::new(1, "resume.bin", content.len() as u64, 1).unwrap()],
    )
    .unwrap();

    // Seed a deterministic paused partial transfer on the receiver, as if an
    // earlier connection had been interrupted after one full block.
    let receiver_subject = asend_kernel::Subject::new([0x21; 16], [0x22; 16]);
    let sender_subject = asend_kernel::Subject::new([0x11; 16], [0x12; 16]);
    let key = TransferKey::new(
        receiver_subject,
        sender_subject,
        receiver_identity.endpoint_id(),
        transfer_id,
    );
    let manager = FileManager::open(
        &receiver_dir.join("files.sqlite"),
        &receiver_dir.join("files"),
    )
    .unwrap();
    manager.create_offer(&key, &manifest, 1_000).unwrap();
    manager.accept(&key, 1_000).unwrap();
    manager.open_data(&key).unwrap();
    let block = &content[..DEFAULT_FILE_BLOCK_BYTES as usize];
    manager
        .write_block(&key, 1, 0, blake3_32(block), block.to_vec())
        .unwrap();
    let paused = manager.pause_on_disconnect(&key).unwrap();
    assert_eq!(paused.state.as_str(), "PAUSED");
    assert_eq!(paused.epoch, 1);
    drop(manager);

    let mut receiver = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "receive-file",
            "--data-dir",
            receiver_dir.to_str().unwrap(),
            "--control-listen",
            "127.0.0.1:0",
            "--data-listen",
            "127.0.0.1:0",
            "--domain",
            &receiver_domain,
            "--peer",
            &receiver_peer,
            "--trust",
            &format!(
                "{sender_domain}:{sender_peer}:{}",
                hex(&sender_identity.endpoint_id())
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut receiver_out = BufReader::new(receiver.stdout.take().unwrap());
    let mut ready = String::new();
    receiver_out.read_line(&mut ready).unwrap();
    assert!(
        ready.starts_with("asend-receive-file ready "),
        "ready={ready:?}"
    );
    let control_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("control_addr="))
        .unwrap()
        .to_string();
    let data_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("data_addr="))
        .unwrap()
        .to_string();

    let sender = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "resume-file-send",
            "--data-dir",
            sender_dir.to_str().unwrap(),
            "--addr",
            &control_addr,
            "--data-addr",
            &data_addr,
            "--domain",
            &sender_domain,
            "--peer",
            &sender_peer,
            "--trust",
            &format!(
                "{receiver_domain}:{receiver_peer}:{}",
                hex(&receiver_identity.endpoint_id())
            ),
            "--transfer-id",
            &hex(&transfer_id),
            "--last-epoch",
            "1",
            "--file",
            source_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sender.status.success(),
        "sender stderr={}",
        String::from_utf8_lossy(&sender.stderr)
    );
    let sender_stdout = String::from_utf8_lossy(&sender.stdout);
    assert!(
        sender_stdout.contains("asend-resume-file-send saved transfer_id=")
            && sender_stdout.contains(&format!("transfer_id={}", hex(&transfer_id))),
        "stdout={sender_stdout}"
    );
    assert!(receiver.wait().unwrap().success());
    let mut receiver_rest = String::new();
    receiver_out.read_to_string(&mut receiver_rest).unwrap();
    assert!(
        receiver_rest.contains(&format!("transfer_id={}", hex(&transfer_id))),
        "receiver stdout={receiver_rest}"
    );
    let saved = receiver_dir.join("files").join("output").join("resume.bin");
    assert_eq!(std::fs::read(saved).unwrap(), content);
    let summaries = FileManager::sanitized_transfers(&receiver_dir.join("files.sqlite")).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].state.as_str(), "SAVED");
    assert!(summaries[0].saved_evidence);
    assert_eq!(summaries[0].epoch, 2);
    let _ = std::fs::remove_dir_all(base);
}
