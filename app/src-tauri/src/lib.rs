mod commands;
mod hotkey;
mod import;
mod session;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_window_state::StateFlags;
use verge_core::connection::Event;
use verge_core::storage::load_state;
use verge_core::sysproxy::{NativeProxy, clear_orphaned};

use session::{App, Notice, Paths, Session, Shared, data_dir};

/// Где лежит `state.json` Flutter-версии. На macOS это тот же каталог, на
/// Windows — по CompanyName и ProductName из `windows/runner/Runner.rc`.
fn legacy_state(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = if cfg!(windows) {
        app.path().data_dir()?.join("com.singboxclient").join("Verge")
    } else {
        app.path().app_data_dir()?
    };
    Ok(dir.join("state.json"))
}

/// Бинарники движков не копируются: в разработке берутся из репозитория,
/// в сборке лягут в ресурсы (этап 3).
fn engines_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    if !cfg!(debug_assertions) {
        return app.path().resource_dir();
    }
    let vendored = if cfg!(windows) { "windows/runner/resources" } else { "macos/Runner/Resources" };
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(vendored))
}

fn notify(app: &AppHandle, notice: Notice) {
    let _ = match notice {
        Notice::State(state) => {
            tray::set_status(app, state.status);
            hotkey::apply(app, state.toggle_hotkey());
            app.emit("state", state)
        }
        Notice::Log(entry) => app.emit("log", entry),
        Notice::GeoStale => {
            tauri::async_runtime::spawn(commands::update_geo(app.clone()));
            Ok(())
        }
        Notice::Core(_, Event::Connections(list)) => app.emit("connections", list),
        // Строки лога приходят уже разобранными — `Notice::Log`.
        Notice::Core(_, Event::Log(..) | Event::Message(_)) => Ok(()),
        Notice::Core(_, Event::Traffic { up, down }) => app.emit("traffic", json!({ "up": up, "down": down })),
        Notice::Core(_, Event::Totals { up, down }) => app.emit("totals", json!({ "up": up, "down": down })),
        // Приходит только из потока событий подключения, замок там свободен.
        Notice::Core(generation, Event::Crashed(reason)) => {
            app.state::<Shared>().session.lock().unwrap().crashed(generation, reason);
            Ok(())
        }
    };
}

/// Импорт идёт только после подтверждения в окне.
fn open_links(app: &AppHandle, urls: Vec<tauri::Url>) {
    let pending = app.state::<import::Pending>();
    let mut offered = false;
    for url in urls {
        offered |= pending.offer(url.as_str());
    }
    if offered {
        tray::show_main(app);
        let _ = app.emit("import", ());
    }
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = data_dir(&legacy_state(app)?, &app.path().app_data_dir()?, !cfg!(debug_assertions))?;
    let settings = load_state(&data_dir.join("state.json"))?.settings;
    // До сессии: первое же её состояние идёт и в значок, а мини-окно и крестик
    // читают уже заведённое.
    tray::setup(app)?;
    app.manage(hotkey::Registered::default());
    app.manage(import::Pending::default());
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| open_links(&handle, event.urls()));
    let handle = app.clone();
    let session = Session::open(
        Paths { data_dir, engines_dir: engines_dir(app)? },
        Arc::new(NativeProxy::new(&settings.network_service)),
        Arc::new(move |notice| notify(&handle, notice)),
    )?;
    // Прошлый запуск могли убить, не дав снять прокси.
    clear_orphaned(session.local_port());
    let autostart = session.autostart();
    // Запуск по ссылке: на Windows она в аргументах, на macOS придёт событием.
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        open_links(app, urls);
    }
    let shared: Shared = Arc::new(App::new(session));
    app.manage(shared.clone());
    let handle = app.clone();
    thread::spawn(move || {
        // Обновление проверяется и сразу после запуска.
        tauri::async_runtime::spawn(commands::silent_update_check(handle.clone()));
        for second in 1u64.. {
            thread::sleep(Duration::from_secs(1));
            tauri::async_runtime::spawn(commands::hero_tick(handle.clone()));
            if second % 60 == 0 {
                tauri::async_runtime::spawn(commands::refresh_due(handle.clone()));
                tauri::async_runtime::spawn(commands::silent_update_check(handle.clone()));
            }
        }
    });
    if autostart {
        thread::spawn(move || shared.session.lock().unwrap().connect());
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Первым: второй экземпляр убил бы движки первого и затирал бы его state.json.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::show_main(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(hotkey::plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // Только рамка главного окна: видимость не запоминаем, иначе закрытое в
        // трей не показалось бы при следующем запуске.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_denylist(&["popover"])
                .build(),
        )
        .manage(commands::Device::default())
        .setup(|app| setup(app.handle()))
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::import_subscription,
            commands::refresh_profile,
            commands::delete_profile,
            commands::select_node,
            commands::select_routing,
            commands::connect,
            commands::disconnect,
            commands::get_logs,
            commands::set_tunnel_mode,
            commands::update_settings,
            commands::update_network_settings,
            commands::reconnect,
            commands::add_routing,
            commands::clone_routing,
            commands::update_routing,
            commands::remove_routing,
            commands::update_geo,
            commands::rename_profile,
            commands::set_refresh_interval,
            commands::set_engine,
            commands::node_json,
            commands::update_node,
            commands::ping_node,
            commands::ping_profile,
            commands::ping_all,
            commands::refresh_hero_ping,
            commands::clear_logs,
            commands::open_main,
            commands::close_popover,
            commands::quit,
            commands::take_import,
            commands::check_update,
            commands::install_update,
            commands::dismiss_update,
            commands::skip_update,
            commands::versions,
        ])
        .build(tauri::generate_context!())
        .expect("не удалось запустить приложение")
        .run(|app, event| {
            // Клик по значку в Dock возвращает спрятанное окно.
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen { .. } = event {
                tray::show_main(app);
            }
            // Выход не должен оставить прокси и движки.
            if let RunEvent::Exit = event {
                if let Some(shared) = app.try_state::<Shared>() {
                    shared.session.lock().unwrap().shutdown();
                }
            }
        });
}
