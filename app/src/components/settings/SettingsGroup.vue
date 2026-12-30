<script setup lang="ts">
// Подпись над карточкой; строки разделяются линиями.
defineProps<{ title?: string; padded?: boolean }>();
</script>

<template>
  <section class="mb-5">
    <h2 v-if="title" class="mb-2 text-[13px] font-semibold text-muted-foreground">{{ title }}</h2>
    <div class="overflow-hidden rounded-[14px] border border-panel-border bg-panel" :class="padded ? 'p-4' : 'divide-y divide-divider'">
      <slot />
    </div>
  </section>
</template>
