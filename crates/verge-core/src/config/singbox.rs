use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::routing::{self, Fragment};
use crate::models::{NetworkSettings, NodeConfig, NodeProtocol, RawSchema, RoutingProfile, TunnelMode};

/// Порт и секрет локального Clash API.
#[derive(Debug, Clone)]
pub struct ClashApi {
    pub port: u16,
    pub secret: String,
}

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub local_port: u16,
    pub mode: TunnelMode,
    pub server_ip: Option<String>,
    pub routing: Option<RoutingProfile>,
    pub network: NetworkSettings,
    /// Папка с .srs; без неё наборы качаются из сети.
    pub geo_asset_dir: Option<PathBuf>,
    pub clash_api: Option<ClashApi>,
    /// Задан — sing-box заворачивает весь трафик в локальный Xray.
    pub xray_socks_port: Option<u16>,
    /// TUN: ещё процессы, чей трафик идёт мимо туннеля.
    pub extra_bypass: Vec<String>,
    /// TUN: домены серверов. Резолвятся напрямую, иначе при смене ноды запрос
    /// ушёл бы в прокси, который как раз перезапускается.
    pub direct_hosts: Vec<String>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            local_port: 2080,
            mode: TunnelMode::SystemProxy,
            server_ip: None,
            routing: None,
            network: NetworkSettings::default(),
            geo_asset_dir: None,
            clash_api: None,
            xray_socks_port: None,
            extra_bypass: Vec::new(),
            direct_hosts: Vec::new(),
        }
    }
}

pub fn build_singbox(node: &NodeConfig, o: &BuildOptions) -> Value {
    let network = &o.network;
    let tun = o.mode == TunnelMode::Tun;
    // В TUN bypass-правила нужны всегда: без них петля sing-box → Xray → sing-box.
    let profile = o.routing.clone().or_else(|| tun.then(RoutingProfile::default));
    let frag = profile.map_or_else(Fragment::default, |p| {
        routing::build(&p, o.server_ip.as_deref(), tun.then_some(&o.extra_bypass), o.geo_asset_dir.as_deref())
    });

    // Без этого запрос к direct-dns ушёл бы через ещё не поднятый прокси.
    let direct_dns_rule = json!({"ip_cidr": [format!("{}/32", network.direct_dns_server)], "outbound": "direct"});
    let mut rules = Vec::new();
    let inbound = if tun {
        if network.dns_hijack {
            rules.push(json!({"action": "hijack-dns", "port": 53}));
        }
        // Оба reject — до sniff: иначе соединение держится до ClientHello и
        // браузер не откатывается на IPv4/TCP.
        if !network.ipv6_enabled {
            rules.push(json!({"ip_version": 6, "action": "reject"}));
        }
        // naive не переносит UDP — режем QUIC.
        if node.protocol == NodeProtocol::Naive {
            rules.push(json!({"network": "udp", "port": 443, "action": "reject"}));
        }
        // Только веб-порты: в server-first протоколах (SSH, MySQL) sniff виснет.
        rules.push(json!({"port": [80, 443], "action": "sniff"}));
        json!({"type": "tun", "tag": "tun-in",
            "address": [network.tun_address_v4, network.tun_address_v6],
            "auto_route": network.tun_auto_route, "strict_route": network.tun_strict_route,
            "mtu": network.tun_mtu, "stack": network.tun_stack})
    } else {
        json!({"type": "mixed", "tag": "mixed-in", "listen": "127.0.0.1", "listen_port": o.local_port})
    };
    rules.push(direct_dns_rule);
    rules.extend(frag.rules);

    let mut route = json!({"rules": rules, "final": frag.final_tag, "default_domain_resolver": "proxy-dns"});
    if tun {
        route["auto_detect_interface"] = json!(true);
    }

    // Новый формат DNS sing-box 1.12+: по умолчанию резолв через прокси, иначе
    // провайдерский DNS отравляет заблокированные домены.
    let mut dns = json!({
        "servers": [
            {"type": "https", "tag": "proxy-dns", "server": network.proxy_dns_server,
             "detour": "proxy", "domain_resolver": "direct-dns"},
            // Без detour: в sing-box 1.13 detour на пустой direct — FATAL.
            {"type": "https", "tag": "direct-dns", "server": network.direct_dns_server,
             "tls": {"server_name": "common.dot.dns.yandex.net"}},
        ],
        "final": "proxy-dns",
        "strategy": if network.ipv6_enabled { "prefer_ipv4" } else { "ipv4_only" },
    });
    let mut dns_rules = frag.dns_rules;
    if tun && !o.direct_hosts.is_empty() {
        dns_rules.insert(0, json!({"domain": o.direct_hosts, "server": "direct-dns"}));
    }
    if !dns_rules.is_empty() {
        dns["rules"] = json!(dns_rules);
    }

    let mut experimental = Map::new();
    if !frag.rule_sets.is_empty() {
        route["rule_set"] = json!(frag.rule_sets);
        // Разные файлы: proxy- и TUN-процесс могут работать одновременно, а на
        // кэш берётся эксклюзивная блокировка. Путь абсолютный: cwd бывает "/".
        let file = if tun { "cache-tun.db" } else { "cache.db" };
        let path = match &o.geo_asset_dir {
            Some(dir) => format!("{}/{file}", dir.display()),
            None => file.into(),
        };
        experimental.insert("cache_file".into(), json!({"enabled": true, "path": path}));
    }
    if let Some(api) = &o.clash_api {
        experimental.insert(
            "clash_api".into(),
            json!({"external_controller": format!("127.0.0.1:{}", api.port), "secret": api.secret}),
        );
        // Чтобы Clash API отдавал имя приложения соединения.
        route["find_process"] = json!(true);
    }

    let mut config = json!({
        "log": {"level": "info", "timestamp": true},
        "dns": dns,
        "inbounds": [inbound],
        "outbounds": [proxy_outbound(node, o), {"type": "direct", "tag": "direct"}],
        "route": route,
    });
    if !experimental.is_empty() {
        config["experimental"] = Value::Object(experimental);
    }
    config
}

