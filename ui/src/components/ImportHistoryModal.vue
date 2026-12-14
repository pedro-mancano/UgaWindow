<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  CheckSquare,
  Download,
  FolderGit2,
  History,
  Loader2,
  MessageSquare,
  RefreshCw,
  Search,
  Square,
  Terminal,
  X,
} from 'lucide-vue-next';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import type { ImportSource, ImportableSessionPreview } from '../types/ipc';

const appStore = useAppStore();
const sessionStore = useSessionStore();

const loading = ref(false);
const importing = ref(false);
const errorMsg = ref<string | null>(null);
const previews = ref<ImportableSessionPreview[]>([]);
const selectedIds = ref<Set<string>>(new Set());
const searchQuery = ref('');
const sourceFilter = ref<'all' | ImportSource>('all');

async function scan() {
  loading.value = true;
  errorMsg.value = null;
  try {
    const res = await ipc.scanVscodeSessions();
    previews.value = res;
    // Pré-seleciona sessões ainda não importadas que tenham mensagens
    const next = new Set<string>();
    for (const item of res) {
      if (!item.already_imported) {
        next.add(item.external_id);
      }
    }
    selectedIds.value = next;
  } catch (err) {
    errorMsg.value = String(err);
  } finally {
    loading.value = false;
  }
}

watch(
  () => appStore.importHistoryModalOpen,
  (open) => {
    if (open) {
      searchQuery.value = '';
      sourceFilter.value = 'all';
      void scan();
    }
  },
);

function close() {
  if (!importing.value) {
    appStore.importHistoryModalOpen = false;
  }
}

function handleKeydown(e: KeyboardEvent) {
  if (appStore.importHistoryModalOpen && e.key === 'Escape') {
    e.preventDefault();
    close();
  }
}

onMounted(() => window.addEventListener('keydown', handleKeydown));
onUnmounted(() => window.removeEventListener('keydown', handleKeydown));

const filteredPreviews = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return previews.value.filter((item) => {
    if (sourceFilter.value !== 'all' && item.source !== sourceFilter.value) {
      return false;
    }
    if (!q) return true;
    return (
      item.title.toLowerCase().includes(q) ||
      item.workspace_label.toLowerCase().includes(q) ||
      (item.workspace_path?.toLowerCase().includes(q) ?? false)
    );
  });
});

const selectableVisible = computed(() =>
  filteredPreviews.value.filter((p) => !p.already_imported),
);

const selectedCount = computed(() => selectedIds.value.size);

function toggleSelection(id: string, disabled: boolean) {
  if (disabled) return;
  const next = new Set(selectedIds.value);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  selectedIds.value = next;
}

function selectAllAvailable() {
  const next = new Set(selectedIds.value);
  for (const item of selectableVisible.value) {
    next.add(item.external_id);
  }
  selectedIds.value = next;
}

function clearSelection() {
  selectedIds.value = new Set();
}

function sourceLabel(source: ImportSource): string {
  if (source === 'vs_code') return 'VS Code';
  if (source === 'vs_code_insiders') return 'Insiders';
  return 'Copilot CLI';
}

