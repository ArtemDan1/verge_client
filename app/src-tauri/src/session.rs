//! Состояние приложения и действия над ним — без Tauri, чтобы проверять тестами.

use std::path::{Path, PathBuf};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use verge_core::config::geo_update::GeoUpdateResult;
use verge_core::config::{install_geo_assets, resolve_engine, routing_presets};
use verge_core::connection::{ConnectRequest, Connection, Event, kill_orphans};
use verge_core::log::LogEntry;
use verge_core::message::Msg;
use verge_core::models::*;
use verge_core::node_editor::{node_from_json, node_to_editable_json};
use verge_core::ping::PingResult;
use verge_core::storage::{load_state, save_state};
use verge_core::subscription::{LoadResult, SubscriptionError};
use verge_core::tun::{NativeTun, Tun};
use verge_core::sysproxy::SystemProxy;
use verge_core::update::UpdateInfo;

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
    State(Snapshot),
    Log(LogEntry),
    /// Подключение поднялось, а geo-наборы устарели: пора обновить.
    GeoStale,
    /// Событие подключения и его номер.
    Core(u64, Event),
}

const LOG_LIMIT: usize = 500;
/// Наборы старше этого срока обновляются после подключения.
const GEO_MAX_AGE: time::Duration = time::Duration::days(7);
/// Сюда переключаемся, когда активный набор удалён.
const DEFAULT_ROUTING: &str = "preset-all-proxy";
/// Naive поднимает соединение с сервером не сразу, и замер в этот промежуток
/// висел бы до таймаута.
const NAIVE_FIRST_PING: Duration = Duration::from_secs(10);
/// Фоновая проверка обновлений: не чаще, а после неудачи — пауза.
const UPDATE_PERIOD: time::Duration = time::Duration::hours(12);
const UPDATE_RETRY: time::Duration = time::Duration::minutes(30);

/// Замеры нод общие для всех подписок с тем же адресом.
pub fn ping_key(node: &NodeConfig) -> String {
    format!("{}:{}", node.host, node.port)
}

/// Последние строки лога. Свой замок: читать и писать можно и пока идёт подключение.
#[derive(Default)]
pub struct Logs(Mutex<(u64, VecDeque<LogEntry>)>);

impl Logs {
    pub fn push(&self, mut entry: LogEntry) -> LogEntry {
        let mut logs = self.0.lock().unwrap();
        logs.0 += 1;
        entry.id = logs.0;
        if logs.1.len() == LOG_LIMIT {
            logs.1.pop_front();
        }
        logs.1.push_back(entry.clone());
        entry
    }

    pub fn all(&self) -> Vec<LogEntry> {
        self.0.lock().unwrap().1.iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().1.clear();
    }
}

pub type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

/// Сессия под замком и её снимок рядом: читать состояние можно и пока долгое
/// действие (запуск движков) держит замок.
pub struct App {
    pub session: Mutex<Session>,
    pub view: Arc<RwLock<Snapshot>>,
    pub logs: Arc<Logs>,
}

pub type Shared = Arc<App>;

impl App {
    pub fn new(session: Session) -> Self {
        Self { view: session.view(), logs: session.logs(), session: Mutex::new(session) }
    }
}

/// Событие подключения в окно. Показания прошлого подключения не нужны: они
/// перетёрли бы показания нового. Его лог — нужен.
fn forward(notify: &Notify, live: &AtomicU64, logs: &Logs, generation: u64, event: Event) {
    let entry = match event {
        Event::Log(origin, line) => LogEntry::parse(&line, origin),
        Event::Message(message) => LogEntry::app(message),
        Event::Crashed(_) => return notify(Notice::Core(generation, event)),
        _ => {
            if live.load(Ordering::Relaxed) == generation {
                notify(Notice::Core(generation, event));
            }
            return;
        }
    };
    notify(Notice::Log(logs.push(entry)));
}

pub struct Paths {
    pub data_dir: PathBuf,
    pub engines_dir: PathBuf,
}

const STATE: &str = "state.json";

/// Даты Dart-версии бывают и без пояса.
fn parse_time(text: &str) -> Option<OffsetDateTime> {
    let parse = |t: &str| OffsetDateTime::parse(t, &Rfc3339).ok();
    parse(text).or_else(|| parse(&format!("{text}Z")))
}