/// Непривилегированный sing-box под туннелем: принимает от него socks и держит
/// соединение с сервером. Его можно перезапустить, не роняя туннель.
pub fn build_upstream(node: &NodeConfig, port: u16, network: &NetworkSettings) -> Value {
    let o = BuildOptions { network: network.clone(), ..Default::default() };
    let mut rules = Vec::new();
    // naive не переносит UDP — режем QUIC и здесь: нода могла смениться под
    // туннелем, собранным для другой.
    if node.protocol == NodeProtocol::Naive {
        rules.push(json!({"network": "udp", "port": 443, "action": "reject"}));
    }
    json!({
        "log": {"level": "info", "timestamp": true},
        "dns": {"servers": [{"type": "https", "tag": "direct-dns", "server": network.direct_dns_server,
            "tls": {"server_name": "common.dot.dns.yandex.net"}}]},
        "inbounds": [{"type": "mixed", "tag": "mixed-in", "listen": "127.0.0.1", "listen_port": port}],
        "outbounds": [proxy_outbound(node, &o), {"type": "direct", "tag": "direct"}],
        "route": {"rules": rules, "final": "proxy", "default_domain_resolver": "direct-dns"},
    })
}

fn proxy_outbound(node: &NodeConfig, o: &BuildOptions) -> Value {
    if let Some(port) = o.xray_socks_port {
        // udp_over_tcp выключен: hysteria2 поверх QUIC не пакуем в TCP.
        return json!({"type": "socks", "tag": "proxy", "server": "127.0.0.1",
            "server_port": port, "version": "5", "udp_over_tcp": false});
    }
    let mut out = match (&node.raw_outbound, node.raw_schema) {
        (None, _) => from_params(node),
        // Неподдержанный sing-box'ом протокол собираем из params.
        (Some(raw), RawSchema::Xray) => from_xray(raw).unwrap_or_else(|| from_params(node)),
        (Some(raw), RawSchema::Singbox) => Value::Object(raw.clone()),
    };
    // Адрес прокси резолвим напрямую — иначе bootstrap-петля.
    out["domain_resolver"] = json!("direct-dns");
    let naive = out["type"] == "naive";
    let network = &o.network;
    if let Some(tls) = out.get_mut("tls").and_then(Value::as_object_mut) {
        if naive {
            // TLS у naive делает Chromium: с этими ключами sing-box падает.
            for key in ["insecure", "fragment", "fragment_fallback_delay", "record_fragment"] {
                tls.remove(key);
            }
        } else {
            if network.tls_skip_cert_verify {
                tls.insert("insecure".into(), json!(true));
            }
            // Ставим и снимаем: в raw может лежать значение из подписки.
            if network.tls_fragment_enabled {
                tls.insert("fragment".into(), json!(true));
                tls.insert("fragment_fallback_delay".into(), json!(network.tls_fragment_fallback_delay));
            } else {
                tls.remove("fragment");
                tls.remove("fragment_fallback_delay");
            }
            if network.tls_record_fragment {
                tls.insert("record_fragment".into(), json!(true));
            } else {
                tls.remove("record_fragment");
            }
        }
    }
    out["tag"] = json!("proxy");
    out
}

