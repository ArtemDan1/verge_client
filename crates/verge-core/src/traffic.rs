//! Скорость и объём из Clash API sing-box (сообщения раз в секунду).

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::config::ClashApi;
use crate::connection::Event;
use crate::connections::parse_connections;

const TICK: Duration = Duration::from_millis(500);

/// Переподключается сам: API поднимается не мгновенно после старта процесса.
pub(crate) fn watch(api: ClashApi, stop: Arc<AtomicBool>, events: Sender<Event>) {
    for path in ["traffic", "connections"] {
        let (api, stop, events) = (api.clone(), stop.clone(), events.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = read(&api, path, &stop, &events);
                thread::sleep(TICK);
            }
        });
    }
}

/// `/traffic` несёт скорости, `/connections` — суммы за сессию и сам список.
fn parse(path: &str, json: &Value) -> Vec<Event> {
    let number = |key: &str| json[key].as_u64().unwrap_or(0);
    if path == "traffic" {
        vec![Event::Traffic { up: number("up"), down: number("down") }]
    } else {
        vec![
            Event::Totals { up: number("uploadTotal"), down: number("downloadTotal") },
            Event::Connections(parse_connections(json)),
        ]
    }
}

fn read(api: &ClashApi, path: &str, stop: &AtomicBool, events: &Sender<Event>) -> Option<()> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, api.port));
    let stream = TcpStream::connect_timeout(&address, TICK).ok()?;
    stream.set_read_timeout(Some(TICK)).ok()?;
    let url = format!("ws://{address}/{path}?token={}", api.secret);
    let (mut socket, _) = tungstenite::client(url, stream).ok()?;
    while !stop.load(Ordering::Relaxed) {
        match socket.read() {
            Ok(tungstenite::Message::Text(text)) => {
                let json: Value = serde_json::from_str(&text).ok()?;
                for event in parse(path, &json) {
                    events.send(event).ok()?;
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return None,
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::mpsc;

    use super::*;

    /// Подставной Clash API: по сообщению на каждый из двух потоков.
    fn fake_api() -> ClashApi {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || {
                    let mut path = String::new();
                    let callback = |request: &tungstenite::handshake::server::Request, response| {
                        path = request.uri().path().to_string();
                        Ok(response)
                    };
                    let mut socket = tungstenite::accept_hdr(stream, callback).unwrap();
                    let text = if path == "/traffic" {
                        r#"{"up":5,"down":7}"#
                    } else {
                        r#"{"uploadTotal":100,"downloadTotal":200,"connections":[]}"#
                    };
                    let _ = socket.send(text.into());
                    thread::sleep(Duration::from_secs(3));
                });
            }
        });
        ClashApi { port, secret: "s".into() }
    }

    #[test]
    fn reports_speed_and_session_totals() {
        let (events, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        watch(fake_api(), stop.clone(), events);
        let (mut speed, mut totals, mut connections) = (None, None, None);
        while speed.is_none() || totals.is_none() || connections.is_none() {
            match rx.recv_timeout(Duration::from_secs(2)).expect("нет события") {
                Event::Traffic { up, down } => speed = Some((up, down)),
                Event::Totals { up, down } => totals = Some((up, down)),
                Event::Connections(list) => connections = Some(list.len()),
                _ => {}
            }
        }
        stop.store(true, Ordering::Relaxed);
        assert_eq!((speed, totals, connections), (Some((5, 7)), Some((100, 200)), Some(0)));
    }
}
