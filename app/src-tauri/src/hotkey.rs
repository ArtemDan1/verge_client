//! Регистрация глобального сочетания по настройкам и переключение по нажатию.

use std::sync::Mutex;
use std::thread;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use verge_core::hotkey::Hotkey;

use crate::session::Shared;

#[derive(Default)]
pub struct Registered {
    /// Что сейчас хотят настройки.
    wanted: Mutex<String>,
    /// Регистрации идут по одной, и каждая берёт самое свежее значение.
    work: Mutex<()>,
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state() == ShortcutState::Pressed {
                let shared = app.state::<Shared>().inner().clone();
                // Подключение долгое, а это главный поток.
                thread::spawn(move || shared.session.lock().unwrap().toggle());
            }
        })
        .build()
}

/// Зовётся на каждое новое состояние, в том числе из-под замка сессии, а
/// регистрация ждёт главный поток — поэтому она в своём потоке.
pub fn apply(app: &AppHandle, value: &str) {
    let registered = app.state::<Registered>();
    {
        let mut wanted = registered.wanted.lock().unwrap();
        if *wanted == value {
            return;
        }
        *wanted = value.to_string();
    }
    let app = app.clone();
    thread::spawn(move || {
        let registered = app.state::<Registered>();
        let failed = {
            let _one_at_a_time = registered.work.lock().unwrap();
            let value = registered.wanted.lock().unwrap().clone();
            let shortcuts = app.global_shortcut();
            let _ = shortcuts.unregister_all();
            Hotkey::parse(&value).is_some_and(|key| shortcuts.register(key.accelerator().as_str()).is_err())
        };
        if let Some(shared) = app.try_state::<Shared>() {
            shared.session.lock().unwrap().set_hotkey_failed(failed);
        }
    });
}
