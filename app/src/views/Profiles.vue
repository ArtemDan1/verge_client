<script setup lang="ts">
import { Activity, Plus, RefreshCw } from "@lucide/vue";
import { ref } from "vue";
import { toast } from "vue-sonner";
import AddProfileDialog from "@/components/AddProfileDialog.vue";
import HeroPanel from "@/components/HeroPanel.vue";
import ProfileCard from "@/components/ProfileCard.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { app, call, run } from "@/stores/app";

const adding = ref(false);
const refreshing = ref(false);

async function refreshAll() {
  refreshing.value = true;
  const failed: string[] = [];
  for (const profile of [...app.snapshot.profiles]) {
    await call("refresh_profile", { id: profile.id }).catch(() => failed.push(profile.name));
  }
  refreshing.value = false;
  if (failed.length) toast.error(t("refreshFailed", { names: failed.join(", ") }));
  else toast(t("subscriptionsUpdated"));
}
</script>

<template>
  <div class="flex h-full flex-col px-[26px] py-[22px]">
    <div class="flex justify-end gap-2">
      <Button variant="outline" class="size-9" :title="t('pingAll')" :aria-label="t('pingAll')" :disabled="!app.snapshot.profiles.length"
        @click="run('ping_all')">
        <Activity />
      </Button>
      <Button variant="outline" class="size-9" :title="t('refreshSubscriptions')" :aria-label="t('refreshSubscriptions')"
        :disabled="refreshing || !app.snapshot.profiles.length" @click="refreshAll">
        <RefreshCw :class="refreshing && 'animate-spin'" />
      </Button>
      <Button class="h-9 px-4" @click="adding = true"><Plus />{{ t("addSubscription") }}</Button>
    </div>
    <HeroPanel class="mt-4" />
    <h2 class="mt-[18px] mb-2.5 text-base font-semibold">{{ t("servers") }}</h2>
    <div class="min-h-0 flex-1 space-y-2.5 overflow-y-auto">
      <p v-if="!app.snapshot.profiles.length" class="pt-8 text-center text-muted-foreground">{{ t("noSubscriptions") }}</p>
      <ProfileCard v-for="profile in app.snapshot.profiles" :key="profile.id" :profile="profile" />
    </div>
    <AddProfileDialog v-model:open="adding" />
  </div>
</template>
