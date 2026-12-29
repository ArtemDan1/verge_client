mod commands;
mod session;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use verge_core::connection::Event;
use verge_core::storage::load_state;
use verge_core::sysproxy::{NativeProxy, clear_orphaned};

use commands::Shared;
use session::{Notice, Paths, Session, import_legacy_state};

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
        Notice::Status(status) => app.emit("status", status),
        Notice::Core(_, Event::Log(line)) => app.emit("log", line),
        Notice::Core(_, Event::Traffic { up, down }) => app.emit("traffic", json!({ "up": up, "down": down })),
        Notice::Core(_, Event::Totals { up, down }) => app.emit("totals", json!({ "up": up, "down": down })),
        // Приходит только из потока событий подключения, замок там свободен.
        Notice::Core(generation, Event::Crashed(reason)) => {
            app.state::<Shared>().lock().unwrap().crashed(generation, reason);
            Ok(())
        }
    };
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = app.path().app_data_dir()?.join("next");
    import_legacy_state(&data_dir, &legacy_state(app)?)?;
    let settings = load_state(&data_dir.join("state.json"))?.settings;
    let handle = app.clone();
    let session = Session::open(
        Paths { data_dir, engines_dir: engines_dir(app)? },
        Arc::new(NativeProxy::new(&settings.network_service)),
        Arc::new(move |notice| notify(&handle, notice)),
    )?;
    // Прошлый запуск могли убить, не дав снять прокси.
    clear_orphaned(session.local_port());
    let autostart = session.autostart();
    let shared: Shared = Arc::new(Mutex::new(session));
    app.manage(shared.clone());
    if autostart {
        thread::spawn(move || shared.lock().unwrap().connect());
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Первым: второй экземпляр убил бы движки первого и затирал бы его state.json.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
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
        ])
        .build(tauri::generate_context!())
        .expect("не удалось запустить приложение")
        .run(|app, event| {
            // Выход не должен оставить прокси и движки.
            if let RunEvent::Exit = event {
                if let Some(shared) = app.try_state::<Shared>() {
                    shared.lock().unwrap().shutdown();
                }
            }
        });
}
