<script setup lang="ts">
import { LoaderCircle } from "@lucide/vue";
import { computed } from "vue";
import { t } from "@/i18n";
import { latencyBar, latencyClass } from "@/lib/latency";
import type { Ping } from "@/stores/app";

// Клик — перезамер.
const props = defineProps<{ ping?: Ping }>();
defineEmits<{ ping: [] }>();

const view = computed(() => {
  const { ms = null, failure = null } = props.ping ?? {};
  if (ms != null) return { width: Math.min(1, Math.max(0.06, ms / 500)), bar: latencyBar(ms), label: t("ms", { ms }), text: latencyClass(ms) };
  if (failure) return { width: 1, bar: "bg-panel-border", label: t(failure === "timeout" ? "timeout" : "error"), text: "text-danger-text" };
  return { width: 0, bar: "", label: "—", text: "text-muted-foreground" };
});
</script>

<template>
  <button type="button" class="flex w-[136px] shrink-0 items-center gap-2 text-start" :aria-label="t('ping')" :disabled="ping?.loading" @click="$emit('ping')">
    <LoaderCircle v-if="ping?.loading" class="size-3.5 animate-spin text-muted-foreground" />
    <template v-else>
      <span class="h-1.5 w-14 shrink-0 overflow-hidden rounded-full bg-chip">
        <span class="block h-full rounded-full" :class="view.bar" :style="{ width: `${view.width * 100}%` }" />
      </span>
      <span class="truncate font-mono text-xs" :class="view.text">{{ view.label }}</span>
    </template>
  </button>
</template>
