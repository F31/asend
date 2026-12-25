use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use tokio::io::AsyncWriteExt;

use asend_core::binding_repository::JsonBindingRepository;
use asend_core::identity::{
    generate_identity_at, pairing_client_config, pairing_server_config, validate_certificate,
};
use asend_core::pairing::{accept_pairing, connect_pairing};
use asend_kernel::{
    BindingState, BindingStore, PairCode, PairingError, PairingOutcome, PairingSession,
    PairingWindow,
};
use asend_kernel::{EndpointIdentity, IdentityError, BUSINESS_ALPN, PAIR_ALPN};

fn now() -> SystemTime {
    SystemTime::now()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}",
        std::process::id(),
        now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ids(tag: u8) -> ([u8; 16], [u8; 16]) {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x11;
    p[0] = tag;
    p[15] = 0x22;
    (d, p)
}

fn session_pair(
    deadline: SystemTime,
    now: SystemTime,
) -> (
    PairingSession,
    PairingSession,
    EndpointIdentity,
    EndpointIdentity,
) {
    let (d_a, p_a) = ids(1);
    let (d_b, p_b) = ids(2);
    let id_a = generate_identity_at(now, 101).unwrap();
    let id_b = generate_identity_at(now, 102).unwrap();
    let mut a = PairingSession::with_nonce(
        d_a,
        p_a,
        id_a.endpoint_id(),
        None,
        [0x0a; 16],
        deadline,
        now,
    )
    .unwrap();
    let b = PairingSession::with_nonce(
        d_b,
        p_b,
        id_b.endpoint_id(),
        None,
        [0x0b; 16],
        deadline,
        now,
    )
    .unwrap();
    // Both must send PairInfo and receive the remote one.
    let a_frame = a.local_info_frame(now).unwrap();
    let mut b = b;
    let b_frame = b.local_info_frame(now).unwrap();
    assert_eq!(a_frame[0..4], [0, 0, 0, 58]);
    b.on_remote_frame(&a_frame, id_a.endpoint_id(), now)
        .unwrap();
    a.on_remote_frame(&b_frame, id_b.endpoint_id(), now)
        .unwrap();
    let a_code = a.verification_code().unwrap();
    let b_code = b.verification_code().unwrap();
    assert_eq!(a_code, b_code);
    assert_eq!(a_code.len(), 6);
    assert!(a_code.bytes().all(|byte| byte.is_ascii_digit()));
    (a, b, id_a, id_b)
}

#[test]
fn pair_code_format_is_strict_lowercase_hex() {
    let (domain, peer) = ids(1);
    let spki = [0xabu8; 32];
    let nonce = [0x0cu8; 16];
    let code = PairCode {
        domain_id: domain,
        peer_id: peer,
        spki_sha256: spki,
        nonce,
    }
    .format();
    assert!(code.starts_with("asend-pair:1:"));
    let parts: Vec<&str> = code.split(':').collect();
    assert_eq!(parts.len(), 6);
    assert_eq!(parts[2].len(), 32);
    assert_eq!(parts[3].len(), 32);
    assert_eq!(parts[4].len(), 64);
    assert_eq!(parts[5].len(), 32);
    assert_eq!(code, code.to_lowercase());
    assert_eq!(
        PairCode::parse(&code).unwrap(),
        PairCode::parse(&code).unwrap()
    );
    assert_eq!(PairCode::parse(&code).unwrap().spki_sha256, spki);

    assert!(PairCode::parse(&code.to_uppercase()).is_err());
    assert!(PairCode::parse(&format!("{code} ")).is_err());
    assert!(PairCode::parse(&format!("{code}:00")).is_err());
    assert!(PairCode::parse(&code.replacen("asend-pair:1:", "asend-pair:2:", 1)).is_err());
    assert!(PairCode::parse(&code[..code.len() - 1]).is_err());
}

