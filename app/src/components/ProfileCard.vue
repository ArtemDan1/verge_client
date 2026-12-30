<script setup lang="ts">
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, Ellipsis, ExternalLink, LifeBuoy, Link, Pencil, Radar, RefreshCw, Timer, Trash2 } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { t } from "@/i18n";
import { formatBytes, formatDate, splitCountryFlag } from "@/lib/format";
import { app, run, type Node, type Profile } from "@/stores/app";
import CountryChip from "./CountryChip.vue";
import EditNodeDialog from "./EditNodeDialog.vue";
import LatencyCell from "./LatencyCell.vue";
import TextDialog from "./TextDialog.vue";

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
  const parts = [t("serverCount", { count: props.profile.nodes.length })];
  const { used, total } = usage.value;
  if (used != null && total == null) parts.push(t("usedNoLimit", { used: formatBytes(used) }));
  const expire = props.profile.info?.expire;
  if (expire != null) parts.push(t("validUntil", { date: formatDate(expire) }));
  return parts.join(" · ");
});

const nodes = computed(() => props.profile.nodes.map((node) => ({ ...node, ...splitCountryFlag(node.name) })));

const engineHint = (node: Node) => t(node.fell_back ? "xrayFailedRunningSingbox" : node.manual ? "engineChosenManually" : "engineChosenAutomatically");

const renaming = ref(false);
const settingInterval = ref(false);
const editing = ref<number | null>(null);

// Хранение в минутах, показ в часах: провайдеры присылают интервал именно в
// часах. Вверх, чтобы интервал меньше часа не превратился в «0 ч».
const ownHours = computed(() => {
  const minutes = props.profile.refreshIntervalMinutesOverride;
  return minutes && minutes > 0 ? Math.ceil(minutes / 60) : null;
});
const metaHours = computed(() => props.profile.meta?.updateIntervalHours || null);
const refreshLabel = computed(() => {
  if (ownHours.value) return t("refreshOwn", { hours: ownHours.value });
  return metaHours.value ? t("refreshBySubscription", { hours: metaHours.value }) : t("off");
});

// Пустое поле снимает свой интервал, мусор — ничего не меняет.
function saveInterval(value: string) {
  const hours = Number(value);
  if (value && !(Number.isInteger(hours) && hours >= 1)) return;
  run("set_refresh_interval", { id: props.profile.id, minutes: value ? hours * 60 : null });
}

const engineName = (engine: "xray" | "singbox") => (engine === "xray" ? "Xray" : "sing-box");
const engineChoices = (node: Node) =>
  [
    { value: "auto", label: t("engineAuto", { engine: engineName(node.auto_engine) }) },
    { value: "xray", label: "Xray" },
    { value: "singbox", label: "sing-box" },
  ] as const;

async function copyLink() {
  await writeText(props.profile.url);
  toast(t("subscriptionLinkCopied"));
}
</script>

