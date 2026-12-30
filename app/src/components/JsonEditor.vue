<script setup lang="ts">
import { computed, ref } from "vue";

// Обычное поле с номерами строк: подсветка не стоит зависимости на редактор кода.
const text = defineModel<string>({ required: true });
const lines = computed(() => text.value.split("\n").map((_, i) => i + 1).join("\n"));
const gutter = ref<HTMLElement>();

// Tab вставляет отступ, а не уводит фокус — привычно для редактора кода.
function indent(event: KeyboardEvent) {
  const field = event.target as HTMLTextAreaElement;
  field.setRangeText("  ", field.selectionStart, field.selectionEnd, "end");
  text.value = field.value;
}
</script>

<template>
  <div dir="ltr" class="flex h-[360px] rounded-md border border-border font-mono text-[13px] leading-[1.4]">
    <pre ref="gutter" aria-hidden="true" class="w-10 shrink-0 overflow-hidden py-2 ps-2 text-end text-muted-foreground">{{ lines }}</pre>
    <textarea v-model="text" spellcheck="false" wrap="off" class="min-w-0 flex-1 resize-none bg-transparent p-2 outline-none"
      @keydown.tab.exact.prevent="indent" @scroll="gutter!.scrollTop = ($event.target as HTMLElement).scrollTop" />
  </div>
</template>