#[test]
fn certificate_profile_validation_and_rejections() {
    let t = now();
    let identity = generate_identity_at(t, 7).unwrap();
    let cert = identity.cert_der();
    let validated = validate_certificate(cert, t, None, &[]).unwrap();
    assert_eq!(validated.endpoint_id, identity.endpoint_id());

    // Expected pin mismatch.
    let wrong = [0xffu8; 32];
    assert!(matches!(
        validate_certificate(cert, t, Some(wrong), &[]),
        Err(IdentityError::FingerprintMismatch)
    ));

    // Revoked pin.
    assert!(matches!(
        validate_certificate(
            cert,
            t,
            Some(identity.endpoint_id()),
            &[identity.endpoint_id()]
        ),
        Err(IdentityError::Revoked)
    ));

    // Expired certificate (valid 2020).
    let old = generate_identity_at(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000),
        9,
    )
    .unwrap();
    assert!(matches!(
        validate_certificate(old.cert_der(), t, None, &[]),
        Err(IdentityError::Expired)
    ));

    // Tampered DER must fail signature/parse validation.
    let mut tampered = cert.to_vec();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    assert!(validate_certificate(&tampered, t, None, &[]).is_err());

    // Truncated certificate.
    assert!(validate_certificate(&cert[..10], t, None, &[]).is_err());
}

#[test]
fn strict_pairing_session_confirm_and_error_paths() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let (mut a, mut b, id_a, id_b) = session_pair(deadline, t);

    let code_b = b.remote_pair_code().expect("remote code");
    assert!(code_b.starts_with("asend-pair:1:"));
    // Fingerprint substituted in displayed code must be rejected.
    let wrong_code = PairCode {
        domain_id: b.remote_domain_id().unwrap(),
        peer_id: b.remote_peer_id().unwrap(),
        spki_sha256: [0x55; 32],
        nonce: b.remote_nonce().unwrap(),
    }
    .format();
    assert!(matches!(
        b.verify_remote_code(&wrong_code, t),
        Err(PairingError::FingerprintMismatch)
    ));

    // Correct out-of-band code follows session values.
    let mut no_store = BindingStore::new();
    assert!(matches!(
        a.register_pending_if_confirmed(&mut no_store, t, deadline),
        Err(PairingError::NotConfirmed)
    ));
    b.verify_remote_code(&code_b, t).unwrap();
    let confirm_b = b.local_confirm(1, t).unwrap();
    // A has not verified B's code yet.
    assert!(matches!(
        a.local_confirm(1, t),
        Err(PairingError::RemoteCodeNotVerified)
    ));
    let code_a = a.remote_pair_code().unwrap();
    a.verify_remote_code(&code_a, t).unwrap();
    assert_eq!(a.outcome(), PairingOutcome::InProgress);
    assert_eq!(b.outcome(), PairingOutcome::InProgress);
    a.on_remote_frame(&confirm_b, id_b.endpoint_id(), t)
        .unwrap();
    assert_eq!(a.outcome(), PairingOutcome::InProgress);

    let confirm_a = a.local_confirm(1, t).unwrap();
    assert_eq!(a.outcome(), PairingOutcome::Confirmed);
    b.on_remote_frame(&confirm_a, id_a.endpoint_id(), t)
        .unwrap();
    assert_eq!(b.outcome(), PairingOutcome::Confirmed);

    // Replay/duplicate after confirmation is rejected.
    assert!(a
        .on_remote_frame(&confirm_b, id_b.endpoint_id(), t)
        .is_err());
}

