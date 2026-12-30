<script setup lang="ts">
import { ref } from "vue";
import { app } from "@/stores/app";
import { rtl } from "@/i18n";
import About from "@/views/About.vue";
import Connections from "@/views/Connections.vue";
import Logs from "@/views/Logs.vue";
import Profiles from "@/views/Profiles.vue";
import Routing from "@/views/Routing.vue";
import Settings from "@/views/Settings.vue";
import ImportDialog from "./ImportDialog.vue";
import Sidebar from "./Sidebar.vue";
import TrafficWidget from "./TrafficWidget.vue";
import UpdateCard from "./UpdateCard.vue";

const section = ref("home");
// Светофор всегда слева: в RTL он ложится на панель контента.
const mac = navigator.userAgent.includes("Mac");
</script>

<template>
  <div class="flex h-full bg-chrome">
    <!-- Окно таскают за верхнюю кромку: кнопки экранов начинаются ниже неё. -->
    <div data-tauri-drag-region class="fixed inset-x-0 top-0 z-10 h-7" />
    <Sidebar v-model="section">
      <template #traffic>
        <TrafficWidget v-bind="app.traffic" />
      </template>
    </Sidebar>
    <!-- Контент — «вставленная» панель поверх фона окна. -->
    <main :class="mac && rtl && 'pt-5'" class="my-2.5 me-2.5 min-w-0 flex-1 overflow-hidden rounded-2xl border border-panel-border bg-panel">
      <Profiles v-if="section === 'home'" />
      <Settings v-else-if="section === 'settings'" />
      <Routing v-else-if="section === 'routing'" />
      <Logs v-else-if="section === 'logs'" />
      <Connections v-else-if="section === 'connections'" />
      <About v-else />
          </main>
    <ImportDialog />
    <!-- Поверх контента в углу; на «О приложении» свой блок обновления. -->
    <UpdateCard v-if="app.snapshot.updateOffered && section !== 'about'" class="fixed end-[26px] bottom-[26px] z-20" />
  </div>
</template>