/// Интервал автообновления в минутах: свой важнее присланного подпиской.
/// Панели иногда шлют 0 — это «не обновлять», а не «постоянно».
fn refresh_interval(profile: &Profile) -> Option<i64> {
    let own = profile.refresh_interval_minutes_override.filter(|m| *m > 0);
    let hours = profile.subscription_meta.as_ref().and_then(|m| m.update_interval_hours);
    own.or_else(|| hours.filter(|h| *h > 0).map(|h| h.saturating_mul(60)))
}

/// Копия появляется только целиком: оборванная выглядела бы готовой.
fn copy_whole(from: &Path, to: &Path) -> io::Result<()> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::copy(from, &tmp)?;
    fs::rename(tmp, to)
}

/// Каталог данных. Выпущенное приложение работает с файлом Flutter-версии на
/// месте, отложив однажды его копию; сборка для разработки — с копией в `next/`,
/// чтобы не портить данные установленного приложения.
pub fn data_dir(legacy: &Path, app_data: &Path, release: bool) -> io::Result<PathBuf> {
    if !release {
        let next = app_data.join("next");
        let target = next.join(STATE);
        if !target.exists() && legacy.exists() {
            fs::create_dir_all(&next)?;
            copy_whole(legacy, &target)?;
        }
        return Ok(next);
    }
    let dir = legacy.parent().expect("у файла есть каталог");
    let backup = legacy.with_file_name("state.json.flutter-backup");
    if legacy.exists() && !backup.exists() {
        copy_whole(legacy, &backup)?;
    }
    Ok(dir.into())
}

pub struct Session {
    state: PersistedState,
    paths: Paths,
    proxy: Arc<dyn SystemProxy>,
    tun: Arc<dyn Tun>,
    bypass: Option<u32>,
    notify: Notify,
    connection: Option<Connection>,
    /// Номер текущего подключения; читается и потоками событий.
    live: Arc<AtomicU64>,
    view: Arc<RwLock<Snapshot>>,
    logs: Arc<Logs>,
    status: Status,
    error: Option<Msg>,
    connected_at: Option<i64>,
    /// Приложение выходит: ждавшие замок команды ничего не должны запускать.
    closed: bool,
    geo_updating: bool,
    geo_error: Option<Msg>,
    /// Подписки, которые сейчас загружаются.
    refreshing: HashSet<String>,
    pings: BTreeMap<String, PingView>,
    hero: Hero,
    /// Сочетание из настроек система не отдала.
    hotkey_failed: bool,
    update: Update,
}

#[derive(Default)]
struct Update {
    available: Option<UpdateInfo>,
    /// Идёт проверка по кнопке.
    checking: bool,
    /// «Позже»: до перезапуска не предлагать.
    dismissed: bool,
    /// Идёт установка: проценты загрузки, 100 — запускается установщик.
    progress: Option<u8>,
    attempt: Option<OffsetDateTime>,
}

/// Проверка интернета через поднятое подключение.
#[derive(Default)]
struct Hero {
    ms: Option<u64>,
    failed: bool,
    /// Номер последнего запущенного замера: ответы прежних не нужны.
    generation: u64,
    due: Option<Instant>,
}

pub struct HeroPing {
    pub generation: u64,
    pub url: String,
    pub proxy_port: u16,
    /// В TUN мерить TCP до хоста мимо туннеля.
    pub bypass: Option<u32>,
}

#[derive(Clone, Default, Serialize)]
struct PingView {
    loading: bool,
    ms: Option<u64>,
    /// `timeout` или `error`.
    failure: Option<&'static str>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: Status,
    error: Option<Msg>,
    /// Миллисекунды с начала эпохи.
    connected_at: Option<i64>,
    settings: AppSettings,
    network_settings: NetworkSettings,
    active_profile_id: Option<String>,
    profiles: Vec<ProfileView>,
    routing_profiles: Vec<RoutingProfile>,
    active_routing_profile_id: Option<String>,
    geo_updated_at: Option<String>,
    geo_updating: bool,
    geo_error: Option<Msg>,
    /// По `host:port`.
    pings: BTreeMap<String, PingView>,
    gstatic_failed: bool,
    hotkey_failed: bool,
    update: Option<UpdateInfo>,
    update_checking: bool,
    update_progress: Option<u8>,
    /// Показывать ли всплывающую карточку.
    update_offered: bool,
}

