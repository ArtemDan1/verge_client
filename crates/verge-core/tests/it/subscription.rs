use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use base64::{Engine, engine::general_purpose::STANDARD};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use verge_core::models::{NodeProtocol, PersistedState, RawSchema};
use verge_core::subscription::*;

fn b64(s: &str) -> String {
    STANDARD.encode(s)
}

fn headers(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

// --- share-ссылки ---

#[test]
fn parses_vless_reality_link() {
    let node = parse_share_link(
        "vless://11111111-1111-1111-1111-111111111111@example.com:443\
         ?security=reality&pbk=KEY&fp=chrome&sni=www.apple.com&sid=ab&flow=xtls-rprx-vision#Server%20A",
    )
    .unwrap();
    assert_eq!(node.protocol, NodeProtocol::Vless);
    assert_eq!((node.host.as_str(), node.port, node.name.as_str()), ("example.com", 443, "Server A"));
    assert_eq!(node.params["uuid"], "11111111-1111-1111-1111-111111111111");
    assert_eq!(node.params["pbk"], "KEY");
    assert_eq!(node.params["sni"], "www.apple.com");
    assert_eq!(node.params["flow"], "xtls-rprx-vision");
    assert_eq!(node.security().as_deref(), Some("reality"));
}

#[test]
fn parses_naive_link() {
    let node = parse_share_link("naive+https://user:p%40ss@example.com:443#Naive%20B").unwrap();
    assert_eq!(node.protocol, NodeProtocol::Naive);
    assert_eq!((node.host.as_str(), node.port, node.name.as_str()), ("example.com", 443, "Naive B"));
    assert_eq!(node.params["username"], "user");
    assert_eq!(node.params["password"], "p@ss");
}

#[test]
fn parses_hysteria2_links() {
    let node = parse_share_link("hysteria2://mypassword@example.com:443?sni=example.com#Hy2%20S").unwrap();
    assert_eq!(node.protocol, NodeProtocol::Hysteria2);
    assert_eq!(node.name, "Hy2 S");
    assert_eq!(node.params["password"], "mypassword");
    assert_eq!(node.params["sni"], "example.com");

    let short = parse_share_link("hy2://secret@hy.example.com:8443#HY2").unwrap();
    assert_eq!((short.protocol, short.port), (NodeProtocol::Hysteria2, 8443));
}

#[test]
fn ipv6_host_has_no_brackets_and_emoji_name_survives() {
    let node = parse_share_link("vless://u@[2001:db8::1]:443#🇫🇷 Paris").unwrap();
    assert_eq!(node.host, "2001:db8::1");
    assert_eq!(node.name, "🇫🇷 Paris");
}

#[test]
fn unknown_scheme_is_skipped() {
    assert!(parse_share_link("ss://whatever").is_none());
}

// --- разбор тела подписки ---

#[test]
fn decodes_base64_and_skips_unknown_lines() {
    let body = b64("ss://bad\nvless://u@h:443?security=reality#A\nnaive+https://u:p@h2:443#B");
    let nodes = parse_subscription(&body).unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].protocol, NodeProtocol::Vless);
    assert_eq!(nodes[1].protocol, NodeProtocol::Naive);
}

#[test]
fn html_and_empty_body_are_errors() {
    for body in ["", "   ", "<!DOCTYPE html><html><body>nope</body></html>", "ss://only-bad", "{broken", "[]"] {
        assert!(parse_subscription(body).is_err(), "{body:?}");
    }
}

#[test]
fn reads_singbox_json() {
    let nodes = parse_subscription(
        r#"{"outbounds":[
            {"type":"naive","tag":"proxy","server":"cdn1.example","server_port":443,"password":"p"},
            {"type":"hysteria2","tag":"","server":"hy.example.com","password":"s"},
            {"type":"direct","tag":"direct"}]}"#,
    )
    .unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!((nodes[0].protocol, nodes[0].name.as_str()), (NodeProtocol::Naive, "proxy"));
    assert_eq!(nodes[0].raw_outbound.as_ref().unwrap()["password"], "p");
    assert_eq!((nodes[1].protocol, nodes[1].name.as_str(), nodes[1].port), (NodeProtocol::Hysteria2, "hy.example.com", 443));
}

