#![cfg(unix)]

use asend_store_sqlite::MessageStore;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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
fn node_holds_writer_lock_rejects_second_writer_and_allows_console_read_only() {
    let dir = temp_dir("arc02-cli-lock");
    drop(MessageStore::open(&dir.join("messages.db")).unwrap());
    let mut node = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(node.stdout.take().unwrap());
    let mut ready = String::new();
    reader.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("asend-node ready"), "ready={ready:?}");

    let second = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("node")
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(second.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("already in use"), "stderr={stderr}");

    let console = Command::new(env!("CARGO_BIN_EXE_asend-cli"))
        .arg("console")
        .arg("--data-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        console.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&console.stderr)
    );
    assert!(String::from_utf8_lossy(&console.stdout).starts_with("console messages=0"));

    let status = Command::new("kill")
        .args(["-TERM", &node.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(node.wait().unwrap().code(), Some(143));
    std::fs::remove_dir_all(&dir).unwrap();
}
