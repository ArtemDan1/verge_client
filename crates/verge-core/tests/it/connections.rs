use serde_json::{Value, json};
use verge_core::connections::{ConnectionInfo, OutboundKind, parse_connections};

fn conn(chains: &[&str], rule: &str, host: &str, process: &str) -> Value {
    json!({
        "id": "abc-1",
        "start": "2026-07-25T10:00:00.000Z",
        "upload": 67174,
        "download": 25190,
        "chains": chains,
        "rule": rule,
        "rulePayload": "geosite-gfw",
        "metadata": {
            "network": "tcp", "type": "tls", "host": host,
            "destinationIP": "160.79.104.10", "destinationPort": "443",
            "sourceIP": "10.20.0.1", "sourcePort": "62836",
            "processPath": process,
        },
    })
}

const BRAVE: &str = "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser";

fn one(value: Value) -> ConnectionInfo {
    parse_connections(&json!({ "connections": [value] })).remove(0)
}

fn usual() -> ConnectionInfo {
    one(conn(&["proxy", "Автовыбор"], "rule_set", "claude.ai", BRAVE))
}

#[test]
fn parses_main_fields() {
    let c = usual();
    assert_eq!(c.id, "abc-1");
    assert_eq!((c.upload, c.download), (67174, 25190));
    assert_eq!((c.network.as_str(), c.sniffed_type.as_str()), ("tcp", "tls"));
    assert_eq!((c.destination_port, c.source_port), (443, 62836));
    assert_eq!(c.title, "claude.ai:443");
    assert_eq!(c.source, "10.20.0.1:62836");
    assert_eq!(c.app_name.as_deref(), Some("Brave Browser"));
    assert_eq!(c.chain_label, "Автовыбор → proxy");
    assert_eq!(c.start, 1_784_973_600_000);
}

#[test]
fn empty_host_titles_by_ip() {
    assert_eq!(one(conn(&["proxy"], "", "", BRAVE)).title, "160.79.104.10:443");
}

#[test]
fn empty_process_path_has_no_app() {
    assert_eq!(one(conn(&["proxy"], "", "h", "")).app_name, None);
}

#[test]
fn outbound_kind_follows_first_chain_then_rule() {
    let kind = |chains: &[&str], rule: &str| one(conn(chains, rule, "h", "")).outbound_kind;
    assert_eq!(kind(&["direct"], "rule_set"), OutboundKind::Direct);
    assert_eq!(kind(&["block"], "rule_set"), OutboundKind::Block);
    assert_eq!(kind(&["reject"], "rule_set"), OutboundKind::Block);
    assert_eq!(kind(&["proxy", "Anton-565GB"], "rule_set"), OutboundKind::Proxy);
    assert_eq!(kind(&[], "direct"), OutboundKind::Direct);
}

#[test]
fn reads_list_and_tolerates_absence() {
    let both = json!({ "connections": [conn(&[], "", "a", ""), conn(&[], "", "b", "")] });
    assert_eq!(parse_connections(&both).len(), 2);
    assert!(parse_connections(&json!({ "connections": null })).is_empty());
}
