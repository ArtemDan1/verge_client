//! Задержка до сервера: TCP-connect, а для QUIC — проба по UDP.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use socket2::Type;
use tokio::net::{TcpSocket, TcpStream, UdpSocket, lookup_host};
use tokio::task::JoinSet;

use crate::models::{NodeConfig, NodeProtocol};
use crate::netif;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PingResult {
    Ok(u64),
    Timeout,
    Failure(String),
}

fn millis(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

async fn resolve(target: (&str, u16)) -> io::Result<SocketAddr> {
    Ok(lookup_host(target).await?.next().ok_or(io::ErrorKind::NotFound)?)
}

async fn connect(target: (&str, u16), bypass: Option<u32>) -> io::Result<TcpStream> {
    let Some(interface) = bypass else { return TcpStream::connect(target).await };
    let address = resolve(target).await?;
    let socket = netif::bound(address, Type::STREAM, interface)?;
    TcpSocket::from_std_stream(socket.into()).connect(address).await
}

/// `bypass` — интерфейс, которым мерить мимо поднятого туннеля: в TUN обычный
/// сокет меряет туннель, а не сервер.
pub async fn ping(node: &NodeConfig, timeout: Duration, bypass: Option<u32>) -> PingResult {
    let target = (node.host.as_str(), node.port);
    // hysteria2 живёт поверх QUIC: TCP-порта у сервера нет вовсе, и connect
    // всегда давал бы таймаут на живой ноде.
    if node.protocol == NodeProtocol::Hysteria2 {
        let answer = tokio::time::timeout(timeout, quic_ping(target, bypass)).await;
        return answer.ok().and_then(Result::ok).map_or(PingResult::Timeout, PingResult::Ok);
    }
    let start = Instant::now();
    match tokio::time::timeout(timeout, connect(target, bypass)).await {
        Ok(Ok(_)) => PingResult::Ok(millis(start)),
        Ok(Err(e)) if e.kind() != io::ErrorKind::TimedOut => PingResult::Failure(e.to_string()),
        _ => PingResult::Timeout,
    }
}

/// Только TCP-connect мимо туннеля: есть ли вообще интернет под ним.
pub async fn reachable(host: &str, port: u16, timeout: Duration, bypass: u32) -> Option<u64> {
    let start = Instant::now();
    let connected = tokio::time::timeout(timeout, connect((host, port), Some(bypass))).await;
    matches!(connected, Ok(Ok(_))).then(|| millis(start))
}

/// Любой ответ означает живой сервер: разбирать его незачем.
async fn quic_ping(target: (&str, u16), bypass: Option<u32>) -> io::Result<u64> {
    let address = resolve(target).await?;
    let socket = match bypass {
        Some(interface) => UdpSocket::from_std(netif::bound(address, Type::DGRAM, interface)?.into())?,
        None => UdpSocket::bind(if address.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).await?,
    };
    socket.connect(address).await?;
    let start = Instant::now();
    socket.send(&version_negotiation_probe()).await?;
    socket.recv(&mut [0; 1500]).await?;
    Ok(millis(start))
}

/// Пакет с зарезервированной версией QUIC: по RFC 9000 сервер обязан ответить
/// Version Negotiation, не требуя ни пароля, ни рукопожатия. Короче 1200 байт
/// сервер вправе отбросить. Обфусцированные серверы (salamander) молчат.
pub fn version_negotiation_probe() -> [u8; 1200] {
    let mut packet = [0; 1200];
    packet[0] = 0xC0;
    packet[1..5].fill(0x0A);
    let random = uuid::Uuid::new_v4().into_bytes();
    for (i, id) in random.chunks(8).enumerate() {
        let at = 5 + i * 9;
        packet[at] = 8;
        packet[at + 1..at + 9].copy_from_slice(id);
    }
    packet
}

/// Выполняет `task` для каждого элемента, не больше `limit` разом: сотни
/// соединений сразу исказили бы замеры.
pub async fn for_each_limited<T, F, Fut>(items: Vec<T>, limit: usize, task: F)
where
    F: Fn(T) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut running = JoinSet::new();
    for item in items {
        if running.len() >= limit {
            running.join_next().await;
        }
        running.spawn(task(item));
    }
    while running.join_next().await.is_some() {}
}
