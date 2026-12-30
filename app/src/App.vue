<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ConfigProvider } from "reka-ui";
import { onMounted, watchEffect, ref } from "vue";
import "vue-sonner/style.css";
import AppShell from "@/components/AppShell.vue";
import TrayPopover from "@/views/TrayPopover.vue";
import { Toaster } from "@/components/ui/sonner";
import { rtl } from "@/i18n";
import { app, start } from "@/stores/app";

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
const prefersDark = ref(systemDark.matches);
systemDark.addEventListener("change", (e) => (prefersDark.value = e.matches));

watchEffect(() => {
  const mode = app.snapshot.settings.themeMode;
  document.documentElement.classList.toggle("dark", mode === "dark" || (mode === "system" && prefersDark.value));
});

// Мини-окно трея — второе окно с той же страницей.
const popover = getCurrentWindow().label === "popover";

onMounted(start);
</script>

<template>
  <!-- Выпадающие списки и меню сами направление документа не читают. -->
  <ConfigProvider :dir="rtl ? 'rtl' : 'ltr'">
    <TrayPopover v-if="popover" />
    <AppShell v-else />
    <Toaster :position="rtl ? 'bottom-left' : 'bottom-right'" :dir="rtl ? 'rtl' : 'ltr'" />
  </ConfigProvider>
</template>