fn from_params(n: &NodeConfig) -> Value {
    let param = |key: &str| n.params.get(key).map(String::as_str);
    let (host, port) = (n.host.as_str(), n.port);
    match n.protocol {
        NodeProtocol::Vless => {
            let mut tls = json!({"enabled": true, "server_name": param("sni").unwrap_or(host)});
            if let Some(fp) = param("fp") {
                tls["utls"] = json!({"enabled": true, "fingerprint": fp});
            }
            if param("security") == Some("reality") {
                tls["reality"] = json!({"enabled": true, "public_key": param("pbk").unwrap_or(""),
                    "short_id": param("sid").unwrap_or("")});
            }
            let mut out = json!({"type": "vless", "tag": "proxy", "server": host, "server_port": port,
                "uuid": param("uuid").unwrap_or(""), "tls": tls});
            if let Some(flow) = param("flow").filter(|f| !f.is_empty()) {
                out["flow"] = json!(flow);
            }
            out
        }
        NodeProtocol::Naive => json!({"type": "naive", "tag": "proxy", "server": host, "server_port": port,
            "username": param("username").unwrap_or(""), "password": param("password").unwrap_or(""),
            "tls": {"enabled": true, "server_name": host}}),
        NodeProtocol::Hysteria2 => json!({"type": "hysteria2", "tag": "proxy", "server": host, "server_port": port,
            "password": param("password").unwrap_or(""),
            "tls": {"enabled": true, "server_name": param("sni").unwrap_or(host)}}),
    }
}

/// Значение ключа, если оно есть и не null.
fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|v| !v.is_null())
}

fn or_empty(value: Option<&Value>) -> Value {
    value.cloned().unwrap_or_else(|| json!(""))
}

