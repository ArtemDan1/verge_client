use serde_json::{Value, json};

use crate::models::{NetworkSettings, NodeConfig, NodeProtocol, RawSchema};

/// Конфиг Xray: socks-inbound на loopback и один outbound. Роутинга и DNS тут
/// нет — ими владеет sing-box. `None` — из ноды Xray-outbound не собрать.
pub fn build_xray(node: &NodeConfig, socks_port: u16, network: &NetworkSettings) -> Option<Value> {
    Some(json!({
        "log": {"loglevel": "warning"},
        "inbounds": [{"listen": "127.0.0.1", "port": socks_port, "protocol": "socks",
            "tag": "socks-in",
            // Без UDP ASSOCIATE цепочка для hysteria2 мертва.
            "settings": {"auth": "noauth", "udp": true}}],
        "outbounds": [outbound(node, network)?],
    }))
}

fn outbound(node: &NodeConfig, network: &NetworkSettings) -> Option<Value> {
    if let Some(raw) = &node.raw_outbound {
        // Обратной конвертации из схемы sing-box нет.
        if node.raw_schema != RawSchema::Xray {
            return None;
        }
        let mut out = Value::Object(raw.clone());
        out["tag"] = json!("proxy");
        if network.tls_skip_cert_verify
            && let Some(tls) = out.pointer_mut("/streamSettings/tlsSettings").and_then(Value::as_object_mut)
        {
            tls.insert("allowInsecure".into(), json!(true));
        }
        return Some(out);
    }
    let param = |key: &str| node.params.get(key).map(String::as_str);
    let filled = |key: &str| param(key).filter(|v| !v.is_empty());
    let (host, port) = (node.host.as_str(), node.port);
    let tls = || {
        let mut tls = json!({"serverName": param("sni").unwrap_or(host)});
        if let Some(fp) = filled("fp") {
            tls["fingerprint"] = json!(fp);
        }
        if param("insecure") == Some("1") || param("allowInsecure") == Some("1") || network.tls_skip_cert_verify {
            tls["allowInsecure"] = json!(true);
        }
        tls
    };
    match node.protocol {
        // В Xray такого протокола нет.
        NodeProtocol::Naive => None,
        NodeProtocol::Hysteria2 => {
            let mut tls = tls();
            // Без alpn h3 сервер рвёт хендшейк.
            tls["alpn"] = json!(["h3"]);
            Some(json!({"protocol": "hysteria", "tag": "proxy",
                "settings": {"address": host, "port": port, "version": 2},
                "streamSettings": {"network": "hysteria", "security": "tls",
                    "hysteriaSettings": {"version": 2, "auth": param("password").unwrap_or("")},
                    "tlsSettings": tls}}))
        }
        NodeProtocol::Vless => {
            let mut user = json!({"id": param("uuid").unwrap_or(""), "encryption": "none"});
            if let Some(flow) = filled("flow") {
                user["flow"] = json!(flow);
            }
            let transport = node.transport();
            let mut stream = json!({"network": transport.as_deref().unwrap_or("tcp")});
            if param("security") == Some("reality") {
                let mut reality = json!({"serverName": param("sni").unwrap_or(host),
                    "publicKey": param("pbk").unwrap_or(""), "shortId": param("sid").unwrap_or("")});
                if let Some(fp) = filled("fp") {
                    reality["fingerprint"] = json!(fp);
                }
                stream["security"] = json!("reality");
                stream["realitySettings"] = reality;
            } else {
                stream["security"] = json!("tls");
                stream["tlsSettings"] = tls();
            }
            if transport.as_deref() == Some("xhttp") {
                let mut xhttp = json!({"path": param("path").unwrap_or("/")});
                for key in ["mode", "host"] {
                    if let Some(value) = filled(key) {
                        xhttp[key] = json!(value);
                    }
                }
                stream["xhttpSettings"] = xhttp;
            }
            Some(json!({"protocol": "vless", "tag": "proxy",
                "settings": {"vnext": [{"address": host, "port": port, "users": [user]}]},
                "streamSettings": stream}))
        }
    }
}
