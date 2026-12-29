//! Состояние приложения и действия над ним — без Tauri, чтобы проверять тестами.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::{fs, io, thread};

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use verge_core::config::{resolve_engine, routing_presets};
use verge_core::connection::{ConnectRequest, Connection, Event, kill_orphans};
use verge_core::models::*;
use verge_core::storage::{load_state, save_state};
use verge_core::subscription::{LoadResult, SubscriptionError};
use verge_core::sysproxy::SystemProxy;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Error,
}

/// То, о чём приложение сообщает окну само, без запроса.
pub enum Notice {
    Status(Status),
    /// Событие подключения и его номер: запоздавшее от прошлого не в счёт.
    Core(u64, Event),
}

pub type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

pub struct Paths {
    pub data_dir: PathBuf,
    pub engines_dir: PathBuf,
}

const STATE: &str = "state.json";

/// Первый запуск: берём состояние Flutter-версии. Оригинал не трогаем.
pub fn import_legacy_state(data_dir: &Path, legacy: &Path) -> io::Result<()> {
    let target = data_dir.join(STATE);
    if target.exists() || !legacy.exists() {
        return Ok(());
    }
    fs::create_dir_all(data_dir)?;
    fs::copy(legacy, &target)?;
    let mut state = load_state(&target)?;
    // TUN здесь ещё нет, и с ним копия не смогла бы подключиться вовсе.
    state.settings.tunnel_mode = TunnelMode::SystemProxy;
    save_state(&target, &state)
}

pub struct Session {
    state: PersistedState,
    paths: Paths,
    proxy: Arc<dyn SystemProxy>,
    notify: Notify,
    connection: Option<Connection>,
    generation: u64,
    status: Status,
    error: Option<String>,
    connected_at: Option<i64>,
    /// Приложение выходит: ждавшие замок команды ничего не должны запускать.
    closed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: Status,
    error: Option<String>,
    /// Миллисекунды с начала эпохи.
    connected_at: Option<i64>,
    theme_mode: AppThemeMode,
    active_profile_id: Option<String>,
    profiles: Vec<ProfileView>,
    routing_profiles: Vec<Named>,
    active_routing_profile_id: Option<String>,
}

#[derive(Serialize)]
struct Named {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileView {
    id: String,
    name: String,
    url: String,
    selected_node_index: Option<usize>,
    info: Option<SubscriptionInfo>,
    meta: Option<SubscriptionMeta>,
    nodes: Vec<NodeView>,
}

#[derive(Serialize)]
struct NodeView {
    name: String,
    address: String,
    protocol: String,
    /// План; у активной подключённой ноды — факт.
    engine: &'static str,
    manual: bool,
    fell_back: bool,
}

impl Session {
    pub fn open(paths: Paths, proxy: Arc<dyn SystemProxy>, notify: Notify) -> io::Result<Self> {
        fs::create_dir_all(&paths.data_dir)?;
        kill_orphans(&paths.data_dir);
        let state = load_state(&paths.data_dir.join(STATE))?;
        let mut session = Self {
            state,
            paths,
            proxy,
            notify,
            connection: None,
            generation: 0,
            status: Status::Disconnected,
            error: None,
            connected_at: None,
            closed: false,
        };
        if session.state.routing_profiles.is_empty() {
            let presets = routing_presets();
            session.state.active_routing_profile_id.get_or_insert_with(|| presets[0].id.clone());
            session.state.routing_profiles = presets;
            session.save().map_err(io::Error::other)?;
        }
        Ok(session)
    }

    pub fn local_port(&self) -> u16 {
        self.state.settings.local_port
    }

    pub fn autostart(&self) -> bool {
        self.state.settings.autostart && self.selected().is_some()
    }

    pub fn state_mut(&mut self) -> &mut PersistedState {
        &mut self.state
    }

    pub fn save(&self) -> Result<(), String> {
        save_state(&self.paths.data_dir.join(STATE), &self.state)
            .map_err(|e| format!("не удалось сохранить настройки: {e}"))
    }

    fn selected(&self) -> Option<(&Profile, &NodeConfig)> {
        let profile = self.state.profiles.iter().find(|p| Some(&p.id) == self.state.active_profile_id.as_ref())?;
        Some((profile, profile.nodes.get(profile.selected_node_index?)?))
    }

    fn profile_mut(&mut self, id: &str) -> Result<&mut Profile, String> {
        self.state.profiles.iter_mut().find(|p| p.id == id).ok_or_else(|| "профиль не найден".to_string())
    }

    pub fn profile_url(&self, id: &str) -> Option<String> {
        self.state.profiles.iter().find(|p| p.id == id).map(|p| p.url.clone())
    }

    /// Имя из подписки важнее выведенного из ссылки, но пользователь его ещё
    /// не выбирал — значит имя автоматическое.
    pub fn apply_import(&mut self, name: String, url: String, result: LoadResult) -> Result<(), String> {
        let title = result.meta.as_ref().and_then(|m| m.title.clone()).filter(|t| !t.is_empty());
        let profile = Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: title.unwrap_or(name),
            url,
            selected_node_index: (!result.nodes.is_empty()).then_some(0),
            nodes: result.nodes,
            subscription_info: result.info,
            subscription_meta: result.meta,
            ..Default::default()
        };
        self.state.active_profile_id.get_or_insert_with(|| profile.id.clone());
        self.state.profiles.push(profile);
        self.save()
    }

