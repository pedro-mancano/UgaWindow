<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import {
  Columns2,
  ExternalLink,
  Eye,
  FileCode2,
  RefreshCw,
  Rows2,
  Undo2,
} from 'lucide-vue-next';
import { extFromPath, highlightCodeSync } from '../services/markdown';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import type { ChangeKind, DiffLine, FileChange } from '../types/ipc';

const appStore = useAppStore();
const sessionStore = useSessionStore();

const selectedRelPath = ref<string | null>(null);
const diffViewMode = ref<'unified' | 'split'>('unified');
const confirmRevertPath = ref<string | null>(null);
const refreshing = ref(false);

const session = computed(() => sessionStore.activeSession);
const changes = computed(() => sessionStore.activeChanges);
const theme = computed(() => appStore.settings.theme_mode);

const selectedFile = computed<FileChange | null>(() => {
  if (changes.value.length === 0) return null;
  return (
    changes.value.find((c) => c.rel_path === selectedRelPath.value) ??
    changes.value[0] ??
    null
  );
});

watch(
  changes,
  (list) => {
    if (list.length > 0 && !list.some((c) => c.rel_path === selectedRelPath.value)) {
      selectedRelPath.value = list[0]?.rel_path ?? null;
    }
    confirmRevertPath.value = null;
  },
  { immediate: true },
);

function splitParts(relPath: string): { name: string; dir: string } {
  const norm = relPath.replace(/\\/g, '/');
  const idx = norm.lastIndexOf('/');
  if (idx === -1) return { name: norm, dir: '' };
  return { name: norm.slice(idx + 1), dir: norm.slice(0, idx) };
}

function kindBadge(kind: ChangeKind): { label: string; cls: string } {
  switch (kind) {
    case 'Added':
      return { label: 'A', cls: 'text-[var(--success)]' };
    case 'Deleted':
      return { label: 'D', cls: 'text-[var(--danger)]' };
    case 'Modified':
      return { label: 'M', cls: 'text-[var(--warning)]' };
  }
}

function buildSplitRows(lines: DiffLine[]): { left: DiffLine | null; right: DiffLine | null }[] {
  const rows: { left: DiffLine | null; right: DiffLine | null }[] = [];
  let i = 0;
  while (i < lines.length) {
    const cur = lines[i];
    if (!cur) break;
    if (cur.kind === 'Context') {
      rows.push({ left: cur, right: cur });
      i += 1;
    } else if (cur.kind === 'Delete') {
      const next = lines[i + 1];
      if (next && next.kind === 'Add') {
        rows.push({ left: cur, right: next });
        i += 2;
      } else {
        rows.push({ left: cur, right: null });
        i += 1;
      }
    } else {
      rows.push({ left: null, right: cur });
      i += 1;
    }
  }
  return rows;
}

async function refresh() {
  if (!session.value || refreshing.value) return;
  refreshing.value = true;
  try {
    const res = await ipc.refreshChanges(session.value.id);
    sessionStore.handleChangesUpdated(res);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    refreshing.value = false;
  }
}

