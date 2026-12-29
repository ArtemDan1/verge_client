import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";
import { toast } from "vue-sonner";

export type Status = "disconnected" | "connecting" | "connected" | "error";

export interface Node {
  name: string;
  address: string;
  protocol: string;
  engine: "xray" | "singbox";
  manual: boolean;
  fell_back: boolean;
}

export interface Profile {
  id: string;
  name: string;
  url: string;
  selectedNodeIndex: number | null;
  info: { upload: number | null; download: number | null; total: number | null; expire: number | null } | null;
  meta: { announce: string | null; webPageUrl: string | null; supportUrl: string | null } | null;
  nodes: Node[];
}

export interface Snapshot {
  status: Status;
  error: string | null;
  connectedAt: number | null;
  themeMode: "system" | "light" | "dark";
  activeProfileId: string | null;
  profiles: Profile[];
  routingProfiles: { id: string; name: string }[];
  activeRoutingProfileId: string | null;
}

export const app = reactive({
  snapshot: {
    status: "disconnected",
    error: null,
    connectedAt: null,
    themeMode: "system",
    activeProfileId: null,
    profiles: [],
    routingProfiles: [],
    activeRoutingProfileId: null,
  } as Snapshot,
  traffic: { down: 0, up: 0, downTotal: 0, upTotal: 0 },
});

/** Команда, отдающая новое состояние. Ошибка уходит вызывающему. */
export async function call(command: string, args?: Record<string, unknown>) {
  apply(await invoke<Snapshot>(command, args));
}

/** То же для действий, где ошибку достаточно показать. */
export async function run(command: string, args?: Record<string, unknown>) {
  try {
    await call(command, args);
  } catch (e) {
    toast.error(String(e));
  }
}

function apply(next: Snapshot) {
  if (next.status === "error" && next.error && app.snapshot.error !== next.error) toast.error(next.error);
  if (next.status !== "connected") app.traffic = { down: 0, up: 0, downTotal: 0, upTotal: 0 };
  app.snapshot = next;
}

export async function start() {
  // Статус приходит и тогда, когда команды ещё идут или их не было вовсе
  // (падение движка, автозапуск).
  await listen<Status>("status", ({ payload }) => {
    // Старую ошибку сбрасываем: та же самая после новой попытки — снова новость.
    if (payload === "connecting") Object.assign(app.snapshot, { status: payload, error: null });
    else void run("get_state");
  });
  await listen<{ up: number; down: number }>("traffic", ({ payload }) => Object.assign(app.traffic, payload));
  await listen<{ up: number; down: number }>("totals", ({ payload }) => {
    app.traffic.upTotal = payload.up;
    app.traffic.downTotal = payload.down;
  });
  await run("get_state");
}
