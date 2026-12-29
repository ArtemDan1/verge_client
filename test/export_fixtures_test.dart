// Снимает эталоны для Rust-порта (crates/verge-core/tests/fixtures).
// Без EXPORT_FIXTURES=1 тест пропускается.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:singbox_client/models/app_settings.dart';
import 'package:singbox_client/models/auto_select_settings.dart';
import 'package:singbox_client/models/network_settings.dart';
import 'package:singbox_client/models/node_config.dart';
import 'package:singbox_client/models/node_engine.dart';
import 'package:singbox_client/models/persisted_state.dart';
import 'package:singbox_client/models/profile.dart';
import 'package:singbox_client/models/routing_profile.dart';
import 'package:singbox_client/models/routing_rule.dart';
import 'package:singbox_client/models/subscription_info.dart';
import 'package:singbox_client/models/subscription_meta.dart';
import 'package:singbox_client/services/config_builder.dart';
import 'package:singbox_client/services/routing_presets.dart';
import 'package:singbox_client/services/xray_config_builder.dart';

const _dir = 'crates/verge-core/tests/fixtures';

void _write(String name, Object json) => File('$_dir/$name')
    .writeAsStringSync('${const JsonEncoder.withIndent('  ').convert(json)}\n');

PersistedState _state() {
  const share = NodeConfig(
    name: '🇳🇱 Node A',
    protocol: NodeProtocol.vless,
    host: 'a.example.com',
    port: 443,
    params: {'uuid': '00000000-0000-0000-0000-000000000001', 'type': 'ws'},
  );
  const xray = NodeConfig(
    name: 'Node B',
    protocol: NodeProtocol.hysteria2,
    host: 'b.example.com',
    port: 8443,
    params: {},
    rawOutbound: {
      'protocol': 'hysteria',
      'settings': {'port': 8443, 'flags': [true, 1, 'x']},
    },
    rawSchema: RawSchema.xray,
  );
  final full = Profile(
    id: 'p1',
    name: 'Full',
    url: 'https://sub.example.com/token',
    nodes: const [share, xray],
    selectedNodeIndex: 1,
    lastRefreshedAt: DateTime.utc(2026, 1, 2, 3, 4, 5, 678),
    subscriptionInfo: SubscriptionInfo(
      upload: 1,
      download: 2,
      total: 100,
      expire: DateTime.fromMillisecondsSinceEpoch(1800000000000),
    ),
    subscriptionMeta: const SubscriptionMeta(
      title: 'Title',
      announce: 'Hello',
      webPageUrl: 'https://example.com',
      supportUrl: 'https://example.com/help',
      updateIntervalHours: 12,
    ),
    nameIsCustom: false,
    engineOverrides: const {'vless|a.example.com:443': EngineChoice.xray},
    refreshIntervalMinutesOverride: 30,
  );
  const empty = Profile(
    id: 'p2',
    name: 'Empty',
    url: '',
    nodes: [],
    selectedNodeIndex: null,
  );
  const rules = [
    RoutingRule(kind: RoutingRuleKind.geo, value: 'geoip-ru'),
    RoutingRule(kind: RoutingRuleKind.domain, value: 'example.com'),
    RoutingRule(kind: RoutingRuleKind.ip, value: '10.0.0.0/8'),
  ];
  return PersistedState(
    profiles: [full, empty],
    activeProfileId: 'p1',
    settings: AppSettings(
      themeMode: AppThemeMode.dark,
      localPort: 2090,
      networkService: 'Wi-Fi',
      autostart: true,
      tunnelMode: TunnelMode.tun,
      lastUpdateCheckAt: DateTime.utc(2026, 3, 4, 5, 6, 7),
      skippedVersion: '2026.1.1',
      gstaticPingEnabled: false,
      gstaticPingIntervalSeconds: 15,
      gstaticPingUrl: 'https://example.com/204',
      language: 'fa',
      toggleHotkey: 'ctrl+alt+V',
    ),
    routingProfiles: const [
      RoutingProfile(
        id: 'r1',
        name: 'Mine',
        isBuiltIn: false,
        allowRules: rules,
        allowAction: RoutingFinal.proxy,
        directRules: rules,
        proxyRules: rules,
        blockRules: rules,
        finalAction: RoutingFinal.direct,
      ),
      RoutingProfile(
        id: 'r2',
        name: 'Builtin',
        isBuiltIn: true,
        directRules: [],
        proxyRules: [],
        blockRules: [],
        finalAction: RoutingFinal.proxy,
      ),
    ],
    activeRoutingProfileId: 'r1',
    geoUpdatedAt: DateTime.utc(2026, 5, 6),
    hwid: 'test-hwid',
    networkSettings: const NetworkSettings(
      ipv6Enabled: true,
      tunAddressV4: '198.19.0.1/30',
      tunAddressV6: 'fd00::1/126',
      tunMtu: 1500,
      tunStack: TunStack.mixed,
      tunStrictRoute: true,
      tunAutoRoute: false,
      dnsHijack: false,
      proxyDnsServer: '8.8.8.8',
      directDnsServer: '1.0.0.1',
      tlsSkipCertVerify: true,
      tlsFragmentEnabled: true,
      tlsRecordFragment: true,
      tlsFragmentFallbackDelay: '1s',
    ),
    autoSelect: const AutoSelectSettings(
      enabled: true,
      testUrl: 'https://example.com/204',
      profileIds: {'p1', 'p2'},
      healthCheckIntervalSeconds: 120,
    ),
  );
}