    /// Неудача не меняет ничего: старые ноды остаются рабочими.
    pub fn apply_refresh(&mut self, id: &str, result: Result<LoadResult, SubscriptionError>) -> Result<(), String> {
        let result = result.map_err(|e| e.to_string())?;
        if result.nodes.is_empty() {
            return Err("в подписке нет серверов".into());
        }
        let now = OffsetDateTime::now_utc().format(&Rfc3339).map_err(|e| e.to_string())?;
        let profile = self.profile_mut(id)?;
        profile.selected_node_index = profile.selected_node_index.filter(|i| *i < result.nodes.len()).or(Some(0));
        profile.nodes = result.nodes;
        profile.last_refreshed_at = Some(now);
        let title = result.meta.as_ref().and_then(|m| m.title.clone()).filter(|t| !t.is_empty());
        // Ручное имя провайдер не перебивает.
        if let Some(title) = title.filter(|_| !profile.name_is_custom) {
            profile.name = title;
        }
        profile.subscription_info = result.info.or(profile.subscription_info.take());
        profile.subscription_meta = result.meta.or(profile.subscription_meta.take());
        self.save()
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        if self.state.active_profile_id.as_deref() == Some(id) {
            self.disconnect();
            self.state.active_profile_id = None;
        }
        self.state.profiles.retain(|p| p.id != id);
        self.save()
    }

    pub fn select_node(&mut self, profile_id: &str, index: usize) -> Result<(), String> {
        let profile = self.profile_mut(profile_id)?;
        if index >= profile.nodes.len() {
            return Err("сервер не найден".into());
        }
        profile.selected_node_index = Some(index);
        self.state.active_profile_id = Some(profile_id.to_string());
        self.save()?;
        self.reconnect();
        Ok(())
    }

    pub fn select_routing(&mut self, id: &str) -> Result<(), String> {
        if !self.state.routing_profiles.iter().any(|p| p.id == id) {
            return Err("набор правил не найден".into());
        }
        self.state.active_routing_profile_id = Some(id.to_string());
        self.save()?;
        self.reconnect();
        Ok(())
    }

    fn reconnect(&mut self) {
        let Some(old) = self.connection.take() else { return };
        old.stop_keeping_proxy();
        self.connect();
        if self.connection.is_none() {
            self.proxy.disable();
        }
    }

    fn set_status(&mut self, status: Status, error: Option<String>) {
        self.status = status;
        self.error = error;
        self.connected_at = (status == Status::Connected)
            .then(|| (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64);
        (self.notify)(Notice::Status(status));
    }

    /// Блокирует на запуск движков. Ошибка остаётся в состоянии.
    pub fn connect(&mut self) {
        if self.closed {
            return;
        }
        self.connection = None;
        self.generation += 1;
        self.set_status(Status::Connecting, None);
        let (events, received) = mpsc::channel();
        let request = ConnectRequest {
            state: self.state.clone(),
            engines_dir: self.paths.engines_dir.clone(),
            data_dir: self.paths.data_dir.clone(),
            proxy: self.proxy.clone(),
        };
        match Connection::connect(request, events) {
            Ok(connection) => {
                self.connection = Some(connection);
                self.set_status(Status::Connected, None);
                let (notify, generation) = (self.notify.clone(), self.generation);
                thread::spawn(move || received.into_iter().for_each(|e| notify(Notice::Core(generation, e))));
            }
            Err(e) => {
                // Вывод движка объясняет отказ — он нужен в логе.
                received.try_iter().for_each(|e| (self.notify)(Notice::Core(self.generation, e)));
                self.set_status(Status::Error, Some(e.to_string()));
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.connection = None;
        self.set_status(Status::Disconnected, None);
    }

    /// Последнее действие перед выходом из приложения.
    pub fn shutdown(&mut self) {
        self.closed = true;
        self.disconnect();
    }

    /// Движок умер сам; прокси ядро уже сняло.
    pub fn crashed(&mut self, generation: u64, reason: String) {
        if generation == self.generation && self.connection.is_some() {
            self.connection = None;
            self.set_status(Status::Error, Some(reason));
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let live = self.connection.as_ref().map(Connection::engine);
        let selected = self.selected().map(|(p, n)| (p.id.clone(), n.engine_key()));
        let name = |engine| match engine {
            NodeEngine::Xray => "xray",
            NodeEngine::Singbox => "singbox",
        };
        let profiles = self
            .state
            .profiles
            .iter()
            .map(|p| ProfileView {
                id: p.id.clone(),
                name: p.name.clone(),
                url: p.url.clone(),
                selected_node_index: p.selected_node_index,
                info: p.subscription_info.clone(),
                meta: p.subscription_meta.clone(),
                nodes: p
                    .nodes
                    .iter()
                    .map(|n| {
                        let key = n.engine_key();
                        let choice = p.engine_overrides.get(&key).copied().unwrap_or_default();
                        let planned = resolve_engine(n, choice);
                        let actual = live.filter(|_| selected.as_ref() == Some(&(p.id.clone(), key)));
                        NodeView {
                            name: n.name.clone(),
                            address: format!("{}:{}", n.host, n.port),
                            protocol: [Some(n.display_protocol()), n.security(), n.transport()]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<_>>()
                                .join(" · "),
                            engine: name(actual.unwrap_or(planned)),
                            manual: choice != EngineChoice::Auto,
                            fell_back: planned == NodeEngine::Xray && actual == Some(NodeEngine::Singbox),
                        }
                    })
                    .collect(),
            })
            .collect();
        Snapshot {
            status: self.status,
            error: self.error.clone(),
            connected_at: self.connected_at,
            theme_mode: self.state.settings.theme_mode,
            active_profile_id: self.state.active_profile_id.clone(),
            profiles,
            routing_profiles: self
                .state
                .routing_profiles
                .iter()
                .map(|r| Named { id: r.id.clone(), name: r.name.clone() })
                .collect(),
            active_routing_profile_id: self.state.active_routing_profile_id.clone(),
        }
    }
}

#[cfg(all(test, unix))]
#[path = "session_tests.rs"]
mod tests;
