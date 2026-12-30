<script setup lang="ts">
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { ClipboardPaste } from "@lucide/vue";
import { ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { errorText, t } from "@/i18n";
import { deriveProfileName } from "@/lib/format";
import { call } from "@/stores/app";

const open = defineModel<boolean>("open", { required: true });
const link = ref("");
const error = ref("");
const busy = ref(false);

watch(open, () => {
  link.value = "";
  error.value = "";
});

/** Сразу в поле ссылки, а не на первую кнопку диалога. */
function focusLink(event: Event) {
  event.preventDefault();
  (event.target as HTMLElement).querySelector("input")?.focus();
}

async function add(value: string) {
  const url = value.trim();
  if (!url) {
    error.value = t("emptyLink");
    return;
  }
  busy.value = true;
  error.value = "";
  try {
    await call("import_subscription", { name: deriveProfileName(url, t("profile")), url });
    open.value = false;
  } catch (e) {
    error.value = errorText(e);
  } finally {
    busy.value = false;
  }
}

async function paste() {
  // Пустой буфер плагин отдаёт ошибкой.
  const text = await readText().catch(() => "");
  if (text.trim()) await add(text);
  else error.value = t("clipboardEmpty");
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-[440px]" @open-auto-focus="focusLink">
      <DialogHeader>
        <DialogTitle>{{ t("addSubscription") }}</DialogTitle>
        <DialogDescription>{{ t("addSubscriptionDescription") }}</DialogDescription>
      </DialogHeader>
      <div class="flex items-center gap-3 rounded-[14px] border border-cobalt-soft-border bg-cobalt-soft p-3.5">
        <ClipboardPaste class="size-5 shrink-0 text-cobalt-text" />
        <span class="flex-1 text-[13px]">{{ t("pasteFromClipboardHint") }}</span>
        <Button size="sm" class="bg-cobalt text-white hover:bg-cobalt/90" :disabled="busy" @click="paste">{{ t("paste") }}</Button>
      </div>
      <div class="flex items-center gap-2.5 text-xs text-muted-foreground">
        <span class="h-px flex-1 bg-panel-border" />{{ t("or") }}<span class="h-px flex-1 bg-panel-border" />
      </div>
      <form class="space-y-3" @submit.prevent="add(link)">
        <Input v-model="link" :placeholder="t('subscriptionUrlHint')" />
        <p v-if="error" class="break-words text-danger-text">{{ error }}</p>
        <div class="flex justify-end gap-2">
          <Button type="button" variant="outline" :disabled="busy" @click="open = false">{{ t("cancel") }}</Button>
          <Button type="submit" :disabled="busy">{{ t("add") }}</Button>
        </div>
      </form>
    </DialogContent>
  </Dialog>
</template>
