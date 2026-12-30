use serde_json::{Value, json};
use verge_core::models::{NodeConfig, NodeProtocol, RawSchema};
use verge_core::node_editor::{node_from_json, node_to_editable_json};

fn node(raw: Value, schema: RawSchema) -> NodeConfig {
    NodeConfig {
        name: "n".into(),
        protocol: NodeProtocol::Vless,
        host: "old".into(),
        port: 1,
        raw_outbound: raw.as_object().cloned(),
        raw_schema: schema,
        ..Default::default()
    }
}

fn edit(raw: Value, schema: RawSchema, edited: Value) -> NodeConfig {
    node_from_json(&node(raw, schema), "n", &edited.to_string()).unwrap()
}

#[test]
fn singbox_address_comes_from_server_fields() {
    let edited = json!({"type": "vless", "server": "new.example", "server_port": 8443});
    let n = node_from_json(&node(json!({"type": "vless"}), RawSchema::Singbox), "Новое имя", &edited.to_string()).unwrap();
    assert_eq!((n.host.as_str(), n.port, n.name.as_str()), ("new.example", 8443, "Новое имя"));
}

#[test]
fn xray_address_comes_from_vnext_servers_or_settings() {
    for (settings, host, port) in [
        (json!({"vnext": [{"address": "v.example", "port": 443, "users": []}]}), "v.example", 443),
        (json!({"servers": [{"address": "s.example", "port": 8443}]}), "s.example", 8443),
        (json!({"address": "h.example", "port": 9443}), "h.example", 9443),
    ] {
        let n = edit(json!({}), RawSchema::Xray, json!({"protocol": "vless", "settings": settings}));
        assert_eq!((n.host.as_str(), n.port), (host, port));
    }
}

#[test]
fn missing_address_and_empty_name_keep_old_values() {
    let n = node_from_json(&node(json!({}), RawSchema::Singbox), "  ", r#"{"type":"vless"}"#).unwrap();
    assert_eq!((n.name.as_str(), n.host.as_str(), n.port), ("n", "old", 1));
}

#[test]
fn unknown_keys_are_kept() {
    let multiplex = json!({"enabled": true, "protocol": "smux"});
    let n = edit(json!({}), RawSchema::Singbox, json!({"type": "vless", "multiplex": multiplex}));
    assert_eq!(n.raw_outbound.unwrap()["multiplex"], multiplex);
}

#[test]
fn broken_json_and_non_objects_are_rejected() {
    let source = node(json!({}), RawSchema::Singbox);
    assert_eq!(node_from_json(&source, "n", r#"{"a":"#).unwrap_err().key, "invalidJson");
    assert_eq!(node_from_json(&source, "n", "[]").unwrap_err().key, "expectedOutboundObject");
}

#[test]
fn share_link_node_gets_synthesized_json() {
    let source = verge_core::subscription::parse_share_link("vless://u1@h.example:443?security=reality&pbk=K").unwrap();
    let text = node_to_editable_json(&source);
    assert!(text.contains("\n  "), "{text}");
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((out["server"].as_str(), out["server_port"].as_u64()), (Some("h.example"), Some(443)));
    assert_eq!(out["uuid"], "u1");
    assert_eq!(out["tls"]["reality"]["public_key"], "K");
}
