//! Конфиги движков. sing-box владеет входящим трафиком, DNS и роутингом; Xray
//! работает нижним звеном цепочки.

mod geo;
pub mod geo_update;
mod routing;
mod singbox;
mod xray;

pub use geo::install_geo_assets;
pub use routing::routing_presets;
pub use singbox::{BuildOptions, ClashApi, build_singbox, build_upstream};
pub use xray::build_xray;

use serde_json::Value;

use crate::models::{EngineChoice, NodeConfig, NodeEngine, NodeProtocol, RawSchema};

fn real_encryption(value: Option<&str>) -> bool {
    value.is_some_and(|v| !matches!(v.trim().to_lowercase().as_str(), "" | "none"))
}

/// Ноды, которые sing-box не умеет или не тянет: hysteria2, xhttp,
/// VLESS-шифрование, gRPC multiMode, finalmask. reality тут нет намеренно.
pub fn prefer_xray(node: &NodeConfig) -> bool {
    match node.protocol {
        NodeProtocol::Hysteria2 => true,
        NodeProtocol::Naive => false,
        NodeProtocol::Vless => node.transport().as_deref() == Some("xhttp") || needs_xray_only_feature(node),
    }
}

fn needs_xray_only_feature(node: &NodeConfig) -> bool {
    let Some(raw) = &node.raw_outbound else {
        return real_encryption(node.params.get("encryption").map(String::as_str))
            || (node.transport().as_deref() == Some("grpc")
                && node.params.get("mode").is_some_and(|m| m.eq_ignore_ascii_case("multi")));
    };
    if node.raw_schema != RawSchema::Xray {
        return false;
    }
    let stream = raw.get("streamSettings");
    let has_mask = stream.and_then(|s| s.get("finalmask")).is_some_and(|m| !m.is_null());
    let multi = stream.and_then(|s| s.pointer("/grpcSettings/multiMode")) == Some(&Value::Bool(true));
    let servers = raw.get("settings").and_then(|s| s.get("vnext")).and_then(Value::as_array);
    has_mask
        || multi
        || servers.into_iter().flatten().any(|server| {
            let users = server.get("users").and_then(Value::as_array);
            users.into_iter().flatten().any(|u| real_encryption(u["encryption"].as_str()))
        })
}

/// Ручной выбор движка всегда важнее автоматики.
pub fn resolve_engine(node: &NodeConfig, choice: EngineChoice) -> NodeEngine {
    match choice {
        EngineChoice::Singbox => NodeEngine::Singbox,
        EngineChoice::Xray => NodeEngine::Xray,
        EngineChoice::Auto if prefer_xray(node) => NodeEngine::Xray,
        EngineChoice::Auto => NodeEngine::Singbox,
    }
}
