//! Прокси задаётся на сетевой сервис через `networksetup`.

use std::process::Command;
use std::sync::Mutex;

use super::SystemProxy;

pub struct NativeProxy {
    /// Имя сервиса из настроек или `auto`.
    setting: String,
    enabled: Mutex<Option<String>>,
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        Err(format!("{program}: {}", text.trim()))
    }
}

fn setup(args: &[&str]) -> Result<String, String> {
    run("/usr/sbin/networksetup", args)
}

fn services() -> Vec<String> {
    setup(&["-listallnetworkservices"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty() && !l.contains("denotes that"))
        .map(str::to_string)
        .collect()
}

/// Сервис, обслуживающий маршрут по умолчанию.
fn default_service() -> Option<String> {
    let route = run("/sbin/route", &["-n", "get", "default"]).ok()?;
    let interface = route.lines().find(|l| l.contains("interface:"))?.split(':').nth(1)?.trim();
    let order = setup(&["-listnetworkserviceorder"]).ok()?;
    service_for_device(&order, interface)
}

/// Блоки вида `(1) Wi-Fi` / `(Hardware Port: Wi-Fi, Device: en0)`.
fn service_for_device(order: &str, device: &str) -> Option<String> {
    let lines: Vec<&str> = order.lines().collect();
    let marker = format!("Device: {device})");
    let index = lines.iter().position(|l| l.contains(&marker))?;
    let name = lines[index.checked_sub(1)?].split_once(") ")?.1;
    Some(name.trim().to_string())
}

impl NativeProxy {
    pub fn new(setting: &str) -> Self {
        Self { setting: setting.to_string(), enabled: Mutex::new(None) }
    }

    fn chosen_service(&self) -> String {
        if self.setting != "auto" {
            return self.setting.clone();
        }
        default_service().unwrap_or_else(|| {
            let all = services();
            let wifi = all.iter().find(|s| *s == "Wi-Fi");
            let first = all.iter().find(|s| !s.starts_with('*'));
            wifi.or(first).cloned().unwrap_or_else(|| "Wi-Fi".into())
        })
    }
}

impl SystemProxy for NativeProxy {
    fn service(&self) -> String {
        self.chosen_service()
    }

    fn enable(&self, port: u16) -> Result<(), String> {
        let service = self.chosen_service();
        let port = port.to_string();
        // Запоминаем сразу: часть настроек могла примениться до ошибки.
        *self.enabled.lock().unwrap() = Some(service.clone());
        setup(&["-setwebproxy", &service, "127.0.0.1", &port])?;
        setup(&["-setsecurewebproxy", &service, "127.0.0.1", &port])?;
        setup(&["-setwebproxystate", &service, "on"])?;
        setup(&["-setsecurewebproxystate", &service, "on"])?;
        Ok(())
    }

    fn disable(&self) {
        if let Some(service) = self.enabled.lock().unwrap().take() {
            off(&service);
        }
    }
}

fn off(service: &str) {
    let _ = setup(&["-setwebproxystate", service, "off"]);
    let _ = setup(&["-setsecurewebproxystate", service, "off"]);
}

/// Указывает ли вывод `-getwebproxy` на наш локальный порт.
fn points_to(output: &str, port: u16) -> bool {
    let has = |line: &str| output.lines().any(|l| l.trim() == line);
    has("Enabled: Yes") && has("Server: 127.0.0.1") && has(&format!("Port: {port}"))
}

pub(super) fn clear(port: u16) {
    for service in services() {
        let ours = ["-getwebproxy", "-getsecurewebproxy"]
            .iter()
            .any(|get| setup(&[get, &service]).is_ok_and(|out| points_to(&out, port)));
        if ours {
            off(&service);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_our_proxy_only() {
        let ours = "Enabled: Yes\nServer: 127.0.0.1\nPort: 2080\nAuthenticated Proxy Enabled: 0\n";
        assert!(points_to(ours, 2080));
        assert!(!points_to(ours, 20));
        assert!(!points_to("Enabled: No\nServer: 127.0.0.1\nPort: 2080\n", 2080));
        assert!(!points_to("Enabled: Yes\nServer: 10.0.0.1\nPort: 2080\n", 2080));
    }

    #[test]
    fn finds_service_by_device() {
        let order = "(1) USB LAN\n(Hardware Port: USB, Device: en10)\n\n(2) Wi-Fi\n(Hardware Port: Wi-Fi, Device: en1)\n";
        assert_eq!(service_for_device(order, "en1").as_deref(), Some("Wi-Fi"));
        assert_eq!(service_for_device(order, "utun3"), None);
    }
}
