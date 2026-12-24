use std::time::{Duration, SystemTime};

use rustls::pki_types::ServerName;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use std::sync::Arc;

use asend_core::data::DataChannel;
use asend_core::duplex::DataDuplex;
use asend_core::files::FileError;
use asend_core::identity::{generate_identity_at, pairing_client_config, DATA_ALPN};
use asend_core::load::LoadControl;
use asend_core::protocol::{encode_message_with_limit, Block, Message, MAX_DATA_FRAME};
use asend_core::scheduler::TrafficScheduler;
use asend_core::storage::Subject;

fn block(data: Vec<u8>) -> Message {
    Message::Block(Block {
        file_id: 1,
        offset: 0,
        digest: vec![7; 32],
        data,
    })
}

#[tokio::test]
async fn data_read_timeout_is_configurable_and_recovers() {
    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1601).unwrap();
    let server_id = generate_identity_at(t, 1602).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        ch.set_read_timeout(Duration::from_millis(50));
        let err = ch.receive().await.unwrap_err();
        assert!(matches!(&err, FileError::Io(msg) if msg.contains("timeout")));
        ch.receive().await.unwrap()
    });
    let mut client = DataChannel::connect(addr, &client_id, Some(server_pin), &[])
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(70)).await;
    let expected = block(vec![1, 2, 3, 4]);
    client.send(&expected).await.unwrap();
    let received = server.await.unwrap();
    assert_eq!(received, expected);
}

#[tokio::test]
async fn data_split_halves_read_write_concurrently() {
    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1611).unwrap();
    let server_id = generate_identity_at(t, 1612).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let from_client = block(vec![10; 64]);
    let from_server = block(vec![20; 96]);
    let server_expected = from_client.clone();
    let server_sends = from_server.clone();
    let server = tokio::spawn(async move {
        let ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        let (mut read, mut write) = ch.into_split();
        let send_fut = write.send(&server_sends);
        let recv_fut = read.receive();
        let (sent, received) = tokio::join!(send_fut, recv_fut);
        sent.unwrap();
        received.unwrap()
    });
    let ch = DataChannel::connect(addr, &client_id, Some(server_pin), &[])
        .await
        .unwrap();
    let (mut read, mut write) = ch.into_split();
    let (sent, received) = tokio::join!(write.send(&from_client), read.receive());
    sent.unwrap();
    assert_eq!(received.unwrap(), from_server);
    assert_eq!(server.await.unwrap(), server_expected);
}

#[tokio::test]
async fn data_read_timeout_retains_partial_frame() {
    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1621).unwrap();
    let server_id = generate_identity_at(t, 1622).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let expected = block(vec![9; 4096]);
    let expected_clone = expected.clone();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        ch.set_read_timeout(Duration::from_millis(80));
        let _ = ready_tx.send(());
        let err = ch.receive().await.unwrap_err();
        assert!(matches!(&err, FileError::Io(msg) if msg.contains("timeout")));
        ch.receive().await.unwrap()
    });
    let cfg = pairing_client_config(&client_id, Some(server_pin), &[], DATA_ALPN).unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let name = ServerName::try_from("asend").unwrap();
    let mut tls = TlsConnector::from(cfg).connect(name, tcp).await.unwrap();
    let frame = encode_message_with_limit(&expected_clone, MAX_DATA_FRAME).unwrap();
    let _ = ready_rx.await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    tls.write_all(&frame[..2]).await.unwrap();
    tls.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(120)).await;
    tls.write_all(&frame[2..]).await.unwrap();
    tls.flush().await.unwrap();
    assert_eq!(server.await.unwrap(), expected);
}

fn subj(tag: u8) -> Subject {
    let mut d = [0u8; 16];
    let mut p = [0u8; 16];
    d[0] = tag;
    d[15] = 0xc1;
    p[0] = tag;
    p[15] = 0xc2;
    Subject::new(d, p)
}

#[tokio::test]
async fn data_duplex_pumps_external_and_command_blocks_concurrently() {
    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1631).unwrap();
    let server_id = generate_identity_at(t, 1632).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let external = block(vec![1; 32]);
    let command = block(vec![2; 48]);
    let server_sends = block(vec![3; 64]);
    let server_payload = server_sends.clone();
    let server_task = tokio::spawn(async move {
        let ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        let (mut read, mut write) = ch.into_split();
        write.send(&server_payload).await.unwrap();
        let first = read.receive().await.unwrap();
        let second = read.receive().await.unwrap();
        (first, second)
    });
    let ch = DataChannel::connect(addr, &client_id, Some(server_pin), &[])
        .await
        .unwrap();
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load.clone());
    let target = subj(1);
    let mut duplex = DataDuplex::start(
        ch,
        scheduler.clone(),
        [1; 16],
        target,
        Duration::from_millis(10),
    )
    .unwrap();
    scheduler
        .submit_classified_message([1; 16], target, external.clone(), SystemTime::now())
        .unwrap();
    duplex.send(command.clone()).await.unwrap();
    let received = tokio::time::timeout(Duration::from_secs(2), duplex.receive())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(received, server_sends);
    let (first, second) = tokio::time::timeout(Duration::from_secs(2), server_task)
        .await
        .unwrap()
        .unwrap();
    assert!((first == external && second == command) || (first == command && second == external));
    let stats = scheduler.stats();
    assert_eq!(stats.data_items, 0);
    assert_eq!(stats.in_flight, 0);
    let budget = load.budget.snapshot();
    assert_eq!(budget.tx_slots, 0);
    assert!(load.budget.peak_snapshot().tx_slots >= 1);
    duplex.shutdown().await;
}

