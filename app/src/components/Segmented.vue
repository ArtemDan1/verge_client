<script setup lang="ts" generic="T extends string | boolean">
import type { Component } from "vue";

defineProps<{ options: { value: T; label: string; icon?: Component }[] }>();
const value = defineModel<T>({ required: true });
</script>

<template>
  <div class="flex h-9 rounded-[10px] bg-chip p-[3px] text-[13px] dark:bg-chrome">
    <button v-for="option in options" :key="String(option.value)" type="button" :aria-pressed="value === option.value"
      class="flex min-w-0 flex-1 items-center justify-center gap-1.5 rounded-lg px-2 transition-colors"
      :class="value === option.value
        ? 'bg-panel font-semibold shadow-[0_1px_2px_rgb(0_0_0/0.08)] dark:bg-nav-active-ring dark:shadow-none'
        : 'font-medium text-muted-foreground'"
      @click="value = option.value">
      <component :is="option.icon" v-if="option.icon" class="size-3.5" />
      <span class="truncate">{{ option.label }}</span>
    </button>
  </div>
</template>
