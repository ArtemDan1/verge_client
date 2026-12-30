<script setup lang="ts">
import { ArrowLeftRight, FileText, House, Info, Route, SlidersVertical } from "@lucide/vue";
import { computed } from "vue";
import { t } from "@/i18n";
import { app } from "@/stores/app";

const section = defineModel<string>({ required: true });

const items = [
  { id: "home", label: "home", icon: House },
  { id: "settings", label: "settings", icon: SlidersVertical },
  { id: "logs", label: "logs", icon: FileText },
  { id: "connections", label: "connections", icon: ArrowLeftRight },
  { id: "routing", label: "routing", icon: Route },
] as const;
const about = { id: "about", label: "about", icon: Info } as const;

// «Позже» прячет только карточку: метка остаётся, пока версию не пропустили.
const hasUpdate = computed(() => !!app.snapshot.update && app.snapshot.update.version !== app.snapshot.settings.skippedVersion);

// На macOS заголовка нет: светофор лежит поверх сайдбара, над пунктами меню.
const mac = navigator.userAgent.includes("Mac");

const itemClass = (id: string) => [
  "flex h-[38px] w-full items-center gap-3 rounded-[10px] border px-3 text-sm font-medium transition-colors duration-100",
  section.value === id
    ? "border-nav-active-ring bg-nav-active text-foreground shadow-[0_1px_2px_rgb(28_27_24/0.08)] dark:shadow-none"
    : "border-transparent text-nav-foreground hover:bg-nav-active/60",
];
</script>

<template>
  <nav :class="mac ? 'pt-[52px]' : 'pt-3.5'" class="flex w-[232px] shrink-0 flex-col px-3.5 pb-3.5">
    <button v-for="item in items" :key="item.id" type="button" class="mb-0.5" :class="itemClass(item.id)"
      :aria-current="section === item.id ? 'page' : undefined" @click="section = item.id">
      <component :is="item.icon" class="size-[17px]" />
      <span class="flex-1 truncate text-start">{{ t(item.label) }}</span>
      <!-- Счётчик скрыт при нуле — при выключенном VPN он шум. -->
      <span v-if="item.id === 'connections' && app.connections.length" class="text-xs text-muted-foreground">{{ app.connections.length }}</span>
    </button>
    <div class="flex-1" />
    <slot name="traffic" />
    <button type="button" class="mt-1.5" :class="[itemClass(about.id), hasUpdate && 'gap-2!']" @click="section = about.id">
      <component :is="about.icon" class="size-[17px]" />
      <span class="flex-1 truncate text-start">{{ t(about.label) }}</span>
      <span v-if="hasUpdate" class="-me-1 rounded-full bg-cobalt px-1.5 py-px text-[11px] font-semibold text-white">{{ t("newBadge") }}</span>
    </button>
  </nav>
</template>
