<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { onMounted, onUnmounted, ref } from "vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { errorText, t } from "@/i18n";
import { call } from "@/stores/app";

// Ссылку `verge://` может подсунуть любая страница, поэтому импорт — только
// после подтверждения.
const request = ref<{ url: string; name: string } | null>(null);

async function take() {
  request.value = (await invoke<{ url: string; name: string } | null>("take_import")) ?? request.value;
}

let stop: (() => void) | undefined;
onMounted(async () => {
  stop = await listen("import", take);
  // Ссылка могла прийти раньше окна.
  await take();
});
onUnmounted(() => stop?.());

async function add() {
  const args = request.value!;
  request.value = null;
  try {
    await call("import_subscription", { ...args });
  } catch (e) {
    toast.error(errorText(e));
  }
}
</script>

<template>
  <Dialog :open="!!request" @update:open="request = null">
    <DialogContent class="sm:max-w-[420px]" :aria-describedby="undefined">
      <DialogHeader>
        <DialogTitle>{{ t("addSubscription") }}</DialogTitle>
      </DialogHeader>
      <div v-if="request" class="space-y-1 py-2 text-sm">
        <p class="break-words">{{ t("name") }}: {{ request.name }}</p>
        <p class="break-all">URL: {{ request.url }}</p>
      </div>
      <DialogFooter>
        <Button variant="outline" @click="request = null">{{ t("cancel") }}</Button>
        <Button @click="add">{{ t("add") }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
