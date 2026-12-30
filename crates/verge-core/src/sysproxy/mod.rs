//! Системный прокси ОС.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

use std::net::{Ipv4Addr, TcpStream};

/// Трейт нужен тестам: настройки машины они не меняют.
pub trait SystemProxy: Send + Sync {
    fn enable(&self, port: u16) -> Result<(), String>;
    /// Снимает только то, что сам включил.
    fn disable(&self);
    /// Сетевой сервис, на котором в TUN подменяется DNS; пусто — их нет.
    fn service(&self) -> String {
        String::new()
    }
}

#[cfg(any(target_os = "macos", windows))]
pub use platform::NativeProxy;

/// Снимает прокси, оставшийся от убитого приложения: он указывает на наш порт,
/// а там никого нет.
pub fn clear_orphaned(port: u16) {
    if TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
        return;
    }
    #[cfg(any(target_os = "macos", windows))]
    platform::clear(port);
}
