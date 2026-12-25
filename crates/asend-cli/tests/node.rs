#[cfg(unix)]
use std::io::{BufRead, BufReader, Read};
use std::process::Command;
#[cfg(unix)]
use std::process::Stdio;

#[cfg(unix)]
#[test]
fn node_subcommand_starts_and_gracefully_stops_on_sigterm() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(
        line.starts_with("asend-node ready"),
        "unexpected stdout: {line:?}"
    );
    assert!(line.contains("extensions=false"));
    assert!(line.contains("public=false"));
    assert!(line.contains("uploads=false"));

    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(143));
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
}

#[test]
fn unknown_subcommand_returns_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("unknown")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: asend-cli node"));
}

#[cfg(unix)]
#[test]
fn node_subcommand_accepts_bounded_runtime_flags() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "node",
            "--concurrency",
            "4",
            "--sample-ms",
            "10",
            "--shutdown-ms",
            "100",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.starts_with("asend-node ready"), "line={line:?}");
    assert!(line.contains("concurrency=4"), "line={line:?}");
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(child.wait().unwrap().code(), Some(143));
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
}

#[test]
fn node_subcommand_rejects_invalid_runtime_flags() {
    for args in [
        vec!["node", "--concurrency", "0"],
        vec!["node", "--sample-ms", "0"],
        vec!["node", "--shutdown-ms", "0"],
        vec!["node", "--unknown"],
        vec!["node", "--listen", "not-an-address"],
        vec!["node", "--domain", "00000000000000000000000000000000"],
        vec!["node", "--trust", "bad"],
        vec!["node", "--peer", "zz"],
        vec!["node", "--revoke", "bad"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "args={args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("usage: asend-cli node"),
            "args={args:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn node_data_dir_persists_identity_across_restarts() {
    let dir = std::env::temp_dir().join(format!(
        "asend-node-id-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let start = |dir: &std::path::Path| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
            .arg("node")
            .arg("--data-dir")
            .arg(dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("asend-node ready"), "line={line:?}");
        let endpoint = line
            .split_whitespace()
            .find_map(|part| part.strip_prefix("endpoint="))
            .expect("endpoint in ready line")
            .to_string();
        assert_eq!(endpoint.len(), 64, "endpoint={endpoint}");
        assert!(endpoint.bytes().all(|b| b.is_ascii_hexdigit()));
        let status = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(child.wait().unwrap().code(), Some(143));
        let mut rest = String::new();
        reader.read_to_string(&mut rest).unwrap();
        assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
        endpoint
    };
    let first = start(&dir);
    assert!(dir.join("cert.der").is_file());
    assert!(dir.join("key.pk8").is_file());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(dir.join("key.pk8"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let second = start(&dir);
    assert_eq!(first, second);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn node_rejects_incomplete_identity_directory() {
    let dir = std::env::temp_dir().join(format!(
        "asend-node-id-half-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cert.der"), b"not-a-certificate").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("asend-node identity failed"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn node_listen_binds_port_and_closes_on_sigterm() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(["node", "--listen", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.starts_with("asend-node ready"), "line={line:?}");
    let addr = line
        .split_whitespace()
        .find_map(|part| part.strip_prefix("listen="))
        .expect("listen in ready line")
        .to_string();
    let addr: std::net::SocketAddr = addr.parse().unwrap();
    assert_ne!(addr.port(), 0);
    std::net::TcpStream::connect(addr).unwrap();
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(child.wait().unwrap().code(), Some(143));
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
    assert!(std::net::TcpStream::connect(addr).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn node_accepts_trusted_business_client_after_provisioning() {
    use asend_core::business::{connect_business, BusinessConfig, ProviderPolicy};
    use asend_core::identity::generate_identity_at;
    use asend_kernel::BindingStore;
    use std::time::{Duration, SystemTime};

    fn read_ready(
        child: &mut std::process::Child,
    ) -> (BufReader<std::process::ChildStdout>, String) {
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("asend-node ready"), "line={line:?}");
        (reader, line)
    }
    fn stop(
        child: &mut std::process::Child,
        reader: &mut BufReader<std::process::ChildStdout>,
    ) -> String {
        let status = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(child.wait().unwrap().code(), Some(143));
        let mut rest = String::new();
        reader.read_to_string(&mut rest).unwrap();
        assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
        rest
    }
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let dir = std::env::temp_dir().join(format!(
        "asend-node-accept-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut provision = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut prov_reader, line) = read_ready(&mut provision);
    let server_hex = line
        .split_whitespace()
        .find_map(|p| p.strip_prefix("endpoint="))
        .unwrap()
        .to_string();
    let _ = stop(&mut provision, &mut prov_reader);
    let server_pin: [u8; 32] = {
        let mut out = [0u8; 32];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = u8::from_str_radix(&server_hex[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    };
    let now = SystemTime::now();
    let now_secs = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let client_id = generate_identity_at(now, 950).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_d = [0x61u8; 16];
    let server_p = [0x62u8; 16];
    let client_d = [0x71u8; 16];
    let client_p = [0x72u8; 16];
    let trust = format!("{}:{}:{}", hex(&client_d), hex(&client_p), hex(&client_pin));
    let mut server = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&server_d))
        .arg("--peer")
        .arg(hex(&server_p))
        .arg("--trust")
        .arg(&trust)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut server_reader, line) = read_ready(&mut server);
    assert!(line.contains("accept=on"), "line={line:?}");
    assert!(line.contains("trusted=1"), "line={line:?}");
    let addr: std::net::SocketAddr = line
        .split_whitespace()
        .find_map(|p| p.strip_prefix("listen="))
        .unwrap()
        .parse()
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(
            server_d,
            server_p,
            server_pin,
            now,
            now + Duration::from_secs(120),
        )
        .unwrap();
    let client_cfg = BusinessConfig::new(
        client_d,
        client_p,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .unwrap();
    let mut client = connect_business(
        addr,
        &ProviderPolicy::default(),
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        now,
    )
    .await
    .unwrap();
    assert_eq!(client.peer_endpoint_id(), server_pin);
    assert!(client_store.is_active(server_pin, now));
    let mut accepted = String::new();
    server_reader.read_line(&mut accepted).unwrap();
    assert_eq!(
        accepted.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    client
        .send(&asend_protocol::Message::Ping(asend_protocol::Ping {
            nonce: 42,
        }))
        .await
        .unwrap();
    let mut pinged = String::new();
    server_reader.read_line(&mut pinged).unwrap();
    assert_eq!(pinged.trim(), "asend-node ping nonce=42");
    match client.receive().await.unwrap() {
        asend_protocol::Message::Pong(pong) => assert_eq!(pong.nonce, 42),
        other => panic!("expected pong, got {other:?}"),
    }
    let mut second = connect_business(
        addr,
        &ProviderPolicy::default(),
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        now,
    )
    .await
    .unwrap();
    let mut accepted_second = String::new();
    server_reader.read_line(&mut accepted_second).unwrap();
    assert_eq!(
        accepted_second.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    second
        .send(&asend_protocol::Message::Ping(asend_protocol::Ping {
            nonce: 43,
        }))
        .await
        .unwrap();
    let mut pinged_second = String::new();
    server_reader.read_line(&mut pinged_second).unwrap();
    assert_eq!(pinged_second.trim(), "asend-node ping nonce=43");
    match second.receive().await.unwrap() {
        asend_protocol::Message::Pong(pong) => assert_eq!(pong.nonce, 43),
        other => panic!("expected pong, got {other:?}"),
    }
    let now_ms = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let envelope = asend_protocol::Envelope {
        message_id: vec![9u8; 16],
        conversation_id: vec![8u8; 16],
        target: asend_kernel::Subject::new(server_d, server_p)
            .target_bytes()
            .to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"secret-body".to_vec(),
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
    client
        .send(&asend_protocol::Message::Envelope(envelope.clone()))
        .await
        .unwrap();
    let mut stored = String::new();
    server_reader.read_line(&mut stored).unwrap();
    assert_eq!(
        stored.trim(),
        "asend-node envelope duplicate=false count=1 receipt=true"
    );
    let receipt = match client.receive().await.unwrap() {
        asend_protocol::Message::Receipt(receipt) => receipt,
        other => panic!("expected receipt, got {other:?}"),
    };
    assert_eq!(receipt.message_id, vec![9u8; 16]);
    assert_eq!(receipt.result, 2);
    assert_eq!(receipt.endpoint_id, server_pin.to_vec());
    client
        .send(&asend_protocol::Message::Envelope(envelope.clone()))
        .await
        .unwrap();
    let mut duplicate = String::new();
    server_reader.read_line(&mut duplicate).unwrap();
    assert_eq!(
        duplicate.trim(),
        "asend-node envelope duplicate=true count=1 receipt=true"
    );
    let duplicate_receipt = match client.receive().await.unwrap() {
        asend_protocol::Message::Receipt(receipt) => receipt,
        other => panic!("expected receipt, got {other:?}"),
    };
    assert_eq!(duplicate_receipt, receipt);
    let client_dir = std::env::temp_dir().join(format!(
        "asend-send-client-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    asend_core::identity::save_identity_to_dir(&client_id, &client_dir).unwrap();
    let sent = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&client_dir)
        .arg("--addr")
        .arg(addr.to_string())
        .arg("--domain")
        .arg(hex(&client_d))
        .arg("--peer")
        .arg(hex(&client_p))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&server_d),
            hex(&server_p),
            hex(&server_pin)
        ))
        .arg("--to-domain")
        .arg(hex(&server_d))
        .arg("--to-peer")
        .arg(hex(&server_p))
        .arg("--text")
        .arg("hello from cli")
        .output()
        .unwrap();
    assert!(
        sent.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&sent.stderr)
    );
    let sent_stdout = String::from_utf8_lossy(&sent.stdout);
    assert!(
        sent_stdout.starts_with("sent message="),
        "out={sent_stdout:?}"
    );
    assert!(
        sent_stdout.contains(&format!(" result=2 endpoint={}", hex(&server_pin))),
        "out={sent_stdout:?}"
    );
    assert!(
        sent_stdout.trim_end().ends_with(" state=delivered"),
        "out={sent_stdout:?}"
    );
    let sent_message_hex = sent_stdout
        .split_whitespace()
        .find_map(|p| p.strip_prefix("message="))
        .unwrap();
    let mut sent_message_id = [0u8; 16];
    for (i, slot) in sent_message_id.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&sent_message_hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    let sent_store =
        asend_store_sqlite::MessageStore::open(&client_dir.join("messages.db")).unwrap();
    let snapshot = sent_store
        .delivery(
            asend_kernel::Subject::new(client_d, client_p),
            asend_kernel::Subject::new(server_d, server_p),
            server_pin,
            &sent_message_id,
        )
        .unwrap();
    assert_eq!(snapshot.state, asend_kernel::DeliveryState::Delivered);
    assert_eq!(snapshot.receipt_result, Some(2));
    let mut cli_accepted = String::new();
    server_reader.read_line(&mut cli_accepted).unwrap();
    assert_eq!(
        cli_accepted.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    let mut cli_stored = String::new();
    server_reader.read_line(&mut cli_stored).unwrap();
    assert_eq!(
        cli_stored.trim(),
        "asend-node envelope duplicate=false count=2 receipt=true"
    );
    let accepted_message_hex = "55".repeat(16);
    let accepted = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&client_dir)
        .arg("--addr")
        .arg(addr.to_string())
        .arg("--domain")
        .arg(hex(&client_d))
        .arg("--peer")
        .arg(hex(&client_p))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&server_d),
            hex(&server_p),
            hex(&server_pin)
        ))
        .arg("--to-domain")
        .arg(hex(&server_d))
        .arg("--to-peer")
        .arg(hex(&server_p))
        .arg("--text")
        .arg("level two")
        .arg("--delivery")
        .arg("2")
        .arg("--message-id")
        .arg(&accepted_message_hex)
        .arg("--conversation-id")
        .arg("66".repeat(16))
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let accepted_stdout = String::from_utf8_lossy(&accepted.stdout);
    assert!(
        accepted_stdout.contains(&format!(
            " result=1 endpoint={} state=accepted",
            hex(&server_pin)
        )),
        "out={accepted_stdout:?}"
    );
    let mut accepted_peer_line = String::new();
    server_reader.read_line(&mut accepted_peer_line).unwrap();
    assert_eq!(
        accepted_peer_line.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    let mut accepted_stored = String::new();
    server_reader.read_line(&mut accepted_stored).unwrap();
    assert_eq!(
        accepted_stored.trim(),
        "asend-node envelope duplicate=false count=3 receipt=true"
    );
    let accepted_store =
        asend_store_sqlite::MessageStore::open(&client_dir.join("messages.db")).unwrap();
    let accepted_snapshot = accepted_store
        .delivery(
            asend_kernel::Subject::new(client_d, client_p),
            asend_kernel::Subject::new(server_d, server_p),
            server_pin,
            &[0x55; 16],
        )
        .unwrap();
    assert_eq!(
        accepted_snapshot.state,
        asend_kernel::DeliveryState::Accepted
    );
    assert_eq!(accepted_snapshot.receipt_result, Some(1));
    let local_message_hex = "77".repeat(16);
    let local = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&client_dir)
        .arg("--addr")
        .arg(addr.to_string())
        .arg("--domain")
        .arg(hex(&client_d))
        .arg("--peer")
        .arg(hex(&client_p))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&server_d),
            hex(&server_p),
            hex(&server_pin)
        ))
        .arg("--to-domain")
        .arg(hex(&server_d))
        .arg("--to-peer")
        .arg(hex(&server_p))
        .arg("--text")
        .arg("level one")
        .arg("--delivery")
        .arg("1")
        .arg("--message-id")
        .arg(&local_message_hex)
        .arg("--conversation-id")
        .arg("88".repeat(16))
        .output()
        .unwrap();
    assert!(
        local.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&local.stderr)
    );
    let local_stdout = String::from_utf8_lossy(&local.stdout);
    assert!(
        local_stdout.contains(&format!(
            " result=none endpoint={} state=local_write",
            hex(&server_pin)
        )),
        "out={local_stdout:?}"
    );
    let mut local_peer_line = String::new();
    server_reader.read_line(&mut local_peer_line).unwrap();
    assert_eq!(
        local_peer_line.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    let mut local_stored = String::new();
    server_reader.read_line(&mut local_stored).unwrap();
    assert_eq!(
        local_stored.trim(),
        "asend-node envelope duplicate=false count=4 receipt=false"
    );
    let local_store =
        asend_store_sqlite::MessageStore::open(&client_dir.join("messages.db")).unwrap();
    let local_snapshot = local_store
        .delivery(
            asend_kernel::Subject::new(client_d, client_p),
            asend_kernel::Subject::new(server_d, server_p),
            server_pin,
            &[0x77; 16],
        )
        .unwrap();
    assert_eq!(
        local_snapshot.state,
        asend_kernel::DeliveryState::LocalWrite
    );
    assert_eq!(local_snapshot.receipt_result, None);
    let rejected_message_hex = "33".repeat(16);
    let rejected = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&client_dir)
        .arg("--addr")
        .arg(addr.to_string())
        .arg("--domain")
        .arg(hex(&client_d))
        .arg("--peer")
        .arg(hex(&client_p))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&server_d),
            hex(&server_p),
            hex(&server_pin)
        ))
        .arg("--to-domain")
        .arg("99".repeat(16))
        .arg("--to-peer")
        .arg(hex(&server_p))
        .arg("--text")
        .arg("wrong target")
        .arg("--message-id")
        .arg(&rejected_message_hex)
        .arg("--conversation-id")
        .arg("44".repeat(16))
        .output()
        .unwrap();
    assert_eq!(rejected.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("state Rejected"),
        "stderr={:?}",
        String::from_utf8_lossy(&rejected.stderr)
    );
    let mut rejected_accepted = String::new();
    server_reader.read_line(&mut rejected_accepted).unwrap();
    assert_eq!(
        rejected_accepted.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    let mut rejected_line = String::new();
    server_reader.read_line(&mut rejected_line).unwrap();
    assert_eq!(
        rejected_line.trim(),
        "asend-node envelope rejected kind=rejected result=3"
    );
    let rejected_store =
        asend_store_sqlite::MessageStore::open(&client_dir.join("messages.db")).unwrap();
    let rejected_snapshot = rejected_store
        .delivery(
            asend_kernel::Subject::new(client_d, client_p),
            asend_kernel::Subject::new([0x99; 16], server_p),
            server_pin,
            &[0x33; 16],
        )
        .unwrap();
    assert_eq!(
        rejected_snapshot.state,
        asend_kernel::DeliveryState::Rejected
    );
    std::fs::remove_dir_all(&client_dir).unwrap();
    drop(second);
    drop(client);
    let _ = stop(&mut server, &mut server_reader);
    assert!(now_secs > 0);
    assert!(dir.join("bindings.json").is_file());
    assert!(dir.join("messages.db").is_file());
    let mut restarted = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&server_d))
        .arg("--peer")
        .arg(hex(&server_p))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut restarted_reader, line) = read_ready(&mut restarted);
    assert!(line.contains("accept=on trusted=1"), "line={line:?}");
    let addr: std::net::SocketAddr = line
        .split_whitespace()
        .find_map(|p| p.strip_prefix("listen="))
        .unwrap()
        .parse()
        .unwrap();
    let mut restarted_client = connect_business(
        addr,
        &ProviderPolicy::default(),
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        now,
    )
    .await
    .unwrap();
    assert_eq!(restarted_client.peer_endpoint_id(), server_pin);
    let mut accepted = String::new();
    restarted_reader.read_line(&mut accepted).unwrap();
    assert_eq!(
        accepted.trim(),
        format!("asend-node accepted peer={}", hex(&client_pin))
    );
    restarted_client
        .send(&asend_protocol::Message::Envelope(envelope))
        .await
        .unwrap();
    let mut restarted_stored = String::new();
    restarted_reader.read_line(&mut restarted_stored).unwrap();
    assert_eq!(
        restarted_stored.trim(),
        "asend-node envelope duplicate=true count=4 receipt=true"
    );
    match restarted_client.receive().await.unwrap() {
        asend_protocol::Message::Receipt(again) => assert_eq!(again, receipt),
        other => panic!("expected receipt, got {other:?}"),
    }
    let restarted_rest = stop(&mut restarted, &mut restarted_reader);
    assert!(
        restarted_rest.contains("asend-node draining connections"),
        "rest={restarted_rest:?}"
    );
    assert!(restarted_client.receive().await.is_err());
    drop(restarted_client);
    let mut revoked_node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&server_d))
        .arg("--peer")
        .arg(hex(&server_p))
        .arg("--revoke")
        .arg(hex(&client_pin))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut revoked_reader, line) = read_ready(&mut revoked_node);
    assert!(line.contains("accept=on trusted=0"), "line={line:?}");
    let addr: std::net::SocketAddr = line
        .split_whitespace()
        .find_map(|p| p.strip_prefix("listen="))
        .unwrap()
        .parse()
        .unwrap();
    assert!(connect_business(
        addr,
        &ProviderPolicy::default(),
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        now,
    )
    .await
    .is_err());
    let _ = stop(&mut revoked_node, &mut revoked_reader);
    let mut after_revoke = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&server_d))
        .arg("--peer")
        .arg(hex(&server_p))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut after_reader, line) = read_ready(&mut after_revoke);
    assert!(line.contains("accept=on trusted=0"), "line={line:?}");
    let _ = stop(&mut after_revoke, &mut after_reader);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn node_rejects_corrupt_bindings_file_without_overwriting() {
    let dir = std::env::temp_dir().join(format!(
        "asend-node-bindings-bad-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bindings.json"), b"{not json").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg("61".repeat(16))
        .arg("--peer")
        .arg("62".repeat(16))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("asend-node bindings failed"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read(dir.join("bindings.json")).unwrap(),
        b"{not json"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn send_subcommand_requires_complete_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("usage: asend-cli send"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    let invalid = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(["send", "--retries", "101"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("usage: asend-cli send"));
    let invalid_delivery = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(["send", "--delivery", "0"])
        .output()
        .unwrap();
    assert_eq!(invalid_delivery.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid_delivery.stderr).contains("usage: asend-cli send"));
}

#[test]
fn send_persists_queued_delivery_when_connect_fails() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let dir = std::env::temp_dir().join(format!(
        "asend-send-queued-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let msg_hex = "11".repeat(16);
    let conv_hex = "22".repeat(16);
    let pin_hex = "aa".repeat(32);
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--addr")
        .arg(addr.to_string())
        .arg("--domain")
        .arg("31".repeat(16))
        .arg("--peer")
        .arg("32".repeat(16))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            "41".repeat(16),
            "42".repeat(16),
            pin_hex
        ))
        .arg("--to-domain")
        .arg("41".repeat(16))
        .arg("--to-peer")
        .arg("42".repeat(16))
        .arg("--text")
        .arg("queued body")
        .arg("--message-id")
        .arg(&msg_hex)
        .arg("--conversation-id")
        .arg(&conv_hex)
        .arg("--retries")
        .arg("2")
        .arg("--retry-delay-ms")
        .arg("1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("asend-send connect failed"),
        "stderr={stderr:?}"
    );
    assert!(stderr.contains("attempt=1/3"), "stderr={stderr:?}");
    assert!(stderr.contains("attempt=3/3"), "stderr={stderr:?}");
    let store = asend_store_sqlite::MessageStore::open(&dir.join("messages.db")).unwrap();
    let snapshot = store
        .delivery(
            asend_kernel::Subject::new([0x31; 16], [0x32; 16]),
            asend_kernel::Subject::new([0x41; 16], [0x42; 16]),
            [0xaa; 32],
            &[0x11; 16],
        )
        .unwrap();
    assert_eq!(snapshot.state, asend_kernel::DeliveryState::Queued);
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn node_fails_to_start_when_listen_port_is_occupied() {
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = occupied.local_addr().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--listen")
        .arg(addr.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("asend-node listen failed"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn node_rejects_corrupt_store_without_overwriting() {
    let dir = std::env::temp_dir().join(format!(
        "asend-node-store-bad-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("messages.db"), b"not a sqlite database").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg("61".repeat(16))
        .arg("--peer")
        .arg("62".repeat(16))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("asend-node store failed"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read(dir.join("messages.db")).unwrap(),
        b"not a sqlite database"
    );
    assert!(output.stdout.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn pair_cli_exchanges_codes_and_persists_pending_binding() {
    use asend_kernel::BindingState;
    use std::io::Write;
    use std::time::{Duration, SystemTime};
    let now = SystemTime::now();
    let base = std::env::temp_dir().join(format!(
        "asend-pair-cli-{}-{}",
        std::process::id(),
        now.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    let id_a = asend_core::identity::generate_identity_at(now, 960).unwrap();
    let id_b = asend_core::identity::generate_identity_at(now, 961).unwrap();
    asend_core::identity::save_identity_to_dir(&id_a, &dir_a).unwrap();
    asend_core::identity::save_identity_to_dir(&id_b, &dir_b).unwrap();
    let domain_a = [0x71u8; 16];
    let peer_a = [0x72u8; 16];
    let domain_b = [0x81u8; 16];
    let peer_b = [0x82u8; 16];
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut server = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("pair")
        .arg("--data-dir")
        .arg(&dir_a)
        .arg("--domain")
        .arg(hex(&domain_a))
        .arg("--peer")
        .arg(hex(&peer_a))
        .arg("--listen")
        .arg("127.0.0.1:0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut server_out = BufReader::new(server.stdout.take().unwrap());
    let mut server_in = server.stdin.take().unwrap();
    let mut listening = String::new();
    server_out.read_line(&mut listening).unwrap();
    if !listening.starts_with("asend-pair listening") {
        let _ = server.kill();
        panic!("line={listening:?}");
    }
    let addr = listening
        .split_whitespace()
        .find_map(|p| p.strip_prefix("addr="))
        .unwrap()
        .to_string();
    let mut client = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("pair")
        .arg("--data-dir")
        .arg(&dir_b)
        .arg("--domain")
        .arg(hex(&domain_b))
        .arg("--peer")
        .arg(hex(&peer_b))
        .arg("--addr")
        .arg(&addr)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut client_out = BufReader::new(client.stdout.take().unwrap());
    let mut client_in = client.stdin.take().unwrap();
    let mut server_code_line = String::new();
    let mut client_code_line = String::new();
    server_out.read_line(&mut server_code_line).unwrap();
    client_out.read_line(&mut client_code_line).unwrap();
    let server_code = server_code_line
        .trim()
        .strip_prefix("asend-pair local_code=")
        .unwrap_or_else(|| panic!("server line={server_code_line:?}"))
        .to_string();
    let client_code = client_code_line
        .trim()
        .strip_prefix("asend-pair local_code=")
        .unwrap_or_else(|| panic!("client line={client_code_line:?}"))
        .to_string();
    assert!(server_code.starts_with("asend-pair:1:"));
    assert!(client_code.starts_with("asend-pair:1:"));
    let mut server_verify_line = String::new();
    let mut client_verify_line = String::new();
    server_out.read_line(&mut server_verify_line).unwrap();
    client_out.read_line(&mut client_verify_line).unwrap();
    let server_verify = server_verify_line
        .trim()
        .strip_prefix("asend-pair verify_code=")
        .unwrap_or_else(|| panic!("server verify={server_verify_line:?}"));
    let client_verify = client_verify_line
        .trim()
        .strip_prefix("asend-pair verify_code=")
        .unwrap_or_else(|| panic!("client verify={client_verify_line:?}"));
    assert_eq!(server_verify, client_verify);
    assert_eq!(server_verify.len(), 6);
    server_in.write_all(b"yes\n").unwrap();
    drop(server_in);
    client_in.write_all(b"yes\n").unwrap();
    drop(client_in);
    let mut server_confirmed = String::new();
    let mut client_confirmed = String::new();
    server_out.read_line(&mut server_confirmed).unwrap();
    client_out.read_line(&mut client_confirmed).unwrap();
    let server_status = server.wait().unwrap();
    let client_status = client.wait().unwrap();
    assert!(
        server_status.success(),
        "server stderr={:?}",
        server_out.into_inner()
    );
    assert!(client_status.success());
    assert_eq!(
        server_confirmed.trim(),
        format!(
            "asend-pair confirmed peer={} bindings=1",
            hex(&id_b.endpoint_id())
        )
    );
    assert_eq!(
        client_confirmed.trim(),
        format!(
            "asend-pair confirmed peer={} bindings=1",
            hex(&id_a.endpoint_id())
        )
    );
    let deadline = SystemTime::now() + Duration::from_secs(1);
    let store_a = asend_core::binding_repository::JsonBindingRepository::from_path(
        &dir_a.join("bindings.json"),
    )
    .load()
    .unwrap()
    .store;
    assert_eq!(store_a.len(), 1);
    assert_eq!(
        store_a.state(id_b.endpoint_id(), deadline),
        Some(BindingState::Pending)
    );
    let store_b = asend_core::binding_repository::JsonBindingRepository::from_path(
        &dir_b.join("bindings.json"),
    )
    .load()
    .unwrap()
    .store;
    assert_eq!(store_b.len(), 1);
    assert_eq!(
        store_b.state(id_a.endpoint_id(), deadline),
        Some(BindingState::Pending)
    );
    let mut node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir_a)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&domain_a))
        .arg("--peer")
        .arg(hex(&peer_a))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut node_out = BufReader::new(node.stdout.take().unwrap());
    let mut ready = String::new();
    node_out.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("asend-node ready"), "line={ready:?}");
    assert!(ready.contains("accept=on trusted=1"), "line={ready:?}");
    let node_addr = ready
        .split_whitespace()
        .find_map(|p| p.strip_prefix("listen="))
        .unwrap()
        .to_string();
    let sent = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send")
        .arg("--data-dir")
        .arg(&dir_b)
        .arg("--addr")
        .arg(&node_addr)
        .arg("--domain")
        .arg(hex(&domain_b))
        .arg("--peer")
        .arg(hex(&peer_b))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&domain_a),
            hex(&peer_a),
            hex(&id_a.endpoint_id())
        ))
        .arg("--to-domain")
        .arg(hex(&domain_a))
        .arg("--to-peer")
        .arg(hex(&peer_a))
        .arg("--text")
        .arg("after pair")
        .output()
        .unwrap();
    assert!(
        sent.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&sent.stderr)
    );
    assert!(String::from_utf8_lossy(&sent.stdout).contains("state=delivered"));
    let mut accepted = String::new();
    node_out.read_line(&mut accepted).unwrap();
    assert_eq!(
        accepted.trim(),
        format!("asend-node accepted peer={}", hex(&id_b.endpoint_id()))
    );
    let mut stored = String::new();
    node_out.read_line(&mut stored).unwrap();
    assert_eq!(
        stored.trim(),
        "asend-node envelope duplicate=false count=1 receipt=true"
    );
    let status = Command::new("kill")
        .args(["-TERM", &node.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(node.wait().unwrap().code(), Some(143));
    let mut rest = String::new();
    node_out.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
    let store_a = asend_core::binding_repository::JsonBindingRepository::from_path(
        &dir_a.join("bindings.json"),
    )
    .load()
    .unwrap()
    .store;
    assert_eq!(
        store_a.state(
            id_b.endpoint_id(),
            SystemTime::now() + Duration::from_secs(1)
        ),
        Some(BindingState::Active)
    );
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn pair_subcommand_requires_complete_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("pair")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("usage: asend-cli pair"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn group_send_cli_delivers_to_member() {
    use std::time::{Duration, SystemTime};
    let now = SystemTime::now();
    let base = std::env::temp_dir().join(format!(
        "asend-group-send-{}-{}",
        std::process::id(),
        now.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let recv_dir = base.join("recv");
    let send_dir = base.join("send");
    let id_r = asend_core::identity::generate_identity_at(now, 970).unwrap();
    let id_s = asend_core::identity::generate_identity_at(now, 971).unwrap();
    asend_core::identity::save_identity_to_dir(&id_r, &recv_dir).unwrap();
    asend_core::identity::save_identity_to_dir(&id_s, &send_dir).unwrap();
    let rd = [0xa1u8; 16];
    let rp = [0xa2u8; 16];
    let sd = [0xb1u8; 16];
    let sp = [0xb2u8; 16];
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&recv_dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--domain")
        .arg(hex(&rd))
        .arg("--peer")
        .arg(hex(&rp))
        .arg("--trust")
        .arg(format!(
            "{}:{}:{}",
            hex(&sd),
            hex(&sp),
            hex(&id_s.endpoint_id())
        ))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut node_out = BufReader::new(node.stdout.take().unwrap());
    let mut ready = String::new();
    node_out.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("asend-node ready"), "line={ready:?}");
    let addr = ready
        .split_whitespace()
        .find_map(|p| p.strip_prefix("listen="))
        .unwrap()
        .to_string();
    let conv = "aa".repeat(16);
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send-group")
        .arg("--data-dir")
        .arg(&send_dir)
        .arg("--domain")
        .arg(hex(&sd))
        .arg("--peer")
        .arg(hex(&sp))
        .arg("--conversation-id")
        .arg(&conv)
        .arg("--member")
        .arg(format!(
            "{}:{}:{}:{}:{}",
            hex(&rd),
            hex(&rp),
            hex(&id_r.endpoint_id()),
            addr,
            "bb".repeat(16)
        ))
        .arg("--text")
        .arg("group hello")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("sent-group delivered=1 offline=0 failed=0"),
        "out={stdout:?}"
    );
    let mut accepted = String::new();
    node_out.read_line(&mut accepted).unwrap();
    assert_eq!(
        accepted.trim(),
        format!("asend-node accepted peer={}", hex(&id_s.endpoint_id()))
    );
    let mut stored = String::new();
    node_out.read_line(&mut stored).unwrap();
    assert_eq!(
        stored.trim(),
        "asend-node envelope duplicate=false count=1 receipt=true"
    );
    let status = Command::new("kill")
        .args(["-TERM", &node.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(node.wait().unwrap().code(), Some(143));
    let mut rest = String::new();
    node_out.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("asend-node stopped"), "rest={rest:?}");
    let _ = Duration::from_secs(0);
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn group_send_subcommand_requires_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("send-group")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("usage: asend-cli send-group"),
        "stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn group_cli_saves_shows_and_revokes_members() {
    let dir = std::env::temp_dir().join(format!(
        "asend-group-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let conv = "cc".repeat(16);
    let member = format!(
        "{}:{}:{}",
        "d1".repeat(16),
        "d2".repeat(16),
        "d3".repeat(32)
    );
    let save = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("group-save")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--conversation-id")
        .arg(&conv)
        .arg("--epoch")
        .arg("2")
        .arg("--member")
        .arg(&member)
        .output()
        .unwrap();
    assert!(
        save.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&save.stderr)
    );
    assert!(String::from_utf8_lossy(&save.stdout).contains("group saved epoch=2 members=1"));
    let show = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("group-show")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--conversation-id")
        .arg(&conv)
        .output()
        .unwrap();
    assert!(show.status.success());
    let shown = String::from_utf8_lossy(&show.stdout);
    assert!(shown.contains("group conversation="), "out={shown:?}");
    assert!(shown.contains("epoch=2 members=1"), "out={shown:?}");
    assert!(
        shown.contains(&format!(
            "member domain={} peer={} endpoint={} revoked=false",
            "d1".repeat(16),
            "d2".repeat(16),
            "d3".repeat(32)
        )),
        "out={shown:?}"
    );
    let revoke = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("group-revoke")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--conversation-id")
        .arg(&conv)
        .arg("--domain")
        .arg("d1".repeat(16))
        .arg("--peer")
        .arg("d2".repeat(16))
        .output()
        .unwrap();
    assert!(revoke.status.success());
    assert!(String::from_utf8_lossy(&revoke.stdout).contains("group revoked=true"));
    let show_revoked = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("group-show")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--conversation-id")
        .arg(&conv)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&show_revoked.stdout).contains("revoked=true"));
    let missing = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("group-show")
        .arg("--data-dir")
        .arg(&dir)
        .arg("--conversation-id")
        .arg("ee".repeat(16))
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("group not found"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn console_cli_shows_sanitized_snapshot_without_content() {
    use std::time::{Duration, SystemTime};
    let dir = std::env::temp_dir().join(format!(
        "asend-console-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = asend_store_sqlite::MessageStore::open(&dir.join("messages.db")).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let envelope = asend_protocol::Envelope {
        message_id: vec![0x9a; 16],
        conversation_id: vec![0x9b; 16],
        target: asend_kernel::Subject::new([3; 16], [4; 16])
            .target_bytes()
            .to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"console-secret".to_vec(),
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
            asend_kernel::Subject::new([1; 16], [2; 16]),
            asend_kernel::Subject::new([3; 16], [4; 16]),
            [5; 32],
            &envelope,
            now_ms,
        )
        .unwrap();
    drop(store);
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("console")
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
        stdout.contains("console messages=0 deliveries=1 receipt_evidence=0"),
        "out={stdout:?}"
    );
    assert!(
        stdout.contains(&format!(
            "delivery message={} state=Queued result=none endpoint={} target_domain={} target_peer={}",
            "9a".repeat(16),
            "05".repeat(32),
            "03".repeat(16),
            "04".repeat(16)
        )),
        "out={stdout:?}"
    );
    assert!(!stdout.contains("console-secret"));
    let db_after = std::fs::read(dir.join("messages.db")).unwrap();
    assert!(!db_after.is_empty());
    let rerun = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("console")
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(rerun.status.success());
    assert_eq!(std::fs::read(dir.join("messages.db")).unwrap(), db_after);
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("console")
        .arg("--data-dir")
        .arg(&empty)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("db not found"));
    let _ = Duration::from_secs(0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn console_cli_rejects_corrupt_database_and_bad_arguments() {
    let dir = std::env::temp_dir().join(format!(
        "asend-console-bad-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("messages.db"), b"not a sqlite database").unwrap();
    let corrupt = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("console")
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(corrupt.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&corrupt.stderr).contains("asend-console failed"),
        "stderr={:?}",
        String::from_utf8_lossy(&corrupt.stderr)
    );
    assert_eq!(
        std::fs::read(dir.join("messages.db")).unwrap(),
        b"not a sqlite database"
    );
    assert!(corrupt.stdout.is_empty());
    let bad_args = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(["console", "--unknown"])
        .output()
        .unwrap();
    assert_eq!(bad_args.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad_args.stderr).contains("usage: asend-cli console"));
    std::fs::remove_dir_all(&dir).unwrap();
}
