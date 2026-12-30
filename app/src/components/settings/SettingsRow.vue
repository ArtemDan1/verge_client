<script setup lang="ts">
// `wide` — поле во всю ширину под подписью, для длинных значений.
defineProps<{ label: string; description?: string; wide?: boolean }>();
</script>

<template>
  <div class="px-4 py-3.5" :class="!wide && 'flex items-center gap-6'">
    <div class="min-w-0 flex-1">
      <div class="text-sm leading-snug font-medium">{{ label }}</div>
      <div v-if="description" class="mt-[3px] text-[13px] leading-snug text-muted-foreground">{{ description }}</div>
    </div>
    <div :class="wide ? 'mt-2.5' : 'shrink-0'"><slot /></div>
  </div>
</template>
