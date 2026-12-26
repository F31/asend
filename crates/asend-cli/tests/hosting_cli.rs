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

#[test]
fn hosting_cli_setup_status_events_revoke_cleanup_and_retry() {
    let dir = temp_dir("hosting-cli");
    let group_id = [0xcc; 16];
    let operator = Subject::new([0x11; 16], [0x12; 16]);
    let store = MessageStore::open(&dir.join("messages.db")).unwrap();
    store
        .save_group(group_id, 1, &[(operator, [0x91; 32])])
        .unwrap();
    drop(store);
    let source_path = dir.join("cli-host.bin");
    std::fs::write(&source_path, b"cli hosted bytes").unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let expires = (now_ms + 600_000).to_string();
    let dir_str = dir.to_str().unwrap();
    let source_str = source_path.to_str().unwrap();
    let domain = "11".repeat(16);
    let peer = "12".repeat(16);
    let group = "cc".repeat(16);
    let endpoint = "91".repeat(32);
    let service_domain = "a1".repeat(16);
    let service_peer = "a2".repeat(16);
    let args = [
        "hosting-setup",
        "--data-dir",
        dir_str,
        "--operation-id",
        "cli-host-setup-1",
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
        source_str,
    ];
    let setup = run(&args);
    assert!(
        setup.status.success(),
        "setup stderr={}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setup_out = String::from_utf8_lossy(&setup.stdout).to_string();
    assert!(setup_out.contains("asend-hosting setup"), "{setup_out}");
    let field = |name: &str| {
        setup_out
            .split_whitespace()
            .find_map(|part| part.strip_prefix(&format!("{name}=")))
            .unwrap_or_else(|| panic!("missing {name} in {setup_out}"))
            .to_string()
    };
    let assignment_id = field("assignment_id");
    let group_grant_id = field("group_grant_id");
    let object_id = field("object_id");
    assert_eq!(field("state"), "PUBLISHED");
    assert!(setup_out.contains(&format!("group_id={}", "cc".repeat(16))));

    let replay = run(&args);
    assert!(
        replay.status.success(),
        "replay stderr={}",
        String::from_utf8_lossy(&replay.stderr)
    );
    let replay_out = String::from_utf8_lossy(&replay.stdout).to_string();
    assert!(replay_out.contains(&format!("assignment_id={assignment_id}")));
    assert!(replay_out.contains(&format!("object_id={object_id}")));

    let status = run(&["hosting-status", "--data-dir", dir_str]);
    assert!(
        status.status.success(),
        "status stderr={}",
        String::from_utf8_lossy(&status.stderr)
    );
    let status_out = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(status_out.contains("asend-hosting status"), "{status_out}");
    assert!(status_out.contains("items=1"), "{status_out}");
    assert!(status_out.contains(&format!("assignment_id={assignment_id}")));
    assert!(status_out.contains("state=ACTIVE"), "{status_out}");
    assert!(status_out.contains("used_bytes=16"), "{status_out}");
    assert!(
        status_out.contains("replica_verification=healthy"),
        "{status_out}"
    );

    let events = run(&["hosting-events", "--data-dir", dir_str, "--limit", "50"]);
    assert!(
        events.status.success(),
        "events stderr={}",
        String::from_utf8_lossy(&events.stderr)
    );
    let events_out = String::from_utf8_lossy(&events.stdout).to_string();
    assert!(events_out.contains("PREPARING"), "{events_out}");
    assert!(events_out.contains("PUBLISHED"), "{events_out}");
    assert!(!events_out.contains(" SAVED"), "{events_out}");

    let revoke = run(&[
        "hosting-revoke",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--grant-id",
        group_grant_id.as_str(),
        "--expected-revision",
        "1",
    ]);
    assert!(
        revoke.status.success(),
        "revoke stderr={}",
        String::from_utf8_lossy(&revoke.stderr)
    );
    let revoke_out = String::from_utf8_lossy(&revoke.stdout).to_string();
    assert!(revoke_out.contains("asend-hosting revoke"), "{revoke_out}");
    assert!(revoke_out.contains("state=revoked"), "{revoke_out}");

    let after_revoke = run(&["hosting-status", "--data-dir", dir_str]);
    let after_revoke_out = String::from_utf8_lossy(&after_revoke.stdout).to_string();
    assert!(
        after_revoke_out.contains("state=REVOKED"),
        "{after_revoke_out}"
    );
    assert!(
        after_revoke_out.contains("available=false"),
        "{after_revoke_out}"
    );

    let cleanup = run(&[
        "hosting-cleanup",
        "--data-dir",
        dir_str,
        "--domain",
        domain.as_str(),
        "--peer",
        peer.as_str(),
        "--assignment-id",
        assignment_id.as_str(),
    ]);
    assert!(
        cleanup.status.success(),
        "cleanup stderr={}",
        String::from_utf8_lossy(&cleanup.stderr)
    );
    let cleanup_out = String::from_utf8_lossy(&cleanup.stdout).to_string();
    assert!(
        cleanup_out.contains("asend-hosting cleanup"),
        "{cleanup_out}"
    );
    assert!(cleanup_out.contains("complete=false"), "{cleanup_out}");
    assert!(
        cleanup_out.contains("controlled_replicas_erased=1"),
        "{cleanup_out}"
    );
    assert!(
        cleanup_out.contains("user_local_copies_removed=false"),
        "{cleanup_out}"
    );
    assert!(
        !cleanup_out.contains("CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED"),
        "{cleanup_out}"
    );

    let bad = run(&["hosting-setup", "--unknown", "x"]);
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
