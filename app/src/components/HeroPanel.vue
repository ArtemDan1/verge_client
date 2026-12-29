<script setup lang="ts">
import { Globe, Network, Power, Route } from "@lucide/vue";
import { computed, onUnmounted, ref } from "vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatDuration, splitCountryFlag } from "@/lib/format";
import { app, run } from "@/stores/app";
import { t } from "@/strings";
import CountryChip from "./CountryChip.vue";

const snapshot = computed(() => app.snapshot);
const running = computed(() => snapshot.value.status === "connected");
const connecting = computed(() => snapshot.value.status === "connecting");

const profile = computed(() => snapshot.value.profiles.find((p) => p.id === snapshot.value.activeProfileId));
const node = computed(() => {
  const index = profile.value?.selectedNodeIndex;
  return index == null ? undefined : profile.value?.nodes[index];
});
const nodeName = computed(() => node.value && splitCountryFlag(node.value.name));

const look = computed(() => {
  if (running.value)
    return { card: "bg-success-soft border-success-border", title: "text-success-text", text: t.connected, track: "bg-success", knob: "translate-x-[42px] bg-white text-success-text" };
  if (connecting.value)
    return { card: "bg-warning-soft border-warning-border", title: "text-warning-text", text: t.connecting, track: "bg-warning-track", knob: "translate-x-[21px] bg-white text-warning-text" };
  // В тёмной теме выключенная ручка приглушена, чтобы не светить ярче экрана.
  return { card: "bg-surface-header border-panel-border", title: "text-foreground", text: t.notConnected, track: "bg-idle-track", knob: "bg-white text-nav-foreground dark:bg-[#C9C5BB]" };
});

const now = ref(Date.now());
const timer = setInterval(() => (now.value = Date.now()), 1000);
onUnmounted(() => clearInterval(timer));
const uptime = computed(() =>
  running.value && snapshot.value.connectedAt ? formatDuration((now.value - snapshot.value.connectedAt) / 1000) : "—",
);

function toggle() {
  void run(running.value || connecting.value ? "disconnect" : "connect");
}
</script>

<template>
  <div>
    <div class="flex items-center gap-[22px] rounded-2xl border px-[22px] py-5 transition-colors duration-200" :class="look.card">
      <button type="button" role="switch" :aria-checked="running" :aria-label="running || connecting ? t.disconnect : t.connect"
        class="h-[54px] w-24 shrink-0 rounded-full p-[5px] transition active:scale-[0.96]" :class="look.track" @click="toggle">
        <span class="flex size-11 items-center justify-center rounded-full shadow-[0_2px_6px_rgb(0_0_0/0.2)] transition-transform duration-200 ease-[cubic-bezier(0.34,1.4,0.64,1)]"
          :class="look.knob">
          <Power class="size-[18px]" />
        </span>
      </button>
      <div class="min-w-0 flex-1">
        <div class="text-2xl font-bold tracking-tight" :class="look.title">{{ look.text }}</div>
        <div class="mt-1 flex items-center gap-2 text-muted-foreground">
          <CountryChip v-if="nodeName?.code">{{ nodeName.code }}</CountryChip>
          <span class="truncate">
            {{ nodeName ? [nodeName.name, profile?.name].filter(Boolean).join("  ·  ") : t.chooseServerBelow }}
          </span>
        </div>
      </div>
      <div class="w-[236px] shrink-0 space-y-2">
        <div class="flex h-[38px] rounded-[10px] bg-chip p-[3px] text-[13px] dark:bg-chrome">
          <span class="flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-panel font-semibold shadow-[0_1px_2px_rgb(0_0_0/0.08)] dark:bg-nav-active-ring dark:shadow-none">
            <Globe class="size-3.5" />{{ t.kindProxy }}
          </span>
          <span class="flex flex-1 items-center justify-center gap-1.5 font-medium text-muted-foreground opacity-60" :title="t.tunLater">
            <Network class="size-3.5" />TUN
          </span>
        </div>
        <Select v-if="snapshot.routingProfiles.length" :model-value="snapshot.activeRoutingProfileId ?? undefined"
          @update:model-value="(id) => run('select_routing', { id })">
          <SelectTrigger class="h-[38px]! w-full">
            <span class="flex min-w-0 items-center gap-2">
              <Route class="size-3.5 text-muted-foreground" />
              <SelectValue :placeholder="t.routingRules" class="truncate" />
            </span>
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="routing in snapshot.routingProfiles" :key="routing.id" :value="routing.id">
              {{ routing.name }}
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
    <div class="mt-2.5 grid grid-cols-2 gap-2.5">
      <div v-for="tile in [{ label: t.time, value: uptime }, { label: t.latency, value: '—' }]" :key="tile.label"
        class="rounded-xl bg-surface px-3.5 py-2.5">
        <div class="text-xs text-muted-foreground">{{ tile.label }}</div>
        <div class="mt-0.5 h-6 font-mono text-base">{{ tile.value }}</div>
      </div>
    </div>
  </div>
</template>
