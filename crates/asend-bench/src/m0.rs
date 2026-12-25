use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, BusinessConfig, ProviderPolicy,
};
use asend_core::data::DataAcceptor;
use asend_core::duplex::BusinessDuplex;
use asend_core::hashing::blake3_file;
use asend_core::identity::generate_identity_at;
use asend_core::runtime::RuntimeContext;
use asend_core::transfer::{FileTransferService, TransferOptions};
use asend_kernel::BindingStore;
use asend_kernel::LoadControl;
use asend_kernel::Subject;
use asend_kernel::{FileManifest, ManifestEntry};
use asend_protocol::{Message, Ping};
use asend_store_sqlite::FileManager;

const SOURCE_GEN_CHUNK: usize = 1024 * 1024;

pub struct Config {
    file_bytes: u64,
    messages: usize,
    rounds: usize,
    block_bytes: u32,
    sample_ms: usize,
}

impl Config {
    pub fn from_args(map: &HashMap<String, String>) -> Result<Self, String> {
        let file_bytes = opt_u64(map, "file-bytes", 1024 * 1024)?;
        let messages = opt_usize(map, "messages", 100)?;
        let rounds = opt_usize(map, "rounds", 1)?;
        let block_bytes_u64 = opt_u64(map, "block-bytes", 65_536)?;
        let sample_ms = opt_usize(map, "sample-ms", 100)?;
        if sample_ms == 0 {
            return Err("sample-ms must be positive".into());
        }
        if rounds == 0 {
            return Err("rounds must be positive".into());
        }
        if block_bytes_u64 == 0 || block_bytes_u64 > 4 * 1024 * 1024 {
            return Err("block-bytes must be 1..=4194304".into());
        }
        Ok(Self {
            file_bytes,
            messages,
            rounds,
            block_bytes: block_bytes_u64 as u32,
            sample_ms,
        })
    }
}

fn opt_u64(map: &HashMap<String, String>, key: &str, default: u64) -> Result<u64, String> {
    match map.get(key) {
        Some(raw) => raw.parse().map_err(|_| format!("invalid --{key}: {raw}")),
        None => Ok(default),
    }
}

