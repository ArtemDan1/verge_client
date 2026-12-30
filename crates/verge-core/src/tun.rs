//! Привилегированный туннель глазами ядра. Трейт нужен тестам.

use std::sync::Mutex;

use verge_tunnel::client::{Client, Error};
pub use verge_tunnel::client::State;

use crate::message::Msg;

pub trait Tun: Send + Sync {
    /// Есть ли кому поднимать туннель.
    fn available(&self) -> bool;
    /// Физический интерфейс; спрашивать до `start`.
    fn interface(&self) -> Option<u32>;
    fn start(&self, service: &str, config: &str) -> Result<(), Msg>;
    fn stop(&self);
    /// Новые строки лога и состояние туннеля.
    fn poll(&self) -> (Vec<String>, State);
}

/// Демон macOS и служба Windows. Соединение живёт, пока поднят туннель.
#[derive(Default)]
pub struct NativeTun(Mutex<Option<Client>>);

fn message(error: Error) -> Msg {
    match error {
        Error::Unavailable | Error::Outdated => Msg::new("helperNotInstalled"),
        Error::Refused(reason) => Msg::new("rawError").arg("error", reason),
    }
}

impl Tun for NativeTun {
    fn available(&self) -> bool {
        Client::connect().is_ok()
    }

    fn interface(&self) -> Option<u32> {
        crate::netif::default_interface()
    }

    fn start(&self, service: &str, config: &str) -> Result<(), Msg> {
        let mut client = Client::connect().map_err(message)?;
        client.start(service, config).map_err(message)?;
        *self.0.lock().unwrap() = Some(client);
        Ok(())
    }

    fn stop(&self) {
        if let Some(mut client) = self.0.lock().unwrap().take() {
            // Не ответил — обрыв соединения погасит туннель сам.
            let _ = client.stop();
        }
    }

    fn poll(&self) -> (Vec<String>, State) {
        let mut guard = self.0.lock().unwrap();
        let Some(client) = guard.as_mut() else { return (Vec::new(), State::Stopped(String::new())) };
        let logs = client.logs().unwrap_or_default();
        let state = client.status().unwrap_or_else(|_| State::Stopped(String::new()));
        (logs, state)
    }
}
