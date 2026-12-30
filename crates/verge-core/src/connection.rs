//! Подключение: движки, системный прокси и слежение за ними.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fs, io, thread};

use serde_json::Value;

use crate::config::{
    BuildOptions, ClashApi, build_singbox, build_upstream, build_xray, install_geo_assets, resolve_engine, routing_presets,
};
use crate::connections::ConnectionInfo;
use crate::engine::Engine;
use crate::log::LogOrigin;
use crate::message::Msg;
use crate::models::{EngineChoice, NodeConfig, NodeEngine, PersistedState, Profile, RoutingProfile, TunnelMode};
use crate::sysproxy::SystemProxy;
use crate::traffic;
use crate::tun::{State, Tun};

pub enum Event {
    /// Строка вывода движка, как есть.
    Log(LogOrigin, String),
    /// Строка лога от самого приложения.
    Message(Msg),
    /// Движок умер сам; прокси уже снят.
    Crashed(Msg),
    /// Текущая скорость, байт/с.
    Traffic { up: u64, down: u64 },
    /// Объём за сессию, байт.
    Totals { up: u64, down: u64 },
    Connections(Vec<ConnectionInfo>),
}

#[derive(Debug)]
pub struct ConnectError(pub Msg);

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for ConnectError {}

impl From<Msg> for ConnectError {
    fn from(message: Msg) -> Self {
        Self(message)
    }
}

impl From<io::Error> for ConnectError {
    fn from(e: io::Error) -> Self {
        Self(Msg::new("rawError").arg("error", e))
    }
}

pub struct ConnectRequest {
    pub state: PersistedState,
    pub engines_dir: PathBuf,
    pub data_dir: PathBuf,
    pub proxy: Arc<dyn SystemProxy>,
    pub tun: Arc<dyn Tun>,
}

const UPSTREAM: &str = "sing-box-upstream";

/// То, что нужно для смены ноды под поднятым туннелем.
struct UnderTun {
    tun: Arc<dyn Tun>,
    /// Порт upstream: его знает конфиг туннеля.
    port: u16,
    /// Домены, резолв которых туннель пускает напрямую.
    hosts: Vec<String>,
    /// Всё остальное, из чего собран конфиг туннеля.
    settings: String,
}

const PIDS: &str = "engines.pid";

/// Живое подключение. Отключение — `drop`.
pub struct Connection {
    engines: Arc<Mutex<Vec<Engine>>>,
    proxy: Arc<dyn SystemProxy>,
    stop: Arc<AtomicBool>,
    pids: PathBuf,
    engine: NodeEngine,
    keep_proxy: bool,
    under_tun: Option<UnderTun>,
    events: Sender<Event>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut engines = self.engines.lock().unwrap();
        self.stop.store(true, Ordering::Relaxed);
        if !self.keep_proxy {
            self.proxy.disable();
        }
        if let Some(under) = &self.under_tun {
            under.tun.stop();
        }
        engines.clear();
        let _ = fs::remove_file(&self.pids);
    }
}

fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

/// Конфиг несёт ключи доступа — читать его может только владелец.
fn write_config(path: &Path, config: &Value) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(config.to_string().as_bytes())
}

/// Отвечает ли порт как SOCKS5.
fn probe_socks(port: u16) -> bool {
    let probe = || -> io::Result<bool> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        stream.set_read_timeout(Some(Duration::from_millis(700)))?;
        stream.write_all(&[5, 1, 0])?;
        let mut reply = [0; 2];
        stream.read_exact(&mut reply)?;
        Ok(reply == [5, 0])
    };
    probe().unwrap_or(false)
}