/// Xray-outbound → sing-box-outbound; `None` для неподдержанного протокола.
fn from_xray(raw: &Map<String, Value>) -> Option<Value> {
    let null = Value::Null;
    let settings = raw.get("settings").unwrap_or(&null);
    let stream = raw.get("streamSettings").unwrap_or(&null);
    let endpoint = |src: &Value| -> Option<(String, i64)> {
        Some((src.get("address")?.as_str()?.to_string(), src.get("port")?.as_f64()? as i64))
    };
    let base = |kind: &str, server: &str, port: i64| {
        json!({"type": kind, "tag": "proxy", "server": server, "server_port": port})
    };
    Some(match raw.get("protocol")?.as_str()? {
        "hysteria" | "hysteria2" => {
            let (server, port) = endpoint(settings)?;
            let mut out = base("hysteria2", &server, port);
            let auth = stream.get("hysteriaSettings").and_then(|h| get(h, "auth"));
            out["password"] = or_empty(auth.or_else(|| get(settings, "auth")));
            out["tls"] = tls_from_xray(stream, &server);
            out
        }
        "vless" => {
            let vnext = settings.get("vnext")?.get(0)?;
            let user = vnext.get("users").and_then(|u| u.get(0)).unwrap_or(&null);
            let (server, port) = endpoint(vnext)?;
            let mut out = base("vless", &server, port);
            out["uuid"] = or_empty(get(user, "id"));
            out["tls"] = tls_from_xray(stream, &server);
            if let Some(flow) = user["flow"].as_str().filter(|f| !f.is_empty()) {
                out["flow"] = json!(flow);
            }
            if let Some(transport) = transport_from_xray(stream) {
                out["transport"] = transport;
            }
            out
        }
        "trojan" => {
            let server_entry = settings.get("servers")?.get(0)?;
            let (server, port) = endpoint(server_entry)?;
            let mut out = base("trojan", &server, port);
            out["password"] = or_empty(get(server_entry, "password"));
            out["tls"] = tls_from_xray(stream, &server);
            out
        }
        "shadowsocks" => {
            let server_entry = settings.get("servers")?.get(0)?;
            let (server, port) = endpoint(server_entry)?;
            let mut out = base("shadowsocks", &server, port);
            out["method"] = get(server_entry, "method").cloned().unwrap_or_else(|| json!("aes-256-gcm"));
            out["password"] = or_empty(get(server_entry, "password"));
            out
        }
        _ => return None,
    })
}

fn tls_from_xray(stream: &Value, fallback_sni: &str) -> Value {
    let null = Value::Null;
    let settings = stream.get("tlsSettings").unwrap_or(&null);
    let reality = get(stream, "realitySettings");
    let sni = get(settings, "serverName").cloned().unwrap_or_else(|| json!(fallback_sni));
    let mut tls = json!({"enabled": true, "server_name": sni});
    if let Some(alpn) = settings["alpn"].as_array().filter(|a| !a.is_empty()) {
        tls["alpn"] = json!(alpn);
    }
    if settings["allowInsecure"] == true {
        tls["insecure"] = json!(true);
    }
    let fingerprint = settings["fingerprint"]
        .as_str()
        .or_else(|| reality.and_then(|r| r["fingerprint"].as_str()));
    if let Some(fp) = fingerprint.filter(|f| !f.is_empty()) {
        tls["utls"] = json!({"enabled": true, "fingerprint": fp});
    }
    if let (Some("reality"), Some(reality)) = (stream["security"].as_str(), reality) {
        if let Some(name) = get(reality, "serverName") {
            tls["server_name"] = name.clone();
        }
        tls["reality"] = json!({"enabled": true, "public_key": or_empty(get(reality, "publicKey")),
            "short_id": or_empty(get(reality, "shortId"))});
    }
    tls
}

fn transport_from_xray(stream: &Value) -> Option<Value> {
    let null = Value::Null;
    match stream["network"].as_str()? {
        "ws" => {
            let ws = stream.get("wsSettings").unwrap_or(&null);
            let mut transport = json!({"type": "ws"});
            if let Some(path) = get(ws, "path") {
                transport["path"] = path.clone();
            }
            let headers = ws.get("headers").unwrap_or(&null);
            if let Some(host) = get(headers, "Host").or_else(|| get(headers, "host")) {
                transport["headers"] = json!({"Host": host});
            }
            Some(transport)
        }
        "grpc" => {
            let name = stream.get("grpcSettings").and_then(|g| get(g, "serviceName"));
            Some(json!({"type": "grpc", "service_name": or_empty(name)}))
        }
        _ => None,
    }
}
