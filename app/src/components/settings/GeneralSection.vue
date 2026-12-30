<script setup lang="ts">
import { computed } from "vue";
import HotkeyField from "@/components/HotkeyField.vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { languages, t } from "@/i18n";
import { app, updateSettings } from "@/stores/app";
import SettingsGroup from "./SettingsGroup.vue";
import SettingsInput from "./SettingsInput.vue";
import SettingsRow from "./SettingsRow.vue";

const settings = computed(() => app.snapshot.settings);
const themes = [
  { id: "light", label: "themeLight" },
  { id: "dark", label: "themeDark" },
  { id: "system", label: "themeSystem" },
] as const;

const port = (raw: string) => {
  const value = Number(raw);
  return Number.isInteger(value) && value > 0 && value < 65536 ? value : null;
};
</script>

<template>
  <SettingsGroup :title="t('theme')" padded>
    <div class="grid grid-cols-3 gap-2.5">
      <button v-for="theme in themes" :key="theme.id" type="button" :aria-pressed="settings.themeMode === theme.id"
        class="rounded-xl bg-panel text-start"
        :class="settings.themeMode === theme.id ? 'border-2 border-cobalt p-[9px] dark:border-cobalt-text' : 'border border-panel-border p-2.5'"
        @click="updateSettings({ themeMode: theme.id })">
        <!-- Миниатюра окна: сайдбар и панель, в цветах своей темы. -->
        <span class="flex h-14 overflow-hidden rounded-lg border border-panel-border" dir="ltr">
          <template v-if="theme.id === 'system'">
            <span class="light-preview flex-1 bg-chrome" />
            <span class="dark flex-1 bg-panel" />
          </template>
          <span v-else class="flex flex-1" :class="theme.id === 'dark' ? 'dark' : 'light-preview'">
            <span class="flex-[3] bg-chrome" />
            <span class="flex-[7] bg-panel" />
          </span>
        </span>
        <span class="mt-2 block text-[13px]" :class="settings.themeMode === theme.id ? 'font-semibold' : 'font-medium'">{{ t(theme.label) }}</span>
      </button>
    </div>
  </SettingsGroup>
  <SettingsGroup :title="t('language')">
    <SettingsRow :label="t('interfaceLanguage')">
      <Select :model-value="settings.language" @update:model-value="(language) => updateSettings({ language: String(language) })">
        <SelectTrigger class="w-[200px]"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="system">{{ t("languageSystem") }}</SelectItem>
          <SelectItem v-for="(name, code) in languages" :key="code" :value="code">{{ name }}</SelectItem>
        </SelectContent>
      </Select>
    </SettingsRow>
  </SettingsGroup>
  <SettingsGroup :title="t('startup')">
    <SettingsRow :label="t('autostart')" :description="t('autostartDescription')">
      <Switch dir="ltr" :model-value="settings.autostart" @update:model-value="(autostart: boolean) => updateSettings({ autostart })" />
    </SettingsRow>
  </SettingsGroup>
  <SettingsGroup :title="t('hotkeys')">
    <SettingsRow :label="t('toggleHotkey')" :description="t(app.snapshot.hotkeyFailed ? 'hotkeyTaken' : 'toggleHotkeyDescription')">
      <HotkeyField :value="settings.toggleHotkey" @change="(toggleHotkey) => updateSettings({ toggleHotkey })" />
    </SettingsRow>
  </SettingsGroup>
  <SettingsGroup :title="t('kindProxy')">
    <SettingsRow :label="t('localProxyPort')" :description="t('localProxyPortDescription')">
      <SettingsInput :value="settings.localPort" :parse="port" class="w-[120px] text-end" @save="(v) => updateSettings({ localPort: Number(v) })" />
    </SettingsRow>
  </SettingsGroup>
</template>