#[test]
fn reads_xray_json_and_keeps_original_outbound() {
    let nodes = parse_subscription(
        r#"[{"outbounds":[{"tag":"proxy","protocol":"hysteria",
              "settings":{"address":"193.233.133.11","port":443,"version":2},
              "streamSettings":{"network":"hysteria","security":"tls"}},
              {"tag":"direct","protocol":"freedom"}],"remarks":"FR Mentor"},
            {"outbounds":[{"tag":"proxy","protocol":"vless",
              "settings":{"vnext":[{"address":"h.example","port":443,"users":[]}]},
              "streamSettings":{"network":"xhttp","security":"reality"}}]},
            {"outbounds":[{"tag":"proxy","protocol":"trojan",
              "settings":{"servers":[{"address":"t.com","port":8388}]}}],"remarks":" T "},
            {"outbounds":[{"tag":"direct","protocol":"freedom"}],"remarks":"skip"}]"#,
    )
    .unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].protocol, NodeProtocol::Hysteria2);
    assert_eq!((nodes[0].name.as_str(), nodes[0].host.as_str(), nodes[0].port), ("FR Mentor", "193.233.133.11", 443));
    assert_eq!(nodes[0].raw_schema, RawSchema::Xray);
    assert_eq!(nodes[0].display_protocol(), "hysteria2");
    assert_eq!(nodes[1].name, "h.example");
    assert_eq!(nodes[1].transport().as_deref(), Some("xhttp"));
    assert_eq!((nodes[2].name.as_str(), nodes[2].port), ("T", 8388));
    assert_eq!(nodes[2].display_protocol(), "trojan");
}

#[test]
fn stub_nodes_become_an_error_with_their_remarks() {
    let body = b64(
        "vless://u@0.0.0.0:1?type=tcp#Превышен%20лимит%20устройств\nvless://u@0.0.0.0:1#Свяжитесь",
    );
    let error = parse_subscription(&body).unwrap_err();
    assert!(error.to_string().contains("Превышен лимит устройств"), "{error}");
}

// --- заголовки ответа ---

#[test]
fn parses_userinfo_header() {
    let info = parse_userinfo("upload=100; download=200; total=1000; expire=1700000000").unwrap();
    assert_eq!((info.upload, info.download, info.total), (Some(100), Some(200), Some(1000)));
    assert_eq!(info.expire, Some(1_700_000_000_000));
    assert_eq!(parse_userinfo("download=5; expire=0").unwrap().expire, None);
    assert!(parse_userinfo("").is_none());
    assert!(parse_userinfo("garbage").is_none());
}

#[test]
fn parses_meta_headers() {
    let title = format!("base64:{}", b64("Мой VPN"));
    let announce = b64("Привет");
    let meta = parse_meta(&headers(&[
        ("Profile-Title", &title),
        ("announce", &announce),
        ("profile-web-page-url", "https://panel.example.com/sub"),
        ("support_url", "https://t.me/s"),
        ("profile-update-interval", "12"),
    ]))
    .unwrap();
    assert_eq!(meta.title.as_deref(), Some("Мой VPN"));
    assert_eq!(meta.announce.as_deref(), Some("Привет"));
    assert_eq!(meta.web_page_url.as_deref(), Some("https://panel.example.com/sub"));
    assert_eq!(meta.support_url.as_deref(), Some("https://t.me/s"));
    assert_eq!(meta.update_interval_hours, Some(12));

    let odd = parse_meta(&headers(&[("profile-title", "base64:!!!"), ("profile-update-interval", "скоро")])).unwrap();
    assert_eq!(odd.title.as_deref(), Some("base64:!!!"));
    assert_eq!(odd.update_interval_hours, None);
    assert!(parse_meta(&headers(&[("profile-title", "  ")])).is_none());
}

// --- устройство ---

