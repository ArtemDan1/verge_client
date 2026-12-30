<script setup lang="ts">
import { ChevronDown, TriangleAlert } from "@lucide/vue";
import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { t } from "@/i18n";
import { app, updateNetwork } from "@/stores/app";
import SettingsGroup from "./SettingsGroup.vue";
import SettingsInput from "./SettingsInput.vue";
import SettingsRow from "./SettingsRow.vue";

const network = computed(() => app.snapshot.networkSettings);
const expanded = ref(false);

// Значения подобраны эмпирически — это умолчания `NetworkSettings` ядра.
const reset = () =>
  updateNetwork({
    tunAddressV4: "198.18.0.1/30",
    tunAddressV6: "fdfe:dcba:9876::1/126",
    tunMtu: 4064,
    tunStack: "gvisor",
    tunStrictRoute: false,
    tunAutoRoute: true,
  });

const mtu = (raw: string) => {
  const value = Number(raw);
  return Number.isInteger(value) && value >= 576 && value <= 9000 ? value : null;
};
</script>

<template>
  <SettingsGroup>
    <div class="flex items-center gap-2 pe-4">
      <button type="button" class="min-w-0 flex-1 text-start" :aria-expanded="expanded" @click="expanded = !expanded">
        <SettingsRow :label="t('advanced')" :description="t('tunAdvancedDescription')">
          <ChevronDown class="size-[18px] text-muted-foreground transition-transform" :class="expanded && 'rotate-180'" />
        </SettingsRow>
      </button>
      <Button v-if="expanded" variant="outline" size="sm" @click="reset">{{ t("reset") }}</Button>
    </div>
    <template v-if="expanded">
      <div class="p-3">
        <p class="flex gap-2.5 rounded-[10px] bg-danger-soft px-3 py-2.5 text-[13px] leading-snug text-danger-text">
          <TriangleAlert class="mt-0.5 size-[15px] shrink-0" />{{ t("tunAdvancedWarning") }}
        </p>
      </div>
      <SettingsRow :label="t('interfaceAddress')" wide>
        <SettingsInput :value="network.tunAddressV4" @save="(v) => updateNetwork({ tunAddressV4: String(v) })" />
      </SettingsRow>
      <SettingsRow label="MTU" :description="t('rangeFromTo', { min: 576, max: 9000 })">
        <SettingsInput :value="network.tunMtu" :parse="mtu" class="w-[120px] text-end" @save="(v) => updateNetwork({ tunMtu: Number(v) })" />
      </SettingsRow>
      <SettingsRow :label="t('networkStack')" :description="t('networkStackDescription')">
        <Select :model-value="network.tunStack" @update:model-value="(tunStack) => updateNetwork({ tunStack: String(tunStack) })">
          <SelectTrigger class="w-[140px]"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="stack in ['gvisor', 'system', 'mixed']" :key="stack" :value="stack">{{ stack }}</SelectItem>
          </SelectContent>
        </Select>
      </SettingsRow>
      <SettingsRow :label="t('strictRoute')" :description="t('strictRouteDescription')">
        <Switch dir="ltr" :model-value="network.tunStrictRoute" @update:model-value="(tunStrictRoute: boolean) => updateNetwork({ tunStrictRoute })" />
      </SettingsRow>
      <SettingsRow :label="t('autoRoute')" :description="t('autoRouteDescription')">
        <Switch dir="ltr" :model-value="network.tunAutoRoute" @update:model-value="(tunAutoRoute: boolean) => updateNetwork({ tunAutoRoute })" />
      </SettingsRow>
    </template>
  </SettingsGroup>
</template>