#[test]
fn pairing_session_rejects_wrong_nonce_and_business_frames_and_timeout() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let (d_a, p_a) = ids(1);
    let (d_b, p_b) = ids(2);
    let id_a = generate_identity_at(t, 201).unwrap();
    let id_b = generate_identity_at(t, 202).unwrap();
    let mut a =
        PairingSession::with_nonce(d_a, p_a, id_a.endpoint_id(), None, [1; 16], deadline, t)
            .unwrap();
    let mut b =
        PairingSession::with_nonce(d_b, p_b, id_b.endpoint_id(), None, [2; 16], deadline, t)
            .unwrap();
    let fa = a.local_info_frame(t).unwrap();
    let fb = b.local_info_frame(t).unwrap();

    // Business frame type 5 (PING) on pairing channel.
    let ping = [0, 0, 0, 6, 8, 5, 18, 2, 8, 7];
    assert!(matches!(
        a.on_remote_frame(&ping, id_b.endpoint_id(), t),
        Err(PairingError::BusinessFrameOnPairing)
    ));

    // PairInfo before local PairInfo sent is wrong order.
    let mut unsent =
        PairingSession::with_nonce(d_a, p_a, id_a.endpoint_id(), None, [3; 16], deadline, t)
            .unwrap();
    assert!(matches!(
        unsent.on_remote_frame(&fb, id_b.endpoint_id(), t),
        Err(PairingError::UnexpectedOrder)
    ));

    b.on_remote_frame(&fa, id_a.endpoint_id(), t).unwrap();
    a.on_remote_frame(&fb, id_b.endpoint_id(), t).unwrap();
    let code_b = b.remote_pair_code().unwrap();
    b.verify_remote_code(&code_b, t).unwrap();
    let confirm_b = b.local_confirm(1, t).unwrap();

    // Wrong local_nonce in remote PairConfirm must be rejected before confirm.
    let wrong_nonce = asend_protocol::encode_pair_confirm_frame([9; 16], [2; 16], 1);
    assert!(matches!(
        a.on_remote_frame(&wrong_nonce, id_b.endpoint_id(), t),
        Err(PairingError::NonceMismatch)
    ));
    a.on_remote_frame(&confirm_b, id_b.endpoint_id(), t)
        .unwrap();
    let code_a = a.remote_pair_code().unwrap();
    a.verify_remote_code(&code_a, t).unwrap();

    // Duplicate PairInfo is rejected.
    assert!(matches!(
        b.on_remote_frame(&fa, id_a.endpoint_id(), t),
        Err(PairingError::DuplicateOrUnexpectedMessage)
    ));

    // Timeout at deadline.
    let mut timed =
        PairingSession::with_nonce(d_a, p_a, id_a.endpoint_id(), None, [4; 16], deadline, t)
            .unwrap();
    let _ = timed.local_info_frame(t).unwrap();
    assert!(matches!(
        timed.on_remote_frame(&fb, id_b.endpoint_id(), deadline),
        Err(PairingError::Expired)
    ));
}

#[test]
fn pairing_session_cancel_produces_cancelled_and_no_storage() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let (mut a, mut b, _id_a, id_b) = session_pair(deadline, t);
    let code_b = b.remote_pair_code().unwrap();
    b.verify_remote_code(&code_b, t).unwrap();
    let cancel_b = b.local_confirm(2, t).unwrap();
    assert_eq!(b.outcome(), PairingOutcome::Cancelled);
    assert_eq!(a.outcome(), PairingOutcome::InProgress);
    a.on_remote_frame(&cancel_b, id_b.endpoint_id(), t).unwrap();
    assert_eq!(a.outcome(), PairingOutcome::Cancelled);
    assert!(a.local_confirm(1, t).is_err());
    let mut store = BindingStore::new();
    assert!(a
        .register_pending_if_confirmed(&mut store, t, deadline)
        .is_err());
    assert!(store.is_empty());
}

#[test]
fn pairing_window_limits_connections_failures_and_expiry() {
    let t = now();
    let mut window = PairingWindow::open_default(t);
    assert!(window.is_open(t));
    window.try_admit(t).unwrap();
    window.try_admit(t).unwrap();
    assert!(matches!(
        window.try_admit(t),
        Err(PairingError::TooManyConnections)
    ));
    window.release(false);
    window.release(false);
    window.try_admit(t).unwrap();
    window.release(false);
    // Three consecutive failures close the window.
    assert!(!window.is_open(t));
    assert!(matches!(
        window.try_admit(t),
        Err(PairingError::WindowClosed)
    ));

    // Success resets consecutive failure count.
    let mut window = PairingWindow::open_default(t);
    window.try_admit(t).unwrap();
    window.release(false);
    window.try_admit(t).unwrap();
    window.release(true);
    window.try_admit(t).unwrap();
    window.release(false);
    window.try_admit(t).unwrap();
    window.release(false);
    assert!(window.is_open(t));
    window.try_admit(t).unwrap();
    window.release(false);
    assert!(!window.is_open(t));

    // Expiry after 120s.
    let mut window = PairingWindow::open_default(t);
    assert!(!window.is_open(t + Duration::from_secs(120)));
    assert!(matches!(
        window.try_admit(t + Duration::from_secs(120)),
        Err(PairingError::WindowClosed)
    ));
}

