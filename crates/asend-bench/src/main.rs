use std::collections::HashMap;
use std::path::PathBuf;
use std::process::exit;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::identity::load_identity_from_dir;
use asend_kernel::config::CAPABILITY_MESSAGING;
use asend_kernel::{DeliveryState, Subject};
use asend_protocol::{Envelope, Message};
use asend_store_sqlite::MessageStore;

mod m0;

fn args() -> HashMap<String, String> {
    let raw: Vec<String> = std::env::args().skip(2).collect();
    let mut map = HashMap::new();
    let mut i = 0;
    while i + 1 < raw.len() {
        if let Some(key) = raw[i].strip_prefix("--") {
            map.insert(key.to_string(), raw[i + 1].clone());
            i += 2;
        } else {
            i += 1;
        }
    }
    map
}

fn req<'a>(map: &'a HashMap<String, String>, key: &str) -> &'a str {
    match map.get(key) {
        Some(v) => v,
        None => {
            eprintln!("missing --{key}");
            exit(64);
        }
    }
}

fn parse_hex(s: &str) -> Vec<u8> {
    if !s.len().is_multiple_of(2) {
        eprintln!("invalid hex length");
        exit(64);
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        match u8::from_str_radix(&s[i..i + 2], 16) {
            Ok(b) => out.push(b),
            Err(_) => {
                eprintln!("invalid hex");
                exit(64);
            }
        }
    }
    out
}

fn parse_hex16(s: &str) -> [u8; 16] {
    parse_hex(s).try_into().unwrap_or_else(|_| {
        eprintln!("expected 16-byte hex");
        exit(64);
    })
}

