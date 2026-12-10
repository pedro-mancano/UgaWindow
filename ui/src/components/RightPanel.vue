<script setup lang="ts">
import { computed } from 'vue';
import { X } from 'lucide-vue-next';
import { useAppStore } from '../stores/appStore';
import ChangesTab from './ChangesTab.vue';
import FilesTab from './FilesTab.vue';
import LogsTab from './LogsTab.vue';
import RunnerTab from './RunnerTab.vue';

const appStore = useAppStore();

const title = computed(() => {
  switch (appStore.rightTab) {
    case 'changes':
      return 'Alterações';
    case 'files':
      return 'Arquivos';
    case 'runner':
      return 'Runner';
    case 'logs':
      return 'Logs & Diagnóstico';
  }
});
</script>

<template>
  <aside
    class="flex h-full shrink-0 flex-col border-l border-[var(--border)] bg-[var(--bg-surface)]"
    :style="{ width: `${appStore.settings.right_panel_width}px` }"
  >
    <div class="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3">
      <span class="text-[12.5px] font-semibold text-[var(--text-primary)]">
        {{ title }}
      </span>
      <button
        type="button"
        class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Fechar painel"
        @click="appStore.toggleRightPanel()"
      >
        <X class="h-3.5 w-3.5" />
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-hidden">
      <ChangesTab v-if="appStore.rightTab === 'changes'" />
      <FilesTab v-else-if="appStore.rightTab === 'files'" />
      <RunnerTab v-else-if="appStore.rightTab === 'runner'" />
      <LogsTab v-else />
    </div>
  </aside>
</template>
