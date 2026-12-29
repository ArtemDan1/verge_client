<script setup lang="ts">
import { ArrowLeftRight, FileText, House, Info, Route, SlidersVertical } from "@lucide/vue";
import { t } from "@/strings";
import VergeMark from "./VergeMark.vue";

const section = defineModel<string>({ required: true });

const items = [
  { id: "home", label: t.home, icon: House },
  { id: "settings", label: t.settings, icon: SlidersVertical },
  { id: "logs", label: t.logs, icon: FileText },
  { id: "connections", label: t.connections, icon: ArrowLeftRight },
  { id: "routing", label: t.routing, icon: Route },
];
const about = { id: "about", label: t.about, icon: Info };

const itemClass = (id: string) => [
  "flex h-[38px] w-full items-center gap-3 rounded-[10px] border px-3 text-sm font-medium transition-colors duration-100",
  section.value === id
    ? "border-nav-active-ring bg-nav-active text-foreground shadow-[0_1px_2px_rgb(28_27_24/0.08)] dark:shadow-none"
    : "border-transparent text-nav-foreground hover:bg-nav-active/60",
];
</script>

<template>
  <nav class="flex w-[232px] shrink-0 flex-col px-3.5 pt-[18px] pb-3.5">
    <div class="flex items-center gap-2.5 px-2 pt-0.5 pb-5">
      <VergeMark />
      <span class="text-lg font-bold tracking-tight">Verge</span>
    </div>
    <button v-for="item in items" :key="item.id" type="button" class="mb-0.5" :class="itemClass(item.id)"
      :aria-current="section === item.id ? 'page' : undefined" @click="section = item.id">
      <component :is="item.icon" class="size-[17px]" />
      <span class="truncate">{{ item.label }}</span>
    </button>
    <div class="flex-1" />
    <slot name="traffic" />
    <button type="button" class="mt-1.5" :class="itemClass(about.id)" @click="section = about.id">
      <component :is="about.icon" class="size-[17px]" />
      <span class="truncate">{{ about.label }}</span>
    </button>
  </nav>
</template>
