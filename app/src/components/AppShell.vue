<script setup lang="ts">
import { ref } from "vue";
import { app } from "@/stores/app";
import { t } from "@/strings";
import Profiles from "@/views/Profiles.vue";
import Sidebar from "./Sidebar.vue";
import TrafficWidget from "./TrafficWidget.vue";

const section = ref("home");
</script>

<template>
  <div class="flex h-full bg-chrome">
    <Sidebar v-model="section">
      <template #traffic>
        <TrafficWidget v-bind="app.traffic" />
      </template>
    </Sidebar>
    <!-- Контент — «вставленная» панель поверх фона окна. -->
    <main class="my-2.5 me-2.5 min-w-0 flex-1 overflow-hidden rounded-2xl border border-panel-border bg-panel">
      <Profiles v-if="section === 'home'" />
      <div v-else class="p-6 text-muted-foreground">{{ t.later }}</div>
    </main>
  </div>
</template>
