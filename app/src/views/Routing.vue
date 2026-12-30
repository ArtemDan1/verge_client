<script setup lang="ts">
import { CloudDownload, Copy, LoaderCircle, Lock, Pencil, Plus, Trash2 } from "@lucide/vue";
import { computed, onUnmounted, ref } from "vue";
import RuleGroup from "@/components/routing/RuleGroup.vue";
import TextDialog from "@/components/TextDialog.vue";
import ScreenHeader from "@/components/ScreenHeader.vue";
import Segmented from "@/components/Segmented.vue";
import { Button } from "@/components/ui/button";
import { errorText, t } from "@/i18n";
import { ago, routingName } from "@/lib/routing";
import { app, run, create, type RoutingProfile } from "@/stores/app";

// Клик по карточке только открывает набор; активным он становится по кнопке
// «Использовать» — иначе клик молча менял бы маршрутизацию живого подключения.
const viewId = ref<string | null>(null);
const profiles = computed(() => app.snapshot.routingProfiles);
const viewed = computed(
  () =>
    [viewId.value, app.snapshot.activeRoutingProfileId].map((id) => profiles.value.find((p) => p.id === id)).find(Boolean) ??
    profiles.value[0],
);
const renaming = ref(false);

// «N мин назад» стареет и без новых событий.
const tick = ref(0);
const timer = setInterval(() => tick.value++, 30000);
onUnmounted(() => clearInterval(timer));
const geoStatus = computed(() => {
  void tick.value;
  const { geoError, geoUpdatedAt } = app.snapshot;
  if (geoError) return errorText(geoError);
  return geoUpdatedAt ? t("geoUpdated", { ago: ago(geoUpdatedAt) }) : t("geoNeverUpdated");
});

const actions = [
  { id: "proxyRules", title: "groupViaVpn", color: "var(--cobalt)" },
  { id: "directRules", title: "groupDirect", color: "var(--success)" },
  { id: "blockRules", title: "groupBlock", color: "var(--danger)" },
  { id: "allowRules", title: "groupExceptions", color: "var(--exceptions)" },
] as const;
const destinations = computed(() => [
  { value: "proxy" as const, label: t("viaVpn") },
  { value: "direct" as const, label: t("direct") },
]);

const ruleCount = (p: RoutingProfile) => actions.reduce((sum, a) => sum + p[a.id].length, 0);

function subtitle(p: RoutingProfile) {
  const count = ruleCount(p);
  const direct = p.finalAction === "direct";
  const kind = t(p.isBuiltIn ? "builtIn" : "custom");
  return count === 0
    ? `${kind} · ${t(direct ? "allDirect" : "allViaVpn")}`
    : `${kind} · ${t("ruleCount", { count })} · ${t(direct ? "restDirect" : "restViaVpn")}`;
}

/** Доли правил: прокси · напрямую · блок; без правил — цвет итогового действия. */
function mix(p: RoutingProfile) {
  const parts = [
    { size: p.proxyRules.length, color: "var(--cobalt)" },
    { size: p.directRules.length + p.allowRules.length, color: "var(--success)" },
    { size: p.blockRules.length, color: "var(--danger)" },
  ].filter((part) => part.size);
  return parts.length ? parts : [{ size: 1, color: p.finalAction === "direct" ? "var(--success)" : "var(--cobalt)" }];
}

const save = (change: Partial<RoutingProfile>) => run("update_routing", { profile: { ...viewed.value, ...change } });

async function add() {
  viewId.value = (await create("add_routing", { name: t("newProfile") })) ?? viewId.value;
}
async function clone(p: RoutingProfile) {
  viewId.value = (await create("clone_routing", { id: p.id, name: t("copyOf", { name: p.name }) })) ?? viewId.value;
}
async function remove(p: RoutingProfile) {
  viewId.value = null;
  await run("remove_routing", { id: p.id });
}
</script>

