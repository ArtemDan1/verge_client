//! Правка ноды как JSON outbound'а: у каждого протокола свой набор полей, и
//! формы по ним дороже, чем прямое редактирование конфига.

use serde_json::{Map, Value, json};

use crate::message::Msg;
use crate::models::{NodeConfig, NodeProtocol, RawSchema};

/// У нод из share-ссылок outbound'а нет, только `params` — для них он
/// синтезируется, чтобы редактор был доступен для любой ноды.
fn synthesize(node: &NodeConfig) -> Value {
    let param = |key: &str| node.params.get(key).cloned();
    let or_empty = |key: &str| param(key).unwrap_or_default();
    let sni = param("sni").unwrap_or_else(|| node.host.clone());
    match node.protocol {
        NodeProtocol::Vless => {
            let mut tls = json!({"enabled": true, "server_name": sni});
            if let Some(fp) = param("fp") {
                tls["utls"] = json!({"enabled": true, "fingerprint": fp});
            }
            if or_empty("security") == "reality" {
                tls["reality"] = json!({"enabled": true, "public_key": or_empty("pbk"), "short_id": or_empty("sid")});
            }
            let mut out = json!({"type": "vless", "server": node.host, "server_port": node.port, "uuid": or_empty("uuid"), "tls": tls});
            if !or_empty("flow").is_empty() {
                out["flow"] = or_empty("flow").into();
            }
            out
        }
        NodeProtocol::Naive => json!({"type": "naive", "server": node.host, "server_port": node.port,
            "username": or_empty("username"), "password": or_empty("password"),
            "tls": {"enabled": true, "server_name": node.host}}),
        NodeProtocol::Hysteria2 => json!({"type": "hysteria2", "server": node.host, "server_port": node.port,
            "password": or_empty("password"), "tls": {"enabled": true, "server_name": sni}}),
    }
}

pub fn node_to_editable_json(node: &NodeConfig) -> String {
    let outbound = match &node.raw_outbound {
        Some(raw) => Value::Object(raw.clone()),
        None => synthesize(node),
    };
    serde_json::to_string_pretty(&outbound).unwrap_or_default()
}

/// Адрес нужен только для подписи в списке: маршрутизацию делает сам outbound.
/// Поэтому не найденный адрес — не ошибка, а причина оставить прежний.
fn address(out: &Map<String, Value>, schema: RawSchema) -> (Option<&str>, Option<u16>) {
    let port = |v: Option<&Value>| u16::try_from(v?.as_f64()? as i64).ok();
    if schema == RawSchema::Singbox {
        return (out.get("server").and_then(Value::as_str), port(out.get("server_port")));
    }
    let settings = out.get("settings");
    // hysteria2 и подобные держат адрес прямо в settings.
    let endpoint = ["vnext", "servers"]
        .iter()
        .find_map(|key| settings?.get(key)?.get(0))
        .or(settings);
    let field = |key: &str| endpoint.and_then(|e| e.get(key));
    (field("address").and_then(Value::as_str), port(field("port")))
}

/// Собирает ноду из отредактированного JSON: источником истины становится
/// outbound, `params` остаются как были.
pub fn node_from_json(node: &NodeConfig, name: &str, text: &str) -> Result<NodeConfig, Msg> {
    let value: Value = serde_json::from_str(text).map_err(|e| Msg::new("invalidJson").arg("message", e))?;
    let Value::Object(out) = value else {
        return Err(Msg::new("expectedOutboundObject"));
    };
    let (host, port) = address(&out, node.raw_schema);
    let name = name.trim();
    Ok(NodeConfig {
        name: if name.is_empty() { node.name.clone() } else { name.to_string() },
        host: host.map_or_else(|| node.host.clone(), str::to_string),
        port: port.unwrap_or(node.port),
        raw_outbound: Some(out),
        ..node.clone()
    })
}
