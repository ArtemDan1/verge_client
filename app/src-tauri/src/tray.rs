//! Значок в строке меню и мини-окно под ним.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::image::Image;
use tauri::tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::session::{Shared, Status};

const WIDTH: f64 = 340.0;
/// Клик по значку сначала снимает фокус с мини-окна (оно прячется), и только
/// потом приходит сам клик: без паузы он тут же открывал бы окно заново.
const REOPEN_GUARD: Duration = Duration::from_millis(400);

#[derive(Default)]
struct PopoverGuard(Option<Instant>);

impl PopoverGuard {
    fn hidden(&mut self, now: Instant) {
        self.0 = Some(now);
    }

    fn may_open(&self, now: Instant) -> bool {
        self.0.is_none_or(|at| now.duration_since(at) >= REOPEN_GUARD)
    }
}

/// На macOS значки — монохромные template-образы, на Windows — цветные `.ico`.
fn icon_name(status: Status, windows: bool) -> &'static str {
    macro_rules! name {
        ($state:literal) => {
            if windows { concat!($state, ".ico") } else { concat!($state, ".png") }
        };
    }
    match status {
        Status::Connected => name!("tray_connected"),
        Status::Connecting => name!("tray_connecting"),
        Status::Disconnected | Status::Error => name!("tray_disconnected"),
    }
}

fn icon(status: Status) -> tauri::Result<Image<'static>> {
    macro_rules! files {
        ($($file:literal),*) => {
            match icon_name(status, cfg!(windows)) {
                $($file => include_bytes!(concat!("../../../assets/tray/", $file)).as_slice(),)*
                _ => unreachable!(),
            }
        };
    }
    Image::from_bytes(files!(
        "tray_connected.png", "tray_connecting.png", "tray_disconnected.png",
        "tray_connected.ico", "tray_connecting.ico", "tray_disconnected.ico"
    ))
}

/// Шапка, подпись, строки серверов (не больше шести) и подвал.
fn popover_height(nodes: usize) -> f64 {
    let rows = if nodes == 0 { 1.5 } else { nodes.min(6) as f64 };
    76.0 + 30.0 + rows * 40.0 + 16.0 + 58.0
}

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Окно по центру значка: под строкой меню или над панелью задач.
fn popover_position(cursor: (f64, f64), size: (f64, f64), area: Area) -> (f64, f64) {
    const MARGIN: f64 = 8.0;
    let right = area.x + area.width - size.0 - MARGIN;
    let x = (cursor.0 - size.0 / 2.0).min(right).max(area.x + MARGIN);
    let top = cursor.1 < area.y + area.height / 2.0;
    let y = if top { area.y + 6.0 } else { area.y + area.height - size.1 - 6.0 };
    (x, y)
}

#[derive(Default)]
struct Popover(Mutex<PopoverGuard>);

pub fn hide_popover(app: &AppHandle) {
    let Some(window) = app.get_webview_window("popover") else { return };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        app.state::<Popover>().0.lock().unwrap().hidden(Instant::now());
    }
}

pub fn show_main(app: &AppHandle) {
    hide_popover(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_popover(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, "popover", WebviewUrl::App("index.html".into()))
        .title("Verge")
        .inner_size(WIDTH, popover_height(0))
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .visible(false);
    // Заголовок прячется, а окно остаётся обычным — ради системных скруглений и
    // тени; кнопки светофора уводятся за край.
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(-100.0, 0.0));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    builder.build()
}

fn show_popover(app: &AppHandle, cursor: PhysicalPosition<f64>) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("popover") else { return Ok(()) };
    let height = popover_height(app.state::<Shared>().view.read().unwrap().active_node_count());
    let monitor = app.monitor_from_point(cursor.x, cursor.y)?.or(app.primary_monitor()?);
    let Some(monitor) = monitor else { return Ok(()) };
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let area = Area {
        x: work.position.x as f64 / scale,
        y: work.position.y as f64 / scale,
        width: work.size.width as f64 / scale,
        height: work.size.height as f64 / scale,
    };
    let (x, y) = popover_position((cursor.x / scale, cursor.y / scale), (WIDTH, height), area);
    window.set_size(tauri::LogicalSize::new(WIDTH, height))?;
    window.set_position(tauri::LogicalPosition::new(x, y))?;
    window.show()?;
    window.set_focus()
}

fn clicked(app: &AppHandle, cursor: PhysicalPosition<f64>) {
    let visible = app.get_webview_window("popover").is_some_and(|w| w.is_visible().unwrap_or(false));
    if visible {
        hide_popover(app);
    } else if app.state::<Popover>().0.lock().unwrap().may_open(Instant::now()) {
        let _ = show_popover(app, cursor);
    }
}

/// Значок и скрытое мини-окно. Крестик любого окна только прячет его: VPN
/// продолжает работать в фоне.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Popover::default());
    build_popover(app)?;
    for (label, window) in app.webview_windows() {
        let app = app.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if label == "popover" {
                    hide_popover(&app);
                } else if let Some(main) = app.get_webview_window(&label) {
                    let _ = main.hide();
                }
            }
            WindowEvent::Focused(false) if label == "popover" => hide_popover(&app),
            _ => {}
        });
    }
    TrayIconBuilder::with_id("verge")
        // Template учитывается только на macOS.
        .icon_templated(icon(Status::Disconnected)?)
        .tooltip("Verge")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { position, button_state: MouseButtonState::Up, .. } = event {
                clicked(tray.app_handle(), position);
            }
        })
        .build(app)?;
    Ok(())
}

/// Значок повторяет статус формой. Вызывается из-под замка сессии, поэтому
/// только ставит задачу главному потоку и его не ждёт.
pub fn set_status(app: &AppHandle, status: Status) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(image)) = (handle.tray_by_id("verge"), icon(status)) {
            let _ = tray.set_icon_templated(Some(image));
        }
    });
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn icon_follows_status() {
        assert_eq!(icon_name(Status::Connected, false), "tray_connected.png");
        assert_eq!(icon_name(Status::Connecting, false), "tray_connecting.png");
        assert_eq!(icon_name(Status::Disconnected, false), "tray_disconnected.png");
        assert_eq!(icon_name(Status::Error, false), "tray_disconnected.png");
        // Windows: монохромный PNG на тёмной панели задач не виден.
        assert_eq!(icon_name(Status::Connected, true), "tray_connected.ico");
    }

    #[test]
    fn click_right_after_hide_does_not_reopen() {
        let now = Instant::now();
        let mut guard = PopoverGuard::default();
        assert!(guard.may_open(now));
        guard.hidden(now);
        assert!(!guard.may_open(now + Duration::from_millis(399)));
        assert!(guard.may_open(now + Duration::from_millis(400)));
    }

    #[test]
    fn popover_height_follows_server_count() {
        assert_eq!(popover_height(0), 240.0);
        assert_eq!(popover_height(3), 300.0);
        assert_eq!(popover_height(50), 420.0);
    }

    #[test]
    fn popover_sits_by_the_icon_inside_the_work_area() {
        let area = Area { x: 0.0, y: 25.0, width: 1440.0, height: 875.0 };
        // Строка меню сверху: под ней, по центру значка.
        assert_eq!(popover_position((700.0, 10.0), (340.0, 300.0), area), (530.0, 31.0));
        // У края — не вылезает.
        assert_eq!(popover_position((1435.0, 10.0), (340.0, 300.0), area), (1092.0, 31.0));
        // Панель задач снизу: над ней.
        assert_eq!(popover_position((10.0, 890.0), (340.0, 300.0), area), (8.0, 594.0));
    }
}
