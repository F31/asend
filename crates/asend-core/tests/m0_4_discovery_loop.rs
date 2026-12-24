use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use asend_core::discovery::{DiscoveryPacket, DiscoveryService, PacketKind};
use tokio::net::UdpSocket;

#[tokio::test]
async fn discovery_service_ignores_malformed_packets_and_stops_on_signal() {
    let server = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let server_addr = server.local_addr().unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let instance = [0x31u8; 16];
    let mut service = DiscoveryService::new(
        server,
        instance,
        4242,
        Some("box"),
        Vec::new(),
        SystemTime::now(),
    )
    .unwrap();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let task = tokio::spawn(async move { service.run(stop_rx).await });

    client.send_to(b"BAD", server_addr).await.unwrap();
    let probe = DiscoveryPacket::probe([0x41u8; 16], [0x42u8; 16], None)
        .encode()
        .unwrap();
    client.send_to(&probe, server_addr).await.unwrap();
    let mut buf = [0u8; 1200];
    let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf))
        .await
        .expect("discovery response timeout")
        .unwrap();
    let packet = DiscoveryPacket::decode(&buf[..n]).unwrap();
    assert_eq!(packet.kind, PacketKind::Response);
    assert_eq!(packet.probe.probe_id, [0x41u8; 16]);
    assert_eq!(packet.probe.instance_hint, instance);
    assert_eq!(packet.probe.port, Some(4242));
    assert_eq!(packet.probe.alias.as_deref(), Some("box"));

    stop_tx.send(true).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn discovery_service_probe_round_sends_bounded_probe() {
    let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let target = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let target_addr = target.local_addr().unwrap();
    let mut service = DiscoveryService::new(
        socket,
        [0x51u8; 16],
        4242,
        None,
        vec![target_addr],
        SystemTime::now(),
    )
    .unwrap();
    assert_eq!(service.probe_round(SystemTime::now()).await.unwrap(), 1);
    let mut buf = [0u8; 1200];
    let (n, _) = tokio::time::timeout(Duration::from_secs(1), target.recv_from(&mut buf))
        .await
        .expect("probe datagram timeout")
        .unwrap();
    let packet = DiscoveryPacket::decode(&buf[..n]).unwrap();
    assert_eq!(packet.kind, PacketKind::Probe);
    assert_eq!(packet.probe.instance_hint, [0x51u8; 16]);
}

#[tokio::test]
async fn discovery_service_caches_active_probe_response() {
    let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let target_addr: SocketAddr = "127.0.0.1:4545".parse().unwrap();
    let now = SystemTime::now();
    let mut service =
        DiscoveryService::new(socket, [0x61u8; 16], 4242, None, Vec::new(), now).unwrap();
    let probe_id = [0x62u8; 16];
    service.remember_probe(probe_id);
    let response = DiscoveryPacket::response(probe_id, [0x63u8; 16], 8080, Some("peer"))
        .encode()
        .unwrap();
    service
        .handle_datagram(&response, target_addr, now)
        .await
        .unwrap();
    let candidates = service.candidates(now);
    assert_eq!(candidates.len(), 1);
    assert_eq!(
        candidates[0].address,
        "127.0.0.1:8080".parse::<SocketAddr>().unwrap()
    );
    assert_eq!(candidates[0].instance_hint, [0x63u8; 16]);
    assert_eq!(candidates[0].alias.as_deref(), Some("peer"));
}
