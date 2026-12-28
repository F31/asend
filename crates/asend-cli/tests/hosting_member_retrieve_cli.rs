#![cfg(feature = "messaging")]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::identity::{generate_identity_at, save_identity_to_dir};
use asend_kernel::Subject;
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn payload_field(output: &str, name: &str) -> String {
    let payload = output.split("payload=").nth(1).expect("payload");
    let marker = format!("\"{name}\":");
    let start = payload.find(&marker).unwrap() + marker.len();
    let rest = &payload[start..];
    if let Some(stripped) = rest.strip_prefix('"') {
        stripped.split('"').next().unwrap().to_string()
    } else {
        rest.split([',', '}']).next().unwrap().to_string()
    }
}

fn field(output: &str, name: &str) -> String {
    output
        .split_whitespace()
        .find_map(|part| part.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("missing {name} in {output}"))
        .to_string()
}

#[test]
fn member_cli_retrieves_hosted_object_after_source_deleted_and_commits_saved() {
    let base = temp_dir("hosting-member-cli");
    let provider_dir = base.join("provider");
    let member_dir = base.join("member");
    std::fs::create_dir_all(&provider_dir).unwrap();
    std::fs::create_dir_all(&member_dir).unwrap();
    let now = SystemTime::now();
    let provider_identity = generate_identity_at(now, 6201).unwrap();
    save_identity_to_dir(&provider_identity, &provider_dir).unwrap();
    let member_identity = generate_identity_at(now, 6202).unwrap();
    save_identity_to_dir(&member_identity, &member_dir).unwrap();
    let provider_ep = hex(&provider_identity.endpoint_id());

    let group = "cc".repeat(16);
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let member = Subject::new([0x71; 16], [0x72; 16]);
    let store = MessageStore::open(&provider_dir.join("messages.db")).unwrap();
    let member_endpoint = member_identity.endpoint_id();
    store
        .save_group(
            [0xcc; 16],
            7,
            &[(operator, [0x91; 32]), (member, member_endpoint)],
        )
        .unwrap();
    drop(store);
    let source = provider_dir.join("member-cli-secret-source.bin");
    let secret = b"member CLI ND45 hosted bytes after publisher shutdown";
    std::fs::write(&source, secret).unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let provider_str = provider_dir.to_str().unwrap();
    let setup = run(&[
        "hosting-setup",
        "--data-dir",
        provider_str,
        "--operation-id",
        "member-cli-setup-1",
        "--domain",
        &"11".repeat(16),
        "--peer",
        &"12".repeat(16),
        "--group-id",
        &group,
        "--endpoint-id",
        &"91".repeat(32),
        "--service-domain",
        &"51".repeat(16),
        "--service-peer",
        &"52".repeat(16),
        "--storage-bytes",
        "4096",
        "--retention-ms",
        "600000",
        "--expires-at-ms",
        &expires,
        "--file",
        source.to_str().unwrap(),
        "--allow-contribute",
        "true",
    ]);
    assert!(
        setup.status.success(),
        "setup stderr={}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setup_out = String::from_utf8_lossy(&setup.stdout).to_string();
    let object_id = field(&setup_out, "object_id");
    std::fs::remove_file(&source).unwrap();

    let mut server = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("hosting-member-serve")
        .arg("--data-dir")
        .arg(&provider_dir)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--instance-generation")
        .arg("1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = server.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut ready = String::new();
    reader.read_line(&mut ready).unwrap();
    assert!(
        ready.starts_with("asend-hosting member-serve ready"),
        "ready={ready:?}"
    );
    assert!(
        ready.contains(&format!("endpoint={provider_ep}")),
        "ready={ready:?}"
    );
    let listen_addr = ready
        .split_whitespace()
        .find_map(|part| part.strip_prefix("listen="))
        .unwrap()
        .to_string();

    let member_str = member_dir.to_str().unwrap();
    let retrieve_args = [
        "hosting-member-retrieve",
        "--data-dir",
        member_str,
        "--addr",
        &listen_addr,
        "--domain",
        &"71".repeat(16),
        "--peer",
        &"72".repeat(16),
        "--group-id",
        &group,
        "--group-epoch",
        "7",
        "--tenant",
        &"a1".repeat(16),
        "--node-endpoint",
        &provider_ep,
        "--instance-generation",
        "1",
        "--object-id",
        &object_id,
        "--file-name",
        "saved-member-cli.bin",
        "--operation-id",
        "cli-member-retrieve-1",
    ];
    let retrieved = run(&retrieve_args);
    assert!(
        retrieved.status.success(),
        "retrieve stderr={} stdout={}",
        String::from_utf8_lossy(&retrieved.stderr),
        String::from_utf8_lossy(&retrieved.stdout)
    );
    let out = String::from_utf8_lossy(&retrieved.stdout).to_string();
    assert_eq!(field(&out, "state"), "SAVED");
    assert_eq!(field(&out, "member_saved"), "true");
    assert_eq!(field(&out, "saved_evidence"), "true");
    assert_eq!(
        field(&out, "saved_barrier"),
        "FILE_COMMIT_BARRIER_COMPLETED"
    );
    assert_eq!(field(&out, "object_id"), object_id);
    let transfer_id = field(&out, "transfer_id");
    assert!(!out.contains("storage_ref"), "{out}");
    assert!(!out.contains("member-cli-secret-source.bin"), "{out}");
    assert!(!out.contains(provider_str), "{out}");
    assert!(
        !out.contains(String::from_utf8_lossy(secret).as_ref()),
        "{out}"
    );
    let output = member_dir
        .join("files")
        .join("output")
        .join("saved-member-cli.bin");
    assert_eq!(std::fs::read(&output).unwrap(), secret);

    let replay = run(&retrieve_args);
    assert!(
        replay.status.success(),
        "replay stderr={}",
        String::from_utf8_lossy(&replay.stderr)
    );
    let replay_out = String::from_utf8_lossy(&replay.stdout).to_string();
    assert_eq!(field(&replay_out, "transfer_id"), transfer_id);
    assert_eq!(std::fs::read(&output).unwrap(), secret);

    // Fail closed when the destination file already exists: no SAVED claim.
    let blocked_args = [
        "hosting-member-retrieve",
        "--data-dir",
        member_str,
        "--addr",
        &listen_addr,
        "--domain",
        &"71".repeat(16),
        "--peer",
        &"72".repeat(16),
        "--group-id",
        &group,
        "--group-epoch",
        "7",
        "--tenant",
        &"a1".repeat(16),
        "--node-endpoint",
        &provider_ep,
        "--instance-generation",
        "1",
        "--object-id",
        &object_id,
        "--file-name",
        "saved-member-cli.bin",
        "--operation-id",
        "cli-member-retrieve-blocked",
    ];
    let blocked = run(&blocked_args);
    assert_eq!(blocked.status.code(), Some(1));
    let blocked_out = String::from_utf8_lossy(&blocked.stdout).to_string();
    assert!(!blocked_out.contains("member_saved=true"), "{blocked_out}");
    let blocked_err = String::from_utf8_lossy(&blocked.stderr).to_string();
    assert!(
        blocked_err.contains("HOSTING_LOCAL_SAVE_FAILED"),
        "{blocked_err}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), secret);

    let original = member_dir.join("member-cli-original.bin");
    let original_bytes = b"member local original survives CLI contribution stop";
    std::fs::write(&original, original_bytes).unwrap();
    let common = [
        "--data-dir",
        member_str,
        "--addr",
        &listen_addr,
        "--domain",
        &"71".repeat(16),
        "--peer",
        &"72".repeat(16),
        "--group-id",
        &group,
        "--group-epoch",
        "7",
        "--tenant",
        &"a1".repeat(16),
        "--node-endpoint",
        &provider_ep,
        "--instance-generation",
        "1",
    ];
    let no_consent = run(&[
        &["hosting-member-contribute-enable"][..],
        &common[..],
        &[
            "--object-id",
            &object_id,
            "--consent",
            "false",
            "--max-bandwidth-bps",
            "8000",
            "--operation-id",
            "cli-contrib-no-consent",
        ],
    ]
    .concat());
    assert_eq!(no_consent.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&no_consent.stdout)
        .contains("HOSTING_CONTRIBUTION_CONSENT_REQUIRED"));

    let enabled = run(&[
        &["hosting-member-contribute-enable"][..],
        &common[..],
        &[
            "--object-id",
            &object_id,
            "--consent",
            "true",
            "--max-bandwidth-bps",
            "8000",
            "--operation-id",
            "cli-contrib-enable",
        ],
    ]
    .concat());
    assert!(
        enabled.status.success(),
        "enable stderr={} stdout={}",
        String::from_utf8_lossy(&enabled.stderr),
        String::from_utf8_lossy(&enabled.stdout)
    );
    let enabled_out = String::from_utf8_lossy(&enabled.stdout).to_string();
    let contribution_id = payload_field(&enabled_out, "contribution_id");
    assert_eq!(payload_field(&enabled_out, "state"), "ACTIVE");

    let upload1 = run(&[
        &["hosting-member-contribute-upload"][..],
        &common[..],
        &[
            "--contribution-id",
            &contribution_id,
            "--bytes",
            "600",
            "--operation-id",
            "cli-contrib-upload-1",
        ],
    ]
    .concat());
    assert!(
        upload1.status.success(),
        "upload1 stderr={}",
        String::from_utf8_lossy(&upload1.stderr)
    );
    assert_eq!(
        payload_field(&String::from_utf8_lossy(&upload1.stdout), "uploaded_bytes"),
        "600"
    );
    let upload2 = run(&[
        &["hosting-member-contribute-upload"][..],
        &common[..],
        &[
            "--contribution-id",
            &contribution_id,
            "--bytes",
            "5000",
            "--operation-id",
            "cli-contrib-upload-2",
        ],
    ]
    .concat());
    assert_eq!(upload2.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&upload2.stdout).contains("HOSTING_BANDWIDTH_LIMIT_EXCEEDED"));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let upload3 = run(&[
        &["hosting-member-contribute-upload"][..],
        &common[..],
        &[
            "--contribution-id",
            &contribution_id,
            "--bytes",
            "600",
            "--operation-id",
            "cli-contrib-upload-3",
        ],
    ]
    .concat());
    assert!(
        upload3.status.success(),
        "upload3 stderr={}",
        String::from_utf8_lossy(&upload3.stderr)
    );
    let upload3_out = String::from_utf8_lossy(&upload3.stdout).to_string();
    assert_eq!(payload_field(&upload3_out, "uploaded_bytes"), "1200");
    assert_eq!(payload_field(&upload3_out, "revision"), "3");
    let stopped = run(&[
        &["hosting-member-contribute-stop"][..],
        &common[..],
        &[
            "--contribution-id",
            &contribution_id,
            "--expected-revision",
            "3",
            "--operation-id",
            "cli-contrib-stop",
        ],
    ]
    .concat());
    assert!(
        stopped.status.success(),
        "stop stderr={}",
        String::from_utf8_lossy(&stopped.stderr)
    );
    assert_eq!(
        payload_field(&String::from_utf8_lossy(&stopped.stdout), "state"),
        "STOPPED"
    );
    let after_stop = run(&[
        &["hosting-member-contribute-upload"][..],
        &common[..],
        &[
            "--contribution-id",
            &contribution_id,
            "--bytes",
            "50",
            "--operation-id",
            "cli-contrib-upload-after-stop",
        ],
    ]
    .concat());
    assert_eq!(after_stop.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&after_stop.stdout).contains("HOSTING_CONTRIBUTION_STOPPED"));
    assert_eq!(std::fs::read(&original).unwrap(), original_bytes);

    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&base);
}
