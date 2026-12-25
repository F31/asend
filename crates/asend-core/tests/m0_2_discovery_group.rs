mod support;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use support::*;

use asend_core::business::{
    accept_business, bind_business_listener, BusinessConfig, ProviderPolicy,
};
use asend_core::discovery::{
    probe_once, respond_once, DiscoveryCache, DiscoveryCandidate, DiscoveryError, DiscoveryPacket,
    PacketKind, Probe,
};
use std::sync::Arc;

use asend_core::group::{
    receive_group_envelope, FixedGroup, GroupEndpointKeys, GroupError, GroupMember,
};
use asend_core::identity::generate_identity_at;
use asend_core::scheduler::TrafficScheduler;
use asend_kernel::BindingStore;
use asend_kernel::EndpointIdentity;
use asend_kernel::LoadControl;
use asend_kernel::{DeliveryState, StorageError, Subject};
use asend_protocol::{Envelope, Message};
use asend_store_sqlite::MessageStore;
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
    delay: Duration,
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
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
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
        Duration::ZERO,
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
        Duration::ZERO,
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
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let endpoint_keys = GroupEndpointKeys::from(HashMap::from([
        (m1, [0x21u8; 16]),
        (m2, [0x22u8; 16]),
        (m3, [0x23u8; 16]),
    ]));
    let result = dispatch_fixed_group_scheduled(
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
        &scheduler,
        &endpoint_keys,
    )
    .await
    .unwrap();
    h1.await.unwrap();
    h2.await.unwrap();
    let stats = scheduler.stats();
    assert_eq!(stats.control_items, 0);
    assert_eq!(stats.app_items, 0);
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.in_flight, 0);
    let budget = load.budget.snapshot();
    assert_eq!(budget.control_items, 0);
    assert_eq!(budget.app_items, 0);
    assert_eq!(budget.tx_slots, 0);
    assert!(load.budget.peak_snapshot().app_items >= 1);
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

