//! Живые соединения из Clash API.

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Куда ушло соединение — по цепочке аутбаундов, а не по тексту правила:
/// правило может быть общим (rule_set), а тег аутбаунда всегда конкретный.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutboundKind {
    Direct,
    Proxy,
    Block,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    pub id: String,
    /// Миллисекунды с начала эпохи.
    pub start: i64,
    pub upload: u64,
    pub download: u64,
    pub network: String,
    pub sniffed_type: String,
    pub host: String,
    pub destination_ip: String,
    pub destination_port: u64,
    pub source_port: u64,
    pub process_path: String,
    pub rule: String,
    pub rule_payload: String,
    /// Домен есть не всегда — тогда IP.
    pub title: String,
    pub source: String,
    /// Имя исполняемого файла; `None`, когда sing-box не определил процесс.
    pub app_name: Option<String>,
    /// Аутбаунды в порядке прохождения.
    pub chain_label: String,
    pub outbound_kind: OutboundKind,
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Clash API отдаёт порты строками.
fn number(value: &Value) -> u64 {
    value.as_u64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(0)
}

fn kind_of(tag: &str) -> OutboundKind {
    match tag.to_lowercase().as_str() {
        "direct" => OutboundKind::Direct,
        "block" | "reject" => OutboundKind::Block,
        _ => OutboundKind::Proxy,
    }
}

fn connection(json: &Value) -> ConnectionInfo {
    let meta = &json["metadata"];
    let start = OffsetDateTime::parse(&text(&json["start"]), &Rfc3339).unwrap_or_else(|_| OffsetDateTime::now_utc());
    let chains: Vec<String> = json["chains"].as_array().into_iter().flatten().map(text).collect();
    let host = text(&meta["host"]);
    let destination_ip = text(&meta["destinationIP"]);
    let destination_port = number(&meta["destinationPort"]);
    let source_port = number(&meta["sourcePort"]);
    let process_path = text(&meta["processPath"]);
    let rule = text(&json["rule"]);
    ConnectionInfo {
        id: text(&json["id"]),
        start: (start.unix_timestamp_nanos() / 1_000_000) as i64,
        upload: number(&json["upload"]),
        download: number(&json["download"]),
        network: text(&meta["network"]),
        sniffed_type: text(&meta["type"]),
        title: format!("{}:{destination_port}", if host.is_empty() { &destination_ip } else { &host }),
        source: format!("{}:{source_port}", text(&meta["sourceIP"])),
        app_name: process_path.split(['/', '\\']).filter(|s| !s.is_empty()).next_back().map(str::to_string),
        // Clash отдаёт chains от последнего аутбаунда к первому.
        chain_label: chains.iter().rev().cloned().collect::<Vec<_>>().join(" → "),
        outbound_kind: kind_of(chains.first().unwrap_or(&rule)),
        host,
        destination_ip,
        destination_port,
        source_port,
        process_path,
        rule_payload: text(&json["rulePayload"]),
        rule,
    }
}

pub fn parse_connections(snapshot: &Value) -> Vec<ConnectionInfo> {
    snapshot["connections"].as_array().into_iter().flatten().map(connection).collect()
}
