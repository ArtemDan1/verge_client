<script setup lang="ts">
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Clipboard, Search, Trash2 } from "@lucide/vue";
import { computed, ref } from "vue";
import ScreenHeader from "@/components/ScreenHeader.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { t } from "@/i18n";
import { formatClock } from "@/lib/time";
import { app, clearLogs, type LogEntry, type LogLevel, type LogOrigin } from "@/stores/app";

const origins: Record<LogOrigin, { label: string; color: string }> = {
  app: { label: "app", color: "var(--origin-app)" },
  singbox: { label: "sing-box", color: "var(--cobalt-text)" },
  xray: { label: "xray", color: "var(--origin-xray)" },
};
const levels: Record<LogLevel, string> = {
  trace: "var(--muted-foreground)",
  debug: "var(--muted-foreground)",
  info: "var(--success-text)",
  warn: "var(--warning-text)",
  error: "var(--danger-text)",
};

// Пустой набор — «всё»: погасив последний чип, нельзя решить, что логи пропали.
const activeOrigins = ref(new Set<LogOrigin>());
const activeLevels = ref(new Set<LogLevel>());
const query = ref("");

function toggle<T>(set: Set<T>, value: T) {
  if (!set.delete(value)) set.add(value);
}

function reset() {
  activeOrigins.value.clear();
  activeLevels.value.clear();
}

const text = (e: LogEntry) => (e.msg ? t(e.msg.key, e.msg.args) : e.message);
const clock = (e: LogEntry) => e.time ?? formatClock(e.received);

const shown = computed(() => {
  const q = query.value.toLowerCase();
  return app.logs.filter(
    (e) =>
      (!activeLevels.value.size || activeLevels.value.has(e.level)) &&
      (!activeOrigins.value.size || activeOrigins.value.has(e.origin)) &&
      (!q || text(e).toLowerCase().includes(q) || !!e.source?.toLowerCase().includes(q)),
  );
});

const copy = () =>
  writeText(
    shown.value
      .map((e) => `${clock(e)} ${e.level.toUpperCase().padEnd(5)} ${e.source ? `${e.source}: ` : ""}${text(e)}`)
      .join("\n"),
  );

const chip = (active: boolean, color: string) =>
  active
    ? { color, backgroundColor: `color-mix(in srgb, ${color} 14%, transparent)`, borderColor: `color-mix(in srgb, ${color} 45%, transparent)` }
    : undefined;
const tag = (color: string, strength: number) => ({ color, backgroundColor: `color-mix(in srgb, ${color} ${strength}%, transparent)` });
</script>

<template>
  <div class="flex h-full flex-col px-[26px] py-[22px]">
    <ScreenHeader :title="t('logs')">
      {{ t("usedOfTotal", { used: shown.length, total: app.logs.length }) }}
      <template #actions>
        <Button variant="outline" @click="copy"><Clipboard />{{ t("copy") }}</Button>
        <Button variant="outline" class="text-danger-text" @click="clearLogs"><Trash2 />{{ t("clear") }}</Button>
      </template>
    </ScreenHeader>
    <label class="relative mt-4 block">
      <Search class="absolute start-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input v-model="query" :placeholder="t('searchLogs')" class="h-9 bg-surface ps-9" />
    </label>
    <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
      <button v-for="(origin, id) in origins" :key="id" type="button" :aria-pressed="activeOrigins.has(id)"
        class="rounded-full border px-2.5 py-[3px] text-[11px] font-semibold tracking-wide text-muted-foreground hover:bg-surface"
        :style="chip(activeOrigins.has(id), origin.color)" @click="toggle(activeOrigins, id)">
        {{ origin.label }}
      </button>
      <span class="mx-2 h-5 w-px bg-border" />
      <button v-for="(color, id) in levels" :key="id" type="button" :aria-pressed="activeLevels.has(id)"
        class="rounded-full border px-2.5 py-[3px] text-[11px] font-semibold tracking-wide text-muted-foreground uppercase hover:bg-surface"
        :style="chip(activeLevels.has(id), color)" @click="toggle(activeLevels, id)">
        {{ id }}
      </button>
      <Button v-if="activeLevels.size || activeOrigins.size" variant="ghost" size="sm" @click="reset">{{ t("reset") }}</Button>
    </div>
    <!-- Обратный порядок прижимает список к низу: новые строки видны без прокрутки. -->
    <div class="mt-3 flex min-h-0 flex-1 flex-col-reverse overflow-y-auto rounded-xl border border-panel-border bg-panel py-1 select-text">
      <p v-if="!shown.length" class="m-auto text-muted-foreground">
        {{ app.logs.length ? t("nothingMatchesFilter") : t("noLogsYet") }}
      </p>
      <div v-for="e in [...shown].reverse()" :key="e.id" dir="ltr"
        class="flex items-start border-b border-divider px-3.5 py-[5px] font-mono text-xs leading-[1.45]"
        :class="e.level === 'error' && 'bg-danger-soft/50'">
        <span class="me-2.5 text-muted-foreground">{{ clock(e) }}</span>
        <span class="me-1.5 w-14 shrink-0">
          <span class="rounded px-1.5 py-px text-[10px] font-bold tracking-wide uppercase" :style="tag(levels[e.level], 16)">{{ e.level }}</span>
        </span>
        <span class="me-2 w-[68px] shrink-0">
          <span class="rounded px-1.5 py-px text-[10px] font-bold tracking-wide" :style="tag(origins[e.origin].color, 10)">{{ origins[e.origin].label }}</span>
        </span>
        <span class="min-w-0 flex-1 break-words">
          <span v-if="e.source" class="me-2 font-semibold text-muted-foreground">{{ e.source }}</span>{{ text(e) }}
        </span>
      </div>
    </div>
  </div>
</template>
