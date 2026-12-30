//! Описание устройства для панелей подписок: по заголовкам x-hwid и x-device-*
//! они отдают настоящий конфиг и показывают устройство в списке.

use std::process::Command;

use serde_json::Value;

use crate::models::PersistedState;

#[derive(Debug, Clone, Default)]
pub struct DeviceIdentity {
    pub hwid: String,
    pub os: String,
    pub os_version: String,
    pub model: String,
}

/// В заголовке допустим только печатный ASCII; длину режем.
fn clean(s: &str) -> String {
    let ascii: String = s.chars().filter(|c| (' '..='~').contains(c)).collect();
    ascii.trim().chars().take(64).collect::<String>().trim().to_string()
}

impl DeviceIdentity {
    pub(super) fn headers(&self) -> Vec<(&'static str, String)> {
        [
            ("x-hwid", &self.hwid),
            ("x-device-os", &self.os),
            ("x-ver-os", &self.os_version),
            ("x-device-model", &self.model),
        ]
        .into_iter()
        .map(|(name, value)| (name, clean(value)))
        .filter(|(_, value)| !value.is_empty())
        .collect()
    }

    /// Опрос железа. Любой сбой оставляет поле пустым. Блокирующий и небыстрый
    /// (system_profiler) — звать один раз и не из UI-потока.
    pub fn detect(hwid: String) -> Self {
        let (os, os_version, model) = if cfg!(target_os = "macos") {
            let version = output("/usr/bin/sw_vers", &["-productVersion"]);
            let hardware = output("/usr/sbin/system_profiler", &["SPHardwareDataType", "-json"]);
            ("macOS", parse_os_version(&version), parse_mac_model(&hardware))
        } else if cfg!(windows) {
            let version = output("cmd", &["/c", "ver"]);
            let bios = |name: &str| {
                let out = output("reg", &["query", r"HKLM\HARDWARE\DESCRIPTION\System\BIOS", "/v", name]);
                out.split_once("REG_SZ").map(|(_, v)| v.trim().to_string()).unwrap_or_default()
            };
            let model = windows_model(&bios("SystemManufacturer"), &bios("SystemProductName"));
            // `ver` отдаёт четвёртое число (ревизию), панели оно ни к чему.
            let version = parse_os_version(&version).split('.').take(3).collect::<Vec<_>>().join(".");
            ("Windows", version, model)
        } else {
            (std::env::consts::OS, String::new(), String::new())
        };
        Self { hwid, os: os.into(), os_version, model }
    }
}

pub(crate) fn output(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> String {
    let mut command = Command::new(program);
    command.args(args);
    // Иначе у окна приложения на миг всплывает консоль.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    command
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// «Version 15.6 (Build 24G84)» → «15.6»; «… 10.0 (Build 26100)» → «10.0.26100».
pub fn parse_os_version(raw: &str) -> String {
    let Some(base) = raw
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .map(|s| s.trim_matches('.'))
        .find(|s| s.contains('.'))
    else {
        return String::new();
    };
    let build = raw
        .split_once("Build ")
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(build, _)| build)
        .filter(|b| !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()));
    match build {
        Some(build) => format!("{base}.{build}"),
        None => base.to_string(),
    }
}

/// «MacBook Air (MacBookAir10,1)» из `system_profiler SPHardwareDataType -json`.
pub fn parse_mac_model(json: &str) -> String {
    let parsed: Value = serde_json::from_str(json).unwrap_or_default();
    let hardware = &parsed["SPHardwareDataType"][0];
    let text = |key: &str| hardware[key].as_str().unwrap_or("").trim().to_string();
    let (name, id) = (text("machine_name"), text("machine_model"));
    match (name.is_empty(), id.is_empty()) {
        (true, _) => id,
        (false, true) => name,
        (false, false) => format!("{name} ({id})"),
    }
}

/// Производитель и модель из BIOS-ветки реестра без OEM-заглушек.
pub fn windows_model(manufacturer: &str, product: &str) -> String {
    const JUNK: [&str; 6] = [
        "to be filled by o.e.m.",
        "system product name",
        "system manufacturer",
        "default string",
        "not applicable",
        "none",
    ];
    [manufacturer.trim(), product.trim()]
        .into_iter()
        .filter(|s| !s.is_empty() && !JUNK.contains(&s.to_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Стабильный идентификатор установки; создаётся один раз и живёт в state.
pub fn resolve_hwid(state: &mut PersistedState) -> String {
    match &state.hwid {
        Some(hwid) if !hwid.is_empty() => hwid.clone(),
        _ => {
            let hwid = uuid::Uuid::new_v4().to_string();
            state.hwid = Some(hwid.clone());
            hwid
        }
    }
}