NodeConfig _n(NodeProtocol protocol,
        [Map<String, String> params = const {},
        Map<String, dynamic>? raw,
        RawSchema schema = RawSchema.singbox]) =>
    NodeConfig(
      name: 'n',
      protocol: protocol,
      host: 'proxy.example.com',
      port: 443,
      params: params,
      rawOutbound: raw,
      rawSchema: schema,
    );

Map<String, dynamic> _xrayRaw(String protocol, Map<String, dynamic> settings,
        [Map<String, dynamic>? stream]) =>
    {
      'tag': 'proxy',
      'protocol': protocol,
      'settings': settings,
      if (stream != null) 'streamSettings': stream,
    };

Map<String, dynamic> _vnext([Map<String, dynamic> user = const {}]) => {
      'vnext': [
        {
          'address': 'x.example.com',
          'port': 443,
          'users': [
            {'id': 'uid', ...user}
          ]
        }
      ]
    };

const _servers = {
  'servers': [
    {'address': 't.example.com', 'port': 8388, 'password': 'pw'}
  ]
};

Map<String, NodeConfig> _nodes() => {
      'vless-reality': _n(NodeProtocol.vless, {
        'uuid': 'u',
        'security': 'reality',
        'pbk': 'KEY',
        'sid': 'ab',
        'sni': 'www.apple.com',
        'fp': 'chrome',
        'flow': 'xtls-rprx-vision',
      }),
      'vless-bare': _n(NodeProtocol.vless, {'uuid': 'u'}),
      'vless-ws': _n(NodeProtocol.vless, {'uuid': 'u', 'type': 'ws'}),
      'vless-xhttp': _n(NodeProtocol.vless, {
        'uuid': 'u',
        'type': 'xhttp',
        'path': '/p',
        'mode': 'auto',
        'host': 'h.example.com',
        'allowInsecure': '1',
      }),
      'hysteria2':
          _n(NodeProtocol.hysteria2, {'password': 'pw', 'insecure': '1'}),
      'naive': _n(NodeProtocol.naive, {'username': 'u', 'password': 'p'}),
      'raw-singbox-naive': _n(NodeProtocol.naive, const {}, {
        'type': 'naive',
        'tag': 'custom',
        'server': 's.example.com',
        'server_port': 443,
        'tls': {
          'enabled': true,
          'insecure': true,
          'fragment': true,
          'record_fragment': true,
          'fragment_fallback_delay': '1s',
        },
      }),
      'raw-singbox-vless': _n(NodeProtocol.vless, const {}, {
        'type': 'vless',
        'tag': 'custom',
        'server': 's.example.com',
        'server_port': 443,
        'tls': {'enabled': true, 'fragment': true},
      }),
      'raw-xray-vless-reality': _n(
          NodeProtocol.vless,
          const {},
          _xrayRaw('vless', _vnext({'flow': 'xtls-rprx-vision'}), {
            'network': 'tcp',
            'security': 'reality',
            'realitySettings': {
              'serverName': 'sni.example.com',
              'publicKey': 'KEY',
              'shortId': 'ab',
              'fingerprint': 'firefox',
            },
          }),
          RawSchema.xray),
      'raw-xray-vless-ws': _n(
          NodeProtocol.vless,
          const {},
          _xrayRaw('vless', _vnext(), {
            'network': 'ws',
            'security': 'tls',
            'tlsSettings': {
              'serverName': 'sni.example.com',
              'allowInsecure': true,
              'alpn': ['h2'],
              'fingerprint': 'chrome',
            },
            'wsSettings': {
              'path': '/ws',
              'headers': {'host': 'h.example.com'}
            },
          }),
          RawSchema.xray),
      'raw-xray-vless-grpc': _n(
          NodeProtocol.vless,
          const {},
          _xrayRaw('vless', _vnext(), {
            'network': 'grpc',
            'grpcSettings': {'serviceName': 'svc'},
          }),
          RawSchema.xray),
      'raw-xray-hysteria': _n(
          NodeProtocol.hysteria2,
          const {},
          _xrayRaw('hysteria', {
            'address': 'h.example.com',
            'port': 443,
          }, {
            'network': 'hysteria',
            'security': 'tls',
            'hysteriaSettings': {'auth': 'secret'},
            'tlsSettings': {
              'alpn': ['h3']
            },
          }),
          RawSchema.xray),
      'raw-xray-trojan': _n(NodeProtocol.vless, const {},
          _xrayRaw('trojan', _servers), RawSchema.xray),
      'raw-xray-shadowsocks': _n(NodeProtocol.vless, const {},
          _xrayRaw('shadowsocks', _servers), RawSchema.xray),
      'raw-xray-vmess-fallback': _n(NodeProtocol.vless, {'uuid': 'u'},
          _xrayRaw('vmess', _vnext()), RawSchema.xray),
    };

