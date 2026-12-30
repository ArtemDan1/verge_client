<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, onMounted, ref } from "vue";
import { toast } from "vue-sonner";
import JsonEditor from "@/components/JsonEditor.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { errorText, t } from "@/i18n";
import { call, type Node } from "@/stores/app";

// Имя и outbound-JSON: у каждого протокола свой набор полей, формы по ним не
// оправдывают себя. Диалог живёт, пока открыт, поэтому грузит ноду при монтировании.
const props = defineProps<{ profileId: string; index: number; node: Node }>();
const emit = defineEmits<{ close: [] }>();

const name = ref(props.node.name);
const json = ref("");

onMounted(async () => {
  try {
    json.value = await invoke<string>("node_json", { profileId: props.profileId, index: props.index });
  } catch (e) {
    toast.error(errorText(e));
    emit("close");
  }
});

const error = computed(() => {
  if (!json.value) return null;
  try {
    const value = JSON.parse(json.value);
    if (typeof value !== "object" || value === null || Array.isArray(value)) return t("expectedOutboundObject");
    return null;
  } catch (e) {
    return t("invalidJson", { message: (e as Error).message });
  }
});

function format() {
  if (!error.value) json.value = JSON.stringify(JSON.parse(json.value), null, 2);
}

async function save() {
  try {
    await call("update_node", { profileId: props.profileId, index: props.index, name: name.value, json: json.value });
    emit("close");
  } catch (e) {
    toast.error(errorText(e));
  }
}
</script>

<template>
  <Dialog open @update:open="emit('close')">
    <DialogContent class="max-h-[92vh] overflow-y-auto sm:max-w-[640px]" :aria-describedby="undefined">
      <DialogHeader>
        <DialogTitle>{{ t("editNode") }}</DialogTitle>
      </DialogHeader>
      <div>
        <p class="mb-1 text-sm text-muted-foreground">{{ t("name") }}</p>
        <Input v-model="name" />
        <div class="mt-3 mb-1 flex items-center">
          <span class="flex-1 text-sm text-muted-foreground">{{ t("schema", { engine: node.schema === "xray" ? "Xray" : "sing-box" }) }}</span>
          <Button variant="ghost" size="sm" @click="format">{{ t("format") }}</Button>
        </div>
        <JsonEditor v-model="json" />
        <p v-if="error" class="mt-2 text-sm text-danger-text">{{ error }}</p>
        <p class="mt-3 text-sm text-muted-foreground">{{ t("changesOverwrittenOnRefresh") }}</p>
      </div>
      <DialogFooter>
        <Button variant="outline" @click="emit('close')">{{ t("cancel") }}</Button>
        <Button :disabled="!json || !!error" @click="save">{{ t("save") }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
