<script setup lang="ts">
import { onMounted, ref, watch } from 'vue';
import { Copy, FolderOpen, RefreshCw } from 'lucide-vue-next';
import { ipc, platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import type { LogEntry, LogFilter } from '../types/ipc';

const appStore = useAppStore();
const sessionStore = useSessionStore();

const filter = ref<LogFilter>('All');
const entries = ref<LogEntry[]>([]);
const loading = ref(false);

const filters: { id: LogFilter; label: string }[] = [
  { id: 'All', label: 'All' },
  { id: 'State', label: 'State' },
  { id: 'AcpRpc', label: 'AcpRpc' },
  { id: 'Errors', label: 'Errors' },
];

async function refresh() {
  loading.value = true;
  try {
    entries.value = await ipc.getLogs(filter.value, sessionStore.activeSessionId);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    loading.value = false;
  }
}

watch([filter, () => sessionStore.activeSessionId], () => {
  void refresh();
});

onMounted(() => {
  void refresh();
});

async function copyDiagnostics() {
  try {
    const report = await ipc.copyDiagnosticReport(sessionStore.activeSessionId);
    await platform.copyClipboard(report);
    appStore.showToast('Relatório de diagnóstico copiado');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function openLogsFolder() {
  if (!appStore.portablePaths?.logs_dir) return;
  try {
    await ipc.openPathInExplorer(appStore.portablePaths.logs_dir);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden">
    <!-- Filter & Actions -->
    <div class="flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-[var(--border-subtle)] px-2.5 py-2">
      <div class="flex items-center gap-1">
        <button
          v-for="f in filters"
          :key="f.id"
          type="button"
          class="rounded px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            filter === f.id
              ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
          "
          @click="filter = f.id"
        >
          {{ f.label }}
        </button>
      </div>

      <div class="flex items-center gap-1">
        <button
          type="button"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Atualizar logs"
          @click="refresh"
        >
          <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': loading }" />
        </button>
      </div>
    </div>

    <!-- Log list -->
    <div class="flex-1 overflow-auto p-2 font-mono text-[11px] leading-[1.45] select-text">
      <div
        v-if="entries.length === 0"
        class="py-8 text-center font-sans text-[12px] text-[var(--text-muted)]"
      >
        Nenhum registro para este filtro.
      </div>
      <div
        v-for="(entry, idx) in entries"
        :key="idx"
        class="border-b border-[var(--border-subtle)]/40 py-1"
      >
        <div class="flex items-center gap-1.5 text-[10px]">
          <span class="text-[var(--text-muted)]">{{ entry.time_label }}</span>
          <span
            class="rounded px-1 font-semibold"
            :class="
              entry.category === 'Error'
                ? 'bg-[var(--danger)]/15 text-[var(--danger)]'
                : entry.category === 'Warn'
                  ? 'bg-[var(--warning)]/15 text-[var(--warning)]'
                  : entry.category === 'AcpRpc'
                    ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                    : 'bg-[var(--bg-elevated)] text-[var(--text-secondary)]'
            "
          >
            {{ entry.category }}
          </span>
        </div>
        <div class="mt-0.5 whitespace-pre-wrap break-words text-[var(--text-primary)]">
          {{ entry.message }}
        </div>
      </div>
    </div>

    <!-- Bottom actions -->
    <div class="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-2.5 py-2">
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        @click="copyDiagnostics"
      >
        <Copy class="h-3 w-3" />
        Copiar Diagnóstico
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        @click="openLogsFolder"
      >
        <FolderOpen class="h-3 w-3" />
        Pasta de Logs
      </button>
    </div>
  </div>
</template>
