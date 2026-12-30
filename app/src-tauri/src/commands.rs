//! Команды окна. Долгое — сеть и запуск движков — вне главного потока.
//! Новое состояние окно получает событием `state`.

use std::time::{Duration, Instant};
use std::sync::{Arc, OnceLock};

use tauri::{AppHandle, Manager, State};
use time::OffsetDateTime;
use tauri_plugin_opener::OpenerExt;
use verge_core::config::geo_update;
use verge_core::ping::{for_each_limited, ping, reachable};
use verge_core::probe::http_latency;
use verge_core::deep_link::ImportRequest;
use verge_core::log::LogEntry;
use verge_core::message::Msg;
use verge_core::models::{AppSettings, EngineChoice, NetworkSettings, NodeConfig, RoutingProfile, TunnelMode};
use verge_core::update::{self, engine_versions};
use verge_core::subscription::{DeviceIdentity, load_subscription, resolve_hwid};

use crate::import::Pending;
use crate::engines_dir;
use crate::tray;
use crate::session::{Session, Shared, Snapshot, ping_key};

/// Опрос железа небыстрый — делается один раз.
#[derive(Default)]
pub struct Device(Arc<OnceLock<DeviceIdentity>>);

/// Выполняет действие над сессией на блокирующем потоке.
pub(crate) async fn with<F, T>(app: AppHandle, action: F) -> Result<T, Msg>
where
    F: FnOnce(&mut Session) -> Result<T, Msg> + Send + 'static,
    T: Send + 'static,
{
    let shared = app.state::<Shared>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || action(&mut shared.session.lock().unwrap()))
        .await
        .map_err(failed)?
}

fn failed(e: tauri::Error) -> Msg {
    Msg::new("rawError").arg("error", e)
}

