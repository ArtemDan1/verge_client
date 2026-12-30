<script setup lang="ts">
import { X } from "@lucide/vue";
import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { hotkeyLabel, hotkeyOf } from "@/lib/hotkey";

// Клик — ждём нажатия, Esc — отмена, крестик — снять сочетание.
const props = defineProps<{ value: string }>();
const emit = defineEmits<{ change: [value: string] }>();

const mac = navigator.userAgent.includes("Mac");
const recording = ref(false);
const needsModifier = ref(false);

const text = computed(() => {
  if (recording.value) return t(needsModifier.value ? "hotkeyNeedsModifier" : "hotkeyPress");
  return props.value ? hotkeyLabel(props.value, mac) : t("hotkeyNotSet");
});

function toggle(event: MouseEvent) {
  recording.value = !recording.value;
  needsModifier.value = false;
  // WebKit по клику не фокусирует кнопку, а без фокуса клавиши не придут.
  if (recording.value) (event.currentTarget as HTMLElement).focus();
}

function onKey(e: KeyboardEvent) {
  if (!recording.value) return;
  e.preventDefault();
  if (e.key === "Escape") return void (recording.value = false);
  const hotkey = hotkeyOf(e);
  // Модификатор сам по себе или неназначаемая клавиша — ждём дальше.
  if (!hotkey) return;
  if (!hotkey.valid) return void (needsModifier.value = true);
  recording.value = false;
  emit("change", hotkey.value);
}
</script>

<template>
  <div class="flex items-center gap-1.5">
    <Button variant="outline" size="sm" class="min-w-[120px]"
      :class="recording ? (needsModifier ? 'text-danger-text' : 'text-muted-foreground') : value && 'font-mono'"
      @click="toggle" @keydown="onKey" @blur="recording = false">
      {{ text }}
    </Button>
    <Button v-if="value && !recording" variant="ghost" class="size-8 p-0" :title="t('hotkeyClear')" :aria-label="t('hotkeyClear')" @click="emit('change', '')">
      <X class="size-4" />
    </Button>
  </div>
</template>