const _customNetwork = NetworkSettings(
  ipv6Enabled: true,
  dnsHijack: false,
  tunStack: TunStack.mixed,
  tunMtu: 1500,
  proxyDnsServer: '8.8.8.8',
  directDnsServer: '1.0.0.1',
  tlsSkipCertVerify: true,
  tlsFragmentEnabled: true,
  tlsRecordFragment: true,
  tlsFragmentFallbackDelay: '1s',
);

const _userRouting = RoutingProfile(
  id: 'u',
  name: 'u',
  isBuiltIn: false,
  allowRules: [
    RoutingRule(kind: RoutingRuleKind.domain, value: 'a.example.com'),
    RoutingRule(kind: RoutingRuleKind.geo, value: 'geosite-google'),
    RoutingRule(kind: RoutingRuleKind.geo, value: 'no-such-category'),
  ],
  directRules: [
    RoutingRule(kind: RoutingRuleKind.ip, value: '1.2.3.4'),
    RoutingRule(kind: RoutingRuleKind.ip, value: '10.0.0.0/8'),
    RoutingRule(kind: RoutingRuleKind.geo, value: 'geoip-ru'),
    RoutingRule(kind: RoutingRuleKind.geo, value: 'geosite-google'),
  ],
  proxyRules: [RoutingRule(kind: RoutingRuleKind.domain, value: 'p.example.com')],
  blockRules: [RoutingRule(kind: RoutingRuleKind.domain, value: 'b.example.com')],
  finalAction: RoutingFinal.direct,
);

Map<String, dynamic> _case(
  String name,
  NodeConfig source, {
  TunnelMode mode = TunnelMode.systemProxy,
  NetworkSettings network = const NetworkSettings(),
  RoutingProfile? routing,
  String? geoAssetDir,
  String? serverIp,
  int? clashPort,
  int? xraySocksPort,
}) {
  // Свежая копия: сборщик Xray дописывает в rawOutbound, а карты из JSON —
  // как у настоящей подписки — dynamic.
  final json = jsonEncode(source.toJson());
  final node = NodeConfig.fromJson(jsonDecode(json) as Map<String, dynamic>);
  final builder = ConfigBuilder(
    localPort: 2090,
    network: network,
    geoAssetDir: geoAssetDir,
    clashApiPort: clashPort,
    clashApiSecret: clashPort == null ? null : 'secret',
  );
  return {
    'name': name,
    'node': jsonDecode(json),
    'options': {
      'localPort': 2090,
      'mode': mode.name,
      'serverIp': serverIp,
      'routing': routing?.toJson(),
      'network': network.toJson(),
      'geoAssetDir': geoAssetDir,
      'clashApi': clashPort == null
          ? null
          : {'port': clashPort, 'secret': 'secret'},
      'xraySocksPort': xraySocksPort,
    },
    'singbox': builder.build(node,
        mode: mode,
        routing: routing,
        serverIp: serverIp,
        xraySocksPort: xraySocksPort),
    'xray': buildXrayConfig(node, socksPort: 10808, network: network),
  };
}

List<Map<String, dynamic>> _configs() {
  final nodes = _nodes();
  final reality = nodes['vless-reality']!;
  return [
    for (final e in nodes.entries)
      for (final mode in TunnelMode.values) ...[
        _case('${e.key} ${mode.name}', e.value, mode: mode),
        _case('${e.key} ${mode.name} custom-network', e.value,
            mode: mode, network: _customNetwork),
      ],
    for (final preset in [...routingPresets(), _userRouting])
      for (final mode in TunnelMode.values)
        for (final dir in [null, '/geo'])
          _case('routing ${preset.id} ${mode.name} $dir', reality,
              mode: mode,
              routing: preset,
              geoAssetDir: dir,
              serverIp: '203.0.113.7',
              clashPort: 9090),
    _case('clash api without routing', reality, clashPort: 9090),
    _case('through xray', nodes['hysteria2']!, xraySocksPort: 10808),
    _case('naive through xray tun', nodes['naive']!,
        mode: TunnelMode.tun, xraySocksPort: 10808),
  ];
}

void main() {
  final skip = Platform.environment['EXPORT_FIXTURES'] != '1';

  test('export: state.json', () => _write('state.json', _state().toJson()),
      skip: skip);
  test('export: configs.json', () => _write('configs.json', _configs()),
      skip: skip);
}
