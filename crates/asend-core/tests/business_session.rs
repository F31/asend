use std::time::{Duration, SystemTime};

use asend_core::business::{
    accept_business, bind_business_listener, connect_business, negotiate_capabilities,
    BusinessConfig, BusinessError, ProviderPolicy, TransportProvider,
};
use asend_core::identity::{
    generate_identity_at, pairing_client_config, pairing_server_config, BUSINESS_ALPN, PAIR_ALPN,
};
use asend_core::pairing::BindingStore;
use asend_core::protocol::{
    channel_for_frame, encode_message, Envelope, LogicalChannel, Message, Ping,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn now() -> SystemTime {
    SystemTime::now()
}

fn ids(tag: u8) -> ([u8; 16], [u8; 16]) {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x33;
    p[0] = tag;
    p[15] = 0x44;
    (d, p)
}

fn base_config(domain: [u8; 16], peer: [u8; 16]) -> BusinessConfig {
    BusinessConfig::new(domain, peer, &["envelope", "durable_receipt"], &[], 65_536).unwrap()
}

fn envelope() -> Message {
    Message::Envelope(Envelope {
        message_id: vec![1u8; 16],
        conversation_id: vec![2u8; 16],
        target: vec![3u8; 16],
        kind: 1,
        content_type: "text/plain".into(),
        content: b"hello".to_vec(),
        created_ms: 1234,
        ttl_seconds: 60,
        delivery: 1,
        correlation_id: None,
        group_epoch: None,
        required: Vec::new(),
        hops_left: None,
        operation: None,
        reply_mode: None,
    })
}

#[test]
fn capability_rules_and_channel_mapping() {
    assert_eq!(channel_for_frame(5), LogicalChannel::C);
    assert_eq!(channel_for_frame(10), LogicalChannel::M);
    assert_eq!(channel_for_frame(24), LogicalChannel::D);
    assert_eq!(channel_for_frame(50), LogicalChannel::Pair);
    assert_eq!(channel_for_frame(3), LogicalChannel::Deny);
    assert_eq!(channel_for_frame(99), LogicalChannel::Unknown);

    // Valid base negotiation.
    let local = vec!["durable_receipt".to_string(), "envelope".to_string()];
    let selected = negotiate_capabilities(&local, &[], &local, &[], 65_536, 4096).unwrap();
    assert_eq!(selected.selected, local);
    assert_eq!(selected.max_control, 4096);

    // Missing base capability fails.
    assert!(matches!(
        negotiate_capabilities(
            &["envelope".to_string()],
            &[],
            &["envelope".to_string()],
            &[],
            65_536,
            65_536
        ),
        Err(BusinessError::BaseCapabilitiesMissing)
    ));

    // Missing required capability fails.
    let offers = vec![
        "durable_receipt".to_string(),
        "envelope".to_string(),
        "file_v1".to_string(),
        "route_epoch".to_string(),
    ];
    let required = vec!["file_v1".to_string()];
    assert!(matches!(
        negotiate_capabilities(
            &offers,
            &required,
            &local,
            &[],
            65_536,
            65_536
        ),
        Err(BusinessError::MissingRequiredCapability(c)) if c == "file_v1"
    ));

    // Dependency missing removes file_v1 even if required by peer.
    let remote_required = vec!["file_v1".to_string()];
    let remote_without_dep = vec![
        "durable_receipt".to_string(),
        "envelope".to_string(),
        "file_v1".to_string(),
    ];
    assert!(matches!(
        negotiate_capabilities(
            &offers,
            &[],
            &remote_without_dep,
            &remote_required,
            65_536,
            65_536
        ),
        Err(BusinessError::MissingRequiredCapability(c)) if c == "file_v1"
    ));

    // Sealed capability cannot be declared.
    let sealed = vec![
        "durable_receipt".to_string(),
        "envelope".to_string(),
        "mailbox_v1".to_string(),
    ];
    assert!(matches!(
        negotiate_capabilities(&sealed, &[], &sealed, &[], 65_536, 65_536),
        Err(BusinessError::SealedCapability(_))
    ));

    // Unsorted or duplicate capability list rejected.
    let unsorted = vec!["envelope".to_string(), "durable_receipt".to_string()];
    assert!(matches!(
        negotiate_capabilities(&unsorted, &[], &local, &[], 65_536, 65_536),
        Err(BusinessError::InvalidCapabilityList)
    ));
    let dup = vec![
        "envelope".to_string(),
        "envelope".to_string(),
        "durable_receipt".to_string(),
    ];
    assert!(matches!(
        negotiate_capabilities(&dup, &[], &local, &[], 65_536, 65_536),
        Err(BusinessError::InvalidCapabilityList)
    ));

    // Invalid capability name characters / max_control range.
    assert!(matches!(
        BusinessConfig::new([1; 16], [2; 16], &["envelope", "Bad-Name"], &[], 65_536),
        Err(BusinessError::InvalidCapabilityList)
    ));
    assert!(matches!(
        BusinessConfig::new([1; 16], [2; 16], &["envelope", "durable_receipt"], &[], 100),
        Err(BusinessError::InvalidMaxControl)
    ));
}

#[tokio::test]
async fn loopback_business_handshake_negotiates_and_shares_t_for_c_and_m() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 501).unwrap();
    let client_id = generate_identity_at(t, 502).unwrap();
    let (server_d, server_p) = ids(31);
    let (client_d, client_p) = ids(32);

    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), t, deadline)
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), t, deadline)
        .unwrap();

    let server_cfg = base_config(server_d, server_p);
    let client_cfg = base_config(client_d, client_p);
    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pin = server_id.endpoint_id();
    let client_pin = client_id.endpoint_id();

    let server_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_store,
            t,
        )
        .await
        .unwrap();
        assert!(server_store.is_active(client_pin, t));
        let first = conn.receive().await.unwrap();
        assert!(matches!(first, Message::Ping(Ping { nonce: 42 })));
        let second = conn.receive().await.unwrap();
        assert!(matches!(second, Message::Envelope(_)));
        let negotiated = conn.negotiated().clone();
        (conn.peer_hello().clone(), negotiated)
    });

    let mut conn = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        t,
    )
    .await
    .unwrap();
    assert!(client_store.is_active(server_pin, t));
    assert_eq!(
        conn.negotiated().selected,
        vec!["durable_receipt", "envelope"]
    );
    assert_eq!(conn.negotiated().max_control, 65_536);
    assert_eq!(
        conn.peer_hello().domain_id,
        server_d.to_vec(),
        "pending binding activates only after AGREE"
    );

    // C channel PING/PONG and M channel Envelope on the same authenticated T connection.
    conn.send(&Message::Ping(Ping { nonce: 42 })).await.unwrap();
    let pong = conn.receive().await.unwrap();
    assert!(matches!(pong, Message::Pong(Ping { nonce: 42 })));
    conn.send(&envelope()).await.unwrap();

    let (peer_hello, negotiated) = server_task.await.unwrap();
    assert_eq!(peer_hello.domain_id, client_d.to_vec());
    assert_eq!(negotiated.selected, vec!["durable_receipt", "envelope"]);
}

