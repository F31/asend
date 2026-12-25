use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_core::identity::{generate_identity_at, save_identity_to_dir};
use asend_kernel::BindingStore;
use asend_kernel::{DeliveryState, StorageError, Subject};
use asend_protocol::{Envelope, Receipt};
use asend_store_sqlite::MessageStore;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_asend-bench")
}

fn unique_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "asend-a06-{tag}-{}-{}-{n}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[derive(Clone, Copy)]
struct Subj {
    domain: [u8; 16],
    peer: [u8; 16],
}

impl Subj {
    fn new(tag: u8) -> Self {
        let mut domain = [0u8; 16];
        let mut peer = [0u8; 16];
        domain[0] = tag;
        domain[15] = 0x91;
        peer[0] = tag;
        peer[15] = 0x92;
        Self { domain, peer }
    }

    fn subject(self) -> Subject {
        Subject::new(self.domain, self.peer)
    }
}

struct Fixture {
    root: PathBuf,
    client_id_dir: PathBuf,
    server_id_dir: PathBuf,
    client_bind: PathBuf,
    server_bind: PathBuf,
    client_db: PathBuf,
    server_db: PathBuf,
    client_subj: Subj,
    server_subj: Subj,
    client_pin: [u8; 32],
    server_pin: [u8; 32],
}

impl Fixture {
    fn new(tag: &str, serial_base: u64) -> Self {
        let root = unique_root(tag);
        let client_id_dir = root.join("client-id");
        let server_id_dir = root.join("server-id");
        let t = SystemTime::now();
        let client_id = generate_identity_at(t, serial_base).unwrap();
        let server_id = generate_identity_at(t, serial_base + 1).unwrap();
        save_identity_to_dir(&client_id, &client_id_dir).unwrap();
        save_identity_to_dir(&server_id, &server_id_dir).unwrap();
        let client_subj = Subj::new(1);
        let server_subj = Subj::new(2);
        let deadline = t + Duration::from_secs(3600);
        let client_bind = root.join("client-binding.json");
        let server_bind = root.join("server-binding.json");
        let mut cb = BindingStore::new();
        cb.register_pending(
            server_subj.domain,
            server_subj.peer,
            server_id.endpoint_id(),
            t,
            deadline,
        )
        .unwrap();
        JsonBindingRepository::from_path(&client_bind)
            .save(0, &cb)
            .unwrap();
        let mut sb = BindingStore::new();
        sb.register_pending(
            client_subj.domain,
            client_subj.peer,
            client_id.endpoint_id(),
            t,
            deadline,
        )
        .unwrap();
        JsonBindingRepository::from_path(&server_bind)
            .save(0, &sb)
            .unwrap();
        Self {
            root: root.clone(),
            client_id_dir,
            server_id_dir,
            client_bind,
            server_bind,
            client_db: root.join("client.sqlite"),
            server_db: root.join("server.sqlite"),
            client_subj,
            server_subj,
            client_pin: client_id.endpoint_id(),
            server_pin: server_id.endpoint_id(),
        }
    }

    fn server_args(&self, mode: &str) -> Vec<String> {
        vec![
            "a06-server".into(),
            "--identity-dir".into(),
            self.server_id_dir.to_string_lossy().into_owned(),
            "--domain".into(),
            hex(&self.server_subj.domain),
            "--peer".into(),
            hex(&self.server_subj.peer),
            "--db".into(),
            self.server_db.to_string_lossy().into_owned(),
            "--binding".into(),
            self.server_bind.to_string_lossy().into_owned(),
            "--mode".into(),
            mode.into(),
        ]
    }

    fn client_args(&self, addr: &str, created_ms: u64, ttl: u32, content: &str) -> Vec<String> {
        vec![
            "a06-client".into(),
            "--identity-dir".into(),
            self.client_id_dir.to_string_lossy().into_owned(),
            "--domain".into(),
            hex(&self.client_subj.domain),
            "--peer".into(),
            hex(&self.client_subj.peer),
            "--binding".into(),
            self.client_bind.to_string_lossy().into_owned(),
            "--target-domain".into(),
            hex(&self.server_subj.domain),
            "--target-peer".into(),
            hex(&self.server_subj.peer),
            "--peer-pin".into(),
            hex(&self.server_pin),
            "--addr".into(),
            addr.into(),
            "--db".into(),
            self.client_db.to_string_lossy().into_owned(),
            "--message-id".into(),
            hex(&[0xaa; 16]),
            "--content".into(),
            content.into(),
            "--created-ms".into(),
            created_ms.to_string(),
            "--ttl".into(),
            ttl.to_string(),
        ]
    }
}

#[allow(clippy::zombie_processes)]
fn start_server(f: &Fixture, mode: &str) -> (Child, String, BufReader<ChildStdout>) {
    let mut child = Command::new(bin())
        .args(f.server_args(mode))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server");
    let stdout = child.stdout.take().expect("server stdout");
    let mut reader = BufReader::new(stdout);
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read ready");
        assert!(n > 0, "server exited before READY");
        if let Some(addr) = line.trim().strip_prefix("READY ") {
            return (child, addr.to_string(), reader);
        }
    }
}

