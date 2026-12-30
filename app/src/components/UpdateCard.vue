<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, Download, LoaderCircle, Sparkles } from "@lucide/vue";
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { app, run } from "@/stores/app";

// И всплывающая в углу окна, и встроенная в «О приложении» (`inline` — во всю
// ширину, без «Позже» и тени).
defineProps<{ inline?: boolean }>();

const progress = computed(() => app.snapshot.updateProgress);
</script>

<template>
  <div v-if="app.snapshot.update" class="rounded-2xl border p-4"
    :class="inline ? 'border-cobalt/30 bg-cobalt-soft' : 'w-[360px] border-panel-border bg-panel shadow-[0_12px_32px_rgb(0_0_0/0.12)] dark:bg-surface-header dark:shadow-[0_12px_32px_rgb(0_0_0/0.45)]'">
    <div class="flex items-start gap-3">
      <span class="flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-cobalt/30 bg-cobalt-soft">
        <Sparkles class="size-[18px] text-cobalt-text" />
      </span>
      <div class="min-w-0 flex-1">
        <div class="text-[15px] font-semibold">{{ t("versionAvailable", { version: app.snapshot.update.version }) }}</div>
        <div class="mt-0.5 text-[13px] text-muted-foreground">
          {{ progress == null ? t("updateReady") : progress < 100 ? `${t("downloadingUpdate")} ${progress}%` : t("installing") }}
        </div>
      </div>
    </div>
    <div class="mt-3.5 flex gap-1.5">
      <Button size="sm" class="bg-cobalt text-white hover:bg-cobalt/90" :disabled="progress != null" @click="run('install_update')">
        <LoaderCircle v-if="progress != null" class="animate-spin" /><Download v-else />{{ t("update") }}
      </Button>
      <Button v-if="!inline" variant="ghost" size="sm" @click="run('dismiss_update')">{{ t("later") }}</Button>
    </div>
    <div class="mt-1 flex flex-wrap gap-x-4">
      <Button variant="link" size="sm" class="px-0 text-cobalt-text" @click="openUrl(app.snapshot.update.releaseUrl)">
        {{ t("whatsNew") }}<ArrowUpRight />
      </Button>
      <Button variant="link" size="sm" class="px-0 text-muted-foreground" @click="run('skip_update')">{{ t("skipVersion") }}</Button>
    </div>
  </div>
</template>
