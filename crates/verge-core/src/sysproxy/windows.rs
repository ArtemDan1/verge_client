//! Прокси общесистемный: реестр пользователя и уведомление WinINET.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Networking::WinInet::{
    INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};

use super::SystemProxy;

/// Локальные адреса мимо прокси: иначе Clash API пошёл бы через sing-box.
const BYPASS: &str = "localhost;127.*;10.*;172.16.*;192.168.*;<local>";

pub struct NativeProxy {
    enabled: AtomicBool,
}

impl NativeProxy {
    /// Сетевых сервисов на Windows нет — настройка игнорируется.
    pub fn new(_setting: &str) -> Self {
        Self { enabled: AtomicBool::new(false) }
    }
}

fn settings() -> io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        KEY_QUERY_VALUE | KEY_SET_VALUE,
    )
}

/// Без этого запущенные приложения остаются на старых настройках.
fn notify() {
    // SAFETY: эти опции не читают буфер.
    unsafe {
        InternetSetOptionW(std::ptr::null(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null(), 0);
        InternetSetOptionW(std::ptr::null(), INTERNET_OPTION_REFRESH, std::ptr::null(), 0);
    }
}

impl SystemProxy for NativeProxy {
    fn enable(&self, port: u16) -> Result<(), String> {
        let write = || -> io::Result<()> {
            let key = settings()?;
            key.set_value("ProxyServer", &format!("127.0.0.1:{port}"))?;
            key.set_value("ProxyOverride", &BYPASS)?;
            key.set_value("ProxyEnable", &1u32)
        };
        write().map_err(|e| format!("системный прокси: {e}"))?;
        self.enabled.store(true, Ordering::Relaxed);
        notify();
        Ok(())
    }

    fn disable(&self) {
        if self.enabled.swap(false, Ordering::Relaxed)
            && let Ok(key) = settings()
        {
            let _ = key.set_value("ProxyEnable", &0u32);
            notify();
        }
    }
}

pub(super) fn clear(port: u16) {
    let Ok(key) = settings() else { return };
    let server: String = key.get_value("ProxyServer").unwrap_or_default();
    if server == format!("127.0.0.1:{port}") {
        let _ = key.set_value("ProxyEnable", &0u32);
        notify();
    }
}
