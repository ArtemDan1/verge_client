<script setup lang="ts">
import { Power } from "@lucide/vue";
import { computed } from "vue";
import { t } from "@/i18n";
import { app, run } from "@/stores/app";

// Большой тумблер подключения: выключен (ручка слева), подключается (посередине),
// подключён (справа). Общий для главной и мини-окна трея.
const running = computed(() => app.snapshot.status === "connected");
const connecting = computed(() => app.snapshot.status === "connecting");

const look = computed(() => {
  if (running.value) return { track: "bg-success", knob: "translate-x-[42px] bg-white text-success-text" };
  if (connecting.value) return { track: "bg-warning-track", knob: "translate-x-[21px] bg-white text-warning-text" };
  // В тёмной теме выключенная ручка приглушена, чтобы не светить ярче экрана.
  return { track: "bg-idle-track", knob: "bg-white text-nav-foreground dark:bg-[#C9C5BB]" };
});

const toggle = () => run(running.value || connecting.value ? "disconnect" : "connect");
</script>

<template>
  <button type="button" role="switch" :aria-checked="running" :aria-label="t(running || connecting ? 'disconnect' : 'connect')" dir="ltr"
    class="h-[54px] w-24 shrink-0 rounded-full p-[5px] transition active:scale-[0.96]" :class="look.track" @click="toggle">
    <span class="flex size-11 items-center justify-center rounded-full shadow-[0_2px_6px_rgb(0_0_0/0.2)] transition-transform duration-200 ease-[cubic-bezier(0.34,1.4,0.64,1)]"
      :class="look.knob">
      <Power class="size-[18px]" />
    </span>
  </button>
</template>