fn opt_usize(map: &HashMap<String, String>, key: &str, default: usize) -> Result<usize, String> {
    match map.get(key) {
        Some(raw) => raw.parse().map_err(|_| format!("invalid --{key}: {raw}")),
        None => Ok(default),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "asend-m0accept-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn subject(tag: u8) -> Subject {
    let mut domain = [0u8; 16];
    let mut peer = [0u8; 16];
    domain[0] = tag;
    domain[15] = 0x41;
    peer[0] = tag;
    peer[15] = 0x42;
    Subject::new(domain, peer)
}

fn generate_source(path: &Path, size: u64) -> Result<(), String> {
    let mut file = File::create(path).map_err(|e| e.to_string())?;
    let chunk = vec![0x5au8; SOURCE_GEN_CHUNK];
    let mut remaining = size;
    while remaining > 0 {
        let len = (remaining as usize).min(chunk.len());
        file.write_all(&chunk[..len]).map_err(|e| e.to_string())?;
        remaining -= len as u64;
    }
    file.sync_all().map_err(|e| e.to_string())
}

fn percentile_us(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((p * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted[idx.min(sorted.len() - 1)]
}

fn rss_field_kb(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn rss_hwm_kb() -> Option<u64> {
    rss_field_kb("VmHWM:")
}

fn rss_current_kb() -> Option<u64> {
    rss_field_kb("VmRSS:")
}

fn binding_for(remote: Subject, remote_pin: [u8; 32], t: SystemTime) -> BindingStore {
    let mut store = BindingStore::new();
    let _ = store.register_pending(
        remote.domain_id,
        remote.peer_id,
        remote_pin,
        t,
        t + Duration::from_secs(3600),
    );
    store
}

fn business_config(subject: Subject) -> Result<BusinessConfig, String> {
    BusinessConfig::from_profile(
        subject.domain_id,
        subject.peer_id,
        asend_kernel::config::CAPABILITY_FILE_TRANSFER,
    )
    .map_err(|e| e.to_string())
}

async fn run_round(
    round: usize,
    cfg: &Config,
) -> Result<(u64, u64, u64, u64, u64, u64, u64, u64), String> {
    let t = SystemTime::now();
    let sender_subj = subject(1);
    let receiver_subj = subject(2);
    let sender_id = generate_identity_at(t, 2000 + round as u64).map_err(|e| e.to_string())?;
    let receiver_id = generate_identity_at(t, 3000 + round as u64).map_err(|e| e.to_string())?;
    let sender_pin = sender_id.endpoint_id();
    let receiver_pin = receiver_id.endpoint_id();
    let policy = ProviderPolicy::default();
    let sender_cfg = business_config(sender_subj)?;
    let receiver_cfg = business_config(receiver_subj)?;
    let dir = temp_dir(&format!("r{round}"));
    let source_dir = dir.join("source");
    let recv_root = dir.join("recv");
    let recv_db = dir.join("recv.sqlite");
    fs::create_dir_all(&source_dir).map_err(|e| e.to_string())?;
    let source_file = source_dir.join("payload.bin");
    generate_source(&source_file, cfg.file_bytes)?;
    let manifest = FileManifest::build(
        [0x5au8; 16],
        cfg.block_bytes,
        vec![ManifestEntry::new(1, "payload.bin", cfg.file_bytes, 1).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    let (source_size, source_digest) = blake3_file(&source_file).map_err(|e| e.to_string())?;

    let file_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .map_err(|e| e.to_string())?;
    let file_addr = file_listener.local_addr().map_err(|e| e.to_string())?;
    let msg_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .map_err(|e| e.to_string())?;
    let msg_addr = msg_listener.local_addr().map_err(|e| e.to_string())?;
    let data_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let data_addr = data_listener.local_addr().map_err(|e| e.to_string())?;

    let sample_interval = Duration::from_millis(cfg.sample_ms as u64);
    let (sample_stop_tx, mut sample_stop_rx) = tokio::sync::watch::channel(false);
    let rss_sampler = tokio::spawn(async move {
        let mut samples = Vec::new();
        let mut ticker = tokio::time::interval(sample_interval);
        loop {
            tokio::select! {
                changed = sample_stop_rx.changed() => {
                    if changed.is_err() || *sample_stop_rx.borrow() {
                        break;
                    }
                }
                _ = ticker.tick() => {
                    if let Some(rss) = rss_current_kb() {
                        samples.push(rss);
                    }
                }
            }
        }
        samples
    });

    let recv_context = RuntimeContext::new(Arc::new(LoadControl::new(8)));
    let recv_load = recv_context.load();
    let data_acceptor = DataAcceptor::start(
        data_listener,
        Arc::new(receiver_id.clone()),
        vec![],
        recv_context.data_router(),
        recv_load.clone(),
    );
    let receiver_file_id = receiver_id.clone();
    let receiver_file_cfg = receiver_cfg.clone();
    let receiver_file_root = recv_root.clone();
    let receiver_file_bindings = binding_for(sender_subj, sender_pin, t);
    let file_receiver = tokio::spawn(async move {
        let mut bindings = receiver_file_bindings;
        let mut conn = accept_business(
            &file_listener,
            &policy,
            &receiver_file_id,
            &receiver_file_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .map_err(|e| e.to_string())?;
        let mgr = FileManager::open(&recv_db, &receiver_file_root).map_err(|e| e.to_string())?;
        let service = FileTransferService::new(recv_context);
        service
            .receive(
                &mut conn,
                [2u8; 16],
                sender_subj,
                &receiver_file_id,
                Some(sender_pin),
                &mgr,
                receiver_subj,
                now_ms(),
                TransferOptions::default(),
            )
            .await
            .map_err(|e| e.to_string())
    });

    let receiver_msg_id = receiver_id.clone();
    let receiver_msg_cfg = receiver_cfg.clone();
    let receiver_msg_bindings = binding_for(sender_subj, sender_pin, t);
    let msg_receiver = tokio::spawn(async move {
        let mut bindings = receiver_msg_bindings;
        let mut conn = accept_business(
            &msg_listener,
            &policy,
            &receiver_msg_id,
            &receiver_msg_cfg,
            None,
            &[],
            &mut bindings,
            t,
        )
        .await
        .map_err(|e| e.to_string())?;
        let mut received = 0usize;
        loop {
            match conn.receive().await {
                Ok(Message::Ping(_)) => received += 1,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        Ok::<usize, String>(received)
    });

    let sender_context = RuntimeContext::new(Arc::new(LoadControl::new(8)));
    let sender_load = sender_context.load();
    let sender_scheduler = sender_context.scheduler();
    let sender_file_bindings = binding_for(receiver_subj, receiver_pin, t);
    let sender_file_id = sender_id.clone();
    let sender_file_cfg = sender_cfg.clone();
    let file_sender = tokio::spawn(async move {
        let mut bindings = sender_file_bindings;
        let mut conn = connect_business(
            file_addr,
            &policy,
            &sender_file_id,
            &sender_file_cfg,
            receiver_pin,
            &[],
            &mut bindings,
            t,
        )
        .await
        .map_err(|e| e.to_string())?;
        let started = Instant::now();
        let service = FileTransferService::new(sender_context);
        let echo = service
            .send(
                &mut conn,
                [1u8; 16],
                receiver_subj,
                data_addr,
                &sender_file_id,
                receiver_pin,
                &manifest,
                &source_dir,
                &[],
                TransferOptions::default(),
            )
            .await
            .map_err(|e| e.to_string())?;
        Ok::<_, String>((started.elapsed(), echo.final_digest))
    });

    let sender_msg_bindings = binding_for(receiver_subj, receiver_pin, t);
    let message_count = cfg.messages;
    let msg_sender = tokio::spawn(async move {
        let mut bindings = sender_msg_bindings;
        let conn = connect_business(
            msg_addr,
            &policy,
            &sender_id,
            &sender_cfg,
            receiver_pin,
            &[],
            &mut bindings,
            t,
        )
        .await
        .map_err(|e| e.to_string())?;
        let mut duplex = BusinessDuplex::start(
            conn,
            sender_scheduler,
            [2u8; 16],
            receiver_subj,
            Duration::from_millis(5),
        )
        .map_err(|e| e.to_string())?;
        let mut latencies = Vec::with_capacity(message_count);
        let mut failures = 0u64;
        for i in 0..message_count {
            let started = Instant::now();
            duplex
                .send(Message::Ping(Ping {
                    nonce: i as u32 + 1,
                }))
                .await
                .map_err(|e| e.to_string())?;
            loop {
                match duplex.receive().await {
                    Ok(Message::Pong(p)) => {
                        if p.nonce != i as u32 + 1 {
                            failures += 1;
                        }
                        latencies.push(started.elapsed().as_micros() as u64);
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        failures += 1;
                        break;
                    }
                }
            }
        }
        duplex.shutdown().await;
        Ok::<_, String>((latencies, failures))
    });

    let (file_result, file_recv_result, msg_send_result, msg_recv_result) =
        tokio::join!(file_sender, file_receiver, msg_sender, msg_receiver);
    let _ = sample_stop_tx.send(true);
    let samples = rss_sampler.await.unwrap_or_default();
    let rss_min = samples.iter().copied().min().unwrap_or(0);
    let rss_max = samples.iter().copied().max().unwrap_or(0);
    let rss_avg = if samples.is_empty() {
        0
    } else {
        samples.iter().sum::<u64>() / samples.len() as u64
    };
    let (file_duration, file_digest) = file_result
        .map_err(|e| format!("file sender task: {e}"))?
        .map_err(|e| format!("file sender: {e}"))?;
    let file_echo = file_recv_result
        .map_err(|e| format!("file receiver task: {e}"))?
        .map_err(|e| format!("file receiver: {e}"))?;
    let (mut latencies, mut failures) = msg_send_result
        .map_err(|e| format!("message sender task: {e}"))?
        .map_err(|e| format!("message sender: {e}"))?;
    let received_messages = msg_recv_result
        .map_err(|e| format!("message receiver task: {e}"))?
        .map_err(|e| format!("message receiver: {e}"))?;
    if file_echo.final_digest != file_digest {
        return Err("file digest mismatch between sender echo and receiver".into());
    }
    if file_echo.transfer_id != [0x5au8; 16] {
        return Err("file transfer id mismatch".into());
    }
    let (_, receiver_digest) =
        blake3_file(&recv_root.join("output").join("payload.bin")).map_err(|e| e.to_string())?;
    let receiver_size = fs::metadata(recv_root.join("output").join("payload.bin"))
        .map_err(|e| e.to_string())?
        .len();
    if receiver_size != source_size || receiver_digest != source_digest {
        return Err("received file content mismatch".into());
    }
    if received_messages != cfg.messages {
        failures += 1;
    }
    latencies.sort_unstable();
    let p50 = percentile_us(&latencies, 0.50);
    let p95 = percentile_us(&latencies, 0.95);
    let p99 = percentile_us(&latencies, 0.99);
    let max = latencies.last().copied().unwrap_or(0);
    data_acceptor.shutdown().await;
    let peak = sender_load.budget.peak_snapshot();
    let recv_peak = recv_load.budget.peak_snapshot();
    let rss = rss_hwm_kb().unwrap_or(0);
    println!(
        "M0_ROUND round={round} file_ok=true file_ms={} file_bytes={} messages={} failures={} p50_us={p50} p95_us={p95} p99_us={p99} max_us={max} sender_peak_app_items={} sender_peak_tx_slots={} receiver_peak_tx_slots={} rss_hwm_kb={rss} rss_samples={} rss_min_kb={rss_min} rss_max_kb={rss_max} rss_avg_kb={rss_avg}",
        file_duration.as_millis(),
        cfg.file_bytes,
        cfg.messages,
        failures,
        peak.app_items,
        peak.tx_slots as u64,
        recv_peak.tx_slots as u64,
        samples.len(),
    );
    let _ = fs::remove_dir_all(&dir);
    Ok((
        file_duration.as_micros() as u64,
        p50,
        p95,
        p99,
        max,
        failures,
        peak.tx_slots as u64,
        recv_peak.tx_slots as u64,
    ))
}

pub async fn run(map: HashMap<String, String>) -> Result<(), String> {
    let cfg = Config::from_args(&map)?;
    let mut total_failures = 0u64;
    for round in 1..=cfg.rounds {
        let (_, _, _, _, _, failures, _, _) = run_round(round, &cfg).await?;
        total_failures += failures;
    }
    println!(
        "M0_SUMMARY rounds={} file_bytes={} messages={} failures={total_failures}",
        cfg.rounds, cfg.file_bytes, cfg.messages
    );
    if total_failures > 0 {
        return Err(format!("{total_failures} message failures"));
    }
    Ok(())
}
