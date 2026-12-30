import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";
import { toast } from "vue-sonner";
import { errorText, setLanguage, type Msg } from "@/i18n";

export type Status = "disconnected" | "connecting" | "connected" | "error";

export interface Node {
  name: string;
  address: string;
  protocol: string;
  engine: "xray" | "singbox";
  manual: boolean;
  choice: "auto" | "xray" | "singbox";
  auto_engine: "xray" | "singbox";
  schema: "singbox" | "xray";
  fell_back: boolean;
}

export interface Profile {
  id: string;
  name: string;
  url: string;
  selectedNodeIndex: number | null;
  refreshIntervalMinutesOverride: number | null;
  info: { upload: number | null; download: number | null; total: number | null; expire: number | null } | null;
  meta: { updateIntervalHours: number | null; announce: string | null; webPageUrl: string | null; supportUrl: string | null } | null;
  nodes: Node[];
}

export type LogLevel = "trace" | "debug" | "info" | "warn" | "error";
export type LogOrigin = "app" | "singbox" | "xray";

export interface LogEntry {
  id: number;
  time: string | null;
  received: number;
  level: LogLevel;
  origin: LogOrigin;
  source: string | null;
  message: string;
  msg: Msg | null;
}

export type OutboundKind = "direct" | "proxy" | "block";

export interface Connection {
  id: string;
  start: number;
  upload: number;
  download: number;
  network: string;
  sniffedType: string;
  host: string;
  destinationIp: string;
  destinationPort: number;
  processPath: string;
  rule: string;
  rulePayload: string;
  title: string;
  source: string;
  appName: string | null;
  chainLabel: string;
  outboundKind: OutboundKind;
}

const LOG_LIMIT = 500;

export interface Settings {
  themeMode: "system" | "light" | "dark";
  tunnelMode: "systemProxy" | "tun";
  localPort: number;
  autostart: boolean;
  gstaticPingEnabled: boolean;
  gstaticPingIntervalSeconds: number;
  gstaticPingUrl: string;
  language: string;
  toggleHotkey: string;
  skippedVersion: string | null;
}

export interface NetworkSettings {
  ipv6Enabled: boolean;
  tunAddressV4: string;
  tunAddressV6: string;
  tunMtu: number;
  tunStack: string;
  tunStrictRoute: boolean;
  tunAutoRoute: boolean;
  dnsHijack: boolean;
  proxyDnsServer: string;
  directDnsServer: string;
  tlsSkipCertVerify: boolean;
  tlsFragmentEnabled: boolean;
  tlsRecordFragment: boolean;
  tlsFragmentFallbackDelay: string;
}

export interface RoutingRule {
  kind: "geo" | "domain" | "ip";
  value: string;
}

export interface RoutingProfile {
  id: string;
  name: string;
  isBuiltIn: boolean;
  allowRules: RoutingRule[];
  allowAction: "proxy" | "direct";
  directRules: RoutingRule[];
  proxyRules: RoutingRule[];
  blockRules: RoutingRule[];
  finalAction: "proxy" | "direct";
}

export interface Ping {
  loading: boolean;
  ms: number | null;
  failure: "timeout" | "error" | null;
}

export interface Snapshot {
  status: Status;
  error: Msg | null;
  connectedAt: number | null;
  settings: Settings;
  networkSettings: NetworkSettings;
  activeProfileId: string | null;
  profiles: Profile[];
  routingProfiles: RoutingProfile[];
  activeRoutingProfileId: string | null;
  geoUpdatedAt: string | null;
  geoUpdating: boolean;
  geoError: Msg | null;
  pings: Record<string, Ping>;
  gstaticFailed: boolean;
  hotkeyFailed: boolean;
  update: { version: string; releaseUrl: string } | null;
  updateChecking: boolean;
  updateProgress: number | null;
  updateOffered: boolean;
}

export const app = reactive({
  snapshot: {
    status: "disconnected",
    error: null,
    connectedAt: null,
    // До первого ответа ядра нужны только тема и язык.
    settings: { themeMode: "system", language: "system" } as Settings,
    networkSettings: {} as NetworkSettings,
    activeProfileId: null,
    profiles: [],
    routingProfiles: [],
    activeRoutingProfileId: null,
    geoUpdatedAt: null,
    geoUpdating: false,
    geoError: null,
    pings: {},
    gstaticFailed: false,
    hotkeyFailed: false,
    update: null,
    updateChecking: false,
    updateProgress: null,
    updateOffered: false,
  } as Snapshot,
  traffic: { down: 0, up: 0, downTotal: 0, upTotal: 0 },
  logs: [] as LogEntry[],
  connections: [] as Connection[],
});

/** Команда ядра. Новое состояние придёт событием, ошибка уходит вызывающему. */
export const call = (command: string, args?: Record<string, unknown>) => invoke<void>(command, args);

/** То же для действий, где ошибку достаточно показать. */
export async function run(command: string, args?: Record<string, unknown>) {
  try {
    await call(command, args);
  } catch (e) {
    toast.error(errorText(e));
  }
}

/** Команда, создающая что-то: отдаёт id нового или ничего при ошибке. */
export async function create(command: string, args: Record<string, unknown>): Promise<string | undefined> {
  try {
    return await invoke<string>(command, args);
  } catch (e) {
    toast.error(errorText(e));
  }
}

function apply(next: Snapshot) {
  // Новая попытка подключения сбрасывает ошибку, поэтому та же самая — снова новость.
  const before = JSON.stringify(app.snapshot.error);
  const news = next.status === "error" && next.error && JSON.stringify(next.error) !== before;
  setLanguage(next.settings.language);
  if (news) toast.error(errorText(next.error));
  if (next.status !== "connected") {
    app.traffic = { down: 0, up: 0, downTotal: 0, upTotal: 0 };
    app.connections = [];
  }
  app.snapshot = next;
}

/** Настройки уходят целиком: ядро сохраняет то, что получило. */
export const updateSettings = (change: Partial<Settings>) =>
  run("update_settings", { settings: { ...app.snapshot.settings, ...change } });
export const updateNetwork = (change: Partial<NetworkSettings>) =>
  run("update_network_settings", { network: { ...app.snapshot.networkSettings, ...change } });

export async function clearLogs() {
  await run("clear_logs");
  app.logs = [];
}

export async function start() {
  await listen<LogEntry>("log", ({ payload }) => {
    app.logs.push(payload);
    if (app.logs.length > LOG_LIMIT) app.logs.shift();
  });
  await listen<Connection[]>("connections", ({ payload }) => (app.connections = payload));
  await listen<Snapshot>("state", ({ payload }) => apply(payload));
  await listen<{ up: number; down: number }>("traffic", ({ payload }) => Object.assign(app.traffic, payload));
  await listen<{ up: number; down: number }>("totals", ({ payload }) => {
    app.traffic.upTotal = payload.up;
    app.traffic.downTotal = payload.down;
  });
  apply(await invoke<Snapshot>("get_state"));
  // Пока шёл запрос, могли прийти новые строки — они уже в `app.logs`.
  const earlier = await invoke<LogEntry[]>("get_logs");
  const first = app.logs[0]?.id ?? Infinity;
  app.logs = [...earlier.filter((e) => e.id < first), ...app.logs].slice(-LOG_LIMIT);
}
