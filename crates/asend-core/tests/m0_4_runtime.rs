use std::time::{Duration, SystemTime};

use asend_core::load::{Lifecycle, LoadError};
use asend_core::runtime::{NodeRuntime, RuntimeConfig};
use asend_core::scheduler::Priority;
use asend_core::storage::Subject;

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    p[0] = tag;
    Subject::new(d, p)
}

#[test]
fn runtime_defaults_keep_extensions_and_public_upload_off() {
    let config = RuntimeConfig::default();
    assert_eq!(config.concurrency, 8);
    assert_eq!(config.sample_interval, Duration::from_secs(1));
    assert_eq!(config.shutdown_timeout, Duration::from_secs(5));
    assert!(!config.extensions_enabled);
    assert!(!config.auto_public);
    assert!(!config.contribute_uploads);
    assert!(matches!(
        NodeRuntime::start(RuntimeConfig {
            concurrency: 0,
            ..RuntimeConfig::default()
        }),
        Err(LoadError::InvalidSize)
    ));
    assert!(matches!(
        NodeRuntime::start(RuntimeConfig {
            sample_interval: Duration::ZERO,
            ..RuntimeConfig::default()
        }),
        Err(LoadError::InvalidSize)
    ));
    assert!(matches!(
        NodeRuntime::start(RuntimeConfig {
            shutdown_timeout: Duration::ZERO,
            ..RuntimeConfig::default()
        }),
        Err(LoadError::InvalidSize)
    ));
}

#[tokio::test]
async fn runtime_starts_scheduler_and_shutdown_pauses_queued_work() {
    let runtime = NodeRuntime::start(RuntimeConfig {
        concurrency: 4,
        sample_interval: Duration::from_millis(5),
        shutdown_timeout: Duration::from_secs(2),
        ..RuntimeConfig::default()
    })
    .unwrap();
    let load = runtime.load();
    let scheduler = runtime.scheduler();
    let ep = [0x11; 16];
    let target = subj(11);
    scheduler.submit_app(ep, target, Priority::P2, 128).unwrap();
    assert_eq!(scheduler.stats().app_items, 1);
    assert_eq!(load.budget.snapshot().app_items, 1);
    let report = runtime.shutdown(SystemTime::now()).await.unwrap();
    assert_eq!(load.lifecycle(), Lifecycle::Stopped);
    assert_eq!(scheduler.stats().app_items, 0);
    assert_eq!(scheduler.stats().paused_on_shutdown, 1);
    assert_eq!(scheduler.stats().paused_items, 0);
    assert_eq!(scheduler.stats().in_flight, 0);
    assert_eq!(load.budget.snapshot().app_items, 0);
    assert_eq!(report.paused_unfinished, 0);
    assert!(report.checkpoint_saved);
    assert!(!report.timed_out);
    assert_eq!(load.handles(), 0);
    assert_eq!(load.timers(), 0);
    assert!(matches!(
        scheduler.submit_control(ep, target, 16),
        Err(LoadError::Busy)
    ));
}

#[tokio::test]
async fn runtime_listener_accepts_approved_business_connection_and_shuts_down() {
    use asend_core::business::{connect_business, BusinessConfig, ProviderPolicy};
    use asend_core::identity::generate_identity_at;
    use asend_core::pairing::BindingStore;

    let now = SystemTime::now();
    let deadline = now + Duration::from_secs(120);
    let server_id = generate_identity_at(now, 901).unwrap();
    let client_id = generate_identity_at(now, 902).unwrap();
    let server_d = [0x31; 16];
    let server_p = [0x32; 16];
    let client_d = [0x41; 16];
    let client_p = [0x42; 16];
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), now, deadline)
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), now, deadline)
        .unwrap();
    let server_cfg = BusinessConfig::new(
        server_d,
        server_p,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .unwrap();
    let client_cfg = BusinessConfig::new(
        client_d,
        client_p,
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .unwrap();
    let policy = ProviderPolicy::default();
    let mut runtime = NodeRuntime::start(RuntimeConfig {
        sample_interval: Duration::from_millis(5),
        shutdown_timeout: Duration::from_secs(2),
        ..RuntimeConfig::default()
    })
    .unwrap();
    let addr = runtime
        .listen("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    assert_eq!(runtime.local_addr(), Some(addr));
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let server_task = tokio::spawn(async move {
        let connection = runtime
            .accept_one(
                &policy,
                &server_id,
                &server_cfg,
                None,
                &[],
                &mut server_store,
                now,
            )
            .await
            .unwrap();
        assert!(server_store.is_active(client_pin, now));
        assert_eq!(connection.peer_endpoint_id(), client_pin);
        let report = runtime.shutdown(SystemTime::now()).await.unwrap();
        (connection, server_store, report)
    });
    let client_conn = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        now,
    )
    .await
    .unwrap();
    assert!(client_store.is_active(server_pin, now));
    assert_eq!(client_conn.peer_endpoint_id(), server_pin);
    let (server_conn, store, report) = server_task.await.unwrap();
    assert!(store.is_active(client_pin, now));
    assert_eq!(server_conn.peer_endpoint_id(), client_pin);
    assert!(report.checkpoint_saved);
    assert!(!report.timed_out);
}

#[tokio::test]
async fn runtime_accept_without_listener_is_rejected() {
    use asend_core::business::{BusinessConfig, ProviderPolicy};
    use asend_core::identity::generate_identity_at;
    use asend_core::pairing::BindingStore;

    let runtime = NodeRuntime::start(RuntimeConfig::default()).unwrap();
    let now = SystemTime::now();
    let identity = generate_identity_at(now, 903).unwrap();
    let config = BusinessConfig::new(
        [0x51; 16],
        [0x52; 16],
        &["envelope", "durable_receipt"],
        &[],
        65_536,
    )
    .unwrap();
    let mut bindings = BindingStore::new();
    assert!(runtime
        .accept_one(
            &ProviderPolicy::default(),
            &identity,
            &config,
            None,
            &[],
            &mut bindings,
            now,
        )
        .await
        .is_err());
    runtime.shutdown(now).await.unwrap();
}
