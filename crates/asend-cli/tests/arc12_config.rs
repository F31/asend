use std::process::Command;

#[test]
fn capabilities_command_reports_build_profile_and_security() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("capabilities")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("profile=headless"), "stdout={stdout:?}");
    assert!(
        stdout.contains("tls_identity_verification"),
        "stdout={stdout:?}"
    );
    assert!(stdout.contains("binding_revocation"), "stdout={stdout:?}");
    assert!(stdout.contains("atomic_persistence"), "stdout={stdout:?}");
}

#[test]
fn config_check_validates_cli_values_and_rejects_duplicate_or_invalid_sources() {
    let ok = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .args([
            "config-check",
            "--concurrency",
            "4",
            "--sample-ms",
            "10",
            "--shutdown-ms",
            "100",
        ])
        .output()
        .unwrap();
    assert_eq!(
        ok.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let stdout = String::from_utf8_lossy(&ok.stdout);
    assert!(
        stdout.contains("config ok concurrency=4"),
        "stdout={stdout:?}"
    );
    assert!(stdout.contains("sample_ms=10"), "stdout={stdout:?}");
    assert!(stdout.contains("shutdown_ms=100"), "stdout={stdout:?}");

    for args in [
        vec!["config-check", "--concurrency", "0"],
        vec!["config-check", "--sample-ms", "0"],
        vec!["config-check", "--shutdown-ms", "0"],
        vec!["config-check", "--concurrency", "4", "--concurrency", "5"],
        vec!["config-check", "--unknown", "1"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "args={args:?}");
    }
}
