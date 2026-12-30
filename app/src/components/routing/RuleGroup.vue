<script setup lang="ts">
import { AtSign, Globe, Plus, X } from "@lucide/vue";
import { ref } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { t } from "@/i18n";
import { geoLabel, geoTags, ruleLabel, textRule } from "@/lib/routing";
import type { RoutingRule } from "@/stores/app";
import TextDialog from "@/components/TextDialog.vue";

const props = defineProps<{ title: string; color: string; rules: RoutingRule[]; editable: boolean }>();
const emit = defineEmits<{ change: [rules: RoutingRule[]] }>();

const picking = ref(false);
const typing = ref(false);

const add = (rule: RoutingRule) => emit("change", [...props.rules, rule]);
const remove = (rule: RoutingRule) => emit("change", props.rules.filter((r) => r.kind !== rule.kind || r.value !== rule.value));
function pick(tag: string) {
  add({ kind: "geo", value: tag });
  picking.value = false;
}
</script>

<template>
  <div class="rounded-[14px] border border-divider bg-surface-header p-3.5">
    <div class="flex h-[26px] items-center gap-2">
      <span class="size-2.5 rounded-[3px]" :style="{ backgroundColor: color }" />
      <span class="min-w-0 flex-1 text-sm font-semibold">{{ title }}</span>
      <DropdownMenu v-if="editable">
        <DropdownMenuTrigger as-child>
          <Button variant="outline" class="size-[26px] p-0" :title="t('addRule')" :aria-label="t('addRule')"><Plus class="size-[13px]" /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem @select="picking = true"><Globe />{{ t("geoCategory") }}</DropdownMenuItem>
          <DropdownMenuItem @select="typing = true"><AtSign />{{ t("domainOrIp") }}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
    <p v-if="!rules.length" class="mt-2.5 text-xs text-muted-foreground">{{ t("empty") }}</p>
    <div v-else class="mt-2.5 flex flex-wrap gap-1.5">
      <span v-for="(rule, i) in rules" :key="i" class="flex h-[26px] items-center gap-0.5 rounded-full border border-panel-border bg-panel ps-2.5 text-xs"
        :class="editable ? 'pe-1' : 'pe-2.5'">
        {{ ruleLabel(rule) }}
        <button v-if="editable" type="button" class="p-[3px] text-muted-foreground" :aria-label="t('delete')" @click="remove(rule)">
          <X class="size-3" />
        </button>
      </span>
    </div>
    <div v-if="$slots.footer" class="mt-3"><slot name="footer" /></div>

    <Dialog v-model:open="picking">
      <DialogContent class="max-h-[80vh] overflow-y-auto sm:max-w-[400px]" :aria-describedby="undefined">
        <DialogHeader>
          <DialogTitle>{{ t("chooseCategory") }}</DialogTitle>
        </DialogHeader>
        <div class="flex flex-col">
          <Button v-for="tag in geoTags" :key="tag" variant="ghost" class="justify-start" @click="pick(tag)">{{ geoLabel(tag) }}</Button>
        </div>
      </DialogContent>
    </Dialog>
    <TextDialog v-model:open="typing" :title="t('domainOrCidr')" :action="t('add')" :placeholder="t('domainOrCidrHint')"
      @submit="(v) => v && add(textRule(v))" />
  </div>
</template>
