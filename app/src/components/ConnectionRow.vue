<script setup lang="ts">
import { t } from "@/i18n";
import { formatBytes, formatDuration } from "@/lib/format";
import type { Connection } from "@/stores/app";
import AppTile from "./AppTile.vue";
import RouteChip from "./RouteChip.vue";

// В плоском списке приложение показывается в строке, в группе оно в шапке.
defineProps<{ conn: Connection; now: number; showApp?: boolean }>();
</script>

<template>
  <button type="button" class="flex w-full items-center py-[9px] pe-3.5 text-start hover:bg-surface-header" :class="showApp ? 'ps-3.5' : 'ps-14'">
    <AppTile v-if="showApp" :name="conn.appName ?? t('otherApps')" class="me-3" />
    <span class="min-w-0 flex-1">
      <span class="block truncate text-sm" dir="auto">{{ conn.title }}</span>
      <span v-if="showApp" class="block truncate text-xs text-muted-foreground">{{ conn.appName ?? t("otherApps") }}</span>
    </span>
    <span class="w-24 shrink-0"><RouteChip :kind="conn.outboundKind" /></span>
    <span class="w-[70px] shrink-0 font-mono text-xs text-muted-foreground">{{ formatDuration((now - conn.start) / 1000) }}</span>
    <span class="w-[170px] shrink-0 text-end font-mono text-xs whitespace-nowrap text-muted-foreground" dir="ltr">
      ↑ {{ formatBytes(conn.upload) }}  ↓ {{ formatBytes(conn.download) }}
    </span>
  </button>
</template>