<template>
  <div class="h-full overflow-y-auto px-[26px] py-[22px]">
    <ScreenHeader :title="t('routing')">
      <span :class="app.snapshot.geoError && 'text-danger-text'">{{ t("geoSets", { status: geoStatus }) }}</span>
      <template #actions>
        <Button variant="outline" :disabled="app.snapshot.geoUpdating" @click="run('update_geo')">
          <LoaderCircle v-if="app.snapshot.geoUpdating" class="animate-spin" /><CloudDownload v-else />{{ t("updateGeo") }}
        </Button>
        <Button @click="add"><Plus />{{ t("profile") }}</Button>
      </template>
    </ScreenHeader>

    <div class="mt-[18px] grid grid-cols-2 gap-3 min-[958px]:grid-cols-3">
      <button v-for="p in profiles" :key="p.id" type="button" :aria-pressed="p.id === viewed?.id"
        class="flex flex-col rounded-[14px] text-start transition-colors"
        :class="p.id === viewed?.id ? 'border-2 border-cobalt bg-cobalt-soft p-[15px] dark:border-cobalt-text' : 'border border-panel-border bg-panel p-4'"
        @click="viewId = p.id">
        <span class="flex h-2 gap-[3px]">
          <span v-for="(part, i) in mix(p)" :key="i" class="rounded" :style="{ flexGrow: part.size, flexBasis: 0, backgroundColor: part.color }" />
        </span>
        <span class="mt-3 flex items-center gap-2">
          <span class="line-clamp-2 text-[15px] font-semibold">{{ routingName(p) }}</span>
          <span v-if="p.id === app.snapshot.activeRoutingProfileId" class="rounded-full bg-cobalt px-[7px] py-px text-[11px] font-semibold text-white">
            {{ t("active") }}
          </span>
        </span>
        <span class="mt-1 flex items-center gap-[5px] text-xs text-muted-foreground">
          <Lock v-if="p.isBuiltIn" class="size-3 shrink-0" />
          <span class="line-clamp-2">{{ subtitle(p) }}</span>
        </span>
      </button>
    </div>

    <template v-if="viewed">
      <div class="mt-[26px] flex items-center gap-1">
        <h2 class="min-w-0 truncate text-base font-semibold">{{ routingName(viewed) }}</h2>
        <Button v-if="!viewed.isBuiltIn" variant="ghost" class="size-[30px] p-0" :title="t('rename')" :aria-label="t('rename')" @click="renaming = true">
          <Pencil class="size-[15px]" />
        </Button>
        <Button variant="ghost" class="size-[30px] p-0" :title="t('duplicate')" :aria-label="t('duplicate')" @click="clone(viewed)">
          <Copy class="size-[15px]" />
        </Button>
        <Button v-if="!viewed.isBuiltIn" variant="ghost" class="size-[30px] p-0 text-danger-text" :title="t('delete')" :aria-label="t('delete')"
          @click="remove(viewed)">
          <Trash2 class="size-[15px]" />
        </Button>
        <span class="flex-1" />
        <Button v-if="viewed.id !== app.snapshot.activeRoutingProfileId" variant="outline" size="sm" @click="run('select_routing', { id: viewed.id })">
          {{ t("use") }}
        </Button>
      </div>
      <p v-if="viewed.isBuiltIn" class="mt-1.5 text-[13px] text-muted-foreground">{{ t("builtInProfileReadOnly") }}</p>
      <div class="mt-3 grid grid-cols-2 gap-2.5">
        <RuleGroup v-for="group in actions" :key="`${viewed.id}-${group.id}`" :title="t(group.title)" :color="group.color"
          :rules="viewed[group.id]" :editable="!viewed.isBuiltIn" @change="(rules) => save({ [group.id]: rules })">
          <template v-if="group.id === 'allowRules'" #footer>
            <div class="flex items-center">
              <span class="flex-1 text-xs text-muted-foreground">{{ t("exceptionsGo") }}</span>
              <Segmented class="h-[30px] w-[190px]" :class="viewed.isBuiltIn && 'pointer-events-none'" :options="destinations"
                :model-value="viewed.allowAction" @update:model-value="(allowAction) => save({ allowAction })" />
            </div>
          </template>
        </RuleGroup>
      </div>
      <div class="mt-2.5 flex items-center rounded-[14px] border border-divider bg-surface-header py-2.5 ps-3.5 pe-2.5">
        <span class="flex-1 text-sm font-semibold">{{ t("everythingElse") }}</span>
        <Segmented class="h-8 w-[220px]" :class="viewed.isBuiltIn && 'pointer-events-none'" :options="destinations"
          :model-value="viewed.finalAction" @update:model-value="(finalAction) => save({ finalAction })" />
      </div>
      <TextDialog v-model:open="renaming" :title="t('renameProfile')" :action="t('save')" :initial="viewed.name"
        @submit="(name) => name && save({ name })" />
    </template>
  </div>
</template>
