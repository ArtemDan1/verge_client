<script setup lang="ts">
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronDown, Ellipsis, ExternalLink, LifeBuoy, Link, RefreshCw, Trash2 } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { formatBytes, splitCountryFlag } from "@/lib/format";
import { app, run, type Node, type Profile } from "@/stores/app";
import { t } from "@/strings";
import CountryChip from "./CountryChip.vue";

const props = defineProps<{ profile: Profile }>();

const active = computed(() => app.snapshot.activeProfileId === props.profile.id);
// Активный профиль раскрыт сразу: его серверы нужны чаще всего.
const expanded = ref(active.value);
watch(active, (value) => value && (expanded.value = true));

const usage = computed(() => {
  const info = props.profile.info;
  const used = info && (info.upload != null || info.download != null) ? (info.upload ?? 0) + (info.download ?? 0) : null;
  return { used, total: info?.total && info.total > 0 ? info.total : null };
});

const summary = computed(() => {
  const parts = [t.servers_count(props.profile.nodes.length)];
  const { used, total } = usage.value;
  if (used != null && total == null) parts.push(t.usedNoLimit(formatBytes(used)));
  const expire = props.profile.info?.expire;
  if (expire != null) parts.push(t.validUntil(new Date(expire).toLocaleDateString("ru-RU")));
  return parts.join(" · ");
});

const nodes = computed(() => props.profile.nodes.map((node) => ({ ...node, ...splitCountryFlag(node.name) })));

const engineHint = (node: Node) => (node.fell_back ? t.xrayFailed : node.manual ? t.engineManual : t.engineAuto);

async function copyLink() {
  await writeText(props.profile.url);
  toast(t.linkCopied);
}
</script>

<template>
  <section class="overflow-hidden rounded-[14px] border border-panel-border bg-panel">
    <header class="flex items-center gap-2 py-3 ps-4 pe-3">
      <button type="button" class="min-w-0 flex-1 text-start" :aria-expanded="expanded" @click="expanded = !expanded">
        <div class="flex items-center gap-2">
          <span class="truncate text-[15px] font-semibold">{{ profile.name }}</span>
          <span v-if="active" class="rounded-full bg-cobalt px-2 py-px text-[11px] font-semibold text-white">{{ t.active }}</span>
        </div>
        <div class="mt-[3px] truncate text-[13px] text-muted-foreground">{{ summary }}</div>
        <div v-if="usage.used != null && usage.total" class="mt-2.5 flex items-center gap-3 text-xs">
          <span class="h-1.5 w-[260px] overflow-hidden rounded-full bg-chip">
            <span class="block h-full bg-cobalt" :style="{ width: `${Math.min(100, (usage.used / usage.total) * 100)}%` }" />
          </span>
          <span class="font-semibold">{{ t.usedOfTotal(formatBytes(usage.used), formatBytes(usage.total)) }}</span>
          <span class="text-muted-foreground">· {{ t.left(formatBytes(Math.max(0, usage.total - usage.used))) }}</span>
        </div>
        <div v-if="profile.meta?.announce" class="mt-0.5 line-clamp-2 text-[13px] text-muted-foreground">{{ profile.meta.announce }}</div>
      </button>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="ghost" size="icon" :aria-label="t.profileMenu"><Ellipsis class="size-[18px]" /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="w-56">
          <DropdownMenuItem @select="run('refresh_profile', { id: profile.id })"><RefreshCw />{{ t.refresh }}</DropdownMenuItem>
          <DropdownMenuItem @select="copyLink"><Link />{{ t.copyLink }}</DropdownMenuItem>
          <DropdownMenuItem v-if="profile.meta?.webPageUrl" @select="openUrl(profile.meta.webPageUrl)">
            <ExternalLink />{{ t.accountPage }}
          </DropdownMenuItem>
          <DropdownMenuItem v-if="profile.meta?.supportUrl" @select="openUrl(profile.meta.supportUrl)">
            <LifeBuoy />{{ t.support }}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem variant="destructive" @select="run('delete_profile', { id: profile.id })"><Trash2 />{{ t.delete }}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button variant="ghost" size="icon" :aria-label="profile.name" @click="expanded = !expanded">
        <ChevronDown class="size-4 transition-transform" :class="expanded && 'rotate-180'" />
      </Button>
    </header>

    <template v-if="expanded">
      <p v-if="!nodes.length" class="px-4 py-3 text-muted-foreground">{{ t.noServers }}</p>
      <template v-else>
        <div class="flex border-t border-divider py-2 ps-4 pe-3 text-xs text-muted-foreground">
          <span class="w-[30px]" />
          <span class="flex-[16]">{{ t.columnServer }}</span>
          <span class="flex-[11]">{{ t.columnProtocol }}</span>
          <span class="w-[58px]">{{ t.columnEngine }}</span>
        </div>
        <button v-for="(node, index) in nodes" :key="index" type="button"
          class="flex w-full items-center border-t border-divider py-2 ps-4 pe-3 text-start transition-colors"
          :class="active && profile.selectedNodeIndex === index ? 'bg-cobalt-soft' : 'hover:bg-surface-header'"
          :aria-pressed="active && profile.selectedNodeIndex === index"
          @click="run('select_node', { profileId: profile.id, index })">
          <span class="w-[30px]">
            <span class="block size-[18px] rounded-full"
              :class="active && profile.selectedNodeIndex === index ? 'border-[5px] border-cobalt dark:border-cobalt-text' : 'border-[1.5px] border-radio-off'" />
          </span>
          <span class="flex min-w-0 flex-[16] items-center gap-2">
            <CountryChip v-if="node.code">{{ node.code }}</CountryChip>
            <span class="min-w-0">
              <span class="block truncate text-sm font-medium">{{ node.name }}</span>
              <span class="block truncate text-xs text-muted-foreground">{{ node.address }}</span>
            </span>
          </span>
          <span class="min-w-0 flex-[11] truncate pe-2 text-[13px] text-muted-foreground">{{ node.protocol }}</span>
          <span class="w-[58px]">
            <span class="rounded border px-1.5 py-0.5 text-[10px] font-bold tracking-wide" :title="engineHint(node)"
              :class="node.fell_back ? 'border-danger text-danger-text' : node.manual ? 'border-primary bg-primary text-primary-foreground' : 'border-border text-muted-foreground'">
              {{ node.engine === "xray" ? "XR" : "SB" }}
            </span>
          </span>
        </button>
      </template>
    </template>
  </section>
</template>
