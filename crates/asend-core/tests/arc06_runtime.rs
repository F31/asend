use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::business::{connect_business, BusinessConfig, ProviderPolicy};
use asend_core::identity::generate_identity_at;
use asend_core::runtime::{NodeRuntime, RuntimeContext};
use asend_core::scheduler::Priority;
use asend_core::transfer::{FileTransferService, TransferOptions};
use asend_kernel::config::RuntimeConfig;
use asend_kernel::config::MAX_CONNECTIONS;
use asend_kernel::BindingStore;
use asend_kernel::Subject;
use asend_kernel::{FileManifest, ManifestEntry, TransferKey, TransferState};
use asend_kernel::{LoadControl, LoadError};
use asend_protocol::{Block, Envelope, Message};
use asend_store_sqlite::FileManager;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn subject(tag: u8) -> Subject {
    let mut domain = [0u8; 16];
    let mut peer = [0u8; 16];
    domain[0] = tag;
    domain[15] = 0xa1;
    peer[0] = tag;
    peer[15] = 0xa2;
    Subject::new(domain, peer)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-arc06-{tag}-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn single_data_acceptor_routes_two_authorized_senders_interleaved() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(60);
    let receiver_subj = subject(1);
    let receiver_id = Arc::new(generate_identity_at(t, 6101).unwrap());
    let receiver_pin = receiver_id.endpoint_id();
    let sender1_id = Arc::new(generate_identity_at(t, 6102).unwrap());
    let sender2_id = Arc::new(generate_identity_at(t, 6103).unwrap());
    let sender1_subj = subject(2);
    let sender2_subj = subject(3);
    let sender1_pin = sender1_id.endpoint_id();
    let sender2_pin = sender2_id.endpoint_id();
    let mut receiver_bindings = BindingStore::new();
    for (subject, pin) in [(sender1_subj, sender1_pin), (sender2_subj, sender2_pin)] {
        receiver_bindings
            .register_pending(subject.domain_id, subject.peer_id, pin, t, deadline)
            .unwrap();
    }
    let caps = ["durable_receipt", "envelope", "file_v1", "route_epoch"];
    let receiver_cfg = BusinessConfig::new(
        receiver_subj.domain_id,
        receiver_subj.peer_id,
        &caps,
        &["file_v1"],
        65_536,
    )
    .unwrap();
    let runtime = NodeRuntime::start(RuntimeConfig {
        sample_interval: Duration::from_millis(10),
        shutdown_timeout: Duration::from_secs(2),
        ..RuntimeConfig::default()
    })
    .unwrap();
    let biz_addr = runtime
        .listen("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let data_addr = runtime
        .listen_data("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    runtime
        .start_data_acceptor(Arc::clone(&receiver_id), vec![])
        .unwrap();
    let receiver_service = FileTransferService::new(runtime.context());

    let base = uniq("interleaved");
    let receiver_root = base.join("receiver");
    let mut manifests = Vec::new();
    for (index, sender_subj) in [(0usize, sender1_subj), (1usize, sender2_subj)] {
        let sender_dir = base.join(format!("sender-{index}"));
        std::fs::create_dir_all(&sender_dir).unwrap();
        let content = vec![0x40 + index as u8; 8192];
        std::fs::write(sender_dir.join(format!("file-{index}.bin")), &content).unwrap();
        let transfer_id = [0x30 + index as u8; 16];
        let manifest = FileManifest::build(
            transfer_id,
            4096,
            vec![
                ManifestEntry::new(1, &format!("file-{index}.bin"), content.len() as u64, 1)
                    .unwrap(),
            ],
        )
        .unwrap();
        manifests.push((sender_subj, sender_dir, manifest));
    }

    let mut sender_tasks = Vec::new();
    for (index, (sender_subj, sender_dir, manifest)) in manifests.into_iter().enumerate() {
        let sender_id = if index == 0 {
            Arc::clone(&sender1_id)
        } else {
            Arc::clone(&sender2_id)
        };
        let sender_pin = if index == 0 { sender1_pin } else { sender2_pin };
        let sender_cfg = BusinessConfig::new(
            sender_subj.domain_id,
            sender_subj.peer_id,
            &caps,
            &["file_v1"],
            65_536,
        )
        .unwrap();
        let mut bindings = BindingStore::new();
        bindings
            .register_pending(
                receiver_subj.domain_id,
                receiver_subj.peer_id,
                receiver_pin,
                t,
                deadline,
            )
            .unwrap();
        // Start the second sender slightly later so control/data connects interleave.
        let delay = if index == 0 {
            Duration::ZERO
        } else {
            Duration::from_millis(20)
        };
        let task_addr = biz_addr;
        let task_data_addr = data_addr;
        sender_tasks.push(tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let mut conn = connect_business(
                task_addr,
                &ProviderPolicy::default(),
                sender_id.as_ref(),
                &sender_cfg,
                receiver_pin,
                &[],
                &mut bindings,
                t,
            )
            .await
            .unwrap();
            let service =
                FileTransferService::new(RuntimeContext::new(Arc::new(LoadControl::new(8))));
            let echo = service
                .send(
                    &mut conn,
                    [0x11; 16],
                    receiver_subj,
                    task_data_addr,
                    sender_id.as_ref(),
                    receiver_pin,
                    &manifest,
                    &sender_dir,
                    &[],
                    TransferOptions::default(),
                )
                .await
                .unwrap();
            (sender_pin, sender_subj, echo)
        }));
    }

    let mut receiver_tasks = Vec::new();
    for _ in 0..2 {
        let connection = runtime
            .accept_one(
                &ProviderPolicy::default(),
                receiver_id.as_ref(),
                &receiver_cfg,
                None,
                &[],
                &mut receiver_bindings,
                t,
            )
            .await
            .unwrap();
        let peer_pin = connection.peer_endpoint_id();
        let hello = connection.peer_hello();
        let origin = Subject::new(
            hello.domain_id.as_slice().try_into().unwrap(),
            hello.peer_id.as_slice().try_into().unwrap(),
        );
        let service = receiver_service.clone();
        let identity = Arc::clone(&receiver_id);
        let recv_db = receiver_root.join("files.sqlite");
        let recv_root = receiver_root.join("root");
        receiver_tasks.push(tokio::spawn(async move {
            let mut connection = connection;
            let mgr = FileManager::open(&recv_db, &recv_root).unwrap();
            let result = service
                .receive(
                    &mut connection,
                    [0x22; 16],
                    origin,
                    identity.as_ref(),
                    Some(peer_pin),
                    &mgr,
                    receiver_subj,
                    now_ms(),
                    TransferOptions::default(),
                )
                .await;
            (origin, result, mgr)
        }));
    }

    let mut saved = Vec::new();
    for task in sender_tasks {
        saved.push(task.await.unwrap());
    }
    assert_eq!(saved.len(), 2);
    for task in receiver_tasks {
        let (origin, result, mgr) = task.await.unwrap();
        let echo = result.unwrap();
        assert_eq!(echo.final_digest.len(), 32);
        let key = TransferKey::new(receiver_subj, origin, receiver_pin, echo.transfer_id);
        assert_eq!(mgr.status(&key).unwrap().state, TransferState::Saved);
    }
    let output0 = std::fs::read(receiver_root.join("root/output/file-0.bin")).unwrap();
    let output1 = std::fs::read(receiver_root.join("root/output/file-1.bin")).unwrap();
    assert_eq!(output0, vec![0x40; 8192]);
    assert_eq!(output1, vec![0x41; 8192]);
    assert_eq!(runtime.data_router().pending_routes(), 0);
    runtime.shutdown(SystemTime::now()).await.unwrap();
    std::fs::remove_dir_all(base).unwrap();
}

