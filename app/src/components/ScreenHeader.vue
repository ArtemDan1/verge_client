<script setup lang="ts">
defineProps<{ title: string }>();
</script>

<template>
  <header class="flex items-center gap-2">
    <div class="min-w-0 flex-1">
      <h1 class="text-[22px] leading-tight font-bold tracking-tight">{{ title }}</h1>
      <p v-if="$slots.default" class="mt-0.5 text-[13px] text-muted-foreground"><slot /></p>
    </div>
    <slot name="actions" />
  </header>
</template>
