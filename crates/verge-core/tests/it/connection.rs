use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use verge_core::message::Msg;
use verge_core::connection::{ConnectRequest, Connection, Event, kill_orphans};
use verge_core::models::*;
use verge_core::subscription::parse_share_link;
use verge_core::sysproxy::SystemProxy;
use verge_core::tun::{State, Tun};

#[derive(Default)]
struct FakeProxy(Mutex<Vec<String>>);

impl FakeProxy {
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl SystemProxy for FakeProxy {
    fn enable(&self, port: u16) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("enable {port}"));
        Ok(())
    }
    fn disable(&self) {
        self.0.lock().unwrap().push("disable".into());
    }
}

/// Тесты по очереди: fork соседнего теста на миг удерживает чужой только что
/// освобождённый порт.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Stand {
    _turn: std::sync::MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    proxy: Arc<FakeProxy>,
    tun: Arc<FakeTun>,
    port: u16,
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Движки — shell-скрипты: проверяем управление процессами, а не сеть.
fn stand(singbox: &str, xray: &str) -> Stand {
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    script(&dir.path().join("sing-box"), singbox);
    script(&dir.path().join("xray"), xray);
    Stand { _turn: turn, dir, proxy: Arc::default(), tun: Arc::default(), port: free_port() }
}

impl Stand {
    fn request(&self, link: &str, choice: EngineChoice) -> ConnectRequest {
        let node = parse_share_link(link).unwrap();
        let mut profile = Profile { id: "p".into(), nodes: vec![node.clone()], selected_node_index: Some(0), ..Default::default() };
        if choice != EngineChoice::Auto {
            profile.engine_overrides.insert(format!("{}|{}:{}", "hysteria2", node.host, node.port), choice);
        }
        let mut state = PersistedState { profiles: vec![profile], active_profile_id: Some("p".into()), ..Default::default() };
        state.settings.local_port = self.port;
        ConnectRequest {
            state,
            engines_dir: self.dir.path().to_path_buf(),
            data_dir: self.dir.path().join("data"),
            proxy: self.proxy.clone(),
            tun: self.tun.clone(),
        }
    }

    /// Запрос в режиме TUN с двумя нодами; выбрана `selected`.
    fn tun_request(&self, selected: usize) -> ConnectRequest {
        let mut request = self.request(VLESS, EngineChoice::Auto);
        request.state.settings.tunnel_mode = TunnelMode::Tun;
        let profile = &mut request.state.profiles[0];
        profile.nodes.push(parse_share_link(VLESS_2).unwrap());
        profile.selected_node_index = Some(selected);
        request
    }

    fn upstream_pid(&self) -> String {
        let path = self.dir.path().join("data/sing-box-upstream.pid");
        wait_for("upstream запущен", || std::fs::read_to_string(&path).is_ok_and(|p| p.ends_with('\n')));
        std::fs::read_to_string(path).unwrap().trim().to_string()
    }
}

const VLESS_2: &str = "vless://22222222-2222-2222-2222-222222222222@node.example:443";
/// Upstream — копия того же скрипта под другим именем.
const PID_SLEEP: &str = "echo $$ > \"$0.pid\"; exec sleep 30";

#[derive(Default)]
struct FakeTun {
    calls: Mutex<Vec<String>>,
    config: Mutex<String>,
    state: Mutex<Option<String>>,
}

impl Tun for FakeTun {
    fn available(&self) -> bool {
        true
    }
    fn interface(&self) -> Option<u32> {
        None
    }
    fn start(&self, service: &str, config: &str) -> Result<(), Msg> {
        self.calls.lock().unwrap().push(format!("start {service}"));
        *self.config.lock().unwrap() = config.into();
        Ok(())
    }
    fn stop(&self) {
        self.calls.lock().unwrap().push("stop".into());
    }
    fn poll(&self) -> (Vec<String>, State) {
        let state = self.state.lock().unwrap().clone();
        (Vec::new(), state.map_or(State::Running, State::Stopped))
    }
}