#[tokio::test]
async fn data_write_timeout_retries_same_frame_without_duplicate() {
    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1641).unwrap();
    let server_id = generate_identity_at(t, 1642).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let big = block(vec![5; 4 * 1024 * 1024 - 128]);
    let big_expected = big.clone();
    let small = block(vec![6; 32]);
    let small_expected = small.clone();
    let big2 = block(vec![8; 4 * 1024 * 1024 - 128]);
    let big2_expected = big2.clone();
    let small2 = block(vec![9; 24]);
    let small2_expected = small2.clone();
    let ready = tokio::sync::oneshot::channel();
    let two_read = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        let _ = ready.0.send(());
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut received = Vec::new();
        received.push(ch.receive().await.unwrap());
        received.push(ch.receive().await.unwrap());
        let _ = two_read.0.send(());
        tokio::time::sleep(Duration::from_millis(100)).await;
        received.push(ch.receive().await.unwrap());
        received.push(ch.receive().await.unwrap());
        received
    });
    let mut client = DataChannel::connect(addr, &client_id, Some(server_pin), &[])
        .await
        .unwrap();
    let _ = ready.1.await;
    client.set_write_timeout(Duration::from_millis(20));
    let first_try = client.send(&big).await;
    assert!(
        matches!(&first_try, Err(FileError::Io(msg)) if msg.contains("timeout")),
        "expected write timeout, got {first_try:?}"
    );
    assert!(client.has_pending_write());
    client.set_write_timeout(Duration::from_secs(5));
    client.send(&big).await.unwrap();
    assert!(!client.has_pending_write());
    client.send(&small).await.unwrap();
    let _ = two_read.1.await;
    client.set_write_timeout(Duration::from_millis(20));
    let second_try = client.send(&big2).await;
    assert!(
        matches!(&second_try, Err(FileError::Io(msg)) if msg.contains("timeout")),
        "expected second write timeout, got {second_try:?}"
    );
    assert!(client.has_pending_write());
    client.set_write_timeout(Duration::from_secs(5));
    client.flush_pending().await.unwrap();
    assert!(!client.has_pending_write());
    client.send(&small2).await.unwrap();
    let received = tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        received,
        vec![big_expected, small_expected, big2_expected, small2_expected]
    );
}

#[tokio::test]
async fn slow_consumer_backpressure_preserves_all_blocks() {
    use tokio::sync::mpsc;

    let t = SystemTime::now();
    let client_id = generate_identity_at(t, 1651).unwrap();
    let server_id = generate_identity_at(t, 1652).unwrap();
    let client_pin = client_id.endpoint_id();
    let server_pin = server_id.endpoint_id();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let total = 200usize;
    let (done_tx, mut done_rx) = mpsc::channel(1);
    let server = tokio::spawn(async move {
        let mut ch = DataChannel::accept(&listener, &server_id, Some(client_pin), &[])
            .await
            .unwrap();
        for i in 0..total {
            let mut data = vec![(i % 251) as u8; 65_536];
            data[0] = (i >> 8) as u8;
            data[1] = i as u8;
            ch.send(&block(data)).await.unwrap();
        }
        done_tx.send(()).await.unwrap();
    });
    let ch = DataChannel::connect(addr, &client_id, Some(server_pin), &[])
        .await
        .unwrap();
    let load = Arc::new(LoadControl::new(8));
    let scheduler = TrafficScheduler::new(load);
    let mut duplex =
        DataDuplex::start(ch, scheduler, [1; 16], subj(1), Duration::from_millis(10)).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        done_rx.try_recv().is_err(),
        "slow consumer must create backpressure before draining"
    );
    for i in 0..total {
        let message = tokio::time::timeout(Duration::from_secs(5), duplex.receive())
            .await
            .unwrap()
            .unwrap();
        let Message::Block(b) = message else {
            panic!("unexpected message");
        };
        assert_eq!(b.data.len(), 65_536);
        assert_eq!(b.data[0], (i >> 8) as u8);
        assert_eq!(b.data[1], i as u8);
        assert_eq!(b.data[2], (i % 251) as u8);
        assert_eq!(b.data[65_535], (i % 251) as u8);
    }
    tokio::time::timeout(Duration::from_secs(5), done_rx.recv())
        .await
        .unwrap()
        .unwrap();
    server.await.unwrap();
    duplex.shutdown().await;
}
