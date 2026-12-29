//! Модели состояния. Имена ключей и значения — ровно как в `toJson` Dart-версии:
//! обе версии приложения читают один и тот же `state.json`. Даты хранятся
//! строками, чтобы переживать чтение и запись без потерь.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeProtocol {
    #[default]
    Vless,
    Naive,
    Hysteria2,
}

/// В какой схеме записан `raw_outbound`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RawSchema {
    #[default]
    Singbox,
    Xray,
}

/// Движок, которым реально запускается нода.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeEngine {
    Singbox,
    Xray,
}

/// Выбор движка пользователем в настройках ноды.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineChoice {
    #[default]
    Auto,
    Singbox,
    Xray,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeConfig {
    pub name: String,
    pub protocol: NodeProtocol,
    pub host: String,
    pub port: u16,
    pub params: BTreeMap<String, String>,
    #[serde(default)]
    pub raw_outbound: Option<Map<String, Value>>,
    #[serde(default)]
    pub raw_schema: RawSchema,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubscriptionInfo {
    pub upload: Option<i64>,
    pub download: Option<i64>,
    pub total: Option<i64>,
    /// Миллисекунды с начала эпохи.
    pub expire: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionMeta {
    pub title: Option<String>,
    pub announce: Option<String>,
    pub web_page_url: Option<String>,
    pub support_url: Option<String>,
    pub update_interval_hours: Option<i64>,
}

/// Отсутствие ключа = state, записанный до появления поля: имя считаем ручным,
/// чтобы не перетереть то, что пользователь уже настроил.
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub url: String,
    pub nodes: Vec<NodeConfig>,
    pub selected_node_index: Option<usize>,
    #[serde(default)]
    pub last_refreshed_at: Option<String>,
    #[serde(default)]
    pub subscription_info: Option<SubscriptionInfo>,
    #[serde(default)]
    pub subscription_meta: Option<SubscriptionMeta>,
    #[serde(default = "yes")]
    pub name_is_custom: bool,
    #[serde(default)]
    pub engine_overrides: BTreeMap<String, EngineChoice>,
    #[serde(default)]
    pub refresh_interval_minutes_override: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutingRuleKind {
    Geo,
    Domain,
    Ip,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingRule {
    pub kind: RoutingRuleKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutingFinal {
    #[default]
    Proxy,
    Direct,
}

fn direct() -> RoutingFinal {
    RoutingFinal::Direct
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub is_built_in: bool,
    /// Исключения: эмитятся раньше `block_rules`.
    #[serde(default)]
    pub allow_rules: Vec<RoutingRule>,
    #[serde(default = "direct")]
    pub allow_action: RoutingFinal,
    #[serde(default)]
    pub direct_rules: Vec<RoutingRule>,
    #[serde(default)]
    pub proxy_rules: Vec<RoutingRule>,
    #[serde(default)]
    pub block_rules: Vec<RoutingRule>,
    #[serde(default)]
    pub final_action: RoutingFinal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TunnelMode {
    #[default]
    SystemProxy,
    Tun,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme_mode: AppThemeMode,
    pub local_port: u16,
    pub network_service: String,
    pub autostart: bool,
    pub tunnel_mode: TunnelMode,
    pub last_update_check_at: Option<String>,
    pub skipped_version: Option<String>,
    pub gstatic_ping_enabled: bool,
    pub gstatic_ping_interval_seconds: i64,
    pub gstatic_ping_url: String,
    pub language: String,
    pub toggle_hotkey: String,
}

const DEFAULT_PING_URL: &str = "https://www.gstatic.com/generate_204";

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_mode: AppThemeMode::System,
            local_port: 2080,
            network_service: "auto".into(),
            autostart: false,
            tunnel_mode: TunnelMode::SystemProxy,
            last_update_check_at: None,
            skipped_version: None,
            gstatic_ping_enabled: true,
            gstatic_ping_interval_seconds: 60,
            gstatic_ping_url: DEFAULT_PING_URL.into(),
            language: "system".into(),
            toggle_hotkey: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TunStack {
    #[default]
    Gvisor,
    System,
    Mixed,
}

/// Неизвестное имя откатывается на умолчание: state, записанный более новой
/// версией, не должен ронять старую.
impl<'de> Deserialize<'de> for TunStack {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "system" => Self::System,
            "mixed" => Self::Mixed,
            _ => Self::Gvisor,
        })
    }
}

/// То, что уходит в sing-box и Xray. Умолчания — в Dart-версии они же.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkSettings {
    pub ipv6_enabled: bool,
    pub tun_address_v4: String,
    pub tun_address_v6: String,
    pub tun_mtu: u32,
    pub tun_stack: TunStack,
    pub tun_strict_route: bool,
    pub tun_auto_route: bool,
    pub dns_hijack: bool,
    pub proxy_dns_server: String,
    pub direct_dns_server: String,
    pub tls_skip_cert_verify: bool,
    pub tls_fragment_enabled: bool,
    pub tls_record_fragment: bool,
    pub tls_fragment_fallback_delay: String,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            ipv6_enabled: false,
            tun_address_v4: "198.18.0.1/30".into(),
            tun_address_v6: "fdfe:dcba:9876::1/126".into(),
            tun_mtu: 4064,
            tun_stack: TunStack::Gvisor,
            tun_strict_route: false,
            tun_auto_route: true,
            dns_hijack: true,
            proxy_dns_server: "1.1.1.1".into(),
            direct_dns_server: "77.88.8.8".into(),
            tls_skip_cert_verify: false,
            tls_fragment_enabled: false,
            tls_record_fragment: false,
            tls_fragment_fallback_delay: "500ms".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoSelectSettings {
    pub enabled: bool,
    pub test_url: String,
    pub profile_ids: Vec<String>,
    pub health_check_interval_seconds: i64,
}

impl Default for AutoSelectSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            test_url: DEFAULT_PING_URL.into(),
            profile_ids: Vec::new(),
            health_check_interval_seconds: 60,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersistedState {
    pub profiles: Vec<Profile>,
    pub active_profile_id: Option<String>,
    pub settings: AppSettings,
    pub routing_profiles: Vec<RoutingProfile>,
    pub active_routing_profile_id: Option<String>,
    pub geo_updated_at: Option<String>,
    pub hwid: Option<String>,
    pub network_settings: NetworkSettings,
    pub auto_select: AutoSelectSettings,
}

/// Пустое значение, 'none' и перечисленные `empties` считаем отсутствием.
fn meaningful(value: Option<&str>, empties: &[&str]) -> Option<String> {
    let v = value?.trim().to_lowercase();
    (!v.is_empty() && v != "none" && !empties.contains(&v.as_str())).then_some(v)
}

impl NodeConfig {
    /// Ключ настроек, переживающих обновление подписки: имя не входит —
    /// провайдеры переименовывают ноды, а адрес остаётся.
    pub fn engine_key(&self) -> String {
        format!("{}|{}:{}", format!("{:?}", self.protocol).to_lowercase(), self.host, self.port)
    }

    fn raw(&self, path: &[&str]) -> Option<&Value> {
        let mut value = self.raw_outbound.as_ref()?.get(path[0])?;
        for key in &path[1..] {
            value = value.get(key)?;
        }
        Some(value)
    }

    fn raw_str(&self, path: &[&str]) -> Option<&str> {
        self.raw(path)?.as_str()
    }

    /// Транспорт в терминах Xray ('xhttp', 'ws', 'grpc'). `None` — голый TCP
    /// или поле не задано.
    pub fn transport(&self) -> Option<String> {
        let value = match (&self.raw_outbound, self.raw_schema) {
            (None, _) => self.params.get("type").map(String::as_str),
            (Some(_), RawSchema::Xray) => self.raw_str(&["streamSettings", "network"]),
            (Some(_), RawSchema::Singbox) => self.raw_str(&["transport", "type"]),
        };
        meaningful(value, &["tcp", "raw"])
    }

    /// Имя протокола для пользователя: в `protocol` всё неизвестное лежит как
    /// vless, потому что такие ноды собираются напрямую из `raw_outbound`.
    pub fn display_protocol(&self) -> String {
        let key = match self.raw_schema {
            RawSchema::Xray => "protocol",
            RawSchema::Singbox => "type",
        };
        let value = match self.raw_str(&[key]).filter(|v| !v.is_empty()) {
            Some(name) => name.to_lowercase(),
            None => format!("{:?}", self.protocol).to_lowercase(),
        };
        match value.as_str() {
            "hysteria" => "hysteria2".into(),
            "shadowsocks" => "ss".into(),
            _ => value,
        }
    }

    /// 'reality', 'tls' или ничего.
    pub fn security(&self) -> Option<String> {
        if self.raw_outbound.is_none() {
            return meaningful(self.params.get("security").map(String::as_str), &[]);
        }
        if self.raw_schema == RawSchema::Xray {
            return meaningful(self.raw_str(&["streamSettings", "security"]), &[]);
        }
        let on = |path: &[&str]| self.raw(path).and_then(Value::as_bool) == Some(true);
        if !on(&["tls", "enabled"]) {
            return None;
        }
        Some(if on(&["tls", "reality", "enabled"]) { "reality" } else { "tls" }.into())
    }
}