const VLESS: &str = "vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443";
const HY2: &str = "hy2://secret@127.0.0.1:443";

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).output().unwrap().status.success()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(5), "не дождались: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn error(result: Result<Connection, verge_core::connection::ConnectError>) -> Msg {
    match result {
        Ok(_) => panic!("ожидалась ошибка"),
        Err(e) => e.0,
    }
}

#[test]
fn early_exit_reports_fatal_line() {
    let stand = stand("printf '\\033[31mFATAL\\033[0m x: bad config\\n'; exit 1", "exit 1");
    let (events, _rx) = mpsc::channel();
    let message = error(Connection::connect(stand.request(VLESS, EngineChoice::Auto), events));
    assert_eq!(message, Msg::new("rawError").arg("error", "FATAL x: bad config"));
    assert!(!stand.proxy.calls().iter().any(|c| c.starts_with("enable")));
}

#[test]
fn busy_local_port_fails_without_proxy() {
    let stand = stand("exec sleep 30", "exit 1");
    let _busy = TcpListener::bind(("127.0.0.1", stand.port)).unwrap();
    let (events, _rx) = mpsc::channel();
    let message = error(Connection::connect(stand.request(VLESS, EngineChoice::Auto), events));
    assert_eq!(message, Msg::new("portBusy").arg("port", stand.port));
    assert!(stand.proxy.calls().is_empty());
}

#[test]
fn crash_disables_proxy() {
    let stand = stand("sleep 1.5; echo 'FATAL boom'; exit 1", "exit 1");
    let (events, rx) = mpsc::channel();
    let _connection = Connection::connect(stand.request(VLESS, EngineChoice::Auto), events).unwrap();
    assert_eq!(stand.proxy.calls(), [format!("enable {}", stand.port)]);

    let reason = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(5)).ok())
        .find_map(|e| match e {
            Event::Crashed(reason) => Some(reason),
            _ => None,
        });
    assert_eq!(reason, Some(Msg::new("rawError").arg("error", "FATAL boom")));
    assert_eq!(stand.proxy.calls().last().unwrap(), "disable");
}

#[test]
fn drop_kills_children_and_disables_proxy() {
    let stand = stand("echo $$ > \"$0.pid\"; exec sleep 30", "exit 1");
    let (events, _rx) = mpsc::channel();
    let connection = Connection::connect(stand.request(VLESS, EngineChoice::Auto), events).unwrap();
    let pid = std::fs::read_to_string(stand.dir.path().join("sing-box.pid")).unwrap().trim().to_string();
    assert!(alive(&pid));

    drop(connection);

    assert!(!alive(&pid));
    assert_eq!(stand.proxy.calls().last().unwrap(), "disable");
}

#[test]
fn xray_failure_falls_back_only_in_auto() {
    let stand = stand("exec sleep 30", "echo 'FATAL no xray'; exit 1");
    let (events, rx) = mpsc::channel();
    let connection = Connection::connect(stand.request(HY2, EngineChoice::Auto), events.clone()).unwrap();
    assert!(rx.try_iter().any(|e| matches!(e, Event::Message(m) if m.key == "xrayFailedFallback")));
    drop(connection);

    let calls = stand.proxy.calls().len();
    let message = error(Connection::connect(stand.request(HY2, EngineChoice::Xray), events));
    assert_eq!(message, Msg::new("xrayStartFailed").arg("error", "FATAL no xray"));
    assert_eq!(stand.proxy.calls().len(), calls);
}

