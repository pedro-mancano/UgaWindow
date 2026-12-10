<script setup lang="ts">
import { computed, shallowRef } from 'vue';
import {
  Ban,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileEdit,
  Loader2,
  XCircle,
} from 'lucide-vue-next';
import type { AgentActivity } from '../types/ipc';
import { getApprovalMeta } from '../utils/approval';

interface DiffSection {
  path: string;
  fileName: string;
  dirName: string;
  lines: string[];
  additions: number;
  deletions: number;
}

const { activity } = defineProps<{
  activity: AgentActivity;
}>();

const emit = defineEmits<{
  openFile: [path: string];
}>();

const manualExpanded = shallowRef<boolean | null>(null);

function splitFilePath(rawPath: string): { fileName: string; dirName: string } {
  const norm = rawPath.replace(/\\/g, '/').trim();
  const idx = norm.lastIndexOf('/');
  if (idx === -1) return { fileName: norm, dirName: '' };
  return { fileName: norm.slice(idx + 1), dirName: norm.slice(0, idx) };
}

const diffSections = computed<DiffSection[]>(() => {
  const preview = activity.output_preview.trim();
  if (!preview) return [];

  const sections: DiffSection[] = [];
  let currentPath = activity.file_path ?? activity.title;
  let currentLines: string[] = [];

  const flush = () => {
    if (currentLines.length === 0) return;
    let additions = 0;
    let deletions = 0;
    for (const l of currentLines) {
      if (l.startsWith('+') && !l.startsWith('+++')) additions += 1;
      else if (l.startsWith('-') && !l.startsWith('---')) deletions += 1;
    }
    const { fileName, dirName } = splitFilePath(currentPath);
    sections.push({
      path: currentPath,
      fileName,
      dirName,
      lines: currentLines,
      additions,
      deletions,
    });
    currentLines = [];
  };

  for (const line of preview.split(/\r?\n/)) {
    const headerMatch = /^===\s+(.+?)\s+===$/.exec(line);
    if (headerMatch) {
      flush();
      currentPath = headerMatch[1] ?? currentPath;
    } else {
      currentLines.push(line);
    }
  }
  flush();
  return sections;
});

const fallbackPaths = computed<string[]>(() => {
  if (diffSections.value.length > 0) return [];
  const raw = activity.detail.trim();
  if (raw) {
    return raw
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
  }
  return activity.file_path ? [activity.file_path] : [];
});

const isExpanded = computed(() => {
  if (manualExpanded.value !== null) return manualExpanded.value;
  return activity.status === 'Failed' || activity.status === 'Denied';
});

const hasExpandableBody = computed(
  () => diffSections.value.length > 0 || fallbackPaths.value.length > 1,
);

const approvalMeta = computed(() => getApprovalMeta(activity.approval_status));

function openPath(path: string, e: MouseEvent) {
  e.stopPropagation();
  emit('openFile', path);
}
</script>

