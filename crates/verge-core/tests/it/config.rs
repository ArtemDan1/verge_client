use serde_json::{Value, json};
use verge_core::config::*;
use verge_core::models::*;
use verge_core::subscription::parse_share_link;

fn field<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

/// Эталоны сняты на macOS; на Windows имена процессов в правилах с `.exe`.
fn expected(value: &Value) -> Value {
    if !cfg!(windows) {
        return value.clone();
    }
    let text = value
        .to_string()
        .replace(r#"["xray","sing-box-test"]"#, r#"["xray.exe","sing-box-test.exe"]"#);
    serde_json::from_str(&text).unwrap()
}

#[test]
fn configs_match_dart() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../fixtures/configs.json")).unwrap();
    assert!(cases.len() > 70);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let node: NodeConfig = field(&case["node"]);
        let o = &case["options"];
        let options = BuildOptions {
            local_port: field(&o["localPort"]),
            mode: field(&o["mode"]),
            server_ip: field(&o["serverIp"]),
            routing: field(&o["routing"]),
            network: field(&o["network"]),
            geo_asset_dir: field(&o["geoAssetDir"]),
            clash_api: (!o["clashApi"].is_null()).then(|| ClashApi {
                port: field(&o["clashApi"]["port"]),
                secret: field(&o["clashApi"]["secret"]),
            }),
            xray_socks_port: field(&o["xraySocksPort"]),
        };

        assert_eq!(build_singbox(&node, &options), expected(&case["singbox"]), "sing-box: {name}");
        let xray = build_xray(&node, 10808, &options.network).unwrap_or(Value::Null);
        assert_eq!(xray, case["xray"], "xray: {name}");
    }
}

fn vless(params: &str) -> NodeConfig {
    parse_share_link(&format!("vless://u@h:443?{params}")).unwrap()
}

fn xray_node(user: Value, stream: Value) -> NodeConfig {
    let raw = json!({"protocol": "vless", "streamSettings": stream,
        "settings": {"vnext": [{"address": "h", "port": 443, "users": [user]}]}});
    NodeConfig {
        raw_outbound: raw.as_object().cloned(),
        raw_schema: RawSchema::Xray,
        ..vless("")
    }
}

#[test]
fn xray_only_features_pick_xray() {
    let hysteria = parse_share_link("hy2://p@h:443").unwrap();
    let naive = parse_share_link("naive+https://u:p@h").unwrap();
    assert!(prefer_xray(&hysteria));
    assert!(!prefer_xray(&naive));
    assert!(prefer_xray(&vless("type=xhttp")));
    for params in ["security=reality&type=tcp", "type=ws", "", "type=grpc&mode=gun&encryption=none"] {
        assert!(!prefer_xray(&vless(params)), "{params}");
    }
    assert!(prefer_xray(&vless("type=tcp&encryption=mlkem768x25519plus.native")));
    assert!(prefer_xray(&vless("type=grpc&mode=multi")));

    let plain = json!({"network": "tcp", "security": "reality"});
    assert!(prefer_xray(&xray_node(json!({"encryption": "mlkem768x25519plus"}), plain.clone())));
    assert!(prefer_xray(&xray_node(json!({}), json!({"finalmask": {"tcp": []}}))));
    assert!(prefer_xray(&xray_node(json!({}), json!({"grpcSettings": {"multiMode": true}}))));
    assert!(!prefer_xray(&xray_node(json!({"encryption": "none"}), plain)));
    assert!(!prefer_xray(&xray_node(json!({}), json!({"grpcSettings": {"multiMode": false}}))));

    assert_eq!(resolve_engine(&hysteria, EngineChoice::Auto), NodeEngine::Xray);
    assert_eq!(resolve_engine(&hysteria, EngineChoice::Singbox), NodeEngine::Singbox);
    assert_eq!(resolve_engine(&naive, EngineChoice::Auto), NodeEngine::Singbox);
    assert_eq!(resolve_engine(&naive, EngineChoice::Xray), NodeEngine::Xray);
}

#[test]
fn geo_assets_are_seeded_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let rule_sets = dir.path().join("rule-sets");
    std::fs::create_dir_all(&rule_sets).unwrap();
    std::fs::write(rule_sets.join("geoip-ru.srs"), "обновлён").unwrap();

    assert_eq!(install_geo_assets(dir.path()).unwrap(), rule_sets);

    assert_eq!(std::fs::read_to_string(rule_sets.join("geoip-ru.srs")).unwrap(), "обновлён");
    // У всех категорий пресетов есть вшитый набор.
    for profile in routing_presets() {
        for rule in profile.direct_rules.iter().chain(&profile.block_rules) {
            assert!(rule_sets.join(format!("{}.srs", rule.value)).exists(), "{}", rule.value);
        }
    }
    assert_eq!(std::fs::read_dir(&rule_sets).unwrap().count(), 16);
}
