<script setup lang="ts">
import { X } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet";
import { t } from "@/i18n";
import { formatBytes, formatDate, formatDuration } from "@/lib/format";
import { formatClock } from "@/lib/time";
import { app, type Connection } from "@/stores/app";
import RouteChip from "./RouteChip.vue";

const selected = defineModel<Connection | null>({ required: true });
defineProps<{ now: number }>();

// Следим за живым списком: байты обновляются, а закрытое соединение
// помечается, но панель из-под курсора не пропадает.
const live = computed(() => app.connections.find((c) => c.id === selected.value?.id));
const conn = ref<Connection | null>(null);
watch([selected, live], () => (conn.value = live.value ?? selected.value ?? conn.value), { immediate: true });
const closed = computed(() => !!selected.value && !live.value);

const dot = { proxy: "bg-cobalt", direct: "bg-success", block: "bg-danger" };

const rows = (c: Connection, now: number) => [
  { label: t("fieldApp"), value: c.appName ?? "—" },
  { label: t("fieldProcessPath"), value: c.processPath, mono: true },
  { label: t("fieldNetwork"), value: c.sniffedType ? `${c.network} / ${c.sniffedType}` : c.network, mono: true },
  { label: t("fieldSource"), value: c.source, mono: true },
  { label: t("fieldDestination"), value: `${c.destinationIp}:${c.destinationPort}`, mono: true },
  { label: t("fieldDomain"), value: c.host, mono: true },
  { label: t("fieldChain"), value: c.chainLabel },
  { label: t("fieldRule"), value: c.rule, mono: true },
  { label: "Payload", value: c.rulePayload, mono: true },
  { label: t("fieldDuration"), value: formatDuration((now - c.start) / 1000), mono: true },
  { label: t("fieldStart"), value: `${formatDate(c.start)} ${formatClock(c.start)}`, mono: true },
  { label: "ID", value: c.id, mono: true },
];
</script>

<template>
  <Sheet :open="!!selected" @update:open="(open) => open || (selected = null)">
    <SheetContent v-if="conn" :show-close-button="false" :aria-describedby="undefined"
      class="w-[380px]! max-w-[380px]! gap-0 border-panel-border bg-panel text-[13px]">
      <div class="flex items-start gap-2.5 ps-5 pe-3 pt-[18px]">
        <span class="mt-[7px] size-[9px] shrink-0 rounded-full" :class="dot[conn.outboundKind]" />
        <div class="min-w-0 flex-1">
          <SheetTitle class="line-clamp-2 text-[17px] font-semibold break-all">{{ conn.title }}</SheetTitle>
          <div class="mt-1 flex flex-wrap items-center gap-2">
            <RouteChip :kind="conn.outboundKind" />
            <span v-if="closed" class="text-xs text-muted-foreground">{{ t("connectionClosed") }}</span>
          </div>
        </div>
        <Button variant="ghost" size="icon" :aria-label="t('close')" @click="selected = null"><X class="size-[18px]" /></Button>
      </div>
      <div class="grid grid-cols-2 gap-2 px-5 pt-4 pb-1">
        <div class="rounded-[10px] bg-surface px-3 py-2.5">
          <div class="text-[11px] text-muted-foreground">{{ t("sent") }}</div>
          <div class="mt-0.5 font-mono text-[15px] text-cobalt-text">{{ formatBytes(conn.upload) }}</div>
        </div>
        <div class="rounded-[10px] bg-surface px-3 py-2.5">
          <div class="text-[11px] text-muted-foreground">{{ t("received") }}</div>
          <div class="mt-0.5 font-mono text-[15px] text-success-text">{{ formatBytes(conn.download) }}</div>
        </div>
      </div>
      <dl class="min-h-0 flex-1 overflow-y-auto px-5 pt-2 pb-5 select-text">
        <div v-for="row in rows(conn, now)" :key="row.label" class="flex border-b border-divider py-[9px]">
          <dt class="w-28 shrink-0 text-xs text-muted-foreground">{{ row.label }}</dt>
          <dd class="min-w-0 flex-1 break-all" :class="row.mono && 'font-mono text-xs'">{{ row.value || "—" }}</dd>
        </div>
      </dl>
    </SheetContent>
  </Sheet>
</template>