#[test]
fn bindings_pending_persist_restart_and_activation_rules() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let (domain, peer) = ids(1);
    let pin = [0x42u8; 32];
    let mut store = BindingStore::new();
    let _ = store
        .register_pending(domain, peer, pin, t, deadline)
        .unwrap();
    assert_eq!(store.state(pin, t), Some(BindingState::Pending));
    assert!(!store.is_active(pin, t));
    assert!(store.allow_hello_identity_check(pin, t));

    // Duplicate pending is idempotent.
    let _ = store
        .register_pending(domain, peer, pin, t, deadline)
        .unwrap();
    assert_eq!(store.len(), 1);

    // Persist and reload: pending must stay pending across restart.
    let dir = temp_dir("a03-bindings");
    let path = dir.join("bindings.json");
    let repo = JsonBindingRepository::from_path(&path);
    repo.save(repo.load().unwrap().revision, &store).unwrap();
    let mut loaded = repo.load().unwrap().store;
    assert_eq!(loaded.state(pin, t), Some(BindingState::Pending));
    assert!(!loaded.is_active(pin, t));

    // Activation without AGREE success is refused, pending remains.
    assert!(matches!(
        loaded.activate_after_agree(pin, t, false),
        Err(PairingError::AgreeRequired)
    ));
    assert_eq!(loaded.state(pin, t), Some(BindingState::Pending));
    loaded.activate_after_agree(pin, t, true).unwrap();
    assert!(loaded.is_active(pin, t));
    assert_eq!(loaded.state(pin, t), Some(BindingState::Active));

    // Re-registering an active same binding is idempotent.
    let _ = loaded
        .register_pending(domain, peer, pin, t, deadline)
        .unwrap();
    assert!(loaded.is_active(pin, t));

    // Same subject with different key cannot overwrite.
    let other_pin = [0x43u8; 32];
    assert!(matches!(
        loaded.register_pending(domain, peer, other_pin, t, deadline),
        Err(PairingError::KeyChangeRequiresUnbind)
    ));

    // Same endpoint pin with different subject cannot overwrite.
    let (other_domain, other_peer) = ids(9);
    assert!(matches!(
        loaded.register_pending(other_domain, other_peer, pin, t, deadline),
        Err(PairingError::SubjectConflict)
    ));

    // Expired pending is cleaned up and cannot activate.
    let mut expiring = BindingStore::new();
    expiring
        .register_pending(domain, peer, other_pin, t, deadline)
        .unwrap();
    assert_eq!(expiring.state(other_pin, deadline), None);
    assert!(matches!(
        expiring.activate_after_agree(other_pin, deadline, true),
        Err(PairingError::BindingExpiredOrMissing)
    ));

    // Revoked endpoint cannot register again.
    let rev_pin = [0x44u8; 32];
    let mut revoked = BindingStore::new();
    revoked.revoke(rev_pin);
    assert!(matches!(
        revoked.register_pending(domain, peer, rev_pin, t, deadline),
        Err(PairingError::Revoked)
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

async fn tls_pairing_exchange(
    identity_a: &EndpointIdentity,
    identity_b: &EndpointIdentity,
    domain_a: [u8; 16],
    peer_a: [u8; 16],
    domain_b: [u8; 16],
    peer_b: [u8; 16],
    deadline: SystemTime,
) -> (PairingOutcome, PairingOutcome) {
    let t = now();
    let server_cfg = pairing_server_config(identity_a, None, &[], PAIR_ALPN).unwrap();
    let client_cfg = pairing_client_config(identity_b, None, &[], PAIR_ALPN).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();

    let id_a = identity_a.clone();
    let id_b = identity_b.clone();
    let server = tokio::spawn(async move {
        let mut ch = accept_pairing(
            &listener, server_cfg, &id_a, domain_a, peer_a, None, deadline, t,
        )
        .await
        .unwrap();
        ch.start(t).await.unwrap();
        let code = ch.remote_pair_code().unwrap();
        let outcome = ch.confirm(Some(&code), 1, t).await.unwrap();
        outcome
    });

    let mut client = connect_pairing(addr, client_cfg, &id_b, domain_b, peer_b, None, deadline, t)
        .await
        .unwrap();
    client.start(t).await.unwrap();
    let code = client.remote_pair_code().unwrap();
    let client_outcome = client.confirm(Some(&code), 1, t).await.unwrap();
    let server_outcome = server.await.unwrap();
    (server_outcome, client_outcome)
}

#[tokio::test]
async fn accept_pairing_ignores_non_tls_probe_connection() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let id_a = generate_identity_at(t, 311).unwrap();
    let id_b = generate_identity_at(t, 312).unwrap();
    let (domain_a, peer_a) = ids(13);
    let (domain_b, peer_b) = ids(14);
    let server_cfg = pairing_server_config(&id_a, None, &[], PAIR_ALPN).unwrap();
    let client_cfg = pairing_client_config(&id_b, None, &[], PAIR_ALPN).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let id_a_task = id_a.clone();
    let server = tokio::spawn(async move {
        let mut ch = accept_pairing(
            &listener, server_cfg, &id_a_task, domain_a, peer_a, None, deadline, t,
        )
        .await
        .unwrap();
        ch.start(t).await.unwrap();
        let code = ch.remote_pair_code().unwrap();
        ch.confirm(Some(&code), 1, t).await.unwrap()
    });

    let mut probe = tokio::net::TcpStream::connect(addr).await.unwrap();
    probe
        .write_all(b"GET / HTTP/1.1\r\nHost: probe\r\n\r\n")
        .await
        .unwrap();
    drop(probe);

    let mut client = connect_pairing(addr, client_cfg, &id_b, domain_b, peer_b, None, deadline, t)
        .await
        .unwrap();
    client.start(t).await.unwrap();
    let code = client.remote_pair_code().unwrap();
    assert_eq!(
        client.confirm(Some(&code), 1, t).await.unwrap(),
        PairingOutcome::Confirmed
    );
    assert_eq!(server.await.unwrap(), PairingOutcome::Confirmed);
}

#[tokio::test]
async fn loopback_tls_pairing_confirm_then_reconnect_pinned_pending_until_agree() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let id_a = generate_identity_at(t, 301).unwrap();
    let id_b = generate_identity_at(t, 302).unwrap();
    let (domain_a, peer_a) = ids(11);
    let (domain_b, peer_b) = ids(12);

    let (server_outcome, client_outcome) =
        tls_pairing_exchange(&id_a, &id_b, domain_a, peer_a, domain_b, peer_b, deadline).await;
    assert_eq!(server_outcome, PairingOutcome::Confirmed);
    assert_eq!(client_outcome, PairingOutcome::Confirmed);

    // Register pending binding on each side using the actual peer pins.
    let mut store_a = BindingStore::new();
    store_a
        .register_pending(domain_b, peer_b, id_b.endpoint_id(), t, deadline)
        .unwrap();
    assert!(!store_a.is_active(id_b.endpoint_id(), t));

    // Reconnect using business ALPN pinned to the exact peer key.
    let server_cfg =
        pairing_server_config(&id_a, Some(id_b.endpoint_id()), &[], BUSINESS_ALPN).unwrap();
    let client_cfg =
        pairing_client_config(&id_b, Some(id_a.endpoint_id()), &[], BUSINESS_ALPN).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(server_cfg);
    let connector = tokio_rustls::TlsConnector::from(client_cfg);
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let tls = acceptor.accept(stream).await.unwrap();
        assert_eq!(tls.get_ref().1.alpn_protocol(), Some(BUSINESS_ALPN));
        tls.get_ref().1.peer_certificates().unwrap().len()
    });
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let tls = connector
        .connect(
            rustls::pki_types::ServerName::try_from("asend").unwrap(),
            stream,
        )
        .await
        .unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(BUSINESS_ALPN));
    assert_eq!(srv.await.unwrap(), 1);

    // Pending binding still requires real AGREE before business activation.
    assert!(matches!(
        store_a.activate_after_agree(id_b.endpoint_id(), t, false),
        Err(PairingError::AgreeRequired)
    ));
    store_a
        .activate_after_agree(id_b.endpoint_id(), t, true)
        .unwrap();
    assert!(store_a.is_active(id_b.endpoint_id(), t));

    // Wrong peer pin on reconnect must fail TLS verification.
    let wrong_pin = [0x99u8; 32];
    let bad_client_cfg = pairing_client_config(&id_b, Some(wrong_pin), &[], BUSINESS_ALPN).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let bad_acceptor = tokio_rustls::TlsAcceptor::from(
        pairing_server_config(&id_a, Some(id_b.endpoint_id()), &[], BUSINESS_ALPN).unwrap(),
    );
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let _ = bad_acceptor.accept(stream).await;
    });
    let connector = tokio_rustls::TlsConnector::from(bad_client_cfg);
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let result = connector
        .connect(
            rustls::pki_types::ServerName::try_from("asend").unwrap(),
            stream,
        )
        .await;
    assert!(result.is_err());
    let _ = srv.await;
}