impl Snapshot {
    pub fn toggle_hotkey(&self) -> &str {
        &self.settings.toggle_hotkey
    }

    /// Сколько серверов в активной подписке — по этому считается высота мини-окна.
    pub fn active_node_count(&self) -> usize {
        let active = self.profiles.iter().find(|p| Some(&p.id) == self.active_profile_id.as_ref());
        active.map_or(0, |p| p.nodes.len())
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileView {
    id: String,
    name: String,
    url: String,
    selected_node_index: Option<usize>,
    refresh_interval_minutes_override: Option<i64>,
    info: Option<SubscriptionInfo>,
    meta: Option<SubscriptionMeta>,
    nodes: Vec<NodeView>,
}

#[derive(Clone, Serialize)]
struct NodeView {
    name: String,
    address: String,
    protocol: String,
    /// План; у активной подключённой ноды — факт.
    engine: &'static str,
    choice: EngineChoice,
    schema: RawSchema,
    /// Что выбрала бы автоматика.
    auto_engine: &'static str,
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
            tun: Arc::new(NativeTun::default()),
            bypass: None,
            notify,
            connection: None,
            live: Arc::default(),
            view: Arc::default(),
            logs: Arc::default(),
            status: Status::Disconnected,
            error: None,
            connected_at: None,
            closed: false,
            geo_updating: false,
            geo_error: None,
            refreshing: HashSet::new(),
            pings: BTreeMap::new(),
            hero: Hero::default(),
            hotkey_failed: false,
            update: Update::default(),
        };
        if session.state.routing_profiles.is_empty() {
            let presets = routing_presets();
            session.state.active_routing_profile_id.get_or_insert_with(|| presets[0].id.clone());
            session.state.routing_profiles = presets;
            session.save().map_err(io::Error::other)?;
        }
        session.publish();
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

    pub fn view(&self) -> Arc<RwLock<Snapshot>> {
        self.view.clone()
    }

    pub fn logs(&self) -> Arc<Logs> {
        self.logs.clone()
    }

    pub fn generation(&self) -> u64 {
        self.live.load(Ordering::Relaxed)
    }

    fn next_generation(&self) -> u64 {
        self.live.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Отдаёт новое состояние читателям и окну.
    fn publish(&self) {
        let snapshot = self.snapshot();
        *self.view.write().unwrap() = snapshot.clone();
        (self.notify)(Notice::State(snapshot));
    }

    /// Конец любого изменения: окно узнаёт о нём, даже если запись не удалась.
    fn change(&mut self) -> Result<(), Msg> {
        self.publish();
        self.save()
    }

    pub fn save(&self) -> Result<(), Msg> {
        save_state(&self.paths.data_dir.join(STATE), &self.state)
            .map_err(|e| Msg::new("saveFailed").arg("error", e))
    }

    fn selected(&self) -> Option<(&Profile, &NodeConfig)> {
        let profile = self.state.profiles.iter().find(|p| Some(&p.id) == self.state.active_profile_id.as_ref())?;
        Some((profile, profile.nodes.get(profile.selected_node_index?)?))
    }

    fn profile_mut(&mut self, id: &str) -> Result<&mut Profile, Msg> {
        self.state.profiles.iter_mut().find(|p| p.id == id).ok_or_else(|| Msg::new("profileNotFound"))
    }

    /// Ссылка для загрузки; до `apply_refresh` профиль считается занятым.
    pub fn start_refresh(&mut self, id: &str) -> Result<String, Msg> {
        let url = self.profile_mut(id)?.url.clone();
        self.refreshing.insert(id.to_string());
        Ok(url)
    }

    /// Кому пора обновиться. Считаем от последнего обновления, а не от запуска:
    /// просроченные догоняются после сна машины и после перезапуска.
    pub fn due_refreshes(&mut self, now: OffsetDateTime) -> Vec<String> {
        if self.closed {
            return Vec::new();
        }
        let due: Vec<String> = self
            .state
            .profiles
            .iter()
            .filter(|p| !self.refreshing.contains(&p.id))
            .filter(|p| {
                let Some(minutes) = refresh_interval(p) else { return false };
                let last = p.last_refreshed_at.as_deref().and_then(parse_time);
                last.is_none_or(|last| (now - last).whole_minutes() >= minutes)
            })
            .map(|p| p.id.clone())
            .collect();
        self.refreshing.extend(due.iter().cloned());
        due
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<(), Msg> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        let profile = self.profile_mut(id)?;
        profile.name = name.to_string();
        // С этого момента имя из подписки не перетирает.
        profile.name_is_custom = true;
        self.change()
    }

    /// `None` снимает свой интервал: дальше действует интервал подписки.
    pub fn set_refresh_interval(&mut self, id: &str, minutes: Option<i64>) -> Result<(), Msg> {
        self.profile_mut(id)?.refresh_interval_minutes_override = minutes;
        self.change()
    }

    fn node(&self, profile_id: &str, index: usize) -> Result<&NodeConfig, Msg> {
        let profile = self.state.profiles.iter().find(|p| p.id == profile_id);
        profile.and_then(|p| p.nodes.get(index)).ok_or_else(|| Msg::new("serverNotFound"))
    }

    pub fn set_engine(&mut self, profile_id: &str, index: usize, choice: EngineChoice) -> Result<(), Msg> {
        let key = self.node(profile_id, index)?.engine_key();
        let active = self.selected().is_some_and(|(p, n)| p.id == profile_id && n.engine_key() == key);
        let overrides = &mut self.profile_mut(profile_id)?.engine_overrides;
        if choice == EngineChoice::Auto {
            overrides.remove(&key);
        } else {
            overrides.insert(key, choice);
        }
        self.change()?;
        if active {
            self.reconnect();
        }
        Ok(())
    }

    pub fn node_json(&self, profile_id: &str, index: usize) -> Result<String, Msg> {
        Ok(node_to_editable_json(self.node(profile_id, index)?))
    }

    /// Правки живут до следующего обновления подписки.
    pub fn update_node(&mut self, profile_id: &str, index: usize, name: &str, json: &str) -> Result<(), Msg> {
        let node = node_from_json(self.node(profile_id, index)?, name, json)?;
        self.profile_mut(profile_id)?.nodes[index] = node;
        self.change()
    }

    /// Имя из подписки важнее выведенного из ссылки, но пользователь его ещё
    /// не выбирал — значит имя автоматическое.
    pub fn apply_import(&mut self, name: String, url: String, result: LoadResult) -> Result<(), Msg> {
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
        self.change()
    }

    /// Неудача не меняет ничего: старые ноды остаются рабочими.
    pub fn apply_refresh(&mut self, id: &str, result: Result<LoadResult, SubscriptionError>) -> Result<(), Msg> {
        self.refreshing.remove(id);
        let result = result.map_err(|e| e.0)?;
        if result.nodes.is_empty() {
            return Err(Msg::new("subscriptionHasNoServers"));
        }
        let now = OffsetDateTime::now_utc().format(&Rfc3339).map_err(|e| Msg::new("rawError").arg("error", e))?;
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
        self.change()
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), Msg> {
        if self.state.active_profile_id.as_deref() == Some(id) {
            self.disconnect();
            self.state.active_profile_id = None;
        }
        self.state.profiles.retain(|p| p.id != id);
        self.change()
    }

    pub fn select_node(&mut self, profile_id: &str, index: usize) -> Result<(), Msg> {
        let profile = self.profile_mut(profile_id)?;
        if index >= profile.nodes.len() {
            return Err(Msg::new("serverNotFound"));
        }
        profile.selected_node_index = Some(index);
        self.state.active_profile_id = Some(profile_id.to_string());
        self.change()?;
        self.reconnect();
        Ok(())
    }

    pub fn select_routing(&mut self, id: &str) -> Result<(), Msg> {
        if !self.state.routing_profiles.iter().any(|p| p.id == id) {
            return Err(Msg::new("routingNotFound"));
        }
        self.state.active_routing_profile_id = Some(id.to_string());
        self.change()?;
        self.reconnect();
        Ok(())
    }

    /// Диапазоны — как у полей Dart-версии: негодное значение оставляет прежнее.
    pub fn update_settings(&mut self, mut settings: AppSettings) -> Result<(), Msg> {
        let old = &self.state.settings;
        if settings.local_port == 0 {
            settings.local_port = old.local_port;
        }
        settings.gstatic_ping_interval_seconds = match settings.gstatic_ping_interval_seconds {
            ..1 => old.gstatic_ping_interval_seconds,
            seconds => seconds.min(3600),
        };
        let url = settings.gstatic_ping_url.trim();
        let valid = url.split_once("://").is_some_and(|(scheme, rest)| !scheme.is_empty() && !rest.is_empty());
        settings.gstatic_ping_url = if valid { url.to_string() } else { old.gstatic_ping_url.clone() };
        let moved = settings.local_port != old.local_port;
        self.state.settings = settings;
        self.schedule_hero_ping();
        self.change()?;
        if moved && self.connection.is_some() {
            // Прокси указывает на старый порт: снимаем и ставим заново.
            self.connection = None;
            self.connect();
        }
        Ok(())
    }

    /// Читается при сборке конфига; живое подключение пересоберёт `reconnect`.
    pub fn update_network_settings(&mut self, network: NetworkSettings) -> Result<(), Msg> {
        self.state.network_settings = network;
        self.change()
    }

    /// Новый набор без правил. Активным не становится.
    pub fn add_routing(&mut self, name: String) -> Result<String, Msg> {
        self.push_routing(RoutingProfile { name, ..Default::default() })
    }

    pub fn clone_routing(&mut self, id: &str, name: String) -> Result<String, Msg> {
        let source = self.state.routing_profiles.iter().find(|p| p.id == id);
        let source = source.ok_or_else(|| Msg::new("routingNotFound"))?.clone();
        self.push_routing(RoutingProfile { name, ..source })
    }

    fn push_routing(&mut self, mut profile: RoutingProfile) -> Result<String, Msg> {
        profile.id = uuid::Uuid::new_v4().to_string();
        profile.is_built_in = false;
        let id = profile.id.clone();
        self.state.routing_profiles.push(profile);
        self.change()?;
        Ok(id)
    }

    /// Свой набор, который можно менять; встроенные только для чтения.
    fn own_routing(&self, id: &str) -> Option<usize> {
        self.state.routing_profiles.iter().position(|p| p.id == id && !p.is_built_in)
    }

    pub fn update_routing(&mut self, mut profile: RoutingProfile) -> Result<(), Msg> {
        let Some(index) = self.own_routing(&profile.id) else { return Ok(()) };
        profile.is_built_in = false;
        let active = self.state.active_routing_profile_id.as_ref() == Some(&profile.id);
        self.state.routing_profiles[index] = profile;
        self.change()?;
        if active {
            self.reconnect();
        }
        Ok(())
    }

    pub fn remove_routing(&mut self, id: &str) -> Result<(), Msg> {
        let Some(index) = self.own_routing(id) else { return Ok(()) };
        self.state.routing_profiles.remove(index);
        let active = self.state.active_routing_profile_id.as_deref() == Some(id);
        if active {
            self.state.active_routing_profile_id = Some(DEFAULT_ROUTING.to_string());
        }
        self.change()?;
        if active {
            self.reconnect();
        }
        Ok(())
    }

    fn geo_stale(&self) -> bool {
        let updated = self.state.geo_updated_at.as_deref().and_then(parse_time);
        updated.is_none_or(|at| OffsetDateTime::now_utc() - at > GEO_MAX_AGE)
    }

    /// Что нужно для загрузки наборов: каталог и порт прокси, если он поднят.
    /// `None` — загрузка уже идёт или каталог не создать. Сама загрузка долгая
    /// и идёт без замка; итог принимает `finish_geo_update`.
    pub fn start_geo_update(&mut self) -> Option<(PathBuf, Option<u16>)> {
        if self.geo_updating || self.closed {
            return None;
        }
        let dir = install_geo_assets(&self.paths.data_dir).ok()?;
        self.geo_updating = true;
        self.geo_error = None;
        self.publish();
        // В TUN порта прокси нет: весь трафик и так идёт через туннель.
        let proxied = self.connection.is_some() && !self.tun_selected();
        Some((dir, proxied.then_some(self.state.settings.local_port)))
    }

    pub fn finish_geo_update(&mut self, result: GeoUpdateResult) -> Result<(), Msg> {
        self.geo_updating = false;
        self.geo_error = (!result.failed.is_empty())
            .then(|| Msg::new("geoSetsNotUpdated").arg("count", result.failed.len()));
        if result.updated > 0 {
            self.state.geo_updated_at = OffsetDateTime::now_utc().format(&Rfc3339).ok();
        }
        self.change()
    }

    /// Переподключает с новыми настройками. В TUN смена ноды туннель не трогает.
    pub fn reconnect(&mut self) {
        let request = self.connect_request();
        if let Some(connection) = self.connection.as_mut().filter(|c| c.can_switch(&request)) {
            match connection.switch_node(&request) {
                Ok(()) => self.set_status(Status::Connected, None),
                Err(e) => {
                    self.connection = None;
                    self.set_status(Status::Error, Some(e.0));
                }
            }
            return;
        }
        let Some(old) = self.connection.take() else { return };
        old.stop_keeping_proxy();
        self.connect();
        if self.connection.is_none() {
            self.proxy.disable();
        }
    }

    fn set_status(&mut self, status: Status, error: Option<Msg>) {
        self.status = status;
        self.error = error;
        self.connected_at = (status == Status::Connected)
            .then(|| (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64);
        if status != Status::Connected {
            self.hero = Hero { generation: self.hero.generation + 1, ..Hero::default() };
        }
        self.schedule_hero_ping();
        self.publish();
    }

    /// Первый замер — сразу после подключения, чтобы плитка не пустовала.
    fn schedule_hero_ping(&mut self) {
        let enabled = self.status == Status::Connected && self.state.settings.gstatic_ping_enabled;
        let naive = self.selected().is_some_and(|(_, n)| n.protocol == NodeProtocol::Naive);
        let delay = if naive { NAIVE_FIRST_PING } else { Duration::ZERO };
        self.hero.due = enabled.then(|| Instant::now() + delay);
    }

    /// Пора ли мерить по расписанию; спрашивается раз в секунду.
    pub fn hero_ping_due(&mut self, now: Instant) -> bool {
        if self.hero.due.is_none_or(|due| due > now) {
            return false;
        }
        let interval = self.state.settings.gstatic_ping_interval_seconds.max(1) as u64;
        self.hero.due = Some(now + Duration::from_secs(interval));
        true
    }

    pub fn start_hero_ping(&mut self) -> Option<HeroPing> {
        if self.status != Status::Connected {
            return None;
        }
        self.hero.generation += 1;
        Some(HeroPing {
            generation: self.hero.generation,
            url: self.state.settings.gstatic_ping_url.clone(),
            proxy_port: self.state.settings.local_port,
            bypass: self.bypass(),
        })
    }

    pub fn finish_hero_ping(&mut self, generation: u64, ms: Option<u64>) {
        if generation == self.hero.generation {
            self.hero.ms = ms;
            self.hero.failed = ms.is_none();
            self.publish();
        }
    }

    /// Очередь замеров: все ноды, ноды профиля или одна. Уже меряющиеся и
    /// повторы адреса пропускаются; остальные помечаются занятыми. Сам замер
    /// идёт без замка, итог принимает `finish_ping`.
    pub fn start_pings(&mut self, profile_id: Option<&str>, index: Option<usize>) -> Vec<NodeConfig> {
        let mut queue = Vec::new();
        for profile in self.state.profiles.iter().filter(|p| profile_id.is_none_or(|id| p.id == id)) {
            for (i, node) in profile.nodes.iter().enumerate() {
                if index.is_some_and(|index| index != i) {
                    continue;
                }
                let view = self.pings.entry(ping_key(node)).or_default();
                if !view.loading {
                    view.loading = true;
                    queue.push(node.clone());
                }
            }
        }
        self.publish();
        queue
    }

    /// Активная нода — для плитки задержки.
    pub fn start_selected_ping(&mut self) -> Vec<NodeConfig> {
        let selected = self.selected().map(|(p, _)| (p.id.clone(), p.selected_node_index));
        match selected {
            Some((id, index)) => self.start_pings(Some(&id), index),
            None => Vec::new(),
        }
    }

    pub fn finish_ping(&mut self, key: String, result: PingResult) {
        let (ms, failure) = match result {
            PingResult::Ok(ms) => (Some(ms), None),
            PingResult::Timeout => (None, Some("timeout")),
            PingResult::Failure(_) => (None, Some("error")),
        };
        self.pings.insert(key, PingView { loading: false, ms, failure });
        self.publish();
    }

    /// Блокирует на запуск движков. Ошибка остаётся в состоянии.
    pub fn connect(&mut self) {
        if self.closed {
            return;
        }
        self.connection = None;
        let generation = self.next_generation();
        self.set_status(Status::Connecting, None);
        let (events, received) = mpsc::channel();
        // До подъёма туннеля: потом лучший маршрут ведёт в него.
        self.bypass = self.tun_selected().then(|| self.tun.interface()).flatten();
        match Connection::connect(self.connect_request(), events) {
            Ok(connection) => {
                self.connection = Some(connection);
                self.set_status(Status::Connected, None);
                if self.geo_stale() {
                    (self.notify)(Notice::GeoStale);
                }
                let (notify, live, logs) = (self.notify.clone(), self.live.clone(), self.logs.clone());
                thread::spawn(move || received.into_iter().for_each(|e| forward(&notify, &live, &logs, generation, e)));
            }
            Err(e) => {
                // Вывод движка объясняет отказ — он нужен в логе.
                received.try_iter().for_each(|e| forward(&self.notify, &self.live, &self.logs, generation, e));
                self.set_status(Status::Error, Some(e.0));
            }
        }
    }

    fn tun_selected(&self) -> bool {
        self.state.settings.tunnel_mode == TunnelMode::Tun
    }

    fn connect_request(&self) -> ConnectRequest {
        ConnectRequest {
            state: self.state.clone(),
            engines_dir: self.paths.engines_dir.clone(),
            data_dir: self.paths.data_dir.clone(),
            proxy: self.proxy.clone(),
            tun: self.tun.clone(),
        }
    }

    /// Интерфейс для замеров мимо туннеля; `None` — мерить как обычно.
    pub fn bypass(&self) -> Option<u32> {
        self.bypass.filter(|_| self.status == Status::Connected && self.tun_selected())
    }

    pub fn set_tunnel_mode(&mut self, mode: TunnelMode) -> Result<(), Msg> {
        if mode == self.state.settings.tunnel_mode {
            return Ok(());
        }
        if mode == TunnelMode::Tun && !self.tun.available() {
            return Err(Msg::new("helperNotInstalled"));
        }
        self.state.settings.tunnel_mode = mode;
        self.change()?;
        self.reconnect();
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.connection = None;
        self.next_generation();
        self.set_status(Status::Disconnected, None);
    }

    /// Пора ли проверить обновления самим; `true` — проверка считается начатой.
    pub fn start_silent_check(&mut self, now: OffsetDateTime) -> bool {
        let last = self.state.settings.last_update_check_at.as_deref().and_then(parse_time);
        let recent = |at: Option<OffsetDateTime>, period| at.is_some_and(|at| now - at < period);
        if self.closed || recent(last, UPDATE_PERIOD) || recent(self.update.attempt, UPDATE_RETRY) {
            return false;
        }
        self.update.attempt = Some(now);
        true
    }

    /// Молчит об ошибке: нет интернета — не поломка. Отметку при неудаче не
    /// пишем, иначе запуск без сети заткнул бы проверку на весь период.
    pub fn finish_silent_check(&mut self, result: Result<Option<UpdateInfo>, Msg>) {
        let message = match result {
            Ok(info) => {
                let message = match &info {
                    Some(info) => Msg::new("updateCheckAvailable").arg("version", &info.version),
                    None => Msg::new("updateCheckLatest"),
                };
                self.update.available = info;
                self.state.settings.last_update_check_at = OffsetDateTime::now_utc().format(&Rfc3339).ok();
                let _ = self.change();
                message
            }
            Err(error) => error,
        };
        (self.notify)(Notice::Log(self.logs.push(LogEntry::app(message))));
    }

    /// Проверка по кнопке показывает правду, даже если раньше нажали «Позже».
    pub fn start_check(&mut self) {
        self.update.checking = true;
        self.update.dismissed = false;
        self.publish();
    }

    pub fn finish_check(&mut self, result: Result<Option<UpdateInfo>, Msg>) -> Result<(), Msg> {
        self.update.checking = false;
        let outcome = result.map(|info| self.update.available = info);
        if outcome.is_err() {
            self.update.available = None;
        }
        self.publish();
        outcome
    }

    /// Ссылка на установщик; `None` — нечего ставить или уже ставится.
    pub fn start_update_download(&mut self) -> Option<String> {
        if self.closed || self.update.progress.is_some() {
            return None;
        }
        let url = self.update.available.as_ref()?.asset_url.clone();
        self.update.progress = Some(0);
        self.publish();
        Some(url)
    }

    pub fn set_update_progress(&mut self, percent: u8) {
        self.update.progress = Some(percent);
        self.publish();
    }

    /// Отдаёт путь к установщику, уже отключившись: он меняет файлы и демона,
    /// и оборванный на полпути туннель оставил бы подменённые прокси и DNS.
    pub fn finish_update_download(&mut self, result: Result<PathBuf, Msg>) -> Result<PathBuf, Msg> {
        match result {
            Ok(path) => {
                self.update.progress = Some(100);
                self.disconnect();
                Ok(path)
            }
            Err(error) => {
                self.update.progress = None;
                (self.notify)(Notice::Log(self.logs.push(LogEntry::app(error.clone()))));
                self.publish();
                Err(error)
            }
        }
    }

    pub fn dismiss_update(&mut self) {
        self.update.dismissed = true;
        self.publish();
    }

    pub fn skip_update(&mut self) -> Result<(), Msg> {
        let Some(info) = &self.update.available else { return Ok(()) };
        self.state.settings.skipped_version = Some(info.version.clone());
        self.change()
    }

    /// Тумблер горячей клавиши. Во время подключения замок занят, так что
    /// нажатие дождётся его конца и отключит.
    pub fn toggle(&mut self) {
        match self.status {
            Status::Connected | Status::Connecting => self.disconnect(),
            _ => self.connect(),
        }
    }

    pub fn set_hotkey_failed(&mut self, failed: bool) {
        if self.hotkey_failed != failed {
            self.hotkey_failed = failed;
            self.publish();
        }
    }

    /// Последнее действие перед выходом из приложения.
    pub fn shutdown(&mut self) {
        self.closed = true;
        self.disconnect();
    }

    /// Движок умер сам; прокси ядро уже сняло.
    pub fn crashed(&mut self, generation: u64, reason: Msg) {
        if generation == self.generation() && self.connection.is_some() {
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
                refresh_interval_minutes_override: p.refresh_interval_minutes_override,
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
                            choice,
                            schema: n.raw_schema,
                            auto_engine: name(resolve_engine(n, EngineChoice::Auto)),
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
            settings: self.state.settings.clone(),
            network_settings: self.state.network_settings.clone(),
            active_profile_id: self.state.active_profile_id.clone(),
            profiles,
            routing_profiles: self.state.routing_profiles.clone(),
            geo_updated_at: self.state.geo_updated_at.clone(),
            geo_updating: self.geo_updating,
            geo_error: self.geo_error.clone(),
            active_routing_profile_id: self.state.active_routing_profile_id.clone(),
            pings: self.pings.clone(),
            gstatic_failed: self.hero.failed,
            hotkey_failed: self.hotkey_failed,
            update: self.update.available.clone(),
            update_checking: self.update.checking,
            update_progress: self.update.progress,
            update_offered: self.update.available.as_ref().is_some_and(|u| {
                !self.update.dismissed && self.state.settings.skipped_version.as_ref() != Some(&u.version)
            }),
        }
    }
}

#[cfg(all(test, unix))]
#[path = "session_tests.rs"]
mod tests;
