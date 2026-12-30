<script setup lang="ts">
import { Search } from "@lucide/vue";
import { computed, onUnmounted, ref } from "vue";
import AppTile from "@/components/AppTile.vue";
import ConnectionDrawer from "@/components/ConnectionDrawer.vue";
import ConnectionRow from "@/components/ConnectionRow.vue";
import ScreenHeader from "@/components/ScreenHeader.vue";
import Segmented from "@/components/Segmented.vue";
import { Input } from "@/components/ui/input";
import { t } from "@/i18n";
import { formatBytes } from "@/lib/format";
import { app, type Connection, type OutboundKind } from "@/stores/app";

const grouped = ref(true);
const query = ref("");
const kind = ref<OutboundKind | null>(null);
const selected = ref<Connection | null>(null);
const kinds = [
  { id: "proxy", label: "kindProxy" },
  { id: "direct", label: "groupDirect" },
  { id: "block", label: "kindBlock" },
] as const;

// Длительность тикает независимо от снимков Clash API.
const now = ref(Date.now());
const timer = setInterval(() => (now.value = Date.now()), 1000);
onUnmounted(() => clearInterval(timer));

const found = computed(() => {
  const q = query.value.trim().toLowerCase();
  return app.connections.filter((c) => !q || [c.host, c.destinationIp, c.appName ?? ""].some((v) => v.toLowerCase().includes(q)));
});
const countOf = (k: OutboundKind) => found.value.filter((c) => c.outboundKind === k).length;
const list = computed(() =>
  found.value.filter((c) => !kind.value || c.outboundKind === kind.value).sort((a, b) => b.start - a.start),
);

const groups = computed(() => {
  const byName = new Map<string, Connection[]>();
  for (const c of list.value) {
    const name = c.appName ?? t("otherApps");
    byName.set(name, [...(byName.get(name) ?? []), c]);
  }
  const sum = (items: Connection[], key: "upload" | "download") => items.reduce((total, c) => total + c[key], 0);
  return [...byName]
    .map(([name, items]) => ({ name, items, upload: sum(items, "upload"), download: sum(items, "download") }))
    // Сверху — самые «тяжёлые» по трафику приложения.
    .sort((a, b) => b.upload + b.download - a.upload - a.download);
});

const pill = (on: boolean) =>
  ["h-8 shrink-0 rounded-full border px-3 text-[13px] font-medium", on ? "border-primary bg-primary text-primary-foreground" : "border-border"];
</script>

<template>
  <div class="flex h-full flex-col px-[26px] py-[22px]">
    <ScreenHeader :title="t('connections')">
      <template #actions>
        <Segmented v-model="grouped" class="w-[260px]" :options="[{ value: true, label: t('byApp') }, { value: false, label: t('asList') }]" />
      </template>
    </ScreenHeader>
    <div class="mt-4 flex items-center gap-1.5">
      <label class="relative me-0.5 block min-w-0 flex-1">
        <Search class="absolute start-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
        <Input v-model="query" :placeholder="t('connectionsSearchHint')" class="h-9 bg-surface ps-9" />
      </label>
      <button type="button" :class="pill(!kind)" :aria-pressed="!kind" @click="kind = null">{{ t("all") }} · {{ found.length }}</button>
      <button v-for="k in kinds" :key="k.id" type="button" :class="pill(kind === k.id)" :aria-pressed="kind === k.id"
        @click="kind = kind === k.id ? null : k.id">
        {{ t(k.label) }} · {{ countOf(k.id) }}
      </button>
    </div>
    <div class="mt-3.5 min-h-0 flex-1 overflow-y-auto">
      <p v-if="!app.connections.length" class="flex h-full items-center justify-center text-muted-foreground">
        {{ app.snapshot.status === "connected" ? t("noActiveConnections") : t("vpnDisconnected") }}
      </p>
      <p v-else-if="!list.length" class="flex h-full items-center justify-center text-muted-foreground">{{ t("nothingFound") }}</p>
      <div v-else-if="grouped" class="space-y-2.5">
        <section v-for="group in groups" :key="group.name" class="overflow-hidden rounded-[14px] border border-panel-border">
          <header class="flex items-center bg-surface-header px-3.5 py-2.5">
            <AppTile :name="group.name" />
            <span class="ms-3 min-w-0 flex-1 truncate text-sm font-semibold">{{ group.name }}</span>
            <span class="text-[13px] text-muted-foreground">{{ t("connectionCount", { count: group.items.length }) }}</span>
            <span class="ms-4 w-[170px] text-end font-mono text-xs whitespace-nowrap text-muted-foreground" dir="ltr">
              ↑ {{ formatBytes(group.upload) }}  ↓ {{ formatBytes(group.download) }}
            </span>
          </header>
          <ConnectionRow v-for="c in group.items" :key="c.id" :conn="c" :now="now" class="border-t border-divider" @click="selected = c" />
        </section>
      </div>
      <div v-else class="overflow-hidden rounded-[14px] border border-panel-border">
        <ConnectionRow v-for="c in list" :key="c.id" :conn="c" :now="now" show-app class="border-divider not-first:border-t" @click="selected = c" />
      </div>
    </div>
    <ConnectionDrawer v-model="selected" :now="now" />
  </div>
</template>