#[tokio::test]
async fn pairing_connection_rejects_business_frame_over_tls() {
    let t = now();
    let deadline = t + Duration::from_secs(120);
    let id_a = generate_identity_at(t, 401).unwrap();
    let id_b = generate_identity_at(t, 402).unwrap();
    let (domain_a, peer_a) = ids(21);
    let (domain_b, peer_b) = ids(22);

    let server_cfg = pairing_server_config(&id_a, None, &[], PAIR_ALPN).unwrap();
    let client_cfg = pairing_client_config(&id_b, None, &[], PAIR_ALPN).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(server_cfg);
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(stream).await.unwrap();
        use tokio::io::AsyncWriteExt;
        // Business frame PING (type 5) is forbidden on pairing ALPN.
        tls.write_all(&[0, 0, 0, 6, 8, 5, 18, 2, 8, 7])
            .await
            .unwrap();
        // Keep connection open until client decides.
        tokio::time::sleep(Duration::from_millis(200)).await;
    });

    let result =
        connect_pairing(addr, client_cfg, &id_b, domain_b, peer_b, None, deadline, t).await;
    match result {
        Ok(mut ch) => {
            let err = ch.start(t).await.expect_err("must reject");
            assert!(matches!(err, PairingError::BusinessFrameOnPairing));
        }
        Err(PairingError::BusinessFrameOnPairing) => {}
        Err(other) => panic!("unexpected error {other:?}"),
    }
    let _ = srv.await;
    let _ = (domain_a, peer_a);
}

