<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CircleCheck, LoaderCircle, RefreshCw } from "@lucide/vue";
import { onMounted, ref } from "vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import UpdateCard from "@/components/UpdateCard.vue";
import VergeMark from "@/components/VergeMark.vue";
import { errorText, t } from "@/i18n";
import { app, call } from "@/stores/app";

const repo = "https://github.com/ArtemDan1/verge_client";
const versions = ref<{ app: string; singbox: string; xray: string }>();
onMounted(async () => (versions.value = await invoke("versions")));

const checked = ref(false);
async function check() {
  checked.value = false;
  try {
    await call("check_update");
    checked.value = true;
  } catch (e) {
    toast.error(errorText(e));
  }
}
</script>

<template>
  <div class="flex h-full items-start gap-10 overflow-y-auto p-12">
    <div class="w-[280px] shrink-0">
      <VergeMark class="size-[120px]" />
      <h1 class="mt-[18px] text-[34px] font-bold tracking-tight">Verge</h1>
      <p class="mt-1.5 text-[15px] leading-normal text-muted-foreground">{{ t("aboutTagline") }}</p>
      <div class="mt-[18px] flex flex-wrap gap-2">
        <Button variant="outline" size="sm" @click="openUrl(repo)">GitHub</Button>
        <Button variant="outline" size="sm" @click="openUrl(`${repo}/releases`)">{{ t("whatsNew") }}</Button>
      </div>
    </div>
    <div class="min-w-0 flex-1 space-y-4">
      <UpdateCard v-if="app.snapshot.update" inline />
      <div v-else class="flex flex-wrap items-center gap-x-3 gap-y-2.5">
        <Button variant="outline" :disabled="app.snapshot.updateChecking" @click="check">
          <LoaderCircle v-if="app.snapshot.updateChecking" class="animate-spin" /><RefreshCw v-else />
          {{ t(app.snapshot.updateChecking ? "checking" : "checkForUpdates") }}
        </Button>
        <span v-if="checked && !app.snapshot.updateChecking" class="flex items-center gap-1.5 text-muted-foreground">
          <CircleCheck class="size-4 text-success-text" />{{ t("upToDate") }}
        </span>
      </div>
      <div class="divide-y divide-divider rounded-[14px] border border-panel-border">
        <div v-for="row in [
          { label: t('appVersion'), version: versions?.app },
          { label: 'sing-box', version: versions?.singbox },
          { label: 'Xray', version: versions?.xray },
        ]" :key="row.label" class="flex px-4 py-[13px] text-sm">
          <span class="flex-1 text-muted-foreground">{{ row.label }}</span>
          <span class="font-mono">{{ row.version ?? "…" }}</span>
        </div>
      </div>
    </div>
  </div>
</template>
