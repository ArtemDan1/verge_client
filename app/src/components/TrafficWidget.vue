<script setup lang="ts">
import { ArrowDown, ArrowUp } from "@lucide/vue";
import { computed } from "vue";
import { formatBytes, formatSpeed } from "@/lib/format";

const props = defineProps<{ down: number; up: number; downTotal: number; upTotal: number }>();

const rows = computed(() => [
  { icon: ArrowDown, tile: "bg-success/15 text-success-text", speed: props.down, total: props.downTotal },
  { icon: ArrowUp, tile: "bg-cobalt/15 text-cobalt-text", speed: props.up, total: props.upTotal },
]);
</script>

<template>
  <div class="space-y-1.5 px-3 pt-3 pb-2">
    <div v-for="(row, i) in rows" :key="i" class="flex items-center gap-2">
      <span class="flex size-[22px] items-center justify-center rounded-md" :class="row.tile">
        <component :is="row.icon" class="size-3" />
      </span>
      <span class="flex-1 truncate font-mono text-[13px] font-medium">{{ formatSpeed(row.speed) }}</span>
      <span class="text-xs text-muted-foreground">{{ formatBytes(row.total) }}</span>
    </div>
  </div>
</template>
