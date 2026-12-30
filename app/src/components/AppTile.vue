<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{ name: string }>();
// Цвет стабилен для имени.
const color = computed(() => {
  let hash = 0;
  for (const char of props.name) hash = (hash * 31 + char.codePointAt(0)!) | 0;
  return `var(--tile-${(Math.abs(hash) % 7) + 1})`;
});
</script>

<template>
  <span class="flex size-[30px] shrink-0 items-center justify-center rounded-lg text-sm font-bold text-white" :style="{ backgroundColor: color }">
    {{ [...name][0]?.toUpperCase() ?? "?" }}
  </span>
</template>