#[test]
fn orphaned_engines_are_killed_on_start() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    // Имя процесса должно совпадать с движком: чужой pid не трогаем.
    let fake = dir.path().join("sing-box");
    // Ссылка, а не копия: копию системного бинаря macOS убивает из-за подписи.
    std::os::unix::fs::symlink("/bin/sleep", &fake).unwrap();
    let mut engine = Command::new(&fake).arg("30").spawn().unwrap();
    let mut other = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(engine.try_wait().unwrap().is_none(), "подставной движок не запустился");
    std::fs::write(dir.path().join("engines.pid"), format!("{}\n{}\n", engine.id(), other.id())).unwrap();

    kill_orphans(dir.path());

    wait_for("движок убит", || engine.try_wait().unwrap().is_some());
    assert!(other.try_wait().unwrap().is_none());
    other.kill().unwrap();
    other.wait().unwrap();
}

/// Настоящий sing-box из репозитория принимает конфиг, собранный на Rust.
#[cfg(target_os = "macos")]
#[test]
fn real_singbox_starts_on_generated_config() {
    let engines = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../macos/Runner/Resources");
    let stand = stand("exit 1", "exit 1");
    let mut request = stand.request(VLESS, EngineChoice::Auto);
    request.engines_dir = engines;
    request.state.active_routing_profile_id = Some("preset-bypass-ru".into());
    let (events, _rx) = mpsc::channel();

    let connection = Connection::connect(request, events).unwrap();

    wait_for("порт слушается", || TcpStream::connect(("127.0.0.1", stand.port)).is_ok());
    drop(connection);
    wait_for("порт освободился", || TcpListener::bind(("127.0.0.1", stand.port)).is_ok());
}

#[test]
fn reports_engine_actually_used() {
    let stand = stand("exec sleep 30", "exit 1");
    let connection = Connection::connect(stand.request(HY2, EngineChoice::Auto), mpsc::channel().0).unwrap();
    assert_eq!(connection.engine(), NodeEngine::Singbox);
}

/// Убитое посреди подключения приложение должно найти движок при следующем старте.
#[test]
fn engine_pid_is_recorded_before_startup_wait() {
    let stand = stand("echo $$ > \"$(dirname \"$0\")/started\"; exec sleep 30", "exit 1");
    let request = stand.request(VLESS, EngineChoice::Auto);
    let connecting = std::thread::spawn(move || Connection::connect(request, mpsc::channel().0));
    let started = stand.dir.path().join("started");
    wait_for("запуск движка", || std::fs::read_to_string(&started).is_ok_and(|s| !s.is_empty()));
    let pids = std::fs::read_to_string(stand.dir.path().join("data/engines.pid")).unwrap_or_default();
    assert!(!connecting.is_finished(), "движок уже пережил стартовую паузу");
    assert_eq!(pids.trim(), std::fs::read_to_string(&started).unwrap().trim());
    drop(connecting.join().unwrap());
}

#[test]
fn tun_config_points_to_upstream_socks() {
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, _rx) = mpsc::channel();
    let _connection = Connection::connect(stand.tun_request(0), events).unwrap();
    assert!(alive(&stand.upstream_pid()));
    assert!(stand.proxy.calls().iter().all(|c| !c.starts_with("enable")));
    assert_eq!(*stand.tun.calls.lock().unwrap(), ["start "]);

    let tun: serde_json::Value = serde_json::from_str(&stand.tun.config.lock().unwrap()).unwrap();
    let path = stand.dir.path().join("data/upstream-config.json");
    let upstream: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(tun["inbounds"][0]["type"], "tun");
    assert_eq!(tun["outbounds"][0]["type"], "socks");
    assert_eq!(tun["outbounds"][0]["server_port"], upstream["inbounds"][0]["listen_port"]);
    assert_eq!(upstream["outbounds"][0]["type"], "vless");
}

#[test]
fn switch_node_keeps_tunnel() {
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, _rx) = mpsc::channel();
    let mut connection = Connection::connect(stand.tun_request(0), events).unwrap();
    let old = stand.upstream_pid();
    std::fs::remove_file(stand.dir.path().join("data/sing-box-upstream.pid")).unwrap();

    let request = stand.tun_request(1);
    assert!(connection.can_switch(&request));
    connection.switch_node(&request).unwrap();

    assert!(!alive(&old));
    assert!(alive(&stand.upstream_pid()));
    assert_eq!(*stand.tun.calls.lock().unwrap(), ["start "]);
}