#[test]
fn parses_device_strings() {
    assert_eq!(parse_os_version("Version 15.6 (Build 24G84)"), "15.6");
    assert_eq!(parse_os_version("\"Windows 11 Pro\" 10.0 (Build 26100)"), "10.0.26100");
    assert_eq!(parse_os_version("unknown"), "");
    let json = r#"{"SPHardwareDataType":[{"machine_name":"MacBook Air","machine_model":"MacBookAir10,1"}]}"#;
    assert_eq!(parse_mac_model(json), "MacBook Air (MacBookAir10,1)");
    assert_eq!(parse_mac_model(r#"{"SPHardwareDataType":[{"machine_model":"Mac14,2"}]}"#), "Mac14,2");
    assert_eq!(parse_mac_model("not json"), "");
    assert_eq!(windows_model("LENOVO", "20XW0026RT"), "LENOVO 20XW0026RT");
    assert_eq!(windows_model("To be filled by O.E.M.", "B450M DS3H"), "B450M DS3H");
}

#[test]
fn hwid_is_generated_once() {
    let mut state = PersistedState::default();
    let first = resolve_hwid(&mut state);
    assert_eq!(first.len(), 36);
    assert_eq!(resolve_hwid(&mut state), first);
    assert_eq!(state.hwid, Some(first));
}

// --- HTTP ---

/// Локальный сервер: отвечает тем, что вернёт `respond` по тексту запроса.
async fn serve(respond: fn(&str) -> String) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/sub", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = vec![0; 8192];
            let n = socket.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            let response = respond(&request);
            log.lock().unwrap().push(request.to_lowercase());
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    (url, seen)
}

fn reply(status: &str, extra: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n{body}", body.len())
}

fn device(hwid: &str) -> DeviceIdentity {
    DeviceIdentity {
        hwid: hwid.into(),
        os: "macOS".into(),
        os_version: "15.6".into(),
        model: format!("Мак {}", "x".repeat(100)),
    }
}

#[tokio::test]
async fn sends_identity_headers_and_reads_meta() {
    let (url, seen) = serve(|_| {
        reply("200 OK", "profile-title: T\r\nsubscription-userinfo: total=100\r\n", "vless://u@h:443#A")
    })
    .await;
    let result = load_subscription(&url, &device("dev-777")).await.unwrap();
    assert_eq!(result.nodes.len(), 1);
    assert_eq!(result.meta.unwrap().title.as_deref(), Some("T"));
    assert_eq!(result.info.unwrap().total, Some(100));
    let request = seen.lock().unwrap()[0].clone();
    assert!(request.contains("user-agent: v2rayng/1.8.0"), "{request}");
    assert!(request.contains("x-hwid: dev-777"));
    assert!(request.contains("x-device-os: macos"));
    assert!(request.contains("x-ver-os: 15.6"));
    // Не-ASCII вычищается, длина ограничена 64.
    assert!(request.contains(&format!("x-device-model: {}\r\n", "x".repeat(64))));
}

#[tokio::test]
async fn empty_identity_fields_are_not_sent() {
    let (url, seen) = serve(|_| reply("200 OK", "", "vless://u@h:443#A")).await;
    load_subscription(&url, &DeviceIdentity::default()).await.unwrap();
    let request = seen.lock().unwrap()[0].clone();
    assert!(!request.contains("x-hwid") && !request.contains("x-device-os"), "{request}");
}

#[tokio::test]
async fn follows_redirect_with_cookie() {
    let (url, seen) = serve(|request| {
        if request.to_lowercase().contains("cookie: guard=abc") {
            reply("200 OK", "", "vless://u@h:443#A")
        } else {
            reply("302 Found", "Location: /sub\r\nSet-Cookie: guard=abc; Path=/; Expires=Wed, 21 Oct 2026 07:28:00 GMT\r\n", "")
        }
    })
    .await;
    assert_eq!(load_subscription(&url, &device("h")).await.unwrap().nodes.len(), 1);
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn redirect_loop_and_http_error_fail() {
    let (url, _) = serve(|_| reply("302 Found", "Location: /sub\r\n", "")).await;
    assert!(load_subscription(&url, &device("h")).await.is_err());

    let (url, _) = serve(|_| reply("500 Oops", "", "vless://u@h:443#A")).await;
    let error = load_subscription(&url, &device("h")).await.unwrap_err();
    assert!(error.to_string().contains("500"), "{error}");
}

#[tokio::test]
async fn pasted_links_are_parsed_without_network() {
    let result = load_subscription("vless://u@h:443#A", &device("h")).await.unwrap();
    assert_eq!(result.nodes[0].name, "A");
}

#[tokio::test]
async fn network_error_keeps_cause_without_url() {
    // Порт только что освободили: на нём никто не слушает.
    let port = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/secret-token");

    let error = load_subscription(&url, &DeviceIdentity::default()).await.unwrap_err().to_string();

    assert!(error.to_lowercase().contains("refused"), "причина потеряна: {error}");
    assert!(!error.contains("secret-token"), "в тексте ссылка: {error}");
}