fn start_xray(
    node: &NodeConfig,
    request: &ConnectRequest,
    port: Option<u16>,
    events: &Sender<Event>,
) -> Result<(Engine, u16), Msg> {
    let failed = |e: io::Error| Msg::new("xrayStartFailed").arg("error", e);
    let port = port.map_or_else(free_port, Ok).map_err(failed)?;
    let config = build_xray(node, port, &request.state.network_settings)
        .ok_or_else(|| Msg::new("xrayConfigUnsupported"))?;
    let path = request.data_dir.join("xray-config.json");
    write_config(&path, &config).map_err(failed)?;
    let args = [OsStr::new("run"), OsStr::new("-config"), path.as_os_str()];
    let engine = Engine::start("xray", &request.engines_dir, &args, events, &request.data_dir.join(PIDS))
        // Строка из вывода Xray без пояснения выглядела бы отказом sing-box.
        .map_err(|e| match e.args.get("error") {
            Some(line) if e.key == "rawError" => Msg::new("xrayStartFailed").arg("error", line),
            _ => e,
        })?;
    if !probe_socks(port) {
        return Err(Msg::new("xraySocksNotResponding").arg("port", port));
    }
    Ok((engine, port))
}

fn selected(state: &PersistedState) -> Result<(&Profile, &NodeConfig), Msg> {
    state
        .profiles
        .iter()
        .find(|p| Some(&p.id) == state.active_profile_id.as_ref())
        .and_then(|p| Some((p, p.nodes.get(p.selected_node_index?)?)))
        .ok_or_else(|| Msg::new("nodeNotSelected"))
}

fn routing(state: &PersistedState) -> Option<RoutingProfile> {
    let id = state.active_routing_profile_id.as_ref()?;
    let own = state.routing_profiles.iter().find(|p| &p.id == id).cloned();
    own.or_else(|| routing_presets().into_iter().find(|p| &p.id == id))
}

