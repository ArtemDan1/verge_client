use std::path::Path;

use serde_json::{Value, json};

use super::geo;
use crate::models::{RoutingFinal, RoutingProfile, RoutingRule, RoutingRuleKind};

pub(super) struct Fragment {
    pub rules: Vec<Value>,
    pub rule_sets: Vec<Value>,
    pub final_tag: &'static str,
    /// Что идёт direct, то и резолвится напрямую, а не через прокси.
    pub dns_rules: Vec<Value>,
}

impl Default for Fragment {
    fn default() -> Self {
        Self { rules: Vec::new(), rule_sets: Vec::new(), final_tag: "proxy", dns_rules: Vec::new() }
    }
}

fn tag_of(action: RoutingFinal) -> &'static str {
    match action {
        RoutingFinal::Direct => "direct",
        RoutingFinal::Proxy => "proxy",
    }
}

/// Локальный набор предпочтительнее: raw.githubusercontent.com в РФ часто
/// блокируется, а sing-box падает с FATAL, если remote rule-set не загрузился.
fn rule_set(tag: &str, dir: Option<&Path>) -> Value {
    match dir {
        Some(dir) => json!({"type": "local", "tag": tag, "format": "binary",
            "path": format!("{}/{tag}.srs", dir.display())}),
        None => json!({"type": "remote", "tag": tag, "format": "binary", "url": geo::url(tag),
            "http_client": {"detour": "proxy"}, "update_interval": "7d"}),
    }
}

/// Имя процесса, как его видит `find_process` в sing-box.
fn process(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

fn values(rules: &[RoutingRule], kind: RoutingRuleKind) -> Vec<String> {
    rules.iter().filter(|r| r.kind == kind).map(|r| r.value.clone()).collect()
}

fn known_geo(rules: &[RoutingRule]) -> Vec<String> {
    values(rules, RoutingRuleKind::Geo).into_iter().filter(|t| geo::known(t)).collect()
}

pub(super) fn build(
    profile: &RoutingProfile,
    server_ip: Option<&str>,
    // `Some` — режим TUN, внутри процессы мимо туннеля сверх штатных.
    tun: Option<&Vec<String>>,
    geo_dir: Option<&Path>,
) -> Fragment {
    let mut rules = Vec::new();
    let mut set_tags: Vec<String> = Vec::new();

    if let Some(extra) = tun {
        // Трафик самого Xray не должен возвращаться в прокси (петля), замеры
        // тестового sing-box — идти через туннель.
        let names: Vec<String> =
            ["xray", "sing-box-test"].into_iter().chain(extra.iter().map(String::as_str)).map(process).collect();
        rules.push(json!({"process_name": names, "outbound": "direct"}));
        if let Some(ip) = server_ip.filter(|ip| !ip.is_empty()) {
            rules.push(json!({"ip_cidr": [format!("{ip}/32")], "outbound": "direct"}));
        }
        rules.push(json!({"ip_is_private": true, "outbound": "direct"}));
    }

    // Исключения — раньше блоклиста: точечное правило перекрывает гео-набор.
    let buckets = [
        (&profile.allow_rules, json!({"outbound": tag_of(profile.allow_action)})),
        (&profile.block_rules, json!({"action": "reject"})),
        (&profile.direct_rules, json!({"outbound": "direct"})),
        (&profile.proxy_rules, json!({"outbound": "proxy"})),
    ];
    for (bucket, base) in buckets {
        let geo = known_geo(bucket);
        for tag in &geo {
            if !set_tags.contains(tag) {
                set_tags.push(tag.clone());
            }
        }
        // «Голый» IP нормализуем в /32: ip_cidr ждёт CIDR.
        let ips = values(bucket, RoutingRuleKind::Ip)
            .into_iter()
            .map(|ip| if ip.contains('/') { ip } else { format!("{ip}/32") })
            .collect();
        for (key, list) in [
            ("rule_set", geo),
            ("ip_cidr", ips),
            ("domain_suffix", values(bucket, RoutingRuleKind::Domain)),
        ] {
            if !list.is_empty() {
                let mut rule = base.clone();
                rule[key] = json!(list);
                rules.push(rule);
            }
        }
    }

    let allow_direct = profile.allow_action == RoutingFinal::Direct;
    let mut direct_geo = known_geo(&profile.direct_rules);
    if allow_direct {
        direct_geo.extend(known_geo(&profile.allow_rules));
    }
    let mut seen = Vec::new();
    direct_geo.retain(|t| !seen.contains(t) && {
        seen.push(t.clone());
        true
    });

    let mut dns_rules = Vec::new();
    // Домены — только из allow: direct-корзина задаётся гео-наборами.
    let allow_domains = values(&profile.allow_rules, RoutingRuleKind::Domain);
    if allow_direct && !allow_domains.is_empty() {
        dns_rules.push(json!({"domain_suffix": allow_domains, "server": "direct-dns"}));
    }
    if !direct_geo.is_empty() {
        dns_rules.push(json!({"rule_set": direct_geo, "server": "direct-dns"}));
    }

    Fragment {
        rules,
        rule_sets: set_tags.iter().map(|t| rule_set(t, geo_dir)).collect(),
        final_tag: tag_of(profile.final_action),
        dns_rules,
    }
}

fn preset(id: &str, name: &str, direct: &[&str], block: &[&str]) -> RoutingProfile {
    let rules = |tags: &[&str]| {
        tags.iter().map(|t| RoutingRule { kind: RoutingRuleKind::Geo, value: t.to_string() }).collect()
    };
    RoutingProfile {
        id: id.into(),
        name: name.into(),
        is_built_in: true,
        allow_action: RoutingFinal::Direct,
        direct_rules: rules(direct),
        block_rules: rules(block),
        ..Default::default()
    }
}

/// Встроенные профили роутинга, сеются при первом запуске.
pub fn routing_presets() -> Vec<RoutingProfile> {
    const ADS: &str = "geosite-category-ads-all";
    vec![
        preset("preset-all-proxy", "Всё через прокси", &[], &[]),
        preset("preset-bypass-ru", "Обход РФ", &["geosite-category-ru", "geoip-ru"], &[ADS]),
        preset("preset-block-ads", "Только блок рекламы", &[], &[ADS]),
    ]
}
