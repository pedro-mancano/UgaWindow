<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from 'vue';
import {
  ChevronDown,
  ChevronRight,
  Edit3,
  Eye,
  FileCode2,
  Folder,
  FolderOpen,
  Save,
  Search,
  X,
} from 'lucide-vue-next';
import { extFromPath, highlightCodeSync } from '../services/markdown';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import type { ChangeKind, IndexedFile } from '../types/ipc';

interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  file?: IndexedFile;
  children: TreeNode[];
}

const appStore = useAppStore();
const sessionStore = useSessionStore();

const filterQuery = ref('');
const collapsedDirs = reactive<Record<string, boolean>>({});
const codeContainerRef = ref<HTMLElement | null>(null);

const session = computed(() => sessionStore.activeSession);
const theme = computed(() => appStore.settings.theme_mode);

const files = computed<IndexedFile[]>(() => {
  if (!session.value) return [];
  return sessionStore.workspaceFilesBySession[session.value.id] ?? [];
});

const changeKindByRel = computed<Record<string, ChangeKind>>(() => {
  const map: Record<string, ChangeKind> = {};
  for (const ch of sessionStore.activeChanges) {
    map[ch.rel_path.replace(/\\/g, '/')] = ch.kind;
  }
  return map;
});

const filteredFiles = computed(() => {
  const q = filterQuery.value.trim().toLowerCase();
  if (!q) return files.value;
  return files.value.filter((f) => f.rel_display.toLowerCase().includes(q));
});

const treeNodes = computed<TreeNode[]>(() => {
  const root: TreeNode[] = [];
  const dirMap = new Map<string, TreeNode>();

  for (const f of filteredFiles.value) {
    const parts = f.rel_display.replace(/\\/g, '/').split('/').filter(Boolean);
    let currentList = root;
    let accum = '';
    for (let i = 0; i < parts.length; i += 1) {
      const part = parts[i] ?? '';
      accum = accum ? `${accum}/${part}` : part;
      const isLast = i === parts.length - 1;
      if (isLast) {
        currentList.push({
          name: part,
          path: accum,
          isDir: false,
          file: f,
          children: [],
        });
      } else {
        let dir = dirMap.get(accum);
        if (!dir) {
          dir = {
            name: part,
            path: accum,
            isDir: true,
            children: [],
          };
          dirMap.set(accum, dir);
          currentList.push(dir);
        }
        currentList = dir.children;
      }
    }
  }

  const sortNodes = (nodes: TreeNode[]) => {
    nodes.sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
    for (const n of nodes) {
      if (n.children.length > 0) sortNodes(n.children);
    }
  };
  sortNodes(root);
  return root;
});

const flattenedVisible = computed<{ node: TreeNode; depth: number }[]>(() => {
  const out: { node: TreeNode; depth: number }[] = [];
  const forceExpand = filterQuery.value.trim().length > 0;
  const walk = (nodes: TreeNode[], depth: number) => {
    for (const n of nodes) {
      out.push({ node: n, depth });
      if (n.isDir && (forceExpand || !collapsedDirs[n.path])) {
        walk(n.children, depth + 1);
      }
    }
  };
  walk(treeNodes.value, 0);
  return out;
});

function toggleDir(path: string) {
  collapsedDirs[path] = !collapsedDirs[path];
}

const viewerLines = computed(() => {
  const v = sessionStore.viewer;
  if (!v) return [];
  return v.content.split(/\r?\n/);
});

watch(
  () => [sessionStore.viewer?.absPath, sessionStore.viewer?.jumpToLine],
  ([, line]) => {
    if (typeof line === 'number' && line > 0) {
      void nextTick(() => {
        const el = codeContainerRef.value?.querySelector(`[data-line="${line}"]`);
        el?.scrollIntoView({ block: 'center' });
      });
    }
  },
);

function handleEditorKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
    e.preventDefault();
    void sessionStore.saveViewerFile();
  }
}
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden">
    <!-- Search bar -->
    <div class="shrink-0 border-b border-[var(--border-subtle)] p-2">
      <div class="relative flex items-center">
        <Search class="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
        <input
          v-model="filterQuery"
          type="text"
          placeholder="Filtrar arquivos..."
          class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-base)] py-1 pl-8 pr-7 text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
        <button
          v-if="filterQuery"
          type="button"
          class="absolute right-2 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          @click="filterQuery = ''"
        >
          <X class="h-3 w-3" />
        </button>
      </div>
    </div>

    <!-- Tree -->
    <div
      class="overflow-y-auto p-1.5"
      :class="sessionStore.viewer.absPath || sessionStore.viewer.error ? 'h-48 shrink-0 border-b border-[var(--border)]' : 'flex-1'"
    >
      <div
        v-if="flattenedVisible.length === 0"
        class="p-4 text-center text-[12px] text-[var(--text-muted)]"
      >
        Nenhum arquivo encontrado.
      </div>
      <button
        v-for="item in flattenedVisible"
        :key="item.node.path"
        type="button"
        class="flex w-full items-center gap-1.5 rounded px-1.5 py-0.5 text-left text-[12px] transition"
        :style="{ paddingLeft: `${item.depth * 12 + 6}px` }"
        :class="
          !item.node.isDir && sessionStore.viewer?.absPath === item.node.file?.abs_path
            ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
        "
        @click="
          item.node.isDir
            ? toggleDir(item.node.path)
            : item.node.file && sessionStore.openFileInViewer(item.node.file.abs_path)
        "
      >
        <template v-if="item.node.isDir">
          <ChevronRight
            v-if="collapsedDirs[item.node.path] && !filterQuery"
            class="h-3 w-3 shrink-0 text-[var(--text-muted)]"
          />
          <ChevronDown v-else class="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
          <FolderOpen
            v-if="!collapsedDirs[item.node.path] || filterQuery"
            class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]/80"
          />
          <Folder v-else class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          <span class="truncate font-medium">{{ item.node.name }}</span>
        </template>
        <template v-else>
          <FileCode2 class="ml-3.5 h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          <span class="min-w-0 flex-1 truncate">{{ item.node.name }}</span>
          <span
            v-if="changeKindByRel[item.node.path]"
            class="h-1.5 w-1.5 shrink-0 rounded-full"
            :class="
              changeKindByRel[item.node.path] === 'Added'
                ? 'bg-[var(--success)]'
                : changeKindByRel[item.node.path] === 'Deleted'
                  ? 'bg-[var(--danger)]'
                  : 'bg-[var(--warning)]'
            "
          />
        </template>
      </button>
    </div>

    <!-- Internal Viewer / Editor -->
    <div v-if="sessionStore.viewer.absPath || sessionStore.viewer.error" class="flex min-h-0 flex-1 flex-col">
      <div class="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-2.5 py-1.5">
        <span class="min-w-0 truncate font-mono text-[11.5px] font-medium text-[var(--text-primary)]">
          {{ sessionStore.viewer.relDisplay }}
          <span v-if="sessionStore.viewer.dirty" class="text-[var(--warning)]">●</span>
        </span>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            @click="sessionStore.viewer.editMode = !sessionStore.viewer.editMode"
          >
            <Eye v-if="sessionStore.viewer.editMode" class="h-3 w-3" />
            <Edit3 v-else class="h-3 w-3" />
            {{ sessionStore.viewer.editMode ? 'Visualizar' : 'Editar' }}
          </button>
          <button
            v-if="sessionStore.viewer.editMode"
            type="button"
            :disabled="!sessionStore.viewer.dirty"
            class="inline-flex items-center gap-1 rounded bg-[var(--accent)] px-2 py-0.5 text-[11px] font-medium text-white disabled:opacity-40"
            @click="sessionStore.saveViewerFile()"
          >
            <Save class="h-3 w-3" />
            Salvar
          </button>
          <button
            type="button"
            class="rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            @click="
              sessionStore.viewer = {
                absPath: null,
                relDisplay: '',
                content: '',
                editMode: false,
                dirty: false,
                jumpToLine: null,
                error: null,
              }
            "
          >
            <X class="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div v-if="sessionStore.viewer.error" class="p-3 text-[12px] text-[var(--danger)]">
        {{ sessionStore.viewer.error }}
      </div>

      <textarea
        v-else-if="sessionStore.viewer.editMode"
        v-model="sessionStore.viewer.content"
        class="flex-1 resize-none bg-[var(--bg-base)] p-3 font-mono text-[12px] leading-[1.5] text-[var(--text-primary)] focus:outline-none"
        spellcheck="false"
        @input="sessionStore.viewer.dirty = true"
        @keydown="handleEditorKeydown"
      />

      <div
        v-else
        ref="codeContainerRef"
        class="flex-1 overflow-auto bg-[var(--bg-base)] py-2 font-mono text-[11.5px] leading-[1.5]"
      >
        <div
          v-for="(line, idx) in viewerLines"
          :key="idx"
          :data-line="idx + 1"
          class="flex min-w-max px-2"
          :class="
            sessionStore.viewer.jumpToLine === idx + 1
              ? 'bg-[var(--accent)]/15'
              : 'hover:bg-[var(--bg-hover)]/40'
          "
        >
          <span class="w-10 shrink-0 select-none pr-3 text-right text-[10.5px] text-[var(--text-muted)]">
            {{ idx + 1 }}
          </span>
          <span
            class="whitespace-pre pr-4"
            v-html="highlightCodeSync(line, extFromPath(sessionStore.viewer.relDisplay), theme)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
