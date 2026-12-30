<script setup lang="ts">
import { LogOut } from "@lucide/vue";
import { computed, onUnmounted, ref } from "vue";
import ConnectToggle from "@/components/ConnectToggle.vue";
import CountryChip from "@/components/CountryChip.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { formatDuration, formatSpeed, splitCountryFlag } from "@/lib/format";
import { latencyClass } from "@/lib/latency";
import { statusLook } from "@/lib/status";
import { app, run } from "@/stores/app";

// Высоты блоков держат в уме `popover_height` в tray.rs — менять вместе.
const status = computed(() => app.snapshot.status);
const look = computed(() => statusLook(status.value));
const profile = computed(() => app.snapshot.profiles.find((p) => p.id === app.snapshot.activeProfileId));

const now = ref(Date.now());
const timer = setInterval(() => (now.value = Date.now()), 1000);
onUnmounted(() => clearInterval(timer));

const subtitle = computed(() => {
  if (status.value === "connecting") return t("checkingServer");
  if (status.value !== "connected" || !app.snapshot.connectedAt) return t("clickToConnect");
  return `${formatDuration((now.value - app.snapshot.connectedAt) / 1000)}  ·  ↓ ${formatSpeed(app.traffic.down)}`;
});

const nodes = computed(() =>
  (profile.value?.nodes ?? []).map((node) => {
    const ping = app.snapshot.pings[node.address];
    const latency =
      ping?.ms != null
        ? { text: t("ms", { ms: ping.ms }), look: latencyClass(ping.ms) }
        : ping?.failure
          ? { text: t("noResponse"), look: "text-danger-text" }
          : { text: "—", look: "text-muted-foreground" };
    return { ...splitCountryFlag(node.name), latency };
  }),
);

const onKey = (e: KeyboardEvent) => e.key === "Escape" && run("close_popover");
window.addEventListener("keydown", onKey);
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="flex h-screen flex-col overflow-hidden bg-panel select-none">
    <header class="flex h-[76px] shrink-0 items-center gap-3.5 border-b px-4" :class="look.card">
      <!-- Тот же тумблер, что на главной, в 0.6 размера. -->
      <div class="h-8 w-[58px] shrink-0">
        <ConnectToggle class="origin-top-left scale-60" />
      </div>
      <div class="min-w-0 flex-1">
        <div class="truncate text-base font-bold" :class="look.title">{{ look.text }}</div>
        <div class="mt-0.5 truncate text-xs text-muted-foreground" :class="status === 'connected' && 'font-mono'">{{ subtitle }}</div>
      </div>
      <Button variant="ghost" class="size-8 p-0 text-muted-foreground" :title="t('quitVerge')" :aria-label="t('quitVerge')" @click="run('quit')">
        <LogOut class="size-4" />
      </Button>
    </header>

    <div class="flex min-h-0 flex-1 flex-col px-2 pb-2">
      <p v-if="!nodes.length" class="m-auto px-4 text-center text-xs text-muted-foreground">
        {{ t(profile ? "subscriptionHasNoServers" : "noSubscriptionsTray") }}
      </p>
      <template v-else>
        <div class="flex h-[30px] shrink-0 items-end px-2 text-xs text-muted-foreground">
          <span class="truncate">{{ t("columnServer") }} · {{ profile!.name }}</span>
        </div>
        <div class="mt-1 min-h-0 flex-1 overflow-y-auto">
          <button v-for="(node, index) in nodes" :key="index" type="button"
            class="flex h-10 w-full items-center gap-2.5 rounded-[10px] px-2.5 text-start"
            :class="profile!.selectedNodeIndex === index ? 'bg-cobalt-soft' : 'hover:bg-surface'"
            :aria-pressed="profile!.selectedNodeIndex === index"
            @click="run('select_node', { profileId: profile!.id, index })">
            <span class="size-4 shrink-0 rounded-full"
              :class="profile!.selectedNodeIndex === index ? 'border-[5px] border-cobalt dark:border-cobalt-text' : 'border-[1.5px] border-radio-off'" />
            <CountryChip v-if="node.code">{{ node.code }}</CountryChip>
            <span class="min-w-0 flex-1 truncate text-sm" :class="profile!.selectedNodeIndex === index && 'font-semibold'">{{ node.name }}</span>
            <span class="font-mono text-xs" :class="node.latency.look">{{ node.latency.text }}</span>
          </button>
        </div>
      </template>
    </div>

    <footer class="flex h-[58px] shrink-0 items-center gap-2 border-t border-divider px-4 pt-2 pb-3.5">
      <div class="flex h-[34px] flex-1 rounded-[10px] bg-chip p-[3px] text-[13px] dark:bg-chrome">
        <button v-for="mode in ['systemProxy', 'tun']" :key="mode" type="button" :aria-pressed="app.snapshot.settings.tunnelMode === mode"
          class="flex flex-1 items-center justify-center rounded-lg"
          :class="app.snapshot.settings.tunnelMode === mode
            ? 'bg-panel font-semibold shadow-[0_1px_2px_rgb(0_0_0/0.08)] dark:bg-nav-active-ring dark:shadow-none'
            : 'font-medium text-muted-foreground'"
          @click="run('set_tunnel_mode', { mode })">
          {{ mode === "tun" ? "TUN" : t("kindProxy") }}
        </button>
      </div>
      <Button variant="outline" size="sm" @click="run('open_main')">{{ t("openVerge") }}</Button>
    </footer>
  </div>
</template>