async function revertFile(file: FileChange) {
  if (!session.value) return;
  if (confirmRevertPath.value !== file.rel_path) {
    confirmRevertPath.value = file.rel_path;
    return;
  }
  try {
    const res = await ipc.revertChangedFile(session.value.id, file.rel_path);
    sessionStore.handleChangesUpdated(res);
    confirmRevertPath.value = null;
    appStore.showToast(`Revertido: ${file.rel_path}`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function openExternally(file: FileChange) {
  try {
    await ipc.openInIde(file.abs_path);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden">
    <!-- Summary Bar -->
    <div class="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2 text-[11.5px]">
      <div class="flex items-center gap-2 font-medium text-[var(--text-secondary)]">
        <span>{{ changes.length }} {{ changes.length === 1 ? 'arquivo' : 'arquivos' }}</span>
        <span v-if="session" class="font-mono tabular-nums">
          <span class="text-[var(--success)]">+{{ session.diff_summary.additions }}</span>
          <span class="ml-1 text-[var(--danger)]">-{{ session.diff_summary.deletions }}</span>
        </span>
      </div>
      <button
        type="button"
        class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Atualizar alterações"
        @click="refresh"
      >
        <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': refreshing }" />
      </button>
    </div>

    <div
      v-if="changes.length === 0"
      class="flex flex-1 items-center justify-center p-6 text-center text-[12.5px] text-[var(--text-muted)]"
    >
      Nenhuma alteração detectada nesta sessão.
    </div>

    <template v-else>
      <!-- Single-line file list -->
      <div class="max-h-44 shrink-0 overflow-y-auto border-b border-[var(--border)] p-1.5 space-y-0.5">
        <button
          v-for="file in changes"
          :key="file.rel_path"
          type="button"
          class="flex w-full items-center gap-2 rounded px-2 py-1 text-left text-[12px] transition"
          :class="
            selectedFile?.rel_path === file.rel_path
              ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
          "
          @click="selectedRelPath = file.rel_path"
        >
          <FileCode2 class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          <span class="shrink-0 font-medium text-[var(--text-primary)]">
            {{ splitParts(file.rel_path).name }}
          </span>
          <span
            v-if="splitParts(file.rel_path).dir"
            class="min-w-0 flex-1 truncate text-[11px] text-[var(--text-muted)]"
          >
            {{ splitParts(file.rel_path).dir }}
          </span>
          <span class="ml-auto shrink-0 font-mono text-[11px] tabular-nums">
            <span v-if="file.additions > 0" class="text-[var(--success)]">+{{ file.additions }}</span>
            <span v-if="file.deletions > 0" class="ml-1 text-[var(--danger)]">-{{ file.deletions }}</span>
          </span>
          <span
            class="w-3 shrink-0 text-center font-mono text-[11px] font-semibold"
            :class="kindBadge(file.kind).cls"
          >
            {{ kindBadge(file.kind).label }}
          </span>
        </button>
      </div>

      <!-- Diff viewer -->
      <div v-if="selectedFile" class="flex min-h-0 flex-1 flex-col">
        <div class="flex flex-wrap items-center justify-between gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)]/50 px-3 py-1.5">
          <div class="flex items-center gap-1">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium"
              :class="
                diffViewMode === 'unified'
                  ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              "
              @click="diffViewMode = 'unified'"
            >
              <Rows2 class="h-3 w-3" />
              Unified
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium"
              :class="
                diffViewMode === 'split'
                  ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              "
              @click="diffViewMode = 'split'"
            >
              <Columns2 class="h-3 w-3" />
              Split
            </button>
          </div>

          <div class="flex items-center gap-1">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              title="Abrir no Visualizador interno"
              @click="sessionStore.openFileInViewer(selectedFile.abs_path)"
            >
              <Eye class="h-3 w-3" />
              Visualizador
            </button>
            <button
              v-if="appStore.externalEditorAvailable"
              type="button"
              class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              title="Abrir no Editor Externo"
              @click="openExternally(selectedFile)"
            >
              <ExternalLink class="h-3 w-3" />
              IDE
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[11px] transition"
              :class="
                confirmRevertPath === selectedFile.rel_path
                  ? 'border-[var(--danger)] bg-[var(--danger)] text-white'
                  : 'border-[var(--border)] text-[var(--danger)] hover:bg-[var(--danger)]/10'
              "
              @click="revertFile(selectedFile)"
            >
              <Undo2 class="h-3 w-3" />
              {{ confirmRevertPath === selectedFile.rel_path ? 'Confirmar?' : 'Reverter' }}
            </button>
          </div>
        </div>

        <div class="flex-1 overflow-auto font-mono text-[11.5px] leading-[1.45]">
          <div
            v-if="selectedFile.hunks.length === 0"
            class="p-4 text-center font-sans text-[12px] text-[var(--text-muted)]"
          >
            Sem hunks textuais para exibir.
          </div>

          <div v-for="(hunk, hIdx) in selectedFile.hunks" :key="hIdx">
            <div class="border-y border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1 text-[11px] text-[var(--text-muted)]">
              {{ hunk.header }}
            </div>

            <!-- Unified -->
            <template v-if="diffViewMode === 'unified'">
              <div
                v-for="(line, lIdx) in hunk.lines"
                :key="lIdx"
                class="flex min-w-max items-stretch px-2"
                :style="{
                  background:
                    line.kind === 'Add'
                      ? 'var(--diff-add-bg)'
                      : line.kind === 'Delete'
                        ? 'var(--diff-del-bg)'
                        : 'transparent',
                }"
              >
                <span class="w-9 shrink-0 select-none pr-2 text-right text-[10.5px] text-[var(--text-muted)]">
                  {{ line.old_line ?? '' }}
                </span>
                <span class="w-9 shrink-0 select-none pr-2 text-right text-[10.5px] text-[var(--text-muted)]">
                  {{ line.new_line ?? '' }}
                </span>
                <span
                  class="w-4 shrink-0 select-none text-center font-semibold"
                  :class="
                    line.kind === 'Add'
                      ? 'text-[var(--diff-add-text)]'
                      : line.kind === 'Delete'
                        ? 'text-[var(--diff-del-text)]'
                        : 'text-[var(--text-muted)]'
                  "
                >
                  {{ line.kind === 'Add' ? '+' : line.kind === 'Delete' ? '-' : ' ' }}
                </span>
                <span
                  class="whitespace-pre pr-4"
                  v-html="highlightCodeSync(line.content, extFromPath(selectedFile.rel_path), theme)"
                />
              </div>
            </template>

            <!-- Split -->
            <template v-else>
              <div
                v-for="(row, rIdx) in buildSplitRows(hunk.lines)"
                :key="rIdx"
                class="grid grid-cols-2 border-b border-[var(--border-subtle)]/40"
              >
                <div
                  class="flex overflow-hidden border-r border-[var(--border-subtle)] px-1.5"
                  :style="{
                    background: row.left?.kind === 'Delete' ? 'var(--diff-del-bg)' : 'transparent',
                  }"
                >
                  <span class="w-8 shrink-0 select-none pr-1.5 text-right text-[10.5px] text-[var(--text-muted)]">
                    {{ row.left?.old_line ?? '' }}
                  </span>
                  <span
                    v-if="row.left"
                    class="whitespace-pre"
                    v-html="highlightCodeSync(row.left.content, extFromPath(selectedFile.rel_path), theme)"
                  />
                </div>
                <div
                  class="flex overflow-hidden px-1.5"
                  :style="{
                    background: row.right?.kind === 'Add' ? 'var(--diff-add-bg)' : 'transparent',
                  }"
                >
                  <span class="w-8 shrink-0 select-none pr-1.5 text-right text-[10.5px] text-[var(--text-muted)]">
                    {{ row.right?.new_line ?? '' }}
                  </span>
                  <span
                    v-if="row.right"
                    class="whitespace-pre"
                    v-html="highlightCodeSync(row.right.content, extFromPath(selectedFile.rel_path), theme)"
                  />
                </div>
              </div>
            </template>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>