#[test]
fn certificate_profile_negative_profiles_rejected() {
    use rcgen::{
        CertificateParams, CustomExtension, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
        KeyUsagePurpose, SerialNumber, PKCS_ED25519,
    };

    let t = now();
    let base = |mutate: Box<dyn FnOnce(&mut CertificateParams)>| -> Vec<u8> {
        let key = KeyPair::generate_for(&PKCS_ED25519).unwrap();
        let mut p = CertificateParams::new(Vec::new()).unwrap();
        p.distinguished_name.push(DnType::CommonName, "asend");
        p.serial_number = Some(SerialNumber::from(5u64));
        let now_t = ::time::OffsetDateTime::from(t);
        p.not_before = now_t - ::time::Duration::hours(1);
        p.not_after = now_t + ::time::Duration::days(30);
        p.is_ca = IsCa::ExplicitNoCa;
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        p.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        mutate(&mut p);
        p.self_signed(&key).unwrap().der().to_vec()
    };

    // Wrong CN.
    let wrong_cn = base(Box::new(|p| {
        p.distinguished_name = rcgen::DistinguishedName::new();
        p.distinguished_name.push(DnType::CommonName, "other");
    }));
    assert!(matches!(
        validate_certificate(&wrong_cn, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));

    // CA=true.
    let ca_true = base(Box::new(|p| {
        p.is_ca = IsCa::Ca(rcgen::BasicConstraints::Unconstrained)
    }));
    assert!(matches!(
        validate_certificate(&ca_true, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));

    // KeyUsage includes non-digitalSignature usage.
    let wrong_ku = base(Box::new(|p| {
        p.key_usages = vec![KeyUsagePurpose::KeyEncipherment];
    }));
    assert!(matches!(
        validate_certificate(&wrong_ku, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));

    // Missing serverAuth EKU.
    let wrong_eku = base(Box::new(|p| {
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    }));
    assert!(matches!(
        validate_certificate(&wrong_eku, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));

    // Unknown critical extension.
    let unknown_crit = base(Box::new(|p| {
        let mut ext = CustomExtension::from_oid_content(&[1, 2, 3, 4], vec![0x05, 0x00]);
        ext.set_criticality(true);
        p.custom_extensions.push(ext);
    }));
    assert!(matches!(
        validate_certificate(&unknown_crit, t, None, &[]),
        Err(IdentityError::UnknownCriticalExtension(_))
    ));

    // Validity longer than 365 days.
    let too_long = base(Box::new(|p| {
        p.not_after = ::time::OffsetDateTime::from(t) + ::time::Duration::days(366);
    }));
    assert!(matches!(
        validate_certificate(&too_long, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));

    // Non-Ed25519 (ECDSA P-256) SPKI rejected.
    let ecdsa_key = KeyPair::generate().unwrap();
    let mut p = CertificateParams::new(Vec::new()).unwrap();
    p.distinguished_name.push(DnType::CommonName, "asend");
    p.serial_number = Some(SerialNumber::from(6u64));
    let now_t = ::time::OffsetDateTime::from(t);
    p.not_before = now_t - ::time::Duration::hours(1);
    p.not_after = now_t + ::time::Duration::days(30);
    p.is_ca = IsCa::ExplicitNoCa;
    p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    p.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ClientAuth,
        ExtendedKeyUsagePurpose::ServerAuth,
    ];
    let ecdsa = p.self_signed(&ecdsa_key).unwrap().der().to_vec();
    assert!(matches!(
        validate_certificate(&ecdsa, t, None, &[]),
        Err(IdentityError::InvalidProfile(_))
    ));
}

#[test]
fn binding_entries_report_active_pending_expired_and_revoked() {
    let now = now();
    let deadline = now + Duration::from_secs(60);
    let mut store = BindingStore::new();
    store
        .register_pending([0x21; 16], [0x22; 16], [0x23; 32], now, deadline)
        .unwrap();
    store.activate_after_agree([0x23; 32], now, true).unwrap();
    store
        .register_pending([0x31; 16], [0x32; 16], [0x33; 32], now, deadline)
        .unwrap();
    store
        .register_pending([0x41; 16], [0x42; 16], [0x43; 32], now, deadline)
        .unwrap();
    store.revoke([0x43; 32]);
    let entries = store.entries(now);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].state, BindingState::Active);
    assert!(!entries[0].expired);
    assert_eq!(entries[0].endpoint_id, [0x23; 32]);
    assert_eq!(entries[1].state, BindingState::Pending);
    assert!(!entries[1].expired);
    assert_eq!(entries[1].endpoint_id, [0x33; 32]);
    let later = store.entries(now + Duration::from_secs(120));
    assert_eq!(later[0].state, BindingState::Active);
    assert!(!later[0].expired);
    assert_eq!(later[1].state, BindingState::Pending);
    assert!(later[1].expired);
    assert_eq!(store.revoked(), &[[0x43; 32]]);
}
