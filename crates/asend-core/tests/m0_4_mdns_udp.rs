use std::net::{IpAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::mdns::{
    InstanceLabel, MdnsAdvertisement, MdnsBackend, MdnsError, MdnsServiceKind, MDNS_Q_SERVICE,
    MDNS_Q_TXT, MDNS_T_SERVICE,
};
use asend_core::mdns_udp::{
    decode_mdns_candidates, encode_mdns_query, encode_mdns_query_with_known_answers,
    InterfacePermission, UdpMdnsBackend, MDNS_MULTICAST_V4, MDNS_PORT,
};
use std::net::Ipv4Addr;

#[test]
fn udp_mdns_backend_announces_and_browses_q_service() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server_addr = server_socket.local_addr().unwrap();
    let browser_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let browser_addr = browser_socket.local_addr().unwrap();
    let mut server = UdpMdnsBackend::new(
        server_socket,
        "lo",
        browser_addr,
        "127.0.0.1".parse::<IpAddr>().unwrap(),
        "box.local.",
    )
    .unwrap();
    let mut browser = UdpMdnsBackend::new(
        browser_socket,
        "lo",
        server_addr,
        "127.0.0.1".parse::<IpAddr>().unwrap(),
        "browser.local.",
    )
    .unwrap();
    browser.set_timeout(Duration::from_millis(80));
    let label = InstanceLabel::from_bytes([0x5a; 16]);
    let ad = MdnsAdvertisement {
        interface: "lo".into(),
        kind: MdnsServiceKind::Q,
        instance_label: label,
        host: "box.local.".into(),
        port: 7000,
        txt: vec![MDNS_Q_TXT.into()],
        ttl: Duration::from_secs(120),
    };
    server.register(&ad).unwrap();
    let candidates = browser.browse("lo", SystemTime::now()).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].interface, "lo");
    assert_eq!(
        candidates[0].address,
        "127.0.0.1".parse::<IpAddr>().unwrap()
    );
    assert_eq!(candidates[0].port, 7000);
    assert_eq!(candidates[0].kind, MdnsServiceKind::Q);
    assert_eq!(candidates[0].instance_label, label);
    assert_eq!(candidates[0].txt, vec![MDNS_Q_TXT.to_string()]);
    server.unregister("lo", MdnsServiceKind::Q, &label).unwrap();
    assert_eq!(
        server.unregister("lo", MdnsServiceKind::Q, &label),
        Err(MdnsError::BadRecord("unregistered"))
    );
}

#[test]
fn udp_mdns_backend_validates_advertisement_before_sending() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let peer = socket.local_addr().unwrap();
    let mut backend = UdpMdnsBackend::new(
        socket,
        "lo",
        peer,
        "127.0.0.1".parse().unwrap(),
        "box.local.",
    )
    .unwrap();
    let label = InstanceLabel::from_bytes([0x6b; 16]);
    let bad = MdnsAdvertisement {
        interface: "lo".into(),
        kind: MdnsServiceKind::Q,
        instance_label: label,
        host: "box.local.".into(),
        port: 7000,
        txt: Vec::new(),
        ttl: Duration::from_secs(30),
    };
    assert!(matches!(backend.register(&bad), Err(MdnsError::BadTxt(_))));
    let good = MdnsAdvertisement {
        kind: MdnsServiceKind::Tcp,
        txt: Vec::new(),
        ..bad
    };
    backend.register(&good).unwrap();
}

#[test]
fn mdns_backend_rejects_unauthorized_interface_and_encodes_known_answers() {
    assert_eq!(MDNS_PORT, 5353);
    assert_eq!(MDNS_MULTICAST_V4.to_string(), "224.0.0.251");
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let peer = socket.local_addr().unwrap();
    let denied = UdpMdnsBackend::new_authorized(
        socket,
        "lo",
        peer,
        "127.0.0.1".parse().unwrap(),
        "box.local.",
        InterfacePermission::Denied,
    );
    assert!(matches!(denied, Err(MdnsError::UnauthorizedInterface)));
    let packet = encode_mdns_query_with_known_answers(
        &["_asend._tcp.local."],
        &[(
            "_asend._tcp.local.",
            "0123456789abcdef0123456789abcdef._asend._tcp.local.",
            120,
        )],
    )
    .unwrap();
    assert_eq!(u16::from_be_bytes([packet[4], packet[5]]), 1);
    assert_eq!(u16::from_be_bytes([packet[6], packet[7]]), 1);
    let names = asend_core::mdns_udp::decode_mdns_query_names(&packet).unwrap();
    assert_eq!(names, vec!["_asend._tcp.local"]);
}

