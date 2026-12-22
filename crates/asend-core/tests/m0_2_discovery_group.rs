use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::business::{
    accept_business, bind_business_listener, BusinessConfig, ProviderPolicy,
};
use asend_core::discovery::{
    probe_once, respond_once, DiscoveryCache, DiscoveryCandidate, DiscoveryError, DiscoveryPacket,
    PacketKind, Probe,
};
use asend_core::group::{
    dispatch_fixed_group, receive_group_envelope, FixedGroup, GroupError, GroupMember,
};
use asend_core::identity::{generate_identity_at, EndpointIdentity};
use asend_core::pairing::BindingStore;
use asend_core::protocol::{Envelope, Message};
use asend_core::storage::{DeliveryState, MessageStore, StorageError, Subject};
use tokio::net::UdpSocket;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0x71;
    p[0] = tag;
    p[15] = 0x72;
    Subject::new(d, p)
}

fn uniq(tag: &str) -> std::path::PathBuf {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("asend-m02-{tag}-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn env_template(sender: Subject, group_conv: [u8; 16]) -> Envelope {
    let mut id = [0u8; 16];
    id[0] = 0xaa;
    id[15] = 0x33;
    Envelope {
        message_id: id.to_vec(),
        conversation_id: group_conv.to_vec(),
        target: sender.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"group body".to_vec(),
        created_ms: now_ms(),
        ttl_seconds: 3600,
        delivery: 3,
        correlation_id: None,
        group_epoch: Some(1),
        required: vec![
            "durable_receipt".into(),
            "envelope".into(),
            "group_v1".into(),
        ],
        hops_left: None,
        operation: None,
        reply_mode: None,
    }
}

#[test]
fn discovery_packet_codec_strict_and_cache_expiry() {
    let probe = DiscoveryPacket::probe([1u8; 16], [2u8; 16], Some("alias-one"));
    let bytes = probe.encode().unwrap();
    assert!(bytes.len() <= 1200);
    assert_eq!(&bytes[0..4], b"ASND");
    assert_eq!(bytes[4], 1);
    assert_eq!(bytes[5], 1);
    let decoded = DiscoveryPacket::decode(&bytes).unwrap();
    assert_eq!(decoded.kind, PacketKind::Probe);
    assert_eq!(decoded.probe.probe_id, [1u8; 16]);
    assert_eq!(decoded.probe.port, None);

    let response = DiscoveryPacket::response([1u8; 16], [2u8; 16], 4242, Some("alias-one"));
    let rbytes = response.encode().unwrap();
    assert_eq!(rbytes[5], 2);
    let rdec = DiscoveryPacket::decode(&rbytes).unwrap();
    assert_eq!(rdec.kind, PacketKind::Response);
    assert_eq!(rdec.probe.port, Some(4242));

    let bad_port = DiscoveryPacket {
        kind: PacketKind::Response,
        probe: Probe {
            probe_id: [1u8; 16],
            instance_hint: [2u8; 16],
            port: None,
            alias: None,
        },
    };
    assert!(matches!(
        bad_port.encode(),
        Err(DiscoveryError::BadField(_))
    ));
    let zero_port = DiscoveryPacket::response([1u8; 16], [2u8; 16], 0, None);
    assert!(zero_port.encode().is_err());

    let long_alias = "a".repeat(65);
    assert!(
        DiscoveryPacket::probe([1u8; 16], [2u8; 16], Some(&long_alias))
            .encode()
            .is_err()
    );

    assert!(DiscoveryPacket::decode(b"ASND\x01\x09").is_err());
    assert!(DiscoveryPacket::decode(b"ASND\x02\x01").is_err());
    assert!(DiscoveryPacket::decode(b"XXXX\x01\x01").is_err());
    assert!(DiscoveryPacket::decode(&vec![0u8; 1201]).is_err());
    assert!(DiscoveryPacket::probe([0u8; 16], [2u8; 16], None)
        .encode()
        .is_err());

    let mut cache = DiscoveryCache::default();
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
    let c1 = DiscoveryCandidate {
        address: "127.0.0.1:4001".parse().unwrap(),
        instance_hint: [1u8; 16],
        alias: Some("same".into()),
        probe_id: [9u8; 16],
        observed_at: t,
    };
    let c2 = DiscoveryCandidate {
        address: "127.0.0.1:4002".parse().unwrap(),
        instance_hint: [3u8; 16],
        alias: Some("same".into()),
        probe_id: [9u8; 16],
        observed_at: t,
    };
    cache.add(c1.clone(), t);
    cache.add(c2.clone(), t);
    assert_eq!(
        cache.candidates(t).len(),
        2,
        "same alias must not be merged"
    );
    assert_eq!(cache.candidates(t + Duration::from_secs(89)).len(), 2);
    assert_eq!(cache.candidates(t + Duration::from_secs(90)).len(), 0);
}

#[tokio::test]
async fn udp_probe_once_respond_once_and_probe_id_matching() {
    let responder = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let r_addr = responder.local_addr().unwrap();
    let instance_hint = [7u8; 16];
    let server = tokio::spawn(async move {
        respond_once(&responder, instance_hint, Some("same-alias"), 4040)
            .await
            .unwrap();
    });
    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let probe_id = [5u8; 16];
    let cand = probe_once(
        &client,
        r_addr,
        probe_id,
        [6u8; 16],
        Duration::from_millis(500),
    )
    .await
    .unwrap();
    server.await.unwrap();
    assert_eq!(cand.probe_id, probe_id);
    assert_eq!(cand.instance_hint, instance_hint);
    assert_eq!(cand.address.port(), 4040);
    assert_eq!(cand.address.ip(), r_addr.ip());
    assert_eq!(cand.alias.as_deref(), Some("same-alias"));

    let fake = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let f_addr = fake.local_addr().unwrap();
    let fake_task = tokio::spawn(async move {
        let mut buf = [0u8; 1200];
        let (_, src) = fake.recv_from(&mut buf).await.unwrap();
        let wrong = DiscoveryPacket::response([0xffu8; 16], [1u8; 16], 4040, None);
        fake.send_to(&wrong.encode().unwrap(), src).await.unwrap();
    });
    let client2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let res = probe_once(
        &client2,
        f_addr,
        [4u8; 16],
        [3u8; 16],
        Duration::from_millis(80),
    )
    .await;
    assert!(matches!(res, Err(DiscoveryError::Timeout)));
    fake_task.await.unwrap();
}

#[test]
fn fixed_group_validation_quota_single_transaction_and_incoming_stranger_rejected() {
    let sender = subj(1);
    let m1 = subj(2);
    let m2 = subj(3);
    let m3 = subj(4);
    let conv = [0x44u8; 16];
    let group = FixedGroup::new(
        conv,
        vec![
            GroupMember::new(sender, [0x11; 32]),
            GroupMember::new(m1, [0x12; 32]),
            GroupMember::new(m2, [0x13; 32]),
            GroupMember::new(m3, [0x14; 32]),
        ],
    )
    .unwrap();

    assert!(FixedGroup::new([0u8; 16], vec![GroupMember::new(m1, [1; 32])]).is_err());
    assert!(FixedGroup::new(
        conv,
        vec![GroupMember::new(m1, [1; 32]), GroupMember::new(m1, [2; 32])]
    )
    .is_err());

    let template = env_template(sender, conv);
    let dir = uniq("quota");
    let store = MessageStore::open(&dir.join("store.sqlite")).unwrap();
    let targets: Vec<(Subject, [u8; 32])> = group
        .members()
        .iter()
        .filter(|m| m.subject != sender)
        .map(|m| (m.subject, m.endpoint_id))
        .collect();
    assert_eq!(targets.len(), 3);

    assert!(matches!(
        store.prepare_group_outbound(sender, &targets, &template, 2),
        Err(StorageError::QuotaExceeded)
    ));
    assert_eq!(store.counts().unwrap().deliveries, 0);
    assert_eq!(store.counts().unwrap().messages, 0);

    let snaps = store
        .prepare_group_outbound(sender, &targets, &template, 3)
        .unwrap();
    assert_eq!(snaps.len(), 3);
    assert!(snaps.iter().all(|s| s.state == DeliveryState::Queued));
    assert_eq!(store.counts().unwrap().deliveries, 3);
    let mut endpoints: Vec<[u8; 32]> = snaps.iter().map(|s| s.endpoint_id).collect();
    endpoints.sort();
    endpoints.dedup();
    assert_eq!(endpoints.len(), 3);
    let snaps2 = store
        .prepare_group_outbound(sender, &targets, &template, 3)
        .unwrap();
    assert_eq!(snaps2.len(), 3);
    assert_eq!(store.counts().unwrap().deliveries, 3);

    let mut changed = template.clone();
    changed.content = b"changed".to_vec();
    assert!(matches!(
        store.prepare_group_outbound(sender, &targets, &changed, 10),
        Err(StorageError::IdConflict)
    ));

    let mut bad_conv = template.clone();
    bad_conv.conversation_id = vec![0x99; 16];
    assert!(matches!(
        group.validate_outgoing_envelope(sender, &bad_conv),
        Err(GroupError::UnknownConversation)
    ));
    let mut bad_epoch = template.clone();
    bad_epoch.group_epoch = Some(2);
    assert!(matches!(
        group.validate_outgoing_envelope(sender, &bad_epoch),
        Err(GroupError::InvalidEpoch)
    ));
    let mut missing_cap = template.clone();
    missing_cap.required = vec!["durable_receipt".into(), "envelope".into()];
    assert!(matches!(
        group.validate_outgoing_envelope(sender, &missing_cap),
        Err(GroupError::MissingCapability)
    ));
    assert!(matches!(
        group.validate_outgoing_envelope(subj(9), &template),
        Err(GroupError::NotMember)
    ));

    let recv_store = MessageStore::open(&dir.join("recv.sqlite")).unwrap();
    let mut incoming = template.clone();
    incoming.target = m1.target_bytes().to_vec();
    assert!(matches!(
        receive_group_envelope(
            &recv_store,
            &group,
            m1,
            subj(9),
            [0x12; 32],
            &incoming,
            now_ms()
        ),
        Err(GroupError::NotMember)
    ));
    let mut wrong_target = incoming.clone();
    wrong_target.target = m2.target_bytes().to_vec();
    assert!(matches!(
        receive_group_envelope(
            &recv_store,
            &group,
            m1,
            sender,
            [0x12; 32],
            &wrong_target,
            now_ms()
        ),
        Err(GroupError::InvalidGroup(_))
    ));
    assert_eq!(recv_store.counts().unwrap().messages, 0);
    let ok = receive_group_envelope(
        &recv_store,
        &group,
        m1,
        sender,
        [0x12; 32],
        &incoming,
        now_ms(),
    )
    .unwrap();
    assert!(ok.receipt.is_some());
    assert_eq!(recv_store.counts().unwrap().messages, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[allow(clippy::too_many_arguments)]
async fn honest_member(
    local: Subject,
    member_id: EndpointIdentity,
    sender: Subject,
    sender_id: EndpointIdentity,
    group: FixedGroup,
    t: SystemTime,
    deadline: SystemTime,
    store: MessageStore,
    policy: ProviderPolicy,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let pin = member_id.endpoint_id();
    let mut sb = BindingStore::new();
    sb.register_pending(
        sender.domain_id,
        sender.peer_id,
        sender_id.endpoint_id(),
        t,
        deadline,
    )
    .unwrap();
    let listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = BusinessConfig::new(
        local.domain_id,
        local.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let handle = tokio::spawn(async move {
        let mut conn = accept_business(&listener, &policy, &member_id, &cfg, None, &[], &mut sb, t)
            .await
            .unwrap();
        let env = match conn.receive().await.unwrap() {
            Message::Envelope(e) => e,
            other => panic!("unexpected {other:?}"),
        };
        let res = receive_group_envelope(&store, &group, local, sender, pin, &env, env.created_ms)
            .unwrap();
        conn.send(&Message::Receipt(res.receipt.unwrap()))
            .await
            .unwrap();
    });
    (addr, handle)
}

#[tokio::test]
async fn fixed_group_dispatch_online_per_endpoint_receipts_and_offline_listed_separately() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender = subj(11);
    let m1 = subj(12);
    let m2 = subj(13);
    let m3 = subj(14);
    let sender_id = generate_identity_at(t, 801).unwrap();
    let id1 = generate_identity_at(t, 802).unwrap();
    let id2 = generate_identity_at(t, 803).unwrap();
    let id3 = generate_identity_at(t, 804).unwrap();
    let pin1 = id1.endpoint_id();
    let pin2 = id2.endpoint_id();
    let pin3 = id3.endpoint_id();
    let sender_pin = sender_id.endpoint_id();
    let conv = [0x55u8; 16];
    let group = FixedGroup::new(
        conv,
        vec![
            GroupMember::new(sender, sender_pin),
            GroupMember::new(m1, pin1),
            GroupMember::new(m2, pin2),
            GroupMember::new(m3, pin3),
        ],
    )
    .unwrap();

    let dir = uniq("dispatch");
    let sender_store = MessageStore::open(&dir.join("sender.sqlite")).unwrap();
    let recv_store1 = MessageStore::open(&dir.join("r1.sqlite")).unwrap();
    let recv_store2 = MessageStore::open(&dir.join("r2.sqlite")).unwrap();

    let mut sender_bindings = BindingStore::new();
    for (s, pin) in [(m1, pin1), (m2, pin2), (m3, pin3)] {
        sender_bindings
            .register_pending(s.domain_id, s.peer_id, pin, t, deadline)
            .unwrap();
    }

    let policy = ProviderPolicy::default();
    let sender_cfg = BusinessConfig::new(
        sender.domain_id,
        sender.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();

    let (addr1, h1) = honest_member(
        m1,
        id1,
        sender,
        sender_id.clone(),
        group.clone(),
        t,
        deadline,
        recv_store1,
        policy,
    )
    .await;
    let (addr2, h2) = honest_member(
        m2,
        id2,
        sender,
        sender_id.clone(),
        group.clone(),
        t,
        deadline,
        recv_store2,
        policy,
    )
    .await;
    let dead = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let dead_addr = dead.local_addr().unwrap();
    drop(dead);

    let mut addrs: HashMap<Subject, SocketAddr> = HashMap::new();
    addrs.insert(m1, addr1);
    addrs.insert(m2, addr2);
    addrs.insert(m3, dead_addr);

    let template = env_template(sender, conv);
    let result = dispatch_fixed_group(
        &policy,
        &sender_id,
        &sender_cfg,
        &group,
        sender,
        &template,
        &addrs,
        &mut sender_bindings,
        &sender_store,
        10,
        t,
    )
    .await
    .unwrap();
    h1.await.unwrap();
    h2.await.unwrap();
    assert_eq!(result.delivered.len(), 2);
    assert_eq!(
        result.offline,
        vec![m3],
        "offline endpoint listed separately"
    );
    assert!(result.failed.is_empty());
    assert_eq!(
        MessageStore::open(&dir.join("r1.sqlite"))
            .unwrap()
            .counts()
            .unwrap()
            .messages,
        1
    );
    assert_eq!(
        MessageStore::open(&dir.join("r2.sqlite"))
            .unwrap()
            .counts()
            .unwrap()
            .messages,
        1
    );
    assert_eq!(sender_store.counts().unwrap().deliveries, 3);
    assert_eq!(
        sender_store
            .delivery(sender, m3, pin3, &template.message_id)
            .unwrap()
            .state,
        DeliveryState::Queued
    );
    for (m, pin) in [(m1, pin1), (m2, pin2)] {
        assert_eq!(
            sender_store
                .delivery(sender, m, pin, &template.message_id)
                .unwrap()
                .state,
            DeliveryState::Delivered
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn discovery_same_alias_only_pinned_binding_receives() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender = subj(21);
    let server = subj(22);
    let decoy = subj(23);
    let sender_id = generate_identity_at(t, 811).unwrap();
    let server_id = generate_identity_at(t, 812).unwrap();
    let decoy_id = generate_identity_at(t, 813).unwrap();
    let server_pin = server_id.endpoint_id();
    let sender_pin = sender_id.endpoint_id();
    let dir = uniq("alias");
    let sender_store = MessageStore::open(&dir.join("sender.sqlite")).unwrap();
    let recv_store = MessageStore::open(&dir.join("recv.sqlite")).unwrap();
    let decoy_store = MessageStore::open(&dir.join("decoy.sqlite")).unwrap();
    let policy = ProviderPolicy::default();

    // Real server business listener + pending binding for sender.
    let mut server_bind = BindingStore::new();
    server_bind
        .register_pending(sender.domain_id, sender.peer_id, sender_pin, t, deadline)
        .unwrap();
    let real_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let real_addr = real_listener.local_addr().unwrap();
    let server_cfg = BusinessConfig::new(
        server.domain_id,
        server.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let real_task = tokio::spawn(async move {
        let mut conn = accept_business(
            &real_listener,
            &policy,
            &server_id,
            &server_cfg,
            None,
            &[],
            &mut server_bind,
            t,
        )
        .await
        .unwrap();
        let env = match conn.receive().await.unwrap() {
            Message::Envelope(e) => e,
            other => panic!("unexpected {other:?}"),
        };
        let res = recv_store
            .receive_envelope(server, sender, server_pin, &env, env.created_ms)
            .unwrap();
        conn.send(&Message::Receipt(res.receipt.unwrap()))
            .await
            .unwrap();
    });

    // Decoy server with the same discovery alias but a different endpoint key.
    let decoy_listener = bind_business_listener("127.0.0.1:0".parse().unwrap(), &policy)
        .await
        .unwrap();
    let decoy_addr = decoy_listener.local_addr().unwrap();
    let decoy_cfg = BusinessConfig::new(
        decoy.domain_id,
        decoy.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let decoy_bind = BindingStore::new();
    let decoy_task = tokio::spawn(async move {
        let mut bind = decoy_bind;
        let _ = accept_business(
            &decoy_listener,
            &policy,
            &decoy_id,
            &decoy_cfg,
            None,
            &[],
            &mut bind,
            t,
        )
        .await;
    });

    // UDP responders advertise both under the same alias.
    let udp_real = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let udp_real_addr = udp_real.local_addr().unwrap();
    let udp_real_task = tokio::spawn(async move {
        respond_once(&udp_real, [0x11; 16], Some("same-alias"), real_addr.port())
            .await
            .unwrap();
    });
    let udp_decoy = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let udp_decoy_addr = udp_decoy.local_addr().unwrap();
    let udp_decoy_task = tokio::spawn(async move {
        respond_once(
            &udp_decoy,
            [0x22; 16],
            Some("same-alias"),
            decoy_addr.port(),
        )
        .await
        .unwrap();
    });

    let probe_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let cand_real = probe_once(
        &probe_sock,
        udp_real_addr,
        [1u8; 16],
        [2u8; 16],
        Duration::from_millis(500),
    )
    .await
    .unwrap();
    let cand_decoy = probe_once(
        &probe_sock,
        udp_decoy_addr,
        [3u8; 16],
        [4u8; 16],
        Duration::from_millis(500),
    )
    .await
    .unwrap();
    udp_real_task.await.unwrap();
    udp_decoy_task.await.unwrap();
    assert_eq!(cand_real.alias, cand_decoy.alias);
    assert_eq!(cand_real.address.port(), real_addr.port());
    assert_eq!(cand_decoy.address.port(), decoy_addr.port());
    let mut cache = DiscoveryCache::default();
    cache.add(cand_real.clone(), t);
    cache.add(cand_decoy.clone(), t);
    assert_eq!(cache.candidates(t).len(), 2);

    // Client binding pins the real endpoint identity, not the alias.
    let mut sender_bindings = BindingStore::new();
    sender_bindings
        .register_pending(server.domain_id, server.peer_id, server_pin, t, deadline)
        .unwrap();
    let sender_cfg = BusinessConfig::new(
        sender.domain_id,
        sender.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let now = now_ms();
    let mut env = Envelope {
        message_id: vec![0xab; 16],
        conversation_id: vec![0xcd; 16],
        target: server.target_bytes().to_vec(),
        kind: 1,
        content_type: "text/plain".into(),
        content: b"alias-targeted".to_vec(),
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

    // Same alias but decoy endpoint pin fails; no delivery created anywhere.
    assert!(asend_core::business::connect_business(
        cand_decoy.address,
        &policy,
        &sender_id,
        &sender_cfg,
        server_pin,
        &[],
        &mut sender_bindings,
        t
    )
    .await
    .is_err());
    assert_eq!(sender_store.counts().unwrap().deliveries, 0);
    assert_eq!(decoy_store.counts().unwrap().messages, 0);

    // The discovered candidate carrying the bound endpoint receives the message.
    env.target = server.target_bytes().to_vec();
    sender_store
        .prepare_outbound(sender, server, server_pin, &env, now)
        .unwrap();
    let mut conn = asend_core::business::connect_business(
        cand_real.address,
        &policy,
        &sender_id,
        &sender_cfg,
        server_pin,
        &[],
        &mut sender_bindings,
        t,
    )
    .await
    .unwrap();
    sender_store
        .begin_attempt(sender, server, server_pin, &env.message_id)
        .unwrap();
    conn.send(&Message::Envelope(env.clone())).await.unwrap();
    let receipt = match conn.receive().await.unwrap() {
        Message::Receipt(r) => r,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(
        sender_store
            .apply_receipt(sender, server, server_pin, server_pin, &receipt)
            .unwrap()
            .state,
        DeliveryState::Delivered
    );
    assert!(sender_bindings.is_active(server_pin, t));
    real_task.await.unwrap();
    decoy_task.await.unwrap();
    assert_eq!(
        MessageStore::open(&dir.join("recv.sqlite"))
            .unwrap()
            .counts()
            .unwrap()
            .messages,
        1
    );
    assert_eq!(decoy_store.counts().unwrap().messages, 0);
    let _ = std::fs::remove_dir_all(&dir);
}
