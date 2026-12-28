use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn field(output: &str, name: &str) -> String {
    output
        .split_whitespace()
        .find_map(|part| part.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("missing {name} in {output}"))
        .to_string()
}

#[test]
fn nd45_nd46_nd47_files101_cli_local_save_and_contribution_lifecycle() {
    let dir = temp_dir("hosting-files101-cli");
    let bytes = b"cli files101 bytes";
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group([0xcc; 16], 1, &[(operator, [0x91; 32])])
        .unwrap();
    drop(store);
    let source_path = dir.join("cli-files101-source.bin");
    std::fs::write(&source_path, bytes).unwrap();
    let original_path = dir.join("member-personal-original.bin");
    std::fs::write(&original_path, b"member personal original").unwrap();
    let dir_str = dir.to_str().unwrap();
    let domain = "11".repeat(16);
    let peer = "12".repeat(16);
    let group = "cc".repeat(16);
    let endpoint = "91".repeat(32);
    let service_domain = "a1".repeat(16);
    let service_peer = "a2".repeat(16);
    let setup = run(&[
        "hosting-setup",
        "--data-dir",
        dir_str,
        "--operation-id",
        "cli-files101-setup-1",
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--group-id",
        group.as_str(),
        "--endpoint-id",
        endpoint.as_str(),
        "--service-domain",
        service_domain.as_str(),
        "--service-peer",
        service_peer.as_str(),
        "--storage-bytes",
        "4096",
        "--retention-ms",
        "600000",
        "--expires-at-ms",
        expires.as_str(),
        "--file",
        source_path.to_str().unwrap(),
        "--allow-contribute",
        "true",
    ]);
    assert!(
        setup.status.success(),
        "setup stderr={} stdout={}",
        String::from_utf8_lossy(&setup.stderr),
        String::from_utf8_lossy(&setup.stdout)
    );
    let setup_out = String::from_utf8_lossy(&setup.stdout).to_string();
    let object_id = field(&setup_out, "object_id");
    assert_eq!(field(&setup_out, "state"), "PUBLISHED");

    // ND45: source goes offline; member saves hosted bytes through the real
    // local file commit barrier and replay stays idempotent.
    std::fs::remove_file(&source_path).unwrap();
    let save_args = [
        "hosting-download",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--object-id",
        object_id.as_str(),
        "--file-name",
        "saved-files101.bin",
        "--operation-id",
        "cli-files101-save-1",
    ];
    let saved = run(&save_args);
    assert!(
        saved.status.success(),
        "download stderr={} stdout={}",
        String::from_utf8_lossy(&saved.stderr),
        String::from_utf8_lossy(&saved.stdout)
    );
    let saved_out = String::from_utf8_lossy(&saved.stdout).to_string();
    assert!(saved_out.contains("asend-hosting download"), "{saved_out}");
    assert!(saved_out.contains("state=SAVED"), "{saved_out}");
    assert!(saved_out.contains("member_saved=true"), "{saved_out}");
    assert!(saved_out.contains("saved_evidence=true"), "{saved_out}");
    assert!(
        saved_out.contains("saved_barrier=FILE_COMMIT_BARRIER_COMPLETED"),
        "{saved_out}"
    );
    assert!(saved_out.contains("delivered_bytes="), "{saved_out}");
    let transfer_id = field(&saved_out, "transfer_id");
    let local_saved = dir.join("files").join("output").join("saved-files101.bin");
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);
    let replay = run(&save_args);
    assert!(
        replay.status.success(),
        "replay stderr={}",
        String::from_utf8_lossy(&replay.stderr)
    );
    let replay_out = String::from_utf8_lossy(&replay.stdout).to_string();
    assert_eq!(field(&replay_out, "transfer_id"), transfer_id);
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);

    // ND46: consent is explicit; absent/false consent is rejected.
    let no_consent = run(&[
        "hosting-contribute-enable",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--object-id",
        object_id.as_str(),
        "--consent",
        "false",
        "--max-bandwidth-bps",
        "100000",
        "--expires-at-ms",
        expires.as_str(),
        "--operation-id",
        "cli-files101-no-consent",
    ]);
    assert_eq!(no_consent.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&no_consent.stderr)
            .contains("HOSTING_CONTRIBUTION_CONSENT_REQUIRED"),
        "stderr={}",
        String::from_utf8_lossy(&no_consent.stderr)
    );

    // ND47: enable, upload, stop and verify new uploads are invalidated while
    // personal files remain intact.
    let enabled = run(&[
        "hosting-contribute-enable",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--object-id",
        object_id.as_str(),
        "--consent",
        "true",
        "--max-bandwidth-bps",
        "100000",
        "--expires-at-ms",
        expires.as_str(),
        "--operation-id",
        "cli-files101-enable-1",
    ]);
    assert!(
        enabled.status.success(),
        "enable stderr={}",
        String::from_utf8_lossy(&enabled.stderr)
    );
    let enabled_out = String::from_utf8_lossy(&enabled.stdout).to_string();
    assert!(enabled_out.contains("state=ACTIVE"), "{enabled_out}");
    assert!(enabled_out.contains("uploaded_bytes=0"), "{enabled_out}");
    assert!(enabled_out.contains("revision=1"), "{enabled_out}");
    let contribution_id = field(&enabled_out, "contribution_id");
    let upload_args = [
        "hosting-contribute-upload",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--contribution-id",
        contribution_id.as_str(),
        "--bytes",
        "100",
        "--operation-id",
        "cli-files101-upload-1",
    ];
    let uploaded = run(&upload_args);
    assert!(
        uploaded.status.success(),
        "upload stderr={}",
        String::from_utf8_lossy(&uploaded.stderr)
    );
    let uploaded_out = String::from_utf8_lossy(&uploaded.stdout).to_string();
    assert!(
        uploaded_out.contains("uploaded_bytes=100"),
        "{uploaded_out}"
    );
    assert!(uploaded_out.contains("revision=2"), "{uploaded_out}");
    let upload_replay = run(&upload_args);
    assert!(upload_replay.status.success());
    let upload_replay_out = String::from_utf8_lossy(&upload_replay.stdout).to_string();
    assert!(
        upload_replay_out.contains("uploaded_bytes=100"),
        "{upload_replay_out}"
    );
    assert!(
        upload_replay_out.contains("revision=2"),
        "{upload_replay_out}"
    );

    let stop_args = [
        "hosting-contribute-stop",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--contribution-id",
        contribution_id.as_str(),
        "--expected-revision",
        "2",
        "--operation-id",
        "cli-files101-stop-1",
    ];
    let stopped = run(&stop_args);
    assert!(
        stopped.status.success(),
        "stop stderr={}",
        String::from_utf8_lossy(&stopped.stderr)
    );
    let stopped_out = String::from_utf8_lossy(&stopped.stdout).to_string();
    assert!(stopped_out.contains("state=STOPPED"), "{stopped_out}");
    assert!(stopped_out.contains("uploaded_bytes=100"), "{stopped_out}");
    assert!(stopped_out.contains("revision=3"), "{stopped_out}");
    let stop_replay = run(&stop_args);
    assert!(stop_replay.status.success());
    assert!(
        String::from_utf8_lossy(&stop_replay.stdout).contains("revision=3"),
        "{}",
        String::from_utf8_lossy(&stop_replay.stdout)
    );

    let after_stop = run(&[
        "hosting-contribute-upload",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--contribution-id",
        contribution_id.as_str(),
        "--bytes",
        "50",
        "--operation-id",
        "cli-files101-upload-after-stop",
    ]);
    assert_eq!(after_stop.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&after_stop.stderr).contains("HOSTING_CONTRIBUTION_STOPPED"),
        "stderr={}",
        String::from_utf8_lossy(&after_stop.stderr)
    );
    assert_eq!(
        std::fs::read(&original_path).unwrap(),
        b"member personal original"
    );
    assert_eq!(std::fs::read(&local_saved).unwrap(), bytes);

    let events = run(&["hosting-events", "--data-dir", dir_str, "--limit", "50"]);
    assert!(events.status.success());
    let events_out = String::from_utf8_lossy(&events.stdout).to_string();
    for code in [
        "CONTRIBUTION_ENABLED",
        "CONTRIBUTION_UPLOADED",
        "CONTRIBUTION_STOPPED",
    ] {
        assert!(events_out.contains(code), "missing {code} in {events_out}");
    }

    let status = run(&["hosting-status", "--data-dir", dir_str]);
    assert!(
        status.status.success(),
        "status stderr={}",
        String::from_utf8_lossy(&status.stderr)
    );
    let status_out = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(status_out.contains("objects=1"), "{status_out}");
    assert!(status_out.contains("contributions=1"), "{status_out}");
    assert!(
        status_out.contains(&format!("asend-hosting object object_id={object_id}")),
        "{status_out}"
    );
    assert!(status_out.contains("state=PUBLISHED"), "{status_out}");
    assert!(
        status_out.contains(&format!(
            "asend-hosting contribution contribution_id={contribution_id}"
        )),
        "{status_out}"
    );
    assert!(status_out.contains("state=STOPPED"), "{status_out}");
    assert!(status_out.contains("uploaded_bytes=100"), "{status_out}");
    assert!(
        status_out.contains("member_domain=11111111111111111111111111111111"),
        "{status_out}"
    );
    assert!(!status_out.contains("storage_ref"), "{status_out}");
    assert!(!status_out.contains("cli-files101-source"), "{status_out}");
    assert!(!status_out.contains("saved-files101.bin"), "{status_out}");

    let bad = run(&["hosting-download", "--unknown", "x"]);
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