/// Домены серверов всех нод: по ним туннель не надо пересобирать при смене.
fn node_hosts(state: &PersistedState) -> Vec<String> {
    let mut hosts: Vec<String> = state
        .profiles
        .iter()
        .flat_map(|p| &p.nodes)
        .filter(|n| n.host.parse::<std::net::IpAddr>().is_err())
        .map(|n| n.host.clone())
        .collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

fn tun_settings(state: &PersistedState) -> String {
    serde_json::json!([routing(state), state.network_settings]).to_string()
}

/// Движок выбранной ноды: Xray, когда он нужен. `None` — ноду поднимает sing-box.
fn start_node_xray(
    profile: &Profile,
    node: &NodeConfig,
    request: &ConnectRequest,
    port: Option<u16>,
    events: &Sender<Event>,
) -> Result<Option<(Engine, u16)>, Msg> {
    let choice = profile.engine_overrides.get(&node.engine_key()).copied().unwrap_or_default();
    if resolve_engine(node, choice) != NodeEngine::Xray {
        return Ok(None);
    }
    match start_xray(node, request, port, events) {
        Ok(started) => Ok(Some(started)),
        Err(reason) if choice == EngineChoice::Auto => {
            let _ = events.send(Event::Message(reason));
            let _ = events.send(Event::Message(Msg::new("xrayFailedFallback")));
            Ok(None)
        }
        Err(reason) => Err(reason),
    }
}

/// Копия sing-box под своим именем: по нему туннель пускает её трафик мимо
/// себя, не выпуская заодно боевой `sing-box`.
fn upstream_binary(request: &ConnectRequest) -> io::Result<()> {
    let exe = std::env::consts::EXE_SUFFIX;
    let mut files = vec![(format!("sing-box{exe}"), format!("{UPSTREAM}{exe}"))];
    // naive тянет libcronet из своего каталога.
    if cfg!(windows) {
        files.push(("libcronet.dll".into(), "libcronet.dll".into()));
    }
    for (from, to) in files {
        let (from, to) = (request.engines_dir.join(from), request.data_dir.join(to));
        let stamp = |path: &Path| fs::metadata(path).and_then(|m| Ok((m.len(), m.modified()?)));
        let fresh = match (stamp(&from), stamp(&to)) {
            (Ok((size, changed)), Ok((copied, at))) => size == copied && at >= changed,
            _ => false,
        };
        if !fresh {
            // Новым файлом: переписанный поверх запускавшегося бинарь macOS убивает.
            let _ = fs::remove_file(&to);
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Непривилегированная половина TUN-подключения: сервер ноды на socks `port`.
fn start_upstream(
    request: &ConnectRequest,
    port: u16,
    events: &Sender<Event>,
) -> Result<(Engine, NodeEngine), Msg> {
    let (profile, node) = selected(&request.state)?;
    if let Some((engine, _)) = start_node_xray(profile, node, request, Some(port), events)? {
        return Ok((engine, NodeEngine::Xray));
    }
    let failed = |e: io::Error| Msg::new("rawError").arg("error", e);
    upstream_binary(request).map_err(failed)?;
    let path = request.data_dir.join("upstream-config.json");
    write_config(&path, &build_upstream(node, port, &request.state.network_settings)).map_err(failed)?;
    let args = [OsStr::new("run"), OsStr::new("-c"), path.as_os_str()];
    let pids = request.data_dir.join(PIDS);
    let engine = Engine::start(UPSTREAM, &request.data_dir, &args, events, &pids)?;
    Ok((engine, NodeEngine::Singbox))
}

impl Connection {
    /// Блокирует на время запуска движков (секунды).
    pub fn connect(request: ConnectRequest, events: Sender<Event>) -> Result<Self, ConnectError> {
        let state = &request.state;
        let tun = state.settings.tunnel_mode == TunnelMode::Tun;
        let (profile, node) = selected(state)?;
        let port = state.settings.local_port;
        // Проверяем заранее: иначе прокси встал бы на чужой процесс.
        if !tun {
            TcpListener::bind((Ipv4Addr::LOCALHOST, port))
                .map_err(|_| Msg::new("portBusy").arg("port", port))?;
        }
        fs::create_dir_all(&request.data_dir)?;
        let pids = request.data_dir.join(PIDS);
        let _ = fs::remove_file(&pids);

        let mut engines = Vec::new();
        let mut socks_port = None;
        let mut engine = NodeEngine::Singbox;
        if tun {
            let port = free_port()?;
            let (upstream, kind) = start_upstream(&request, port, &events)?;
            engines.push(upstream);
            (socks_port, engine) = (Some(port), kind);
        } else if let Some((xray, port)) = start_node_xray(profile, node, &request, None, &events)? {
            engines.push(xray);
            (socks_port, engine) = (Some(port), NodeEngine::Xray);
        }

        let api = ClashApi { port: free_port()?, secret: uuid::Uuid::new_v4().simple().to_string() };
        let hosts = node_hosts(state);
        let config = build_singbox(node, &BuildOptions {
            local_port: port,
            mode: state.settings.tunnel_mode,
            routing: routing(state),
            network: state.network_settings.clone(),
            geo_asset_dir: Some(install_geo_assets(&request.data_dir)?),
            clash_api: Some(api.clone()),
            xray_socks_port: socks_port,
            extra_bypass: tun.then(|| UPSTREAM.to_string()).into_iter().collect(),
            direct_hosts: hosts.clone(),
            ..Default::default()
        });
        let mut under_tun = None;
        if let (true, Some(socks)) = (tun, socks_port) {
            // Прокси мог остаться от подключения в другом режиме.
            request.proxy.disable();
            request.tun.start(&request.proxy.service(), &config.to_string())?;
            under_tun = Some(UnderTun {
                tun: request.tun.clone(),
                port: socks,
                hosts,
                settings: tun_settings(state),
            });
        } else {
            let path = request.data_dir.join("sing-box-config.json");
            write_config(&path, &config)?;
            let args = [OsStr::new("run"), OsStr::new("-c"), path.as_os_str()];
            engines.push(Engine::start("sing-box", &request.engines_dir, &args, &events, &pids)?);
        }

        let connection = Self {
            engines: Arc::new(Mutex::new(engines)),
            proxy: request.proxy.clone(),
            stop: Arc::default(),
            pids,
            keep_proxy: false,
            engine,
            under_tun,
            events: events.clone(),
        };
        if !tun {
            // Ошибка здесь роняет `connection`, а drop всё гасит.
            connection.proxy.enable(port).map_err(|e| Msg::new("systemProxyFailed").arg("error", e))?;
        }
        connection.watch();
        traffic::watch(api, connection.stop.clone(), events);
        Ok(connection)
    }

    /// Можно ли сменить ноду, не трогая туннель.
    pub fn can_switch(&self, request: &ConnectRequest) -> bool {
        let state = &request.state;
        let Some(under) = &self.under_tun else { return false };
        let Ok((_, node)) = selected(state) else { return false };
        state.settings.tunnel_mode == TunnelMode::Tun
            && tun_settings(state) == under.settings
            && (node.host.parse::<std::net::IpAddr>().is_ok() || under.hosts.contains(&node.host))
    }

    /// Перезапускает только upstream: туннель стоит, и трафик на это время не
    /// уходит напрямую. Неудача гасит всё.
    pub fn switch_node(&mut self, request: &ConnectRequest) -> Result<(), ConnectError> {
        let Some(under) = &self.under_tun else { return Ok(()) };
        // Под замком: иначе слежение приняло бы убранный движок за упавший.
        let mut engines = self.engines.lock().unwrap();
        engines.clear();
        let _ = fs::remove_file(&self.pids);
        match start_upstream(request, under.port, &self.events) {
            Ok((engine, kind)) => {
                engines.push(engine);
                self.engine = kind;
                Ok(())
            }
            Err(reason) => {
                self.stop.store(true, Ordering::Relaxed);
                under.tun.stop();
                Err(reason.into())
            }
        }
    }

    /// На чём реально работает нода: после отката это не то, что планировалось.
    pub fn engine(&self) -> NodeEngine {
        self.engine
    }

    /// Гасит движки, оставляя прокси на месте — перед переподключением, чтобы
    /// трафик на это время не уходил напрямую. Снять прокси, если новое
    /// подключение не выйдет, должен вызывающий.
    pub fn stop_keeping_proxy(mut self) {
        self.keep_proxy = true;
    }

    fn watch(&self) {
        let (engines, proxy, stop, events) =
            (self.engines.clone(), self.proxy.clone(), self.stop.clone(), self.events.clone());
        let tun = self.under_tun.as_ref().map(|under| under.tun.clone());
        thread::spawn(move || {
            for tick in 1u32.. {
                thread::sleep(Duration::from_millis(200));
                // Туннель опрашивается раз в секунду и без замка: ответ идёт
                // от другого процесса.
                let polled = tun.as_ref().filter(|_| tick % 5 == 0).map(|tun| tun.poll());
                let mut engines = engines.lock().unwrap();
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let mut reason = engines.iter_mut().find_map(Engine::exit_reason);
                if let Some((logs, state)) = polled {
                    for line in logs {
                        let _ = events.send(Event::Log(LogOrigin::Singbox, line));
                    }
                    if let State::Stopped(error) = state {
                        reason = reason.or_else(|| {
                            Some(match error.is_empty() {
                                true => Msg::new("helperNotInstalled"),
                                false => Msg::new("rawError").arg("error", error),
                            })
                        });
                    }
                }
                if let Some(reason) = reason {
                    stop.store(true, Ordering::Relaxed);
                    proxy.disable();
                    if let Some(tun) = &tun {
                        tun.stop();
                    }
                    engines.clear();
                    let _ = events.send(Event::Crashed(reason));
                    return;
                }
            }
        });
    }
}

/// Добивает движки, пережившие убитое приложение. Чужой процесс под тем же pid
/// не трогаем. На Windows это делает Job Object.
pub fn kill_orphans(data_dir: &Path) {
    let path = data_dir.join(PIDS);
    let Ok(text) = fs::read_to_string(&path) else { return };
    let _ = fs::remove_file(&path);
    if cfg!(windows) {
        return;
    }
    for pid in text.lines().filter(|l| l.parse::<u32>().is_ok()) {
        let Ok(out) = std::process::Command::new("ps").args(["-p", pid, "-o", "comm="]).output() else {
            continue;
        };
        let command = String::from_utf8_lossy(&out.stdout);
        let name = Path::new(command.trim()).file_name();
        if ["sing-box", UPSTREAM, "xray"].iter().any(|engine| name == Some(OsStr::new(engine))) {
            let _ = std::process::Command::new("kill").args(["-9", pid]).status();
        }
    }
}
