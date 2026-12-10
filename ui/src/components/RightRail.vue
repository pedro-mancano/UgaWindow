<script setup lang="ts">
import { computed } from 'vue';
import { FileCode2, FolderTree, GitCompareArrows, ScrollText, Terminal } from 'lucide-vue-next';
import { useAppStore, type RightTab } from '../stores/appStore';
import { useRunnerStore } from '../stores/runnerStore';
import { useSessionStore } from '../stores/sessionStore';

const appStore = useAppStore();
const sessionStore = useSessionStore();
const runnerStore = useRunnerStore();

const changesCount = computed(() => sessionStore.activeChanges.length);
const runningCount = computed(() => runnerStore.totalRunningCount);

const items: { id: RightTab; label: string; icon: typeof GitCompareArrows }[] = [
  { id: 'changes', label: 'Changes', icon: GitCompareArrows },
  { id: 'files', label: 'Files', icon: FolderTree },
  { id: 'runner', label: 'Runner', icon: Terminal },
  { id: 'logs', label: 'Logs', icon: ScrollText },
];

function selectTab(tab: RightTab) {
  void appStore.toggleRightPanel(tab);
}
</script>

<template>
  <aside
    class="flex w-11 shrink-0 flex-col items-center border-l border-[var(--border)] bg-[var(--bg-surface)] py-2 gap-1"
  >
    <button
      v-for="item in items"
      :key="item.id"
      type="button"
      class="relative flex h-9 w-9 items-center justify-center rounded-md transition"
      :class="
        appStore.settings.right_panel_visible && appStore.rightTab === item.id
          ? 'bg-[var(--bg-active)] text-[var(--accent)]'
          : 'text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
      "
      :title="item.label"
      @click="selectTab(item.id)"
    >
      <component :is="item.icon" class="h-4 w-4" />
      <span
        v-if="item.id === 'changes' && changesCount > 0"
        class="absolute -right-0.5 -top-0.5 flex h-4 min-w-[16px] items-center justify-center rounded-full bg-[var(--accent)] px-1 text-[9.5px] font-semibold tabular-nums text-white"
      >
        {{ changesCount }}
      </span>
      <span
        v-else-if="item.id === 'runner' && runningCount > 0"
        class="absolute -right-0.5 -top-0.5 flex h-4 min-w-[16px] items-center justify-center rounded-full bg-[var(--success)] px-1 text-[9.5px] font-semibold tabular-nums text-white"
      >
        {{ runningCount }}
      </span>
    </button>

    <div class="mt-auto">
      <button
        v-if="sessionStore.viewer.absPath"
        type="button"
        class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--accent)] hover:bg-[var(--bg-hover)]"
        title="Arquivo aberto no visualizador"
        @click="selectTab('files')"
      >
        <FileCode2 class="h-4 w-4" />
      </button>
    </div>
  </aside>
</template>
