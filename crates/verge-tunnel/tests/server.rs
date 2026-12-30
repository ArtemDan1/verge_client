#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use verge_tunnel::protocol::*;
use verge_tunnel::server::serve;
use verge_tunnel::tunnel::{Dns, Tunnel};

#[derive(Clone, Default)]
struct FakeDns(Arc<Mutex<Vec<String>>>);

impl Dns for FakeDns {
    fn set(&mut self, service: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("set {service}"));
        Ok(())
    }
    fn restore(&mut self) {
        self.0.lock().unwrap().push("restore".into());
    }
}

struct Stand {
    dir: tempfile::TempDir,
    dns: FakeDns,
    tunnel: Arc<Mutex<Tunnel>>,
}

fn stand(engine: &str) -> Stand {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sing-box");
    std::fs::write(&path, format!("#!/bin/sh\n{engine}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dns = FakeDns::default();
    let tunnel = Tunnel::new(path, dir.path().join("work"), Box::new(dns.clone()));
    Stand { dns, tunnel: Arc::new(Mutex::new(tunnel)), dir }
}

impl Stand {
    fn client(&self, id: u64) -> (UnixStream, thread::JoinHandle<()>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let tunnel = self.tunnel.clone();
        (ours, thread::spawn(move || serve(theirs, &tunnel, id)))
    }
    fn status(&self) -> String {
        self.tunnel.lock().unwrap().status()
    }
}

fn call(stream: &mut UnixStream, cmd: Cmd, payload: &str) -> (u8, String) {
    write_frame(stream, cmd as u8, payload.as_bytes()).unwrap();
    let (tag, reply) = read_frame(stream).unwrap();
    (tag, String::from_utf8(reply).unwrap())
}

/// Движок, живущий пока не убьют, и пишущий свой pid.
const LIVE: &str = "echo pid $$; exec sleep 30";

#[test]
fn owner_disconnect_stops_tunnel_and_restores_dns() {
    let stand = stand(LIVE);
    let (mut client, served) = stand.client(1);
    assert_eq!(call(&mut client, Cmd::Start, "Wi-Fi\n{\"a\":1}"), (1, String::new()));
    assert_eq!(call(&mut client, Cmd::Status, ""), (1, "running".into()));
    let config = stand.dir.path().join("work/tun-config.json");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "{\"a\":1}");
    assert_eq!(std::fs::metadata(&config).unwrap().permissions().mode() & 0o777, 0o600);
    // Строка движка доходит не мгновенно.
    let started = Instant::now();
    let mut logs = String::new();
    while logs.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(5), "нет лога движка");
        logs = call(&mut client, Cmd::Logs, "").1;
        thread::sleep(Duration::from_millis(20));
    }
    assert!(logs.starts_with("pid "), "{logs}");
    drop(client);
    served.join().unwrap();
    assert_eq!(stand.status(), "stopped:");
    assert_eq!(*stand.dns.0.lock().unwrap(), ["set Wi-Fi", "restore"]);
}

#[test]
fn other_client_disconnect_keeps_tunnel() {
    let stand = stand(LIVE);
    let (mut owner, _served) = stand.client(1);
    call(&mut owner, Cmd::Start, "\n{}");
    let (mut other, served) = stand.client(2);
    assert_eq!(call(&mut other, Cmd::Version, ""), (1, "2".into()));
    drop(other);
    served.join().unwrap();
    assert_eq!(stand.status(), "running");
    assert_eq!(call(&mut owner, Cmd::Stop, ""), (1, String::new()));
    assert_eq!(stand.status(), "stopped:");
}

#[test]
fn bad_config_is_refused_with_engine_line() {
    let stand = stand("echo 'FATAL boom' >&2; exit 1");
    // Первый запуск нового скрипта на macOS бывает дольше штатной паузы.
    stand.tunnel.lock().unwrap().startup_grace = Duration::from_secs(5);
    let (mut client, _served) = stand.client(1);
    assert_eq!(call(&mut client, Cmd::Start, "Wi-Fi\n{}"), (2, "FATAL boom".into()));
    // Возврат DNS без подмены ничего не делает; важно, что подмены не было.
    assert!(!stand.dns.0.lock().unwrap().iter().any(|call| call.starts_with("set")));
}

#[test]
fn crashed_engine_reports_last_error_line() {
    let stand = stand("sleep 1; echo 'ERROR late' >&2; exit 1");
    let (mut client, _served) = stand.client(1);
    assert_eq!(call(&mut client, Cmd::Start, "Wi-Fi\n{}").0, 1);
    let started = Instant::now();
    while stand.status() == "running" {
        assert!(started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(stand.status(), "stopped:ERROR late");
    assert_eq!(*stand.dns.0.lock().unwrap(), ["set Wi-Fi", "restore"]);
}

#[test]
fn unknown_command_closes_connection() {
    let stand = stand(LIVE);
    let (mut client, served) = stand.client(1);
    write_frame(&mut client, 42, b"").unwrap();
    assert_eq!(read_frame(&mut client).unwrap().0, 2);
    served.join().unwrap();
}

/// Wintun-адаптер прошлого запуска ещё жив: sing-box падает не сразу.
const ADAPTER_BUSY: &str = "echo x >> runs; sleep 1; echo 'FATAL configure tun interface: already exists' >&2; exit 1";

fn runs(stand: &Stand) -> usize {
    std::fs::read_to_string(stand.dir.path().join("work/runs")).map_or(0, |text| text.lines().count())
}

#[test]
fn adapter_exists_retries_three_times() {
    let stand = stand(ADAPTER_BUSY);
    stand.tunnel.lock().unwrap().retry_delay = Duration::ZERO;
    stand.tunnel.lock().unwrap().start("", "{}").unwrap();
    let started = Instant::now();
    while stand.status() == "running" {
        assert!(started.elapsed() < Duration::from_secs(15));
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(runs(&stand), 4);
    assert!(stand.status().ends_with("already exists"));
}

#[test]
fn stop_cancels_scheduled_retry() {
    let stand = stand(ADAPTER_BUSY);
    stand.tunnel.lock().unwrap().retry_delay = Duration::from_millis(200);
    stand.tunnel.lock().unwrap().start("", "{}").unwrap();
    thread::sleep(Duration::from_millis(600));
    assert_eq!(stand.status(), "running");
    stand.tunnel.lock().unwrap().stop();
    thread::sleep(Duration::from_millis(400));
    assert_eq!(stand.status(), "stopped:");
    assert_eq!(runs(&stand), 1);
}

#[test]
fn stop_during_scheduled_retry_restores_dns() {
    let stand = stand(ADAPTER_BUSY);
    stand.tunnel.lock().unwrap().retry_delay = Duration::from_secs(30);
    stand.tunnel.lock().unwrap().start("Wi-Fi", "{}").unwrap();
    // Ждём смерти движка: повтор должен быть уже запланирован.
    let started = Instant::now();
    while !stand.tunnel.lock().unwrap().take_logs().contains("already exists") {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(Duration::from_millis(500));
    assert_eq!(stand.status(), "running");
    stand.tunnel.lock().unwrap().stop();
    assert_eq!(stand.dns.0.lock().unwrap().last().unwrap(), "restore");
}