function formatDate(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleString('pt-BR', {
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

async function runImport() {
  if (selectedIds.value.size === 0 || importing.value) return;
  importing.value = true;
  errorMsg.value = null;
  try {
    const ids = Array.from(selectedIds.value);
    const result = await ipc.importVscodeSessions(ids);
    for (const proj of result.created_projects) {
      if (!sessionStore.projects.some((p) => p.id === proj.id)) {
        sessionStore.projects.push(proj);
      }
    }
    for (const sess of result.imported_sessions) {
      sessionStore.upsertSession(sess);
    }
    const first = result.imported_sessions[0];
    if (first) {
      sessionStore.activeSessionId = first.id;
      appStore.pushNav({ kind: 'session', sessionId: first.id });
    }
    const count = result.imported_sessions.length;
    appStore.showToast(
      count > 0
        ? `${count} ${count === 1 ? 'conversa importada' : 'conversas importadas'} com sucesso.`
        : 'Nenhuma conversa nova foi importada.',
    );
    appStore.importHistoryModalOpen = false;
  } catch (err) {
    errorMsg.value = String(err);
    appStore.showToast(`Erro ao importar histórico: ${String(err)}`, true);
  } finally {
    importing.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="appStore.importHistoryModalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      @mousedown.self="close"
    >
      <div
        class="flex max-h-[84vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-[var(--border-strong)] bg-[var(--bg-surface)] shadow-2xl"
      >
        <!-- Header -->
        <div class="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div class="flex items-center gap-2.5">
            <div class="flex h-8 w-8 items-center justify-center rounded-lg bg-[var(--accent)]/15 text-[var(--accent)]">
              <History class="h-4 w-4" :stroke-width="1.8" />
            </div>
            <div>
              <h2 class="text-[14px] font-semibold text-[var(--text-primary)]">
                Importar Chats do VS Code &amp; Copilot CLI
              </h2>
              <p class="text-[11.5px] text-[var(--text-tertiary)]">
                Detecta conversas em <code class="font-mono">%APPDATA%\Code</code> e <code class="font-mono">~/.copilot/session-state</code> sem duplicar.
              </p>
            </div>
          </div>

          <div class="flex items-center gap-1.5">
            <button
              type="button"
              class="rounded-lg p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              title="Reescanear histórico"
              :disabled="loading || importing"
              @click="scan"
            >
              <RefreshCw
                class="h-4 w-4"
                :class="loading ? 'animate-spin' : ''"
                :stroke-width="1.7"
              />
            </button>
            <button
              type="button"
              class="rounded-lg p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              title="Fechar"
              :disabled="importing"
              @click="close"
            >
              <X class="h-4 w-4" :stroke-width="1.8" />
            </button>
          </div>
        </div>

        <!-- Search & Filter Bar -->
        <div class="flex flex-wrap items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-base)]/40 px-5 py-2.5">
          <div class="relative min-w-[200px] flex-1">
            <Search class="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-tertiary)]" />
            <input
              v-model="searchQuery"
              type="text"
              placeholder="Filtrar por título ou pasta..."
              class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-base)] py-1.5 pl-8 pr-3 text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>

          <div class="flex items-center gap-1">
            <button
              v-for="tab in [
                { id: 'all', label: 'Todos' },
                { id: 'vs_code', label: 'VS Code' },
                { id: 'vs_code_insiders', label: 'Insiders' },
                { id: 'copilot_cli', label: 'Copilot CLI' },
              ] as const"
              :key="tab.id"
              type="button"
              class="rounded-md px-2.5 py-1 text-[11.5px] font-medium transition"
              :class="
                sourceFilter === tab.id
                  ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
              "
              @click="sourceFilter = tab.id"
            >
              {{ tab.label }}
            </button>
          </div>
        </div>

        <!-- Bulk selection bar -->
        <div class="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-2 text-[11.5px] text-[var(--text-secondary)]">
          <span>
            {{ previews.length }} {{ previews.length === 1 ? 'conversa encontrada' : 'conversas encontradas' }}
            <span v-if="selectedCount > 0" class="font-medium text-[var(--accent)]">
              • {{ selectedCount }} selecionada(s)
            </span>
          </span>
          <div class="flex items-center gap-3">
            <button
              type="button"
              class="font-medium text-[var(--accent)] hover:underline disabled:opacity-40"
              :disabled="selectableVisible.length === 0"
              @click="selectAllAvailable"
            >
              Selecionar novos ({{ selectableVisible.length }})
            </button>
            <button
              type="button"
              class="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] disabled:opacity-40"
              :disabled="selectedCount === 0"
              @click="clearSelection"
            >
              Limpar
            </button>
          </div>
        </div>

        <!-- List -->
        <div class="min-h-[240px] flex-1 overflow-y-auto p-3 space-y-1.5">
          <div v-if="loading" class="flex flex-col items-center justify-center py-14 text-[var(--text-secondary)]">
            <Loader2 class="mb-2 h-6 w-6 animate-spin text-[var(--accent)]" />
            <span class="text-[12.5px]">Buscando históricos locais do VS Code e Copilot CLI...</span>
          </div>

          <div
            v-else-if="errorMsg"
            class="rounded-xl border border-[var(--status-red)]/40 bg-[var(--status-red-soft)] p-4 text-[12px] text-[var(--status-red)]"
          >
            {{ errorMsg }}
          </div>

          <div
            v-else-if="filteredPreviews.length === 0"
            class="flex flex-col items-center justify-center py-14 text-center text-[var(--text-tertiary)]"
          >
            <MessageSquare class="mb-2 h-7 w-7 opacity-40" />
            <p class="text-[12.5px] font-medium text-[var(--text-secondary)]">
              Nenhum chat encontrado para os filtros atuais
            </p>
            <p class="mt-1 max-w-sm text-[11.5px]">
              Certifique-se de que o VS Code Copilot Chat ou o Copilot CLI já tenham sessões salvas neste computador.
            </p>
          </div>

          <button
            v-for="item in filteredPreviews"
            :key="item.external_id"
            type="button"
            class="flex w-full items-start gap-3 rounded-xl border px-3.5 py-2.5 text-left transition"
            :class="
              item.already_imported
                ? 'cursor-default border-[var(--border-subtle)] bg-[var(--bg-base)]/40 opacity-60'
                : selectedIds.has(item.external_id)
                  ? 'border-[var(--accent)]/50 bg-[var(--accent)]/8'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-base)]/60 hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]'
            "
            @click="toggleSelection(item.external_id, item.already_imported)"
          >
            <div class="mt-0.5 shrink-0 text-[var(--accent)]">
              <CheckSquare
                v-if="item.already_imported || selectedIds.has(item.external_id)"
                class="h-4 w-4"
                :class="item.already_imported ? 'text-[var(--text-tertiary)]' : ''"
              />
              <Square v-else class="h-4 w-4 text-[var(--text-tertiary)]" />
            </div>

            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-2">
                <span class="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                  {{ item.title }}
                </span>
                <div class="flex shrink-0 items-center gap-1.5">
                  <span
                    v-if="item.already_imported"
                    class="rounded-full bg-[var(--bg-active)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-tertiary)]"
                  >
                    Já importado
                  </span>
                  <span
                    class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                    :class="
                      item.source === 'copilot_cli'
                        ? 'bg-[var(--status-green-soft)] text-[var(--status-green)]'
                        : 'bg-[var(--accent-soft)] text-[var(--accent)]'
                    "
                  >
                    <Terminal v-if="item.source === 'copilot_cli'" class="h-2.5 w-2.5" />
                    {{ sourceLabel(item.source) }}
                  </span>
                </div>
              </div>

              <div class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-[var(--text-tertiary)]">
                <span class="inline-flex min-w-0 items-center gap-1 truncate">
                  <FolderGit2 class="h-3 w-3 shrink-0" />
                  <span class="truncate" :title="item.workspace_path ?? item.workspace_label">
                    {{ item.workspace_label }}
                  </span>
                </span>
                <span>{{ item.message_count }} msg(s)</span>
                <span>{{ formatDate(item.updated_at) }}</span>
              </div>
            </div>
          </button>
        </div>

        <!-- Footer -->
        <div class="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] bg-[var(--bg-base)]/40 px-5 py-3">
          <button
            type="button"
            class="rounded-lg border border-[var(--border)] px-3.5 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            :disabled="importing"
            @click="close"
          >
            Cancelar
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-4 py-1.5 text-[12px] font-semibold text-white transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-45"
            :disabled="selectedCount === 0 || importing"
            @click="runImport"
          >
            <Loader2 v-if="importing" class="h-3.5 w-3.5 animate-spin" />
            <Download v-else class="h-3.5 w-3.5" />
            <span>
              {{ importing ? 'Importando...' : `Importar (${selectedCount})` }}
            </span>
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