#[tokio::test]
async fn runtime_budget_caps_connections_disk_jobs_and_releases_on_cancel_exit() {
    let runtime = NodeRuntime::start(RuntimeConfig {
        concurrency: 4,
        sample_interval: Duration::from_millis(5),
        shutdown_timeout: Duration::from_secs(2),
        ..RuntimeConfig::default()
    })
    .unwrap();
    let context = runtime.context();
    let load = context.load();
    let mut connection_permits = Vec::new();
    for _ in 0..MAX_CONNECTIONS {
        connection_permits.push(load.try_acquire_connection().unwrap());
    }
    assert!(matches!(
        load.try_acquire_connection(),
        Err(LoadError::TooManyItems)
    ));
    drop(connection_permits);
    assert_eq!(load.budget.snapshot().connections, 0);

    let mut disk_permits = Vec::new();
    for _ in 0..8 {
        disk_permits.push(load.try_acquire_disk_job().unwrap());
    }
    assert!(matches!(load.try_acquire_disk_job(), Err(LoadError::Busy)));
    drop(disk_permits);
    assert_eq!(load.budget.snapshot().disk_jobs, 0);

    let scheduler = context.scheduler();
    let target_a = subject(11);
    let target_b = subject(12);
    scheduler
        .submit_app([1; 16], target_a, Priority::P2, 1024)
        .unwrap();
    scheduler
        .submit_app([2; 16], target_b, Priority::P2, 1024)
        .unwrap();
    scheduler.submit_control([1; 16], target_a, 64).unwrap();
    let block_data = vec![0x5a; 4096];
    let work_id = scheduler
        .submit_classified_message(
            [1; 16],
            target_a,
            Message::Block(Block {
                file_id: 1,
                offset: 0,
                digest: asend_kernel::blake3_32(&block_data).to_vec(),
                data: block_data,
            }),
            SystemTime::now(),
        )
        .unwrap();
    let drained = scheduler.drain_data_batch(1);
    assert_eq!(drained.len(), 1);
    assert_eq!(load.budget.snapshot().tx_slots, 1);
    assert!(scheduler.cancel_in_flight(drained[0].id));
    assert_eq!(load.budget.snapshot().tx_slots, 0);
    assert_eq!(load.budget.snapshot().app_items, 2);
    assert_eq!(load.budget.snapshot().control_items, 1);

    // Multiple sessions share the same global budget; per-endpoint limit still applies.
    for _ in 0..64 {
        scheduler
            .submit_app([3; 16], target_a, Priority::P2, 16)
            .unwrap();
    }
    assert!(matches!(
        scheduler.submit_app([3; 16], target_a, Priority::P2, 16),
        Err(LoadError::PerEndpointLimit)
    ));

    let report = runtime.shutdown(SystemTime::now()).await.unwrap();
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(load.budget.snapshot().control_items, 0);
    assert_eq!(load.budget.snapshot().tx_slots, 0);
    assert_eq!(load.budget.snapshot().rx_slots, 0);
    assert_eq!(scheduler.stats().in_flight, 0);
    assert_eq!(report.paused_unfinished, 0);
    assert!(report.checkpoint_saved);
    let _ = work_id;
}