fn finish_server(mut child: Child, mut reader: BufReader<ChildStdout>) -> (ExitStatus, String) {
    let status = child.wait().expect("wait server");
    let mut out = String::new();
    let _ = reader.read_to_string(&mut out);
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut err);
    }
    (status, format!("{out}{err}"))
}

fn run_client(
    f: &Fixture,
    addr: &str,
    created_ms: u64,
    ttl: u32,
    content: &str,
) -> (ExitStatus, String) {
    let output = Command::new(bin())
        .args(f.client_args(addr, created_ms, ttl, content))
        .output()
        .expect("run client");
    (
        output.status,
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn last_line(text: &str) -> String {
    text.lines().last().unwrap_or("").to_string()
}

#[test]
fn crash_before_commit_reports_no_success_then_recovers() {
    let f = Fixture::new("before", 701);
    let created = now_ms();
    let (child, addr, reader) = start_server(&f, "crash-before-commit");
    let (client_status, client_out) = run_client(&f, &addr, created, 3600, "a06-body-1");
    let (server_status, server_out) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=crash-before-commit server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status.code(),
        client_status.code(),
        last_line(&client_out),
        last_line(&server_out)
    );
    assert_eq!(server_status.code(), Some(90));
    assert!(
        !client_status.success(),
        "no success while commit never happened"
    );
    assert!(client_out.contains("CLIENT_NO_RECEIPT"));
    let recv = MessageStore::open(&f.server_db).unwrap();
    assert_eq!(recv.counts().unwrap().messages, 0);
    assert_eq!(recv.counts().unwrap().deliveries, 0);
    let send = MessageStore::open(&f.client_db).unwrap();
    let snap = send
        .delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16],
        )
        .unwrap();
    assert_eq!(snap.state, DeliveryState::Unknown);

    let (child, addr2, reader) = start_server(&f, "normal");
    let (client_status2, client_out2) = run_client(&f, &addr2, created, 3600, "a06-body-1");
    let (server_status2, server_out2) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=crash-before-commit-retry server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status2.code(),
        client_status2.code(),
        last_line(&client_out2),
        last_line(&server_out2)
    );
    assert!(client_status2.success());
    assert_eq!(server_status2.code(), Some(0));
    assert_eq!(recv.counts().unwrap().messages, 1);
    assert_eq!(recv.counts().unwrap().deliveries, 1);
    let snap2 = send
        .delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16],
        )
        .unwrap();
    assert_eq!(snap2.state, DeliveryState::Delivered);
    assert_eq!(snap2.receipt_result, Some(2));
    assert_eq!(send.counts().unwrap().receipt_evidence, 1);
    let _ = std::fs::remove_dir_all(&f.root);
}

#[test]
fn crash_after_commit_lost_receipt_restart_keeps_single_row_and_recovers() {
    let f = Fixture::new("after", 711);
    let created = now_ms();
    let (child, addr, reader) = start_server(&f, "crash-after-commit");
    let (client_status, client_out) = run_client(&f, &addr, created, 3600, "a06-body-2");
    let (server_status, server_out) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=crash-after-commit server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status.code(),
        client_status.code(),
        last_line(&client_out),
        last_line(&server_out)
    );
    assert_eq!(server_status.code(), Some(91));
    assert!(!client_status.success(), "lost receipt must remain unknown");
    assert!(client_out.contains("CLIENT_NO_RECEIPT"));
    let recv = MessageStore::open(&f.server_db).unwrap();
    assert_eq!(recv.counts().unwrap().messages, 1);
    assert_eq!(recv.counts().unwrap().deliveries, 1);
    let send = MessageStore::open(&f.client_db).unwrap();
    let snap = send
        .delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16],
        )
        .unwrap();
    assert_eq!(snap.state, DeliveryState::Unknown);

    let (child, addr2, reader) = start_server(&f, "normal");
    let (client_status2, client_out2) = run_client(&f, &addr2, created, 3600, "a06-body-2");
    let (server_status2, server_out2) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=crash-after-commit-retry server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status2.code(),
        client_status2.code(),
        last_line(&client_out2),
        last_line(&server_out2)
    );
    assert!(client_status2.success());
    assert_eq!(server_status2.code(), Some(0));
    assert!(server_out2.contains("duplicate=true"));
    assert_eq!(recv.counts().unwrap().messages, 1, "single received row");
    assert_eq!(recv.counts().unwrap().deliveries, 1);
    let snap2 = send
        .delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16],
        )
        .unwrap();
    assert_eq!(snap2.state, DeliveryState::Delivered);
    assert_eq!(snap2.receipt_result, Some(2));
    assert_eq!(send.counts().unwrap().receipt_evidence, 1);
    let _ = std::fs::remove_dir_all(&f.root);
}