#[tokio::test]
async fn missing_required_capability_fails_and_does_not_activate_binding() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 511).unwrap();
    let client_id = generate_identity_at(t, 512).unwrap();
    let (server_d, server_p) = ids(41);
    let (client_d, client_p) = ids(42);

    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), t, deadline)
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), t, deadline)
        .unwrap();

    let server_cfg = base_config(server_d, server_p);
    let client_cfg = BusinessConfig::new(
        client_d,
        client_p,
        &["durable_receipt", "envelope", "file_v1", "route_epoch"],
        &["file_v1"],
        65_536,
    )
    .unwrap();
    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pin = server_id.endpoint_id();

    let client_pin = client_id.endpoint_id();
    let server_task = tokio::spawn(async move {
        let result = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_store,
            t,
        )
        .await;
        assert!(!server_store.is_active(client_pin, t));
        result.map(|_| ()).map_err(|e| format!("{e:?}"))
    });

    let result = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        t,
    )
    .await;
    assert!(matches!(
        result,
        Err(BusinessError::MissingRequiredCapability(ref c)) if c == "file_v1"
    ));
    assert!(!client_store.is_active(server_pin, t));
    let server_result = server_task.await.unwrap();
    assert!(server_result.is_err(), "server must fail closed");
}

#[tokio::test]
async fn same_name_different_endpoint_rejected() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 521).unwrap();
    let client_a = generate_identity_at(t, 522).unwrap();
    let client_b = generate_identity_at(t, 523).unwrap();
    let (server_d, server_p) = ids(51);
    let (client_d, client_p) = ids(52);

    // Server has bound the name to client A's endpoint key.
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_a.endpoint_id(), t, deadline)
        .unwrap();
    let mut client_b_store = BindingStore::new();
    client_b_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), t, deadline)
        .unwrap();

    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_cfg = base_config(server_d, server_p);
    let client_cfg = base_config(client_d, client_p);
    let server_pin = server_id.endpoint_id();

    let server_task = tokio::spawn(async move {
        let result = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_store,
            t,
        )
        .await;
        assert!(!server_store.is_active(client_a.endpoint_id(), t));
        assert!(server_store.state(client_a.endpoint_id(), t).is_some());
        result.map(|_| ()).map_err(|e| format!("{e:?}"))
    });

    let result = connect_business(
        addr,
        &policy,
        &client_b,
        &client_cfg,
        server_pin,
        &[],
        &mut client_b_store,
        t,
    )
    .await;
    assert!(result.is_err());
    let server_result = server_task.await.unwrap();
    assert!(
        server_result
            .as_ref()
            .is_err_and(|e| e.contains("SubjectConflict") || e.contains("Io") || e.contains("Tls")),
        "unexpected server result {server_result:?}"
    );
    assert!(!client_b_store.is_active(server_pin, t));
}