fn parse_hex32(s: &str) -> [u8; 32] {
    parse_hex(s).try_into().unwrap_or_else(|_| {
        eprintln!("expected 32-byte hex");
        exit(64);
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_millis() as u64
}

fn build_line() {
    println!("BUILD asend-bench {}", env!("CARGO_PKG_VERSION"));
}

async fn run_server(map: HashMap<String, String>) {
    build_line();
    let identity_dir = PathBuf::from(req(&map, "identity-dir"));
    let domain = parse_hex16(req(&map, "domain"));
    let peer = parse_hex16(req(&map, "peer"));
    let db_path = PathBuf::from(req(&map, "db"));
    let binding_path = PathBuf::from(req(&map, "binding"));
    let mode = map.get("mode").map(String::as_str).unwrap_or("normal");
    let listen: std::net::SocketAddr = map
        .get("listen")
        .map(String::as_str)
        .unwrap_or("127.0.0.1:0")
        .parse()
        .expect("listen addr");

    let identity = match load_identity_from_dir(&identity_dir) {
        Ok(id) => id,
        Err(e) => {
            println!("SERVER_ERROR stage=identity error={e}");
            exit(4);
        }
    };
    let cfg = match BusinessConfig::from_profile(domain, peer, CAPABILITY_MESSAGING) {
        Ok(c) => c,
        Err(e) => {
            println!("SERVER_ERROR stage=config error={e}");
            exit(4);
        }
    };
    let bindings_repo = JsonBindingRepository::from_path(&binding_path);
    let binding_snapshot = match bindings_repo.load() {
        Ok(snapshot) => snapshot,
        Err(e) => {
            println!("SERVER_ERROR stage=binding error={e}");
            exit(4);
        }
    };
    let mut bindings = binding_snapshot.store;
    let store = match MessageStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => {
            println!("SERVER_ERROR stage=store error={e}");
            exit(4);
        }
    };
    let policy = ProviderPolicy::default();
    let listener = match bind_business_listener(listen, &policy).await {
        Ok(l) => l,
        Err(e) => {
            println!("SERVER_ERROR stage=bind error={e}");
            exit(4);
        }
    };
    println!("READY {}", listener.local_addr().expect("local addr"));
    use std::io::Write as _;
    let _ = std::io::stdout().flush();

    let t = SystemTime::now();
    let mut conn = match accept_business(
        &listener,
        &policy,
        &identity,
        &cfg,
        None,
        &[],
        &mut bindings,
        t,
    )
    .await
    {
        Ok(c) => c,
        Err(e) => {
            println!("SERVER_ERROR stage=accept error={e}");
            exit(4);
        }
    };
    if let Err(e) = bindings_repo.save(binding_snapshot.revision, &bindings) {
        println!("SERVER_ERROR stage=binding-save error={e}");
        exit(4);
    }

    let envelope = match conn.receive().await {
        Ok(Message::Envelope(env)) => env,
        Ok(other) => {
            println!(
                "SERVER_ERROR stage=receive unexpected={}",
                other.frame_type()
            );
            exit(4);
        }
        Err(e) => {
            println!("SERVER_ERROR stage=receive error={e}");
            exit(4);
        }
    };

    if mode == "crash-before-commit" {
        println!("SERVER_CRASH_BEFORE_COMMIT");
        exit(90);
    }

    let remote = conn.peer_hello();
    let origin = Subject::new(
        remote
            .domain_id
            .as_slice()
            .try_into()
            .expect("origin domain"),
        remote.peer_id.as_slice().try_into().expect("origin peer"),
    );
    let local = Subject::new(domain, peer);
    let local_pin = identity.endpoint_id();
    let res = match store.receive_envelope(local, origin, local_pin, &envelope, now_ms()) {
        Ok(r) => r,
        Err(e) => {
            println!("SERVER_RECEIVE_ERR error={e}");
            exit(3);
        }
    };
    let counts = store.counts().unwrap_or_else(|e| {
        println!("SERVER_ERROR stage=counts error={e}");
        exit(3);
    });

    if mode == "crash-after-commit" {
        println!(
            "SERVER_CRASH_AFTER_COMMIT messages={} deliveries={}",
            counts.messages, counts.deliveries
        );
        exit(91);
    }

    if let Some(receipt) = res.receipt {
        if let Err(e) = conn.send(&Message::Receipt(receipt.clone())).await {
            println!("SERVER_ERROR stage=send-receipt error={e}");
            exit(3);
        }
        println!(
            "SERVER_RECEIPT result={} duplicate={} messages={} deliveries={}",
            receipt.result, res.duplicate, counts.messages, counts.deliveries
        );
    } else {
        println!(
            "SERVER_NO_RECEIPT duplicate={} messages={}",
            res.duplicate, counts.messages
        );
    }
    exit(0);
}

async fn run_client(map: HashMap<String, String>) {
    build_line();
    let identity_dir = PathBuf::from(req(&map, "identity-dir"));
    let domain = parse_hex16(req(&map, "domain"));
    let peer = parse_hex16(req(&map, "peer"));
    let binding_path = PathBuf::from(req(&map, "binding"));
    let target_domain = parse_hex16(req(&map, "target-domain"));
    let target_peer = parse_hex16(req(&map, "target-peer"));
    let peer_pin = parse_hex32(req(&map, "peer-pin"));
    let addr: std::net::SocketAddr = req(&map, "addr").parse().expect("addr");
    let db_path = PathBuf::from(req(&map, "db"));
    let message_id = parse_hex16(req(&map, "message-id"));
    let content = req(&map, "content").as_bytes().to_vec();
    let created_ms: u64 = req(&map, "created-ms").parse().expect("created-ms");
    let ttl_seconds: u32 = req(&map, "ttl").parse().expect("ttl");

    let identity = match load_identity_from_dir(&identity_dir) {
        Ok(id) => id,
        Err(e) => {
            println!("CLIENT_ERROR stage=identity error={e}");
            exit(4);
        }
    };
    let cfg = match BusinessConfig::from_profile(domain, peer, CAPABILITY_MESSAGING) {
        Ok(c) => c,
        Err(e) => {
            println!("CLIENT_ERROR stage=config error={e}");
            exit(4);
        }
    };
    let bindings_repo = JsonBindingRepository::from_path(&binding_path);
    let binding_snapshot = match bindings_repo.load() {
        Ok(snapshot) => snapshot,
        Err(e) => {
            println!("CLIENT_ERROR stage=binding error={e}");
            exit(4);
        }
    };
    let mut bindings = binding_snapshot.store;
    let store = match MessageStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => {
            println!("CLIENT_ERROR stage=store error={e}");
            exit(4);
        }
    };
    let sender = Subject::new(domain, peer);
    let target = Subject::new(target_domain, target_peer);
    let mut conversation_id = [0u8; 16];
    conversation_id[0] = 0xcc;
    let envelope = Envelope {
        message_id: message_id.to_vec(),
        conversation_id: conversation_id.to_vec(),
        target: target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content,
        created_ms,
        ttl_seconds,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    let prepared = match store.prepare_outbound(sender, target, peer_pin, &envelope, now_ms()) {
        Ok(s) => s,
        Err(e) => {
            println!("CLIENT_PREPARE_ERR error={e}");
            exit(7);
        }
    };
    if prepared.state == DeliveryState::Delivered {
        println!("CLIENT_ALREADY_DELIVERED");
        exit(0);
    }
    let policy = ProviderPolicy::default();
    let t = SystemTime::now();
    let mut conn = match connect_business(
        addr,
        &policy,
        &identity,
        &cfg,
        peer_pin,
        &[],
        &mut bindings,
        t,
    )
    .await
    {
        Ok(c) => c,
        Err(e) => {
            println!("CLIENT_CONNECT_ERR state={:?} error={e}", prepared.state);
            exit(5);
        }
    };
    if let Err(e) = bindings_repo.save(binding_snapshot.revision, &bindings) {
        println!("CLIENT_ERROR stage=binding-save error={e}");
        exit(4);
    }
    let _ = store.begin_attempt(sender, target, peer_pin, &envelope.message_id);
    if let Err(e) = conn.send(&Message::Envelope(envelope.clone())).await {
        let _ = store.mark_unknown(sender, target, peer_pin, &envelope.message_id);
        println!("CLIENT_SEND_ERR state=Unknown error={e}");
        exit(6);
    }
    match conn.receive().await {
        Ok(Message::Receipt(receipt)) => {
            match store.apply_receipt(sender, target, peer_pin, peer_pin, &receipt) {
                Ok(snap) => {
                    println!(
                        "CLIENT_DELIVERED state={:?} result={} receipt_result={:?}",
                        snap.state, receipt.result, snap.receipt_result
                    );
                    exit(0);
                }
                Err(e) => {
                    println!("CLIENT_RECEIPT_ERR error={e}");
                    exit(8);
                }
            }
        }
        Ok(other) => {
            let _ = store.mark_unknown(sender, target, peer_pin, &envelope.message_id);
            println!(
                "CLIENT_NO_RECEIPT state=Unknown unexpected={}",
                other.frame_type()
            );
            exit(6);
        }
        Err(e) => {
            let _ = store.mark_unknown(sender, target, peer_pin, &envelope.message_id);
            println!("CLIENT_NO_RECEIPT state=Unknown error={e}");
            exit(6);
        }
    }
}

fn main() {
    let worker = std::thread::Builder::new()
        .name("asend-bench-main".to_string())
        .stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
        .spawn(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
                .build()
                .expect("build asend-bench runtime");
            runtime.block_on(async_main());
        })
        .expect("spawn asend-bench main thread");
    if let Err(payload) = worker.join() {
        std::panic::resume_unwind(payload);
    }
}

async fn async_main() {
    let sub = std::env::args().nth(1).unwrap_or_default();
    match sub.as_str() {
        "a06-server" => run_server(args()).await,
        "a06-client" => run_client(args()).await,
        "m0-accept" => {
            if let Err(error) = m0::run(args()).await {
                eprintln!("M0_ACCEPT_ERROR {error}");
                exit(1);
            }
        }
        _ => {
            println!("asend-bench");
            println!("usage: asend-bench a06-server ... | a06-client ... | m0-accept --file-bytes N --messages M --rounds R --block-bytes K");
        }
    }
}
