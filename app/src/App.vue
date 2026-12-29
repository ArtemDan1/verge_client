<script setup lang="ts">
import { onMounted, watchEffect, ref } from "vue";
import "vue-sonner/style.css";
import AppShell from "@/components/AppShell.vue";
import { Toaster } from "@/components/ui/sonner";
import { app, start } from "@/stores/app";

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
const prefersDark = ref(systemDark.matches);
systemDark.addEventListener("change", (e) => (prefersDark.value = e.matches));

watchEffect(() => {
  const mode = app.snapshot.themeMode;
  document.documentElement.classList.toggle("dark", mode === "dark" || (mode === "system" && prefersDark.value));
});

onMounted(start);
</script>

<template>
  <AppShell />
  <Toaster position="bottom-right" />
</template>