#[test]
fn mdns_responder_answers_query_and_suppresses_known_answer() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server_addr = server_socket.local_addr().unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    let client_addr = client.local_addr().unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut server = UdpMdnsBackend::new(
        server_socket,
        "lo",
        client_addr,
        "127.0.0.1".parse().unwrap(),
        "box.local.",
    )
    .unwrap();
    let label = InstanceLabel::from_bytes([0x7c; 16]);
    let ad = MdnsAdvertisement {
        interface: "lo".into(),
        kind: MdnsServiceKind::Tcp,
        instance_label: label,
        host: "box.local.".into(),
        port: 7100,
        txt: Vec::new(),
        ttl: Duration::from_secs(120),
    };
    server.register(&ad).unwrap();
    let mut drain = [0u8; 1500];
    client.recv_from(&mut drain).unwrap();

    client
        .send_to(&encode_mdns_query(&[MDNS_T_SERVICE]).unwrap(), server_addr)
        .unwrap();
    assert!(server.respond_once(Duration::from_millis(200)).unwrap());
    let mut buf = [0u8; 1500];
    let (n, _) = client.recv_from(&mut buf).unwrap();
    let candidates = decode_mdns_candidates(&buf[..n], "lo", SystemTime::now()).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].port, 7100);
    assert_eq!(candidates[0].instance_label, label);

    let instance = format!("{}._asend._tcp.local.", label.to_hex());
    let suppressed = encode_mdns_query_with_known_answers(
        &[MDNS_T_SERVICE],
        &[(MDNS_T_SERVICE, &instance, 120)],
    )
    .unwrap();
    client.send_to(&suppressed, server_addr).unwrap();
    assert!(!server.respond_once(Duration::from_millis(40)).unwrap());
    assert!(client.recv_from(&mut buf).is_err());

    let low_ttl =
        encode_mdns_query_with_known_answers(&[MDNS_T_SERVICE], &[(MDNS_T_SERVICE, &instance, 10)])
            .unwrap();
    client.send_to(&low_ttl, server_addr).unwrap();
    assert!(server.respond_once(Duration::from_millis(200)).unwrap());
    let (n, _) = client.recv_from(&mut buf).unwrap();
    assert_eq!(
        decode_mdns_candidates(&buf[..n], "lo", SystemTime::now())
            .unwrap()
            .len(),
        1
    );
    let _ = MDNS_Q_SERVICE;
}

#[test]
fn mdns_responder_serve_loop_answers_until_stopped() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server_addr = server_socket.local_addr().unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    let client_addr = client.local_addr().unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut server = UdpMdnsBackend::new(
        server_socket,
        "lo",
        client_addr,
        "127.0.0.1".parse().unwrap(),
        "box.local.",
    )
    .unwrap();
    let label = InstanceLabel::from_bytes([0x7d; 16]);
    server
        .register(&MdnsAdvertisement {
            interface: "lo".into(),
            kind: MdnsServiceKind::Tcp,
            instance_label: label,
            host: "box.local.".into(),
            port: 7200,
            txt: Vec::new(),
            ttl: Duration::from_secs(60),
        })
        .unwrap();
    let mut drain = [0u8; 1500];
    client.recv_from(&mut drain).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let handle =
        std::thread::spawn(move || server.serve_loop(stop_thread, Duration::from_millis(20)));
    client
        .send_to(&encode_mdns_query(&[MDNS_T_SERVICE]).unwrap(), server_addr)
        .unwrap();
    let mut buf = [0u8; 1500];
    let (n, _) = client.recv_from(&mut buf).unwrap();
    assert_eq!(
        decode_mdns_candidates(&buf[..n], "lo", SystemTime::now())
            .unwrap()
            .len(),
        1
    );
    stop.store(true, Ordering::Relaxed);
    let answered = handle.join().unwrap().unwrap();
    assert!(answered >= 1);
}

#[test]
fn mdns_bind_multicast_v4_on_loopback_joins_group() {
    let bind: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    let backend = UdpMdnsBackend::bind_multicast_v4_on(
        bind,
        MDNS_MULTICAST_V4,
        Ipv4Addr::LOCALHOST,
        "lo",
        "box.local.",
        InterfacePermission::Granted,
    )
    .unwrap();
    let local = backend.local_addr().unwrap();
    assert_eq!(local.ip().to_string(), "127.0.0.1");
    assert_ne!(local.port(), 0);
    assert!(matches!(
        UdpMdnsBackend::bind_multicast_v4_on(
            bind,
            MDNS_MULTICAST_V4,
            Ipv4Addr::LOCALHOST,
            "lo",
            "box.local.",
            InterfacePermission::Denied,
        ),
        Err(MdnsError::UnauthorizedInterface)
    ));
}

#[test]
fn mdns_register_with_conflict_check_rejects_same_instance_different_endpoint() {
    let server_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server_addr = server_socket.local_addr().unwrap();
    let checker_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let checker_addr = checker_socket.local_addr().unwrap();
    let mut server = UdpMdnsBackend::new(
        server_socket,
        "lo",
        checker_addr,
        "127.0.0.1".parse().unwrap(),
        "server.local.",
    )
    .unwrap();
    let mut checker = UdpMdnsBackend::new(
        checker_socket,
        "lo",
        server_addr,
        "127.0.0.1".parse().unwrap(),
        "checker.local.",
    )
    .unwrap();
    let label = InstanceLabel::from_bytes([0x7e; 16]);
    server
        .register(&MdnsAdvertisement {
            interface: "lo".into(),
            kind: MdnsServiceKind::Tcp,
            instance_label: label,
            host: "server.local.".into(),
            port: 7300,
            txt: Vec::new(),
            ttl: Duration::from_secs(60),
        })
        .unwrap();
    let conflicting = MdnsAdvertisement {
        interface: "lo".into(),
        kind: MdnsServiceKind::Tcp,
        instance_label: label,
        host: "checker.local.".into(),
        port: 7301,
        txt: Vec::new(),
        ttl: Duration::from_secs(60),
    };
    assert_eq!(
        checker.register_with_conflict_check(&conflicting, Duration::from_millis(50)),
        Err(MdnsError::Conflict)
    );
    let distinct = MdnsAdvertisement {
        instance_label: InstanceLabel::from_bytes([0x7f; 16]),
        ..conflicting
    };
    checker
        .register_with_conflict_check(&distinct, Duration::from_millis(50))
        .unwrap();
}
