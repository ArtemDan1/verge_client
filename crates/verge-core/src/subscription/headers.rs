use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::models::{SubscriptionInfo, SubscriptionMeta};

/// `subscription-userinfo`: `upload=..; download=..; total=..; expire=..`
/// (байты, expire — unix-секунды).
pub fn parse_userinfo(raw: &str) -> Option<SubscriptionInfo> {
    let map: BTreeMap<String, i64> = raw
        .split(';')
        .filter_map(|part| part.split_once('='))
        .filter_map(|(k, v)| Some((k.trim().to_lowercase(), v.trim().parse().ok()?)))
        .collect();
    if map.is_empty() {
        return None;
    }
    Some(SubscriptionInfo {
        upload: map.get("upload").copied(),
        download: map.get("download").copied(),
        total: map.get("total").copied(),
        expire: map.get("expire").filter(|&&v| v != 0).map(|v| v.saturating_mul(1000)),
    })
}

/// Панели шлют значения текстом или base64 (с префиксом `base64:` или без).
/// Битую кодировку берём как есть.
fn decode(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty() {
        return None;
    }
    let encoded = v.strip_prefix("base64:").map(str::trim).unwrap_or(v);
    let decoded = STANDARD
        .decode(encoded)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        // Управляющие символы означают случайное совпадение с алфавитом base64.
        .filter(|s| !s.is_empty() && !s.chars().any(|c| c < ' ' && c != '\n' && c != '\r'));
    Some(decoded.unwrap_or_else(|| v.to_string()))
}

pub fn parse_meta(headers: &BTreeMap<String, String>) -> Option<SubscriptionMeta> {
    let lower: BTreeMap<String, &String> = headers.iter().map(|(k, v)| (k.to_lowercase(), v)).collect();
    let value = |name: &str| lower.get(name).and_then(|v| decode(v));
    let meta = SubscriptionMeta {
        title: value("profile-title"),
        announce: value("announce"),
        web_page_url: value("profile-web-page-url"),
        support_url: value("support-url").or_else(|| value("support_url")),
        update_interval_hours: lower.get("profile-update-interval").and_then(|v| v.trim().parse().ok()),
    };
    (meta != SubscriptionMeta::default()).then_some(meta)
}
