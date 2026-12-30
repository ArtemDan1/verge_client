use base64::{Engine, engine::general_purpose::STANDARD};
use percent_encoding::percent_decode_str;
use serde_json::{Map, Value};

use super::SubscriptionError;
use crate::message::Msg;
use crate::models::{NodeConfig, NodeProtocol, RawSchema};

fn decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Одна share-ссылка; `None` для неизвестной схемы или нечитаемой ссылки.
pub fn parse_share_link(raw: &str) -> Option<NodeConfig> {
    let link = raw.trim();
    let (protocol, url) = if link.starts_with("vless://") {
        (NodeProtocol::Vless, link.to_string())
    } else if let Some(rest) = link.strip_prefix("naive+https://") {
        (NodeProtocol::Naive, format!("https://{rest}"))
    } else {
        let rest = link.strip_prefix("hysteria2://").or_else(|| link.strip_prefix("hy2://"))?;
        (NodeProtocol::Hysteria2, format!("https://{rest}"))
    };
    let url = url::Url::parse(&url).ok()?;
    let host = url.host_str()?.trim_start_matches('[').trim_end_matches(']').to_string();
    let userinfo = match url.password() {
        Some(password) => format!("{}:{password}", url.username()),
        None => url.username().to_string(),
    };

    let mut params = std::collections::BTreeMap::new();
    let port = match protocol {
        NodeProtocol::Vless => {
            params.insert("uuid".into(), userinfo);
            url.port().unwrap_or(0)
        }
        NodeProtocol::Naive => {
            params.insert("username".into(), decode(url.username()));
            params.insert("password".into(), decode(url.password().unwrap_or("")));
            url.port().unwrap_or(443)
        }
        NodeProtocol::Hysteria2 => {
            params.insert("password".into(), decode(&userinfo));
            url.port().unwrap_or(443)
        }
    };
    if protocol != NodeProtocol::Naive {
        params.extend(url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())));
    }
    let name = match url.fragment() {
        Some(f) if !f.is_empty() => decode(f),
        _ => host.clone(),
    };
    Some(NodeConfig { name, protocol, host, port, params, raw_outbound: None, raw_schema: RawSchema::Singbox })
}

/// Всё тело подписки может быть в base64.
fn maybe_base64(body: &str) -> String {
    if body.contains("://") {
        return body.to_string();
    }
    let mut normalized = body.replace('-', "+").replace('_', "/");
    while normalized.len() % 4 != 0 {
        normalized.push('=');
    }
    STANDARD
        .decode(normalized)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_else(|| body.to_string())
}

pub fn parse_subscription(body: &str) -> Result<Vec<NodeConfig>, SubscriptionError> {
    let decoded = maybe_base64(body.trim());
    let decoded = decoded.trim();
    let nodes = match decoded.chars().next() {
        Some('{') => parse_singbox(decoded)?,
        Some('[') => parse_xray(decoded),
        _ => decoded.lines().filter_map(parse_share_link).collect(),
    };
    if nodes.is_empty() {
        return Err(SubscriptionError(Msg::new("subscriptionNoValidNodes")));
    }
    // Панели с HWID-привязкой без принятого x-hwid отдают заглушки с адресом
    // 0.0.0.0 и объяснением в имени.
    if nodes.iter().all(|n| n.host == "0.0.0.0") {
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).filter(|n| !n.is_empty()).collect();
        return Err(SubscriptionError(if names.is_empty() {
            Msg::new("subscriptionStubNodes")
        } else {
            // Объяснение панели в именах нод.
            Msg::new("rawError").arg("error", names.join("; "))
        }));
    }
    Ok(nodes)
}

fn port(value: Option<&Value>) -> Option<u16> {
    u16::try_from(value?.as_f64()? as i64).ok()
}

fn node(name: &str, protocol: &str, host: &str, port: u16, raw: Map<String, Value>, schema: RawSchema) -> NodeConfig {
    NodeConfig {
        name: if name.is_empty() { host } else { name }.to_string(),
        protocol: match protocol {
            "naive" => NodeProtocol::Naive,
            "hysteria2" => NodeProtocol::Hysteria2,
            "hysteria" if schema == RawSchema::Xray => NodeProtocol::Hysteria2,
            _ => NodeProtocol::Vless,
        },
        host: host.to_string(),
        port,
        params: Default::default(),
        raw_outbound: Some(raw),
        raw_schema: schema,
    }
}

/// Ноды из готового sing-box конфига (его `outbounds`).
fn parse_singbox(text: &str) -> Result<Vec<NodeConfig>, SubscriptionError> {
    let config: Map<String, Value> =
        serde_json::from_str(text).map_err(|_| SubscriptionError(Msg::new("invalidJsonConfig")))?;
    let outbounds = config.get("outbounds").and_then(Value::as_array);
    Ok(outbounds
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|o| {
            let kind = o.get("type").and_then(Value::as_str).unwrap_or("");
            !["direct", "block", "dns", "selector", "urltest"].contains(&kind)
        })
        .filter_map(|o| {
            let server = o.get("server")?.as_str()?;
            let text = |key: &str| o.get(key).and_then(Value::as_str).unwrap_or("");
            let port = port(o.get("server_port")).unwrap_or(443);
            Some(node(text("tag"), text("type"), server, port, o.clone(), RawSchema::Singbox))
        })
        .collect())
}

/// Xray-подписка: массив полных конфигов, у каждого `remarks` и outbound `proxy`.
fn parse_xray(text: &str) -> Vec<NodeConfig> {
    let Ok(Value::Array(entries)) = serde_json::from_str(text) else {
        return Vec::new();
    };
    entries.iter().filter_map(xray_node).collect()
}

fn xray_node(entry: &Value) -> Option<NodeConfig> {
    let proxy = entry.get("outbounds")?.as_array()?.iter().find(|o| o["tag"] == "proxy")?.as_object()?;
    let protocol = proxy.get("protocol")?.as_str()?;
    let settings = proxy.get("settings")?;
    // Адрес сервера лежит в разных местах в зависимости от протокола.
    let endpoint = match protocol {
        "hysteria" | "hysteria2" => settings,
        "vless" | "vmess" => settings.get("vnext")?.get(0)?,
        "trojan" | "shadowsocks" => settings.get("servers")?.get(0)?,
        _ => return None,
    };
    let host = endpoint.get("address")?.as_str()?;
    let port = port(endpoint.get("port"))?;
    let name = entry.get("remarks").and_then(Value::as_str).unwrap_or("").trim();
    Some(node(name, protocol, host, port, proxy.clone(), RawSchema::Xray))
}