<template>
  <div class="min-w-0 w-full max-w-full overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
    <!-- Header -->
    <div
      role="button"
      tabindex="0"
      class="flex w-full min-w-0 cursor-pointer items-center gap-2 px-3 py-2 transition hover:bg-[var(--bg-hover)]/60"
      :aria-expanded="isExpanded"
      @click="hasExpandableBody && (manualExpanded = !isExpanded)"
      @keydown.enter.prevent="hasExpandableBody && (manualExpanded = !isExpanded)"
    >
      <span class="flex h-5 w-5 shrink-0 items-center justify-center rounded bg-[var(--bg-elevated)]">
        <Loader2
          v-if="activity.status === 'Running'"
          class="h-3.5 w-3.5 animate-spin text-[var(--accent)]"
          :stroke-width="1.8"
        />
        <Ban
          v-else-if="activity.status === 'Denied'"
          class="h-3.5 w-3.5 text-[var(--status-amber)]"
          :stroke-width="1.8"
        />
        <XCircle
          v-else-if="activity.status === 'Failed'"
          class="h-3.5 w-3.5 text-[var(--status-red)]"
          :stroke-width="1.8"
        />
        <FileEdit
          v-else
          class="h-3.5 w-3.5 text-[var(--accent)]"
          :stroke-width="1.7"
        />
      </span>

      <span class="min-w-0 flex-1 truncate text-[12px] font-medium text-[var(--text-primary)]">
        {{ activity.title }}
      </span>

      <span
        v-if="activity.additions > 0 || activity.deletions > 0"
        class="shrink-0 rounded bg-[var(--bg-code)] px-1.5 py-0.5 font-mono text-[11px] tabular-nums"
      >
        <span v-if="activity.additions > 0" class="text-[var(--status-green)]">
          +{{ activity.additions }}
        </span>
        <span v-if="activity.deletions > 0" class="ml-1 text-[var(--status-red)]">
          -{{ activity.deletions }}
        </span>
      </span>

      <span
        v-if="approvalMeta"
        class="inline-flex shrink-0 items-center gap-1 rounded-full border px-1.5 py-0.5 text-[10.5px] font-medium"
        :class="approvalMeta.cls"
      >
        <component :is="approvalMeta.icon" class="h-2.5 w-2.5" :stroke-width="2" />
        {{ approvalMeta.label }}
      </span>

      <span
        v-if="activity.status === 'Completed'"
        class="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--status-green-soft)] px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--status-green)]"
      >
        <Check class="h-2.5 w-2.5" :stroke-width="2.2" />
        Aplicado
      </span>

      <button
        v-if="activity.file_path"
        type="button"
        class="inline-flex shrink-0 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-base)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] transition hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
        title="Abrir arquivo no visualizador"
        @click="openPath(activity.file_path, $event)"
      >
        <ExternalLink class="h-2.5 w-2.5" :stroke-width="1.6" />
        Abrir
      </button>

      <component
        :is="isExpanded ? ChevronDown : ChevronRight"
        v-if="hasExpandableBody"
        class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
        :stroke-width="1.6"
      />
    </div>

    <!-- Diff Body -->
    <div
      v-if="isExpanded && hasExpandableBody"
      class="min-w-0 divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]"
    >
      <div
        v-for="sec in diffSections"
        :key="sec.path"
        class="min-w-0 bg-[var(--bg-code)]"
      >
        <div class="flex min-w-0 items-center justify-between gap-2 bg-[var(--bg-elevated)]/70 px-3 py-1.5 text-[11px]">
          <div class="flex min-w-0 items-center gap-1.5">
            <span class="shrink-0 font-mono font-semibold text-[var(--text-primary)]">
              {{ sec.fileName }}
            </span>
            <span v-if="sec.dirName" class="min-w-0 truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
              {{ sec.dirName }}
            </span>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <span class="font-mono text-[10.5px] tabular-nums">
              <span v-if="sec.additions > 0" class="text-[var(--status-green)]">+{{ sec.additions }}</span>
              <span v-if="sec.deletions > 0" class="ml-1 text-[var(--status-red)]">-{{ sec.deletions }}</span>
            </span>
            <button
              type="button"
              class="rounded px-1.5 py-0.5 text-[10.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="openPath(sec.path, $event)"
            >
              Abrir
            </button>
          </div>
        </div>

        <div class="max-h-60 w-full overflow-auto py-1 font-mono text-[11.5px] leading-[1.48] select-text">
          <div
            v-for="(line, idx) in sec.lines"
            :key="idx"
            class="min-w-max whitespace-pre px-3"
            :style="{
              background: line.startsWith('+')
                ? 'var(--diff-add-bg)'
                : line.startsWith('-')
                  ? 'var(--diff-del-bg)'
                  : line.startsWith('@@')
                    ? 'var(--diff-hunk-bg)'
                    : 'transparent',
              borderLeft: line.startsWith('+')
                ? '2px solid var(--diff-add-bar)'
                : line.startsWith('-')
                  ? '2px solid var(--diff-del-bar)'
                  : '2px solid transparent',
            }"
            :class="
              line.startsWith('+')
                ? 'text-[var(--status-green)]'
                : line.startsWith('-')
                  ? 'text-[var(--status-red)]'
                  : line.startsWith('@@')
                    ? 'text-[var(--accent)]'
                    : 'text-[var(--text-secondary)]'
            "
          >{{ line }}</div>
        </div>
      </div>

      <!-- Fallback path list when patch diff isn't available yet -->
      <div
        v-if="diffSections.length === 0 && fallbackPaths.length > 0"
        class="space-y-1 bg-[var(--bg-code)] px-3 py-2"
      >
        <button
          v-for="p in fallbackPaths"
          :key="p"
          type="button"
          class="flex w-full min-w-0 items-center justify-between gap-2 rounded px-1.5 py-1 text-left font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          @click="openPath(p, $event)"
        >
          <span class="min-w-0 flex-1 truncate">{{ p }}</span>
          <ExternalLink class="h-3 w-3 shrink-0" :stroke-width="1.6" />
        </button>
      </div>
    </div>
  </div>
</template>
