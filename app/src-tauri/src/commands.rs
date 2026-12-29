//! Команды окна. Долгое — сеть и запуск движков — вне главного потока.

use std::sync::{Arc, Mutex, OnceLock};

use tauri::{AppHandle, Manager, State};
use verge_core::subscription::{DeviceIdentity, load_subscription, resolve_hwid};

use crate::session::{Session, Snapshot};

pub type Shared = Arc<Mutex<Session>>;

/// Опрос железа небыстрый — делается один раз.
#[derive(Default)]
pub struct Device(Arc<OnceLock<DeviceIdentity>>);

/// Выполняет действие над сессией на блокирующем потоке и отдаёт новое состояние.
async fn with<F>(app: AppHandle, action: F) -> Result<Snapshot, String>
where
    F: FnOnce(&mut Session) -> Result<(), String> + Send + 'static,
{
    let shared = app.state::<Shared>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut session = shared.lock().unwrap();
        action(&mut session)?;
        Ok(session.snapshot())
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn device(app: &AppHandle, cache: &Device) -> Result<DeviceIdentity, String> {
    let shared = app.state::<Shared>().inner().clone();
    let cell = cache.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(device) = cell.get() {
            return Ok(device.clone());
        }
        let hwid = {
            let mut session = shared.lock().unwrap();
            let hwid = resolve_hwid(session.state_mut());
            session.save()?;
            hwid
        };
        Ok(cell.get_or_init(|| DeviceIdentity::detect(hwid)).clone())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_state(app: AppHandle) -> Result<Snapshot, String> {
    with(app, |_| Ok(())).await
}

#[tauri::command]
pub async fn import_subscription(
    app: AppHandle,
    cache: State<'_, Device>,
    name: String,
    url: String,
) -> Result<Snapshot, String> {
    let url = url.trim().to_string();
    let device = device(&app, &cache).await?;
    // Без замка: медленная панель не должна останавливать остальное.
    let result = load_subscription(&url, &device).await.map_err(|e| e.to_string())?;
    with(app, move |s| s.apply_import(name, url, result)).await
}

#[tauri::command]
pub async fn refresh_profile(app: AppHandle, cache: State<'_, Device>, id: String) -> Result<Snapshot, String> {
    let device = device(&app, &cache).await?;
    let url = app.state::<Shared>().lock().unwrap().profile_url(&id).ok_or("профиль не найден")?;
    let result = load_subscription(&url, &device).await;
    with(app, move |s| s.apply_refresh(&id, result)).await
}

#[tauri::command]
pub async fn delete_profile(app: AppHandle, id: String) -> Result<Snapshot, String> {
    with(app, move |s| s.delete_profile(&id)).await
}

#[tauri::command]
pub async fn select_node(app: AppHandle, profile_id: String, index: usize) -> Result<Snapshot, String> {
    with(app, move |s| s.select_node(&profile_id, index)).await
}

#[tauri::command]
pub async fn select_routing(app: AppHandle, id: String) -> Result<Snapshot, String> {
    with(app, move |s| s.select_routing(&id)).await
}

#[tauri::command]
pub async fn connect(app: AppHandle) -> Result<Snapshot, String> {
    with(app, |s| {
        s.connect();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn disconnect(app: AppHandle) -> Result<Snapshot, String> {
    with(app, |s| {
        s.disconnect();
        Ok(())
    })
    .await
}