#[test]
fn expired_and_revoked_rejected_without_receipt_or_rows() {
    let f = Fixture::new("expired", 721);
    let old_created = now_ms().saturating_sub(5000);
    let (child, addr, reader) = start_server(&f, "normal");
    let (client_status, client_out) = run_client(&f, &addr, old_created, 1, "a06-body-3");
    let (server_status, server_out) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=expired server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status.code(),
        client_status.code(),
        last_line(&client_out),
        last_line(&server_out)
    );
    assert_eq!(server_status.code(), Some(3));
    assert!(!client_status.success());
    assert!(server_out.contains("SERVER_RECEIVE_ERR"));
    let recv = MessageStore::open(&f.server_db).unwrap();
    assert_eq!(recv.counts().unwrap().messages, 0);
    assert_eq!(recv.counts().unwrap().deliveries, 0);
    let send = MessageStore::open(&f.client_db).unwrap();
    assert_ne!(
        send.delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16]
        )
        .unwrap()
        .state,
        DeliveryState::Delivered
    );
    let _ = std::fs::remove_dir_all(&f.root);

    let f = Fixture::new("revoked", 731);
    JsonBindingRepository::from_path(&f.server_bind)
        .revoke(f.client_pin)
        .unwrap();
    let created = now_ms();
    let (child, addr, reader) = start_server(&f, "normal");
    let (client_status, client_out) = run_client(&f, &addr, created, 3600, "a06-body-4");
    let (server_status, server_out) = finish_server(child, reader);
    println!(
        "A06_TIMELINE scenario=revoked server_exit={:?} client_exit={:?} client_out={} server_out={}",
        server_status.code(),
        client_status.code(),
        last_line(&client_out),
        last_line(&server_out)
    );
    assert_eq!(server_status.code(), Some(4));
    assert!(!client_status.success());
    assert!(client_out.contains("CLIENT_CONNECT_ERR"));
    let recv = MessageStore::open(&f.server_db).unwrap();
    assert_eq!(recv.counts().unwrap().messages, 0);
    let send = MessageStore::open(&f.client_db).unwrap();
    let snap = send
        .delivery(
            f.client_subj.subject(),
            f.server_subj.subject(),
            f.server_pin,
            &[0xaa; 16],
        )
        .unwrap();
    assert_eq!(snap.state, DeliveryState::Queued);
    let _ = std::fs::remove_dir_all(&f.root);
}

#[test]
fn late_receipt_recovers_unknown_and_wrong_endpoint_keeps_state() {
    let root = unique_root("late");
    let store = MessageStore::open(&root.join("store.sqlite")).unwrap();
    let sender = Subj::new(41).subject();
    let receiver = Subj::new(42).subject();
    let sender_pin = [0x11u8; 32];
    let receiver_pin = [0x22u8; 32];
    let now = now_ms();
    let env = Envelope {
        message_id: vec![0xbb; 16],
        conversation_id: vec![0xcc; 16],
        target: receiver.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"late".to_vec(),
        created_ms: now,
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    store
        .prepare_outbound(sender, receiver, receiver_pin, &env, now)
        .unwrap();
    assert_eq!(
        store
            .begin_attempt(sender, receiver, receiver_pin, &env.message_id)
            .unwrap()
            .state,
        DeliveryState::AckWait
    );
    assert_eq!(
        store
            .mark_unknown(sender, receiver, receiver_pin, &env.message_id)
            .unwrap()
            .state,
        DeliveryState::Unknown
    );

    let wrong = Receipt {
        message_id: env.message_id.clone(),
        result: 2,
        endpoint_id: sender_pin.to_vec(),
    };
    assert!(matches!(
        store.apply_receipt(sender, receiver, receiver_pin, receiver_pin, &wrong),
        Err(StorageError::ReceiptEndpointMismatch)
    ));
    assert_eq!(
        store
            .delivery(sender, receiver, receiver_pin, &env.message_id)
            .unwrap()
            .state,
        DeliveryState::Unknown
    );

    let good = Receipt {
        message_id: env.message_id.clone(),
        result: 2,
        endpoint_id: receiver_pin.to_vec(),
    };
    assert_eq!(
        store
            .apply_receipt(sender, receiver, receiver_pin, receiver_pin, &good)
            .unwrap()
            .state,
        DeliveryState::Delivered
    );

    let weak = Receipt {
        message_id: env.message_id.clone(),
        result: 3,
        endpoint_id: receiver_pin.to_vec(),
    };
    assert_eq!(
        store
            .apply_receipt(sender, receiver, receiver_pin, receiver_pin, &weak)
            .unwrap()
            .state,
        DeliveryState::Delivered
    );
    assert!(matches!(
        store.apply_receipt(sender, receiver, receiver_pin, receiver_pin, &wrong),
        Err(StorageError::ReceiptEndpointMismatch)
    ));
    assert_eq!(
        store
            .delivery(sender, receiver, receiver_pin, &env.message_id)
            .unwrap()
            .state,
        DeliveryState::Delivered
    );
    println!(
        "A06_TIMELINE scenario=late-receipt final_state=Delivered counts={:?}",
        store.counts().unwrap()
    );
    let _ = std::fs::remove_dir_all(&root);
}