#[tokio::test]
async fn small_message_is_scheduled_alongside_large_file_work() {
    let context = RuntimeContext::new(Arc::new(LoadControl::new(4)));
    let scheduler = context.scheduler();
    let file_target = subject(21);
    let message_target = subject(22);
    let small = Envelope {
        message_id: vec![1; 16],
        conversation_id: vec![2; 16],
        target: message_target.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"small".to_vec(),
        created_ms: now_ms(),
        ttl_seconds: 60,
        delivery: 3,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    };
    scheduler
        .submit_classified_message(
            [1; 16],
            file_target,
            Message::Envelope(small.clone()),
            SystemTime::now(),
        )
        .unwrap();
    let mut data_ids = Vec::new();
    for index in 0..4u64 {
        let data = vec![0x33; 1024];
        let id = scheduler
            .submit_classified_message(
                [1; 16],
                file_target,
                Message::Block(Block {
                    file_id: 1,
                    offset: index * 1024,
                    digest: asend_kernel::blake3_32(&data).to_vec(),
                    data,
                }),
                SystemTime::now(),
            )
            .unwrap();
        data_ids.push(id);
    }
    let data_work = scheduler.drain_data_batch(4);
    assert_eq!(data_work.len(), 4);
    scheduler.complete(&data_work[0]);
    let app_work = scheduler.drain_batch_for([1; 16], 1);
    assert_eq!(app_work.len(), 1);
    assert_eq!(app_work[0].priority, Priority::P2);
    for work in &data_work[1..] {
        scheduler.complete(work);
    }
    scheduler.complete(&app_work[0]);
    assert_eq!(scheduler.stats().in_flight, 0);
    assert_eq!(context.load().budget.snapshot().tx_slots, 0);
    assert_eq!(context.load().budget.snapshot().app_items, 0);
    let _ = data_ids;
}
