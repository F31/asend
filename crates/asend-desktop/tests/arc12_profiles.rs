use std::process::Command;

#[test]
fn desktop_capabilities_entry_reports_desktop_profile() {
    let output = Command::new(env!("CARGO_BIN_EXE_asend-desktop"))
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
    assert!(stdout.contains("profile=desktop"), "stdout={stdout:?}");
    assert!(stdout.contains("desktop_http"), "stdout={stdout:?}");
    assert!(
        stdout.contains("tls_identity_verification"),
        "stdout={stdout:?}"
    );
    assert!(stdout.contains("binding_revocation"), "stdout={stdout:?}");
}