async fn device(app: &AppHandle, cache: &Device) -> Result<DeviceIdentity, Msg> {
    let cell = cache.0.clone();
    if let Some(device) = cell.get() {
        return Ok(device.clone());
    }
    let hwid = with(app.clone(), |session| {
        let hwid = resolve_hwid(session.state_mut());
        session.save()?;
        Ok(hwid)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || cell.get_or_init(|| DeviceIdentity::detect(hwid)).clone())
        .await
        .map_err(failed)
}

/// Без замка сессии: читается и пока идёт подключение.
#[tauri::command]
pub fn get_state(app: AppHandle) -> Snapshot {
    app.state::<Shared>().view.read().unwrap().clone()
}

#[tauri::command]
pub async fn import_subscription(
    app: AppHandle,
    cache: State<'_, Device>,
    name: String,
    url: String,
) -> Result<(), Msg> {
    let url = url.trim().to_string();
    let device = device(&app, &cache).await?;
    // Без замка: медленная панель не должна останавливать остальное.
    let result = load_subscription(&url, &device).await.map_err(|e| e.0)?;
    with(app, move |s| s.apply_import(name, url, result)).await
}

#[tauri::command]
pub async fn refresh_profile(app: AppHandle, cache: State<'_, Device>, id: String) -> Result<(), Msg> {
    let device = device(&app, &cache).await?;
    let found = id.clone();
    let url = with(app.clone(), move |s| s.start_refresh(&found)).await?;
    let result = load_subscription(&url, &device).await;
    with(app, move |s| s.apply_refresh(&id, result)).await
}

#[tauri::command]
pub async fn delete_profile(app: AppHandle, id: String) -> Result<(), Msg> {
    with(app, move |s| s.delete_profile(&id)).await
}

#[tauri::command]
pub async fn select_node(app: AppHandle, profile_id: String, index: usize) -> Result<(), Msg> {
    with(app, move |s| s.select_node(&profile_id, index)).await
}

#[tauri::command]
pub async fn select_routing(app: AppHandle, id: String) -> Result<(), Msg> {
    with(app, move |s| s.select_routing(&id)).await
}

#[tauri::command]
pub async fn connect(app: AppHandle) -> Result<(), Msg> {
    with(app, |s| {
        s.connect();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn disconnect(app: AppHandle) -> Result<(), Msg> {
    with(app, |s| {
        s.disconnect();
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn get_logs(app: AppHandle) -> Vec<LogEntry> {
    app.state::<Shared>().logs.all()
}

#[tauri::command]
pub fn clear_logs(app: AppHandle) {
    app.state::<Shared>().logs.clear();
}

#[tauri::command]
pub async fn set_tunnel_mode(app: AppHandle, mode: TunnelMode) -> Result<(), Msg> {
    with(app, move |s| s.set_tunnel_mode(mode)).await
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: AppSettings) -> Result<(), Msg> {
    with(app, move |s| s.update_settings(settings)).await
}

#[tauri::command]
pub async fn update_network_settings(app: AppHandle, network: NetworkSettings) -> Result<(), Msg> {
    with(app, move |s| s.update_network_settings(network)).await
}

#[tauri::command]
pub async fn reconnect(app: AppHandle) -> Result<(), Msg> {
    with(app, |s| {
        s.reconnect();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn add_routing(app: AppHandle, name: String) -> Result<String, Msg> {
    with(app, move |s| s.add_routing(name)).await
}

#[tauri::command]
pub async fn clone_routing(app: AppHandle, id: String, name: String) -> Result<String, Msg> {
    with(app, move |s| s.clone_routing(&id, name)).await
}

#[tauri::command]
pub async fn update_routing(app: AppHandle, profile: RoutingProfile) -> Result<(), Msg> {
    with(app, move |s| s.update_routing(profile)).await
}

#[tauri::command]
pub async fn remove_routing(app: AppHandle, id: String) -> Result<(), Msg> {
    with(app, move |s| s.remove_routing(&id)).await
}

/// Загрузка идёт без замка сессии: тумблер и остальное не ждут GitHub.
#[tauri::command]
pub async fn update_geo(app: AppHandle) -> Result<(), Msg> {
    let Some((dir, proxy_port)) = with(app.clone(), |s| Ok(s.start_geo_update())).await? else { return Ok(()) };
    let result = geo_update::update_all(&dir, proxy_port).await;
    with(app, move |s| s.finish_geo_update(result)).await
}

/// Тик раз в минуту: обновляет просроченные подписки по одной — проснувшийся
/// без сети ноутбук не должен слать их пачкой. Неудача молчаливая: ноды
/// остаются прежними, следующий тик попробует снова.
pub async fn refresh_due(app: AppHandle) {
    let due = with(app.clone(), |s| Ok(s.due_refreshes(OffsetDateTime::now_utc()))).await;
    for id in due.unwrap_or_default() {
        let _ = refresh_profile(app.clone(), app.state::<Device>(), id).await;
    }
}

#[tauri::command]
pub async fn rename_profile(app: AppHandle, id: String, name: String) -> Result<(), Msg> {
    with(app, move |s| s.rename_profile(&id, &name)).await
}

#[tauri::command]
pub async fn set_refresh_interval(app: AppHandle, id: String, minutes: Option<i64>) -> Result<(), Msg> {
    with(app, move |s| s.set_refresh_interval(&id, minutes)).await
}

#[tauri::command]
pub async fn set_engine(app: AppHandle, profile_id: String, index: usize, choice: EngineChoice) -> Result<(), Msg> {
    with(app, move |s| s.set_engine(&profile_id, index, choice)).await
}

#[tauri::command]
pub async fn node_json(app: AppHandle, profile_id: String, index: usize) -> Result<String, Msg> {
    with(app, move |s| s.node_json(&profile_id, index)).await
}

#[tauri::command]
pub async fn update_node(app: AppHandle, profile_id: String, index: usize, name: String, json: String) -> Result<(), Msg> {
    with(app, move |s| s.update_node(&profile_id, index, &name, &json)).await
}

const PING_TIMEOUT: Duration = Duration::from_secs(3);

async fn measure(app: AppHandle, queue: Vec<NodeConfig>) {
    let bypass = with(app.clone(), |s| Ok(s.bypass())).await.ok().flatten();
    for_each_limited(queue, 8, |node| {
        let app = app.clone();
        async move {
            let result = ping(&node, PING_TIMEOUT, bypass).await;
            let _ = with(app, move |s| {
                s.finish_ping(ping_key(&node), result);
                Ok(())
            })
            .await;
        }
    })
    .await;
}

#[tauri::command]
pub async fn ping_node(app: AppHandle, profile_id: String, index: usize) -> Result<(), Msg> {
    let queue = with(app.clone(), move |s| Ok(s.start_pings(Some(&profile_id), Some(index)))).await?;
    measure(app, queue).await;
    Ok(())
}

#[tauri::command]
pub async fn ping_profile(app: AppHandle, id: String) -> Result<(), Msg> {
    let queue = with(app.clone(), move |s| Ok(s.start_pings(Some(&id), None))).await?;
    measure(app, queue).await;
    Ok(())
}

#[tauri::command]
pub async fn ping_all(app: AppHandle) -> Result<(), Msg> {
    let queue = with(app.clone(), |s| Ok(s.start_pings(None, None))).await?;
    measure(app, queue).await;
    Ok(())
}

/// Задержка активной ноды и проверка интернета через подключение.
#[tauri::command]
pub async fn refresh_hero_ping(app: AppHandle) -> Result<(), Msg> {
    let (hero, queue) = with(app.clone(), |s| Ok((s.start_hero_ping(), s.start_selected_ping()))).await?;
    let internet = async {
        if let Some(hero) = hero {
            let ms = match hero.bypass {
                // Обычный запрос ушёл бы в туннель и мерил бы его.
                Some(interface) => match tauri::Url::parse(&hero.url) {
                    Ok(url) => {
                        let host = url.host_str().unwrap_or_default();
                        reachable(host, url.port_or_known_default().unwrap_or(443), PING_TIMEOUT, interface).await
                    }
                    Err(_) => None,
                },
                None => http_latency(&hero.url, Some(hero.proxy_port), PING_TIMEOUT).await,
            };
            let _ = with(app.clone(), move |s| {
                s.finish_hero_ping(hero.generation, ms);
                Ok(())
            })
            .await;
        }
    };
    tokio::join!(internet, measure(app.clone(), queue));
    Ok(())
}

/// Раз в секунду: не подошло ли время замера по расписанию.
pub async fn hero_tick(app: AppHandle) {
    if with(app.clone(), |s| Ok(s.hero_ping_due(Instant::now()))).await.unwrap_or(false) {
        let _ = refresh_hero_ping(app).await;
    }
}

#[tauri::command]
pub fn open_main(app: AppHandle) {
    tray::show_main(&app);
}

#[tauri::command]
pub fn close_popover(app: AppHandle) {
    tray::hide_popover(&app);
}

/// Прокси и движки снимает обработчик `RunEvent::Exit`.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn take_import(pending: State<'_, Pending>) -> Option<ImportRequest> {
    pending.take()
}

/// Версия приложения — та же, что у Flutter-версии (build.rs читает pubspec).
const VERSION: &str = env!("VERGE_VERSION");

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<(), Msg> {
    with(app.clone(), |s| {
        s.start_check();
        Ok(())
    })
    .await?;
    let result = update::check(VERSION).await;
    with(app, move |s| s.finish_check(result)).await
}

/// Скачать, отключиться, открыть установщик и выйти.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), Msg> {
    let Some(url) = with(app.clone(), |s| Ok(s.start_update_download())).await? else { return Ok(()) };
    let progress = app.clone();
    let result = match app.path().temp_dir() {
        // Сессия под замком может подключаться — проценты его не ждут.
        Ok(dir) => update::download(&url, &dir, move |percent| {
            if let Ok(mut session) = progress.state::<Shared>().session.try_lock() {
                session.set_update_progress(percent);
            }
        })
        .await,
        Err(e) => Err(Msg::new("updateDownloadFailed").arg("error", e)),
    };
    let path = with(app.clone(), move |s| s.finish_update_download(result)).await?;
    // На Windows это ShellExecute: установщик сам запросит повышение прав.
    if let Err(e) = app.opener().open_path(path.to_string_lossy(), None::<&str>) {
        let error = Msg::new("updateDownloadFailed").arg("error", e);
        return with(app, move |s| s.finish_update_download(Err(error)).map(drop)).await;
    }
    app.exit(0);
    Ok(())
}

/// Раз в минуту; сессия сама решает, пора ли.
pub async fn silent_update_check(app: AppHandle) {
    let due = with(app.clone(), |s| Ok(s.start_silent_check(OffsetDateTime::now_utc()))).await;
    if due.unwrap_or(false) {
        let result = update::check(VERSION).await;
        let _ = with(app, move |s| {
            s.finish_silent_check(result);
            Ok(())
        })
        .await;
    }
}

#[tauri::command]
pub async fn dismiss_update(app: AppHandle) -> Result<(), Msg> {
    with(app, |s| {
        s.dismiss_update();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn skip_update(app: AppHandle) -> Result<(), Msg> {
    with(app, |s| s.skip_update()).await
}

#[derive(serde::Serialize)]
pub struct Versions {
    app: &'static str,
    singbox: String,
    xray: String,
}

#[tauri::command]
pub async fn versions(app: AppHandle) -> Result<Versions, String> {
    let engines = engines_dir(&app).map_err(|e| e.to_string())?;
    let found = tauri::async_runtime::spawn_blocking(move || engine_versions(&engines)).await;
    let (singbox, xray) = found.map_err(|e| e.to_string())?;
    Ok(Versions { app: VERSION, singbox, xray })
}