#[tokio::test]
async fn wrong_entry_alpn_and_business_ping_before_hello_rejected() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 531).unwrap();
    let client_id = generate_identity_at(t, 532).unwrap();
    let (server_d, server_p) = ids(61);
    let (client_d, client_p) = ids(62);
    let server_cfg = base_config(server_d, server_p);
    let policy = ProviderPolicy::default();
    let server_pin = server_id.endpoint_id();

    // Pairing ALPN client cannot enter business endpoint.
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), t, deadline)
        .unwrap();
    let server_id_1 = server_id.clone();
    let server_cfg_1 = server_cfg.clone();
    let server_task = tokio::spawn(async move {
        let mut store = server_store;
        let result = accept_business(
            &listener,
            &policy,
            &server_id_1,
            &server_cfg_1,
            None,
            &[],
            &mut store,
            t,
        )
        .await;
        result.map(|_| ()).map_err(|e| format!("{e:?}"))
    });
    let wrong_cfg = pairing_client_config(&client_id, Some(server_pin), &[], PAIR_ALPN).unwrap();
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let connector = tokio_rustls::TlsConnector::from(wrong_cfg);
    let handshake = connector
        .connect(
            rustls::pki_types::ServerName::try_from("asend").unwrap(),
            stream,
        )
        .await;
    assert!(handshake.is_err(), "wrong ALPN must not enter business");
    assert!(server_task.await.unwrap().is_err());

    // Business ALPN client sending PING before HELLO fails closed.
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), t, deadline)
        .unwrap();
    let client_pin = client_id.endpoint_id();
    let server_task = tokio::spawn(async move {
        let mut store = server_store;
        let result = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut store,
            t,
        )
        .await;
        assert!(!store.is_active(client_pin, t));
        result.map(|_| ()).map_err(|e| format!("{e:?}"))
    });
    let client_cfg =
        pairing_client_config(&client_id, Some(server_pin), &[], BUSINESS_ALPN).unwrap();
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let connector = tokio_rustls::TlsConnector::from(client_cfg);
    let mut tls = connector
        .connect(
            rustls::pki_types::ServerName::try_from("asend").unwrap(),
            stream,
        )
        .await
        .unwrap();
    let ping = encode_message(&Message::Ping(Ping { nonce: 1 })).unwrap();
    tls.write_all(&ping).await.unwrap();
    assert!(server_task.await.unwrap().is_err());
}