#[tokio::test]
async fn scheduled_group_missing_endpoint_key_rejects_without_deliveries() {
    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender = subj(31);
    let m1 = subj(32);
    let sender_id = generate_identity_at(t, 821).unwrap();
    let id1 = generate_identity_at(t, 822).unwrap();
    let pin1 = id1.endpoint_id();
    let conv = [0x66u8; 16];
    let group = FixedGroup::new(
        conv,
        vec![
            GroupMember::new(sender, sender_id.endpoint_id()),
            GroupMember::new(m1, pin1),
        ],
    )
    .unwrap();
    let dir = uniq("missing-key");
    let store = MessageStore::open(&dir.join("sender.sqlite")).unwrap();
    let mut bindings = BindingStore::new();
    bindings
        .register_pending(m1.domain_id, m1.peer_id, pin1, t, deadline)
        .unwrap();
    let policy = ProviderPolicy::default();
    let cfg = BusinessConfig::new(
        sender.domain_id,
        sender.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let template = env_template(sender, conv);
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load);
    let err = dispatch_fixed_group_scheduled(
        &policy,
        &sender_id,
        &cfg,
        &group,
        sender,
        &template,
        &HashMap::new(),
        &mut bindings,
        &store,
        10,
        t,
        &scheduler,
        &GroupEndpointKeys::default(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, GroupError::MissingEndpointKey));
    assert_eq!(store.counts().unwrap().messages, 0);
    assert_eq!(store.counts().unwrap().deliveries, 0);
    assert_eq!(scheduler.stats().app_items, 0);
    assert_eq!(scheduler.stats().in_flight, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discovery_responder_rate_limit_and_dedup() {
    use asend_core::discovery::DiscoveryResponder;

    let mut responder = DiscoveryResponder::new([0x22; 16], 4242, Some("box")).unwrap();
    let src: SocketAddr = "192.168.1.5:5000".parse().unwrap();
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let mut allowed = 0;
    for i in 0..20u8 {
        let probe = DiscoveryPacket::probe([i + 1; 16], [0x33; 16], None);
        if let Some(response) = responder.response_for(&probe, src, now) {
            assert_eq!(response.kind, PacketKind::Response);
            assert_eq!(response.probe.instance_hint, [0x22; 16]);
            assert_eq!(response.probe.port, Some(4242));
            assert_eq!(response.probe.alias.as_deref(), Some("box"));
            allowed += 1;
        }
    }
    assert_eq!(allowed, 16);
    assert!(responder
        .response_for(
            &DiscoveryPacket::probe([0x7f; 16], [0x33; 16], None),
            src,
            now
        )
        .is_none());

    let later = now + Duration::from_secs(1);
    let mut refilled = 0;
    for i in 0..12u8 {
        let probe = DiscoveryPacket::probe([0x80 + i; 16], [0x33; 16], None);
        if responder.response_for(&probe, src, later).is_some() {
            refilled += 1;
        }
    }
    assert_eq!(refilled, 8);

    let mut dedup = DiscoveryResponder::new([0x23; 16], 4243, None).unwrap();
    let probe = DiscoveryPacket::probe([0x91; 16], [0x33; 16], None);
    assert!(dedup.response_for(&probe, src, now).is_some());
    assert!(dedup
        .response_for(&probe, src, now + Duration::from_secs(1))
        .is_none());
    let other = DiscoveryPacket::probe([0x92; 16], [0x33; 16], None);
    assert!(dedup.response_for(&other, src, now).is_some());
    assert!(dedup
        .response_for(&probe, src, now + Duration::from_secs(6))
        .is_some());
}

#[test]
fn discovery_cadence_interval_jitter_and_pause() {
    use asend_core::discovery::DiscoveryCadence;

    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
    let mut cadence = DiscoveryCadence::start(t0, Duration::from_secs(2)).unwrap();
    assert!(!cadence.is_due(t0 + Duration::from_secs(31)));
    assert!(cadence.is_due(t0 + Duration::from_secs(32)));
    let sent = t0 + Duration::from_secs(32);
    let next = cadence.on_sent(sent, Duration::from_secs(5)).unwrap();
    assert_eq!(next, sent + Duration::from_secs(35));
    assert!(!cadence.is_due(next - Duration::from_secs(1)));
    assert!(cadence.is_due(next));
    cadence.stop();
    assert!(!cadence.is_due(next + Duration::from_secs(1000)));
    cadence
        .restart(next + Duration::from_secs(10), Duration::ZERO)
        .unwrap();
    assert!(!cadence.is_due(next + Duration::from_secs(39)));
    assert!(cadence.is_due(next + Duration::from_secs(40)));
    assert!(DiscoveryCadence::start(t0, Duration::from_millis(5001)).is_err());
    assert!(cadence.on_sent(t0, Duration::from_millis(5001)).is_err());
}

#[test]
fn discovery_active_probe_budget_per_interface() {
    use asend_core::discovery::DiscoveryProbeBudget;

    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(2000);
    let mut budget = DiscoveryProbeBudget::new(t0);
    assert!(budget.try_spend(t0, 16 * 1024));
    assert!(!budget.try_spend(t0, 1));
    assert!(budget.try_spend(t0 + Duration::from_secs(60), 16 * 1024));
    assert!(!budget.try_spend(t0 + Duration::from_secs(60), 1));

    let mut half = DiscoveryProbeBudget::new(t0);
    assert!(half.try_spend(t0, 8 * 1024));
    assert!(half.try_spend(t0 + Duration::from_secs(30), 16 * 1024));
    assert!(!half.try_spend(t0 + Duration::from_secs(30), 1));
    assert!(!half.try_spend(t0, 1));
}

#[test]
fn discovery_response_delay_bounds() {
    use asend_core::discovery::response_delay;

    assert_eq!(response_delay(0), Duration::from_millis(0));
    assert_eq!(response_delay(400), Duration::from_millis(400));
    assert_eq!(response_delay(401), Duration::from_millis(0));
    for seed in [1u16, 399, 402, 65_535] {
        assert!(response_delay(seed) <= Duration::from_millis(400));
    }
}

#[tokio::test]
async fn discovery_responder_responds_once_with_bounded_delay() {
    use asend_core::discovery::DiscoveryResponder;

    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let mut responder = DiscoveryResponder::new([0x31; 16], 4242, Some("box")).unwrap();
    let task = tokio::spawn(async move {
        responder
            .respond_once(&server, SystemTime::now())
            .await
            .unwrap()
    });
    let probe = DiscoveryPacket::probe([0x41; 16], [0x42; 16], None)
        .encode()
        .unwrap();
    client.send_to(&probe, addr).await.unwrap();
    let mut buf = [0u8; 1200];
    let (n, _) = tokio::time::timeout(Duration::from_secs(1), client.recv_from(&mut buf))
        .await
        .unwrap()
        .unwrap();
    let packet = DiscoveryPacket::decode(&buf[..n]).unwrap();
    assert_eq!(packet.kind, PacketKind::Response);
    assert_eq!(packet.probe.probe_id, [0x41; 16]);
    assert_eq!(packet.probe.instance_hint, [0x31; 16]);
    assert_eq!(packet.probe.port, Some(4242));
    assert!(task.await.unwrap());
}

#[test]
fn discovery_random_jitter_bounds_and_random_cadence() {
    use asend_core::discovery::{random_jitter, DiscoveryCadence};

    assert_eq!(random_jitter(5000), Duration::from_millis(5000));
    assert!(random_jitter(0) <= Duration::from_secs(5));
    assert!(random_jitter(65_535) <= Duration::from_secs(5));
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(3000);
    let mut cadence = DiscoveryCadence::start_random(t0).unwrap();
    assert!(cadence.is_due(t0 + Duration::from_secs(35)));
    let sent = t0 + Duration::from_secs(40);
    let next = cadence.on_sent_random(sent).unwrap();
    assert!(next >= sent + Duration::from_secs(30));
    assert!(next <= sent + Duration::from_secs(35));
    cadence.restart_random(sent).unwrap();
    assert!(cadence.is_due(sent + Duration::from_secs(35)));
    assert!(!cadence.is_due(sent + Duration::from_secs(29)));
}

#[test]
fn group_endpoint_keys_config_validates_entries_and_members() {
    use asend_core::group::GroupEndpointKeys;

    let mut keys = GroupEndpointKeys::default();
    assert!(keys
        .insert(Subject::new([0; 16], [0; 16]), [0x11; 16])
        .is_err());
    assert!(keys.insert(subj(1), [0; 16]).is_err());
    keys.insert(subj(2), [0x22; 16]).unwrap();
    assert_eq!(keys.get(&subj(2)), Some([0x22; 16]));
    let group = FixedGroup::new(
        [0xaa; 16],
        vec![
            GroupMember::new(subj(1), [0x31; 32]),
            GroupMember::new(subj(2), [0x32; 32]),
        ],
    )
    .unwrap();
    assert!(matches!(
        keys.validate_for(&group, subj(2)),
        Err(GroupError::MissingEndpointKey)
    ));
    keys.insert(subj(1), [0x21; 16]).unwrap();
    keys.validate_for(&group, subj(1)).unwrap();
}

#[test]
fn group_members_persist_sorted_and_revoke() {
    use asend_core::group::{load_fixed_group, persist_group, revoke_group_member};

    let dir = uniq("group-store");
    let store = MessageStore::open(&dir.join("store.sqlite")).unwrap();
    let conv = [0xbb; 16];
    let m1 = GroupMember::new(subj(3), [0x33; 32]);
    let m2 = GroupMember::new(subj(1), [0x11; 32]);
    let m3 = GroupMember::new(subj(2), [0x22; 32]);
    let group = FixedGroup::new(conv, vec![m1, m2, m3]).unwrap();
    persist_group(&store, &group).unwrap();
    let loaded = load_fixed_group(&store, conv).unwrap().unwrap();
    assert_eq!(loaded.epoch(), 1);
    let sorted = loaded.sorted_members();
    assert_eq!(
        sorted.iter().map(|m| m.subject).collect::<Vec<_>>(),
        vec![subj(1), subj(2), subj(3)]
    );
    assert!(revoke_group_member(&store, conv, subj(2)).unwrap());
    assert!(!revoke_group_member(&store, conv, subj(9)).unwrap());
    let after = load_fixed_group(&store, conv).unwrap().unwrap();
    assert_eq!(after.members().len(), 2);
    assert!(after.members().iter().all(|m| m.subject != subj(2)));
    assert!(matches!(
        after.validate_incoming_envelope(subj(2), subj(1), &{
            let mut env = env_template(subj(1), conv);
            env.group_epoch = Some(1);
            env.required = vec!["group_v1".into()];
            env.target = subj(1).target_bytes().to_vec();
            env
        }),
        Err(GroupError::NotMember)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn fixed_group_dispatch_runs_target_handshakes_concurrently() {
    use std::time::Instant;

    let t = SystemTime::now();
    let deadline = t + Duration::from_secs(3600);
    let sender = subj(21);
    let m1 = subj(22);
    let m2 = subj(23);
    let sender_id = generate_identity_at(t, 851).unwrap();
    let id1 = generate_identity_at(t, 852).unwrap();
    let id2 = generate_identity_at(t, 853).unwrap();
    let pin1 = id1.endpoint_id();
    let pin2 = id2.endpoint_id();
    let sender_pin = sender_id.endpoint_id();
    let conv = [0x66u8; 16];
    let group = FixedGroup::new(
        conv,
        vec![
            GroupMember::new(sender, sender_pin),
            GroupMember::new(m1, pin1),
            GroupMember::new(m2, pin2),
        ],
    )
    .unwrap();
    let dir = uniq("group-concurrent");
    let recv_store1 = MessageStore::open(&dir.join("r1.sqlite")).unwrap();
    let recv_store2 = MessageStore::open(&dir.join("r2.sqlite")).unwrap();
    let sender_store = MessageStore::open(&dir.join("s.sqlite")).unwrap();
    let mut sender_bindings = BindingStore::new();
    sender_bindings
        .register_pending(m1.domain_id, m1.peer_id, pin1, t, deadline)
        .unwrap();
    sender_bindings
        .register_pending(m2.domain_id, m2.peer_id, pin2, t, deadline)
        .unwrap();
    let policy = ProviderPolicy::default();
    let sender_cfg = BusinessConfig::new(
        sender.domain_id,
        sender.peer_id,
        &["durable_receipt", "envelope"],
        &[],
        65_536,
    )
    .unwrap();
    let delay = Duration::from_millis(400);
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
        delay,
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
        delay,
    )
    .await;
    let mut addrs: HashMap<Subject, SocketAddr> = HashMap::new();
    addrs.insert(m1, addr1);
    addrs.insert(m2, addr2);
    let template = env_template(sender, conv);
    let started = Instant::now();
    let scheduler = TrafficScheduler::new(Arc::new(LoadControl::new(8)));
    let endpoint_keys =
        GroupEndpointKeys::from(HashMap::from([(m1, [0x71u8; 16]), (m2, [0x72u8; 16])]));
    let result = dispatch_fixed_group_scheduled(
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
        &scheduler,
        &endpoint_keys,
    )
    .await
    .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(result.delivered.len(), 2);
    assert!(result.failed.is_empty());
    assert!(
        elapsed < Duration::from_millis(700),
        "dispatch should overlap handshakes, took {elapsed:?}"
    );
    h1.await.unwrap();
    h2.await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