<template>
  <section class="overflow-hidden rounded-[14px] border border-panel-border bg-panel">
    <header class="flex items-center gap-2 py-3 ps-4 pe-3">
      <button type="button" class="min-w-0 flex-1 text-start" :aria-expanded="expanded" @click="expanded = !expanded">
        <div class="flex items-center gap-2">
          <span class="truncate text-[15px] font-semibold">{{ profile.name }}</span>
          <span v-if="active" class="rounded-full bg-cobalt px-2 py-px text-[11px] font-semibold text-white">{{ t("active") }}</span>
        </div>
        <div class="mt-[3px] truncate text-[13px] text-muted-foreground">{{ summary }}</div>
        <div v-if="usage.used != null && usage.total" class="mt-2.5 flex items-center gap-3 text-xs">
          <span class="h-1.5 w-[260px] overflow-hidden rounded-full bg-chip">
            <span class="block h-full bg-cobalt" :style="{ width: `${Math.min(100, (usage.used / usage.total) * 100)}%` }" />
          </span>
          <span class="font-semibold">{{ t("usedOfTotal", { used: formatBytes(usage.used), total: formatBytes(usage.total) }) }}</span>
          <span class="text-muted-foreground">· {{ t("remaining", { amount: formatBytes(Math.max(0, usage.total - usage.used)) }) }}</span>
        </div>
        <div v-if="profile.meta?.announce" class="mt-0.5 line-clamp-2 text-[13px] text-muted-foreground">{{ profile.meta.announce }}</div>
      </button>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="ghost" size="icon" :aria-label="t('profile')"><Ellipsis class="size-[18px]" /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="w-72">
          <DropdownMenuItem @select="run('refresh_profile', { id: profile.id })"><RefreshCw />{{ t("refresh") }}</DropdownMenuItem>
          <DropdownMenuItem @select="run('ping_profile', { id: profile.id })"><Radar />{{ t("ping") }}</DropdownMenuItem>
          <DropdownMenuItem @select="copyLink"><Link />{{ t("subscription") }}</DropdownMenuItem>
          <DropdownMenuItem v-if="profile.meta?.webPageUrl" @select="openUrl(profile.meta.webPageUrl)">
            <ExternalLink />{{ t("accountPage") }}
          </DropdownMenuItem>
          <DropdownMenuItem v-if="profile.meta?.supportUrl" @select="openUrl(profile.meta.supportUrl)">
            <LifeBuoy />{{ t("support") }}
          </DropdownMenuItem>
          <DropdownMenuItem @select="settingInterval = true">
            <Timer />{{ t("autoRefresh") }}<span class="ms-auto ps-2 text-xs text-muted-foreground">{{ refreshLabel }}</span>
          </DropdownMenuItem>
          <DropdownMenuItem @select="renaming = true"><Pencil />{{ t("rename") }}</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem variant="destructive" @select="run('delete_profile', { id: profile.id })"><Trash2 />{{ t("delete") }}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button variant="ghost" size="icon" :aria-label="profile.name" @click="expanded = !expanded">
        <ChevronDown class="size-4 transition-transform" :class="expanded && 'rotate-180'" />
      </Button>
    </header>

    <template v-if="expanded">
      <p v-if="!nodes.length" class="px-4 py-3 text-muted-foreground">{{ t("subscriptionHasNoServers") }}</p>
      <template v-else>
        <div class="flex border-t border-divider py-2 ps-4 pe-3 text-xs text-muted-foreground">
          <span class="w-[30px]" />
          <span class="flex-[16]">{{ t("columnServer") }}</span>
          <span class="flex-[11]">{{ t("columnProtocol") }}</span>
          <span class="w-[58px]">{{ t("columnEngine") }}</span>
          <span class="w-[136px]">{{ t("columnLatency") }}</span>
          <span class="w-8" />
        </div>
        <div v-for="(node, index) in nodes" :key="index" class="flex items-center border-t border-divider pe-3 transition-colors"
          :class="active && profile.selectedNodeIndex === index ? 'bg-cobalt-soft' : 'hover:bg-surface-header'">
          <button type="button" class="flex min-w-0 flex-1 items-center py-2 ps-4 text-start"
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
          <LatencyCell :ping="app.snapshot.pings[node.address]" @ping="run('ping_node', { profileId: profile.id, index })" />
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" class="size-8 p-0" :aria-label="node.name"><Ellipsis class="size-[18px]" /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="w-52">
              <DropdownMenuItem v-for="choice in engineChoices(node)" :key="choice.value"
                @select="run('set_engine', { profileId: profile.id, index, choice: choice.value })">
                <Check :class="node.choice !== choice.value && 'invisible'" />{{ choice.label }}
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem @select="editing = index"><Pencil />{{ t("edit") }}</DropdownMenuItem>
              <DropdownMenuItem @select="run('ping_node', { profileId: profile.id, index })"><Radar />{{ t("ping") }}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </template>
    </template>
    <TextDialog v-model:open="renaming" :title="t('renameProfile')" :action="t('save')" :initial="profile.name"
      @submit="(name) => run('rename_profile', { id: profile.id, name })" />
    <TextDialog v-model:open="settingInterval" :title="t('autoRefreshInterval')" :action="t('save')"
      :initial="ownHours ? String(ownHours) : ''" :placeholder="t('hours')"
      :description="metaHours ? t('emptyUseSubscriptionInterval', { hours: metaHours }) : t('emptyNoAutoRefresh')"
      @submit="saveInterval" />
    <EditNodeDialog v-if="editing !== null && nodes[editing]" :profile-id="profile.id" :index="editing" :node="nodes[editing]"
      @close="editing = null" />
  </section>
</template>
