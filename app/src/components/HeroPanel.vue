<script setup lang="ts">
import { Globe, LoaderCircle, Network, Route } from "@lucide/vue";
import { computed, onUnmounted, ref } from "vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/i18n";
import { formatDuration, splitCountryFlag } from "@/lib/format";
import { routingName } from "@/lib/routing";
import { latencyClass } from "@/lib/latency";
import { app, run } from "@/stores/app";
import { statusLook } from "@/lib/status";
import ConnectToggle from "./ConnectToggle.vue";
import CountryChip from "./CountryChip.vue";

const snapshot = computed(() => app.snapshot);
const running = computed(() => snapshot.value.status === "connected");

const profile = computed(() => snapshot.value.profiles.find((p) => p.id === snapshot.value.activeProfileId));
const node = computed(() => {
  const index = profile.value?.selectedNodeIndex;
  return index == null ? undefined : profile.value?.nodes[index];
});
const nodeName = computed(() => node.value && splitCountryFlag(node.value.name));

const modes = computed(() => [
  { value: "systemProxy", icon: Globe, label: t("kindProxy") },
  { value: "tun", icon: Network, label: "TUN" },
]);

const look = computed(() => statusLook(snapshot.value.status));

const now = ref(Date.now());
const timer = setInterval(() => (now.value = Date.now()), 1000);
onUnmounted(() => clearInterval(timer));
const uptime = computed(() =>
  running.value && snapshot.value.connectedAt ? formatDuration((now.value - snapshot.value.connectedAt) / 1000) : "—",
);

// Задержка до ноды; «нет интернета» — по отдельной проверке через подключение.
const latency = computed(() => {
  if (!running.value || !snapshot.value.settings.gstaticPingEnabled) return null;
  const ping = node.value && snapshot.value.pings[node.value.address];
  if (ping?.loading && ping.ms == null && !ping.failure) return { loading: true, text: "", look: "" };
  if (snapshot.value.gstaticFailed) return { loading: false, text: t("noInternet"), look: "text-danger-text" };
  if (ping?.failure) return { loading: false, text: t(ping.failure === "timeout" ? "timeout" : "error"), look: "text-danger-text" };
  if (ping?.ms != null) return { loading: false, text: t("ms", { ms: ping.ms }), look: latencyClass(ping.ms) };
  return { loading: false, text: "—", look: "" };
});
</script>

<template>
  <div>
    <div class="flex items-center gap-[22px] rounded-2xl border px-[22px] py-5 transition-colors duration-200" :class="look.card">
      <ConnectToggle />
      <div class="min-w-0 flex-1">
        <div class="text-2xl font-bold tracking-tight" :class="look.title">{{ look.text }}</div>
        <div class="mt-1 flex items-center gap-2 text-muted-foreground">
          <CountryChip v-if="nodeName?.code">{{ nodeName.code }}</CountryChip>
          <span class="truncate">
            {{ nodeName ? [nodeName.name, profile?.name].filter(Boolean).join("  ·  ") : t("chooseServerBelow") }}
          </span>
        </div>
      </div>
      <div class="w-[236px] shrink-0 space-y-2">
        <div class="flex h-[38px] rounded-[10px] bg-chip p-[3px] text-[13px] dark:bg-chrome">
          <button v-for="mode in modes" :key="mode.value" type="button" :aria-pressed="snapshot.settings.tunnelMode === mode.value"
            class="flex flex-1 items-center justify-center gap-1.5 rounded-lg"
            :class="snapshot.settings.tunnelMode === mode.value
              ? 'bg-panel font-semibold shadow-[0_1px_2px_rgb(0_0_0/0.08)] dark:bg-nav-active-ring dark:shadow-none'
              : 'font-medium text-muted-foreground'"
            @click="run('set_tunnel_mode', { mode: mode.value })">
            <component :is="mode.icon" class="size-3.5" />{{ mode.label }}
          </button>
        </div>
        <Select v-if="snapshot.routingProfiles.length" :model-value="snapshot.activeRoutingProfileId ?? undefined"
          @update:model-value="(id) => run('select_routing', { id })">
          <SelectTrigger class="h-[38px]! w-full">
            <span class="flex min-w-0 items-center gap-2">
              <Route class="size-3.5 text-muted-foreground" />
              <SelectValue :placeholder="t('routingRules')" class="truncate" />
            </span>
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="routing in snapshot.routingProfiles" :key="routing.id" :value="routing.id">
              {{ routingName(routing) }}
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
    <div class="mt-2.5 grid grid-cols-2 gap-2.5">
      <div class="rounded-xl bg-surface px-3.5 py-2.5">
        <div class="text-xs text-muted-foreground">{{ t("time") }}</div>
        <div class="mt-0.5 h-6 font-mono text-base">{{ uptime }}</div>
      </div>
      <div class="rounded-xl bg-surface px-3.5 py-2.5">
        <div class="text-xs text-muted-foreground">{{ t("columnLatency") }}</div>
        <div class="mt-0.5 h-6 font-mono text-base">
          <button v-if="latency" type="button" class="block w-full text-start" :class="latency.look" @click="run('refresh_hero_ping')">
            <LoaderCircle v-if="latency.loading" class="size-3.5 animate-spin text-muted-foreground" />
            <template v-else>{{ latency.text }}</template>
          </button>
          <template v-else>—</template>
        </div>
      </div>
    </div>
  </div>
</template>
