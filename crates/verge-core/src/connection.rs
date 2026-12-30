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

use crate::config::{BuildOptions, ClashApi, build_singbox, build_xray, install_geo_assets, resolve_engine, routing_presets};
use crate::connections::ConnectionInfo;
use crate::engine::Engine;
use crate::log::LogOrigin;
use crate::message::Msg;
use crate::models::{EngineChoice, NodeConfig, NodeEngine, PersistedState, TunnelMode};
use crate::sysproxy::SystemProxy;
use crate::traffic;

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
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut engines = self.engines.lock().unwrap();
        self.stop.store(true, Ordering::Relaxed);
        if !self.keep_proxy {
            self.proxy.disable();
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

fn start_xray(node: &NodeConfig, request: &ConnectRequest, events: &Sender<Event>) -> Result<(Engine, u16), Msg> {
    let failed = |e: io::Error| Msg::new("xrayStartFailed").arg("error", e);
    let port = free_port().map_err(failed)?;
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

impl Connection {
    /// Блокирует на время запуска движков (секунды).
    pub fn connect(request: ConnectRequest, events: Sender<Event>) -> Result<Self, ConnectError> {
        let state = &request.state;
        if state.settings.tunnel_mode == TunnelMode::Tun {
            return Err(Msg::new("tunLater").into());
        }
        let (profile, node) = state
            .profiles
            .iter()
            .find(|p| Some(&p.id) == state.active_profile_id.as_ref())
            .and_then(|p| Some((p, p.nodes.get(p.selected_node_index?)?)))
            .ok_or_else(|| Msg::new("nodeNotSelected"))?;

        let port = state.settings.local_port;
        // Проверяем заранее: иначе прокси встал бы на чужой процесс.
        TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|_| Msg::new("portBusy").arg("port", port))?;
        fs::create_dir_all(&request.data_dir)?;
        let pids = request.data_dir.join(PIDS);
        let _ = fs::remove_file(&pids);

        let choice = profile
            .engine_overrides
            .get(&node.engine_key())
            .copied()
            .unwrap_or_default();
        let mut engines = Vec::new();
        let mut xray_socks_port = None;
        if resolve_engine(node, choice) == NodeEngine::Xray {
            match start_xray(node, &request, &events) {
                Ok((engine, port)) => {
                    engines.push(engine);
                    xray_socks_port = Some(port);
                }
                Err(reason) if choice == EngineChoice::Auto => {
                    let _ = events.send(Event::Message(reason));
                    let _ = events.send(Event::Message(Msg::new("xrayFailedFallback")));
                }
                Err(reason) => return Err(reason.into()),
            }
        }

        let routing = state.active_routing_profile_id.as_ref().and_then(|id| {
            let own = state.routing_profiles.iter().find(|p| &p.id == id).cloned();
            own.or_else(|| routing_presets().into_iter().find(|p| &p.id == id))
        });
        let api = ClashApi { port: free_port()?, secret: uuid::Uuid::new_v4().simple().to_string() };
        let config = build_singbox(node, &BuildOptions {
            local_port: port,
            routing,
            network: state.network_settings.clone(),
            geo_asset_dir: Some(install_geo_assets(&request.data_dir)?),
            clash_api: Some(api.clone()),
            xray_socks_port,
            ..Default::default()
        });
        let path = request.data_dir.join("sing-box-config.json");
        write_config(&path, &config)?;
        let args = [OsStr::new("run"), OsStr::new("-c"), path.as_os_str()];
        engines.push(Engine::start("sing-box", &request.engines_dir, &args, &events, &pids)?);

        let connection = Self {
            engines: Arc::new(Mutex::new(engines)),
            proxy: request.proxy.clone(),
            stop: Arc::default(),
            pids,
            keep_proxy: false,
            engine: if xray_socks_port.is_some() { NodeEngine::Xray } else { NodeEngine::Singbox },
        };
        // Ошибка здесь роняет `connection`, а drop всё гасит.
        connection.proxy.enable(port).map_err(|e| Msg::new("systemProxyFailed").arg("error", e))?;
        connection.watch(events.clone());
        traffic::watch(api, connection.stop.clone(), events);
        Ok(connection)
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

    fn watch(&self, events: Sender<Event>) {
        let (engines, proxy, stop) = (self.engines.clone(), self.proxy.clone(), self.stop.clone());
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(200));
                let mut engines = engines.lock().unwrap();
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(reason) = engines.iter_mut().find_map(Engine::exit_reason) {
                    stop.store(true, Ordering::Relaxed);
                    proxy.disable();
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
        if name == Some(OsStr::new("sing-box")) || name == Some(OsStr::new("xray")) {
            let _ = std::process::Command::new("kill").args(["-9", pid]).status();
        }
    }
}
