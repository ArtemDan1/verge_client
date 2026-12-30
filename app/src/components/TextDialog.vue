<script setup lang="ts">
import { ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { t } from "@/i18n";

// Диалог с одним полем: имя набора, домен, интервал.
const props = defineProps<{ title: string; action: string; initial?: string; placeholder?: string; description?: string }>();
const emit = defineEmits<{ submit: [value: string] }>();
const open = defineModel<boolean>("open", { required: true });

const value = ref("");
watch(open, (shown) => shown && (value.value = props.initial ?? ""), { immediate: true });

function submit() {
  emit("submit", String(value.value).trim());
  open.value = false;
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-[400px]" :aria-describedby="undefined">
      <DialogHeader>
        <DialogTitle>{{ title }}</DialogTitle>
      </DialogHeader>
      <form class="space-y-3" @submit.prevent="submit">
        <Input v-model="value" :placeholder="placeholder" />
        <p v-if="description" class="text-xs text-muted-foreground">{{ description }}</p>
        <DialogFooter>
          <Button type="button" variant="outline" @click="open = false">{{ t("cancel") }}</Button>
          <Button type="submit">{{ action }}</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
