use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use verge_core::models::{NodeConfig, NodeProtocol};
use verge_core::ping::{PingResult, for_each_limited, ping, version_negotiation_probe};
use verge_core::probe::http_latency;

const WAIT: Duration = Duration::from_secs(3);
const SHORT: Duration = Duration::from_millis(300);

fn node(port: u16, protocol: NodeProtocol) -> NodeConfig {
    NodeConfig { host: "127.0.0.1".into(), port, protocol, ..Default::default() }
}

/// UDP-сервер, отвечающий на любую датаграмму. TCP на этом порту нет.
async fn udp_echo() -> u16 {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut buffer = [0; 1500];
        while let Ok((_, from)) = server.recv_from(&mut buffer).await {
            let _ = server.send_to(&[1], from).await;
        }
    });
    port
}

#[tokio::test]
async fn open_port_gives_latency_and_refused_gives_failure() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    assert!(matches!(ping(&node(port, NodeProtocol::Vless), WAIT, None).await, PingResult::Ok(_)));
    drop(server);
    assert!(matches!(ping(&node(port, NodeProtocol::Vless), WAIT, None).await, PingResult::Failure(_)));
}

#[tokio::test]
async fn unanswered_connect_is_timeout() {
    let silent = NodeConfig { host: "10.255.255.1".into(), port: 443, ..Default::default() };
    assert_eq!(ping(&silent, Duration::ZERO, None).await, PingResult::Timeout);
}

#[tokio::test]
async fn hysteria2_is_measured_over_udp() {
    let port = udp_echo().await;
    assert!(matches!(ping(&node(port, NodeProtocol::Hysteria2), WAIT, None).await, PingResult::Ok(_)));
    let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let port = silent.local_addr().unwrap().port();
    assert_eq!(ping(&node(port, NodeProtocol::Hysteria2), SHORT, None).await, PingResult::Timeout);
}

#[test]
fn quic_probe_is_long_header_with_reserved_version() {
    let packet = version_negotiation_probe();
    assert_eq!(packet.len(), 1200);
    assert_eq!(packet[0] & 0xC0, 0xC0);
    assert_eq!(packet[1..5], [0x0A; 4]);
    assert_eq!((packet[5], packet[14]), (8, 8));
}

#[tokio::test]
async fn no_more_than_limit_runs_at_once() {
    let (running, peak, done) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    for_each_limited((0..30).collect(), 8, |_| {
        let (running, peak, done) = (running.clone(), peak.clone(), done.clone());
        async move {
            peak.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(5)).await;
            running.fetch_sub(1, Ordering::SeqCst);
            done.fetch_add(1, Ordering::SeqCst);
        }
    })
    .await;
    assert_eq!((done.load(Ordering::SeqCst), peak.load(Ordering::SeqCst)), (30, 8));
}

/// HTTP-прокси, отвечающий заданным статусом.
async fn http(status: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 2048];
            let _ = stream.read(&mut buffer).await;
            let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
        }
    });
    port
}

#[tokio::test]
async fn http_probe_goes_through_proxy_and_rejects_error_status() {
    let port = http("204 No Content").await;
    assert!(http_latency("http://probe.invalid/generate_204", Some(port), WAIT).await.is_some());
    let port = http("502 Bad Gateway").await;
    assert!(http_latency("http://probe.invalid/", Some(port), WAIT).await.is_none());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn ping_bound_to_interface_reaches_loopback() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut node = verge_core::subscription::parse_share_link("vless://u@127.0.0.1:443").unwrap();
    node.port = listener.local_addr().unwrap().port();
    // SAFETY: строка завершена нулём.
    let loopback = unsafe { libc::if_nametoindex(c"lo0".as_ptr()) };
    let result = verge_core::ping::ping(&node, std::time::Duration::from_secs(2), Some(loopback)).await;
    assert!(matches!(result, verge_core::ping::PingResult::Ok(_)), "{result:?}");
}