#[test]
fn tunnel_is_rebuilt_for_unknown_host_or_new_settings() {
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, _rx) = mpsc::channel();
    let connection = Connection::connect(stand.tun_request(0), events).unwrap();

    let mut request = stand.tun_request(0);
    request.state.profiles[0].nodes[0].host = "other.example".into();
    assert!(!connection.can_switch(&request));

    let mut request = stand.tun_request(1);
    request.state.network_settings.tun_mtu = 1500;
    assert!(!connection.can_switch(&request));

    let mut request = stand.tun_request(1);
    request.state.settings.tunnel_mode = TunnelMode::SystemProxy;
    assert!(!connection.can_switch(&request));
}

#[test]
fn failed_switch_stops_tunnel_with_error() {
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, _rx) = mpsc::channel();
    let mut connection = Connection::connect(stand.tun_request(0), events).unwrap();
    script(&stand.dir.path().join("sing-box"), "echo 'FATAL broken'; exit 1");

    let error = connection.switch_node(&stand.tun_request(1)).unwrap_err().0;

    assert_eq!(error, Msg::new("rawError").arg("error", "FATAL broken"));
    assert_eq!(stand.tun.calls.lock().unwrap().last().unwrap(), "stop");
}

fn crashed(rx: &mpsc::Receiver<Event>) -> Msg {
    std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(5)).ok())
        .find_map(|e| match e {
            Event::Crashed(reason) => Some(reason),
            _ => None,
        })
        .expect("нет Crashed")
}

#[test]
fn upstream_crash_stops_tunnel() {
    let stand = stand("sleep 1.5; echo 'FATAL boom'; exit 1", "exit 1");
    let (events, rx) = mpsc::channel();
    let _connection = Connection::connect(stand.tun_request(0), events).unwrap();
    assert_eq!(crashed(&rx), Msg::new("rawError").arg("error", "FATAL boom"));
    assert_eq!(stand.tun.calls.lock().unwrap().last().unwrap(), "stop");
}

#[test]
fn tunnel_stopped_state_becomes_crashed() {
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, rx) = mpsc::channel();
    let _connection = Connection::connect(stand.tun_request(0), events).unwrap();
    let pid = stand.upstream_pid();
    *stand.tun.state.lock().unwrap() = Some("FATAL tun died".into());
    assert_eq!(crashed(&rx), Msg::new("rawError").arg("error", "FATAL tun died"));
    assert!(!alive(&pid));
}

#[test]
fn kill_orphans_knows_upstream() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("sing-box-upstream");
    std::os::unix::fs::symlink("/bin/sleep", &fake).unwrap();
    let mut engine = Command::new(&fake).arg("30").spawn().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(dir.path().join("engines.pid"), format!("{}\n", engine.id())).unwrap();

    kill_orphans(dir.path());

    wait_for("upstream убит", || engine.try_wait().unwrap().is_some());
}

/// macOS убивает бинарь, переписанный поверх уже запускавшегося, поэтому копия
/// upstream после обновления движка должна быть новым файлом.
#[test]
fn updated_engine_replaces_upstream_file() {
    use std::os::unix::fs::MetadataExt;
    let stand = stand(PID_SLEEP, "exit 1");
    let (events, _rx) = mpsc::channel();
    let copy = stand.dir.path().join("data/sing-box-upstream");
    drop(Connection::connect(stand.tun_request(0), events.clone()).unwrap());
    // Старый файл держим открытым, чтобы его номер не достался новому.
    let old = std::fs::File::open(&copy).unwrap();

    script(&stand.dir.path().join("sing-box"), &format!("{PID_SLEEP} # новее"));
    let _connection = Connection::connect(stand.tun_request(0), events).unwrap();

    assert_ne!(std::fs::metadata(&copy).unwrap().ino(), old.metadata().unwrap().ino());
}