#[tokio::test]
async fn handshake_abort_leaves_pending_binding_inactive() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 541).unwrap();
    let client_id = generate_identity_at(t, 542).unwrap();
    let (server_d, server_p) = ids(71);
    let (client_d, client_p) = ids(72);
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), t, deadline)
        .unwrap();

    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pin = server_id.endpoint_id();
    let server_tls_cfg = pairing_server_config(
        &server_id,
        Some(client_id.endpoint_id()),
        &[],
        BUSINESS_ALPN,
    )
    .unwrap();
    let abort_task = tokio::spawn(async move {
        let acceptor = tokio_rustls::TlsAcceptor::from(server_tls_cfg);
        let (stream, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(stream).await.unwrap();
        let mut prefix = [0u8; 4];
        let _ = tls.read_exact(&mut prefix).await;
        let len = u32::from_be_bytes(prefix);
        let mut body = vec![0u8; len as usize];
        let _ = tls.read_exact(&mut body).await;
        // Drop TLS connection before sending responder HELLO.
    });
    let client_cfg = base_config(client_d, client_p);
    let result = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        t,
    )
    .await;
    assert!(result.is_err(), "aborted handshake must fail");
    abort_task.await.unwrap();
    assert!(!client_store.is_active(server_pin, t));
    assert_eq!(
        client_store.state(server_pin, t),
        Some(asend_core::pairing::BindingState::Pending)
    );
}

#[tokio::test]
async fn disabled_provider_rejects_without_listening_or_fallback() {
    let policy = ProviderPolicy::disabled_all();
    assert!(!policy.is_enabled(TransportProvider::T));
    let err = match bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy).await {
        Ok(_) => panic!("disabled provider must not bind"),
        Err(e) => e,
    };
    assert!(matches!(err, BusinessError::ProviderDisabled(_)));
    assert!(matches!(
        policy.require(TransportProvider::T),
        Err(BusinessError::ProviderDisabled(_))
    ));

    let t = now();
    let identity = generate_identity_at(t, 551).unwrap();
    let mut store = BindingStore::new();
    let cfg = base_config([1; 16], [2; 16]);
    let result = connect_business(
        "127.0.0.1:1".parse().unwrap(),
        &policy,
        &identity,
        &cfg,
        [9; 32],
        &[],
        &mut store,
        t,
    )
    .await;
    assert!(matches!(result, Err(BusinessError::ProviderDisabled(_))));
}

#[tokio::test]
async fn graceful_shutdown_sends_tls_close_notify() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let server_id = generate_identity_at(t, 511).unwrap();
    let client_id = generate_identity_at(t, 512).unwrap();
    let (server_d, server_p) = ids(41);
    let (client_d, client_p) = ids(42);
    let mut server_store = BindingStore::new();
    server_store
        .register_pending(client_d, client_p, client_id.endpoint_id(), t, deadline)
        .unwrap();
    let mut client_store = BindingStore::new();
    client_store
        .register_pending(server_d, server_p, server_id.endpoint_id(), t, deadline)
        .unwrap();
    let server_cfg = base_config(server_d, server_p);
    let client_cfg = base_config(client_d, client_p);
    let policy = ProviderPolicy::default();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pin = server_id.endpoint_id();
    let server_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_store,
            t,
        )
        .await
        .unwrap();
        conn.receive().await.map(|_| ()).map_err(|e| e.to_string())
    });
    let mut conn = connect_business(
        addr,
        &policy,
        &client_id,
        &client_cfg,
        server_pin,
        &[],
        &mut client_store,
        t,
    )
    .await
    .unwrap();
    conn.shutdown().await.unwrap();
    let error = server_task.await.unwrap().unwrap_err();
    assert!(error.ends_with("connection closed"), "error={error}");
    assert!(!error.contains("close_notify"), "error={error}");
}
