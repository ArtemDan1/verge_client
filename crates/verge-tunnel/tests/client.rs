#![cfg(unix)]

use std::os::unix::net::UnixListener;
use std::thread;
use std::time::Duration;

use verge_tunnel::client::{Client, Error, State};
use verge_tunnel::protocol::*;

const QUICK: Duration = Duration::from_millis(200);

/// Сервер, отвечающий на команды по очереди заданными кадрами.
fn server(replies: Vec<(Rep, &'static str)>) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let listener = UnixListener::bind(&path).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        for (tag, payload) in replies {
            read_frame(&mut stream).unwrap();
            write_frame(&mut stream, tag as u8, payload.as_bytes()).unwrap();
        }
        // Молчим, не закрывая соединение.
        thread::sleep(Duration::from_secs(5));
    });
    (dir, path)
}

#[test]
fn replies_are_decoded() {
    let (_dir, path) = server(vec![
        (Rep::Ok, "2"),
        (Rep::Ok, ""),
        (Rep::Ok, "running"),
        (Rep::Ok, "stopped:FATAL boom"),
        (Rep::Ok, "a\nb\n"),
        (Rep::Error, "нет"),
    ]);
    let mut client = Client::connect_to(&path, QUICK, QUICK).unwrap();
    client.start("Wi-Fi", "{}").unwrap();
    assert_eq!(client.status(), Ok(State::Running));
    assert_eq!(client.status(), Ok(State::Stopped("FATAL boom".into())));
    assert_eq!(client.logs().unwrap(), ["a", "b"]);
    assert_eq!(client.stop(), Err(Error::Refused("нет".into())));
}

#[test]
fn old_version_is_outdated() {
    let (_dir, path) = server(vec![(Rep::Ok, "1")]);
    assert_eq!(Client::connect_to(&path, QUICK, QUICK).err(), Some(Error::Outdated));
}

#[test]
fn silent_server_times_out() {
    let (_dir, path) = server(vec![]);
    assert_eq!(Client::connect_to(&path, QUICK, QUICK).err(), Some(Error::Unavailable));
}

#[test]
fn missing_socket_is_unavailable() {
    let result = Client::connect_to(std::path::Path::new("/nonexistent/s"), QUICK, QUICK);
    assert_eq!(result.err(), Some(Error::Unavailable));
}
