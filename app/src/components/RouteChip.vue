<script setup lang="ts">
import { t } from "@/i18n";
import type { OutboundKind } from "@/stores/app";

defineProps<{ kind: OutboundKind }>();

const looks = {
  proxy: { class: "bg-cobalt-chip text-cobalt-text", label: "kindProxyShort" },
  direct: { class: "bg-success-chip text-success-text", label: "direct" },
  block: { class: "bg-danger-soft text-danger-text", label: "kindBlockShort" },
} as const;
</script>

<template>
  <span class="inline-block rounded-full px-2 py-0.5 text-xs font-semibold" :class="looks[kind].class">{{ t(looks[kind].label) }}</span>
</template>
