<script setup lang="ts">
import { computed, ref } from "vue";
import ScreenHeader from "@/components/ScreenHeader.vue";
import GeneralSection from "@/components/settings/GeneralSection.vue";
import SettingsGroup from "@/components/settings/SettingsGroup.vue";
import SettingsInput from "@/components/settings/SettingsInput.vue";
import SettingsRow from "@/components/settings/SettingsRow.vue";
import TunSection from "@/components/settings/TunSection.vue";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { t } from "@/i18n";
import { app, run, updateNetwork, updateSettings } from "@/stores/app";

const tabs = ["general", "TUN", "DNS", "TLS", "network", "ping"] as const;
const tab = ref<(typeof tabs)[number]>("general");
const label = (id: (typeof tabs)[number]) => (id === "general" || id === "network" || id === "ping" ? t(id) : id);

const settings = computed(() => app.snapshot.settings);
const network = computed(() => app.snapshot.networkSettings);

const interval = (raw: string) => {
  const value = Number(raw);
  return Number.isInteger(value) && value >= 1 ? Math.min(value, 3600) : null;
};
// Нужны и схема, и хост.
const probeUrl = (raw: string) => (/^[a-z][a-z0-9+.-]*:\/\/[^/?#]+/i.test(raw) ? raw : null);
</script>

<template>
  <div class="flex h-full flex-col px-[26px] pt-[22px]">
    <ScreenHeader :title="t('settings')">
      <!-- Конфиг живого подключения собран на старых настройках; сами его не рвём. -->
      <template v-if="app.snapshot.status === 'connected'" #actions>
        <span class="text-[13px] text-warning-text">{{ t("changesApplyAfterReconnect") }}</span>
        <Button size="sm" @click="run('reconnect')">{{ t("reconnect") }}</Button>
      </template>
    </ScreenHeader>
    <div class="mt-3.5 flex border-b border-panel-border" role="tablist">
      <button v-for="id in tabs" :key="id" type="button" role="tab" :aria-selected="tab === id"
        class="-mb-px h-[38px] border-b-2 px-3 text-sm"
        :class="tab === id ? 'border-cobalt font-semibold dark:border-cobalt-text' : 'border-transparent font-medium text-muted-foreground'"
        @click="tab = id">
        {{ label(id) }}
      </button>
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto pt-[18px] pb-[22px]">
      <GeneralSection v-if="tab === 'general'" />
      <TunSection v-else-if="tab === 'TUN'" />
      <SettingsGroup v-else-if="tab === 'DNS'">
        <SettingsRow :label="t('dnsHijack')" :description="t('dnsHijackDescription')">
          <Switch dir="ltr" :model-value="network.dnsHijack" @update:model-value="(dnsHijack: boolean) => updateNetwork({ dnsHijack })" />
        </SettingsRow>
        <SettingsRow :label="t('dnsProxy')" :description="t('dnsProxyDescription')" wide>
          <SettingsInput :value="network.proxyDnsServer" @save="(v) => updateNetwork({ proxyDnsServer: String(v) })" />
        </SettingsRow>
        <SettingsRow :label="t('dnsDirect')" :description="t('dnsDirectDescription')" wide>
          <SettingsInput :value="network.directDnsServer" @save="(v) => updateNetwork({ directDnsServer: String(v) })" />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup v-else-if="tab === 'TLS'">
        <SettingsRow :label="t('skipCertVerify')" :description="t('skipCertVerifyDescription')">
          <Switch dir="ltr" :model-value="network.tlsSkipCertVerify" @update:model-value="(tlsSkipCertVerify: boolean) => updateNetwork({ tlsSkipCertVerify })" />
        </SettingsRow>
        <SettingsRow :label="t('tlsFragment')" :description="t('tlsFragmentDescription')">
          <Switch dir="ltr" :model-value="network.tlsFragmentEnabled" @update:model-value="(tlsFragmentEnabled: boolean) => updateNetwork({ tlsFragmentEnabled })" />
        </SettingsRow>
        <template v-if="network.tlsFragmentEnabled">
          <SettingsRow :label="t('tlsRecordFragment')" :description="t('tlsRecordFragmentDescription')">
            <Switch dir="ltr" :model-value="network.tlsRecordFragment" @update:model-value="(tlsRecordFragment: boolean) => updateNetwork({ tlsRecordFragment })" />
          </SettingsRow>
          <SettingsRow :label="t('fallbackDelay')" :description="t('fallbackDelayDescription')">
            <SettingsInput :value="network.tlsFragmentFallbackDelay" class="w-[120px] text-end"
              @save="(v) => updateNetwork({ tlsFragmentFallbackDelay: String(v) })" />
          </SettingsRow>
        </template>
      </SettingsGroup>
      <SettingsGroup v-else-if="tab === 'network'">
        <SettingsRow label="IPv6" :description="t('ipv6Description')">
          <Switch dir="ltr" :model-value="network.ipv6Enabled" @update:model-value="(ipv6Enabled: boolean) => updateNetwork({ ipv6Enabled })" />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup v-else>
        <SettingsRow :label="t('showPing')" :description="t('showPingDescription')">
          <Switch dir="ltr" :model-value="settings.gstaticPingEnabled" @update:model-value="(gstaticPingEnabled: boolean) => updateSettings({ gstaticPingEnabled })" />
        </SettingsRow>
        <template v-if="settings.gstaticPingEnabled">
          <SettingsRow :label="t('pingIntervalSeconds')" :description="t('pingIntervalDescription', { min: 1, max: 3600, def: 60 })">
            <SettingsInput :value="settings.gstaticPingIntervalSeconds" :parse="interval" class="w-[120px] text-end"
              @save="(v) => updateSettings({ gstaticPingIntervalSeconds: Number(v) })" />
          </SettingsRow>
          <SettingsRow :label="t('probeUrl')" :description="t('probeUrlDescription')" wide>
            <SettingsInput :value="settings.gstaticPingUrl" :parse="probeUrl" @save="(v) => updateSettings({ gstaticPingUrl: String(v) })" />
          </SettingsRow>
        </template>
      </SettingsGroup>
    </div>
  </div>
</template>
