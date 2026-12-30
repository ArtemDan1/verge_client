<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import { Input } from "@/components/ui/input";

// Значение уходит по Enter, потере фокуса и при уходе с вкладки. `parse`
// возвращает `null` для негодного ввода — поле откатывается к сохранённому.
const props = defineProps<{ value: string | number; parse?: (raw: string) => string | number | null }>();
const emit = defineEmits<{ save: [value: string | number] }>();

const draft = ref<string | number>(props.value);
watch(() => props.value, (value) => (draft.value = value));

function commit() {
  const raw = String(draft.value).trim();
  const accepted = props.parse ? props.parse(raw) : raw;
  draft.value = accepted ?? props.value;
  if (accepted !== null && accepted !== props.value) emit("save", accepted);
}
onBeforeUnmount(commit);
</script>

<template>
  <Input v-model="draft" dir="ltr" class="h-9" @blur="commit" @keydown.enter="commit" />
</template>
