<script setup lang="ts">
import { reactive } from 'vue';
import {
  Brain,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileEdit,
  FileText,
  ListChecks,
  Loader2,
  Plug,
  Search,
  Terminal,
  XCircle,
} from 'lucide-vue-next';
import { useSessionStore } from '../stores/sessionStore';
import type { ActivityKind, AgentActivity } from '../types/ipc';

const props = defineProps<{
  activities: AgentActivity[];
}>();

const sessionStore = useSessionStore();
const expandedIds = reactive<Record<string, boolean>>({});

function isExpanded(act: AgentActivity): boolean {
  const manual = expandedIds[act.id];
  if (manual !== undefined) return manual;
  if (act.kind === 'Thinking' && act.output_preview) return true;
  return !act.collapsed && Boolean(act.output_preview || act.detail);
}

function toggle(id: string, act: AgentActivity) {
  expandedIds[id] = !isExpanded(act);
}

function kindIcon(kind: ActivityKind) {
  switch (kind) {
    case 'Thinking':
      return Brain;
    case 'ReadFile':
      return FileText;
    case 'Search':
      return Search;
    case 'EditFile':
      return FileEdit;
    case 'RunCommand':
      return Terminal;
    case 'McpCall':
      return Plug;
    case 'Plan':
      return ListChecks;
  }
}

function openFile(path: string, event: MouseEvent) {
  event.stopPropagation();
  void sessionStore.openFileInViewer(path);
}
</script>

<template>
  <div
    v-if="props.activities.length > 0"
    class="my-2 rounded-lg border border-[var(--border)] bg-[var(--bg-elevated)]/60 px-3 py-2"
  >
    <div class="relative space-y-1.5 pl-4 before:absolute before:bottom-2 before:left-[7px] before:top-2 before:w-px before:bg-[var(--border)]">
      <div
        v-for="act in props.activities"
        :key="act.id"
        class="relative"
      >
        <!-- Status node on vertical line -->
        <span
          class="absolute -left-4 top-1 flex h-3.5 w-3.5 items-center justify-center rounded-full bg-[var(--bg-elevated)]"
        >
          <Loader2
            v-if="act.status === 'Running'"
            class="h-3 w-3 animate-spin text-[var(--accent)]"
          />
          <Check
            v-else-if="act.status === 'Completed'"
            class="h-3 w-3 text-[var(--success)]"
          />
          <XCircle
            v-else
            class="h-3 w-3 text-[var(--danger)]"
          />
        </span>

        <button
          type="button"
          class="group flex w-full items-center gap-2 rounded px-1.5 py-0.5 text-left text-[12px] hover:bg-[var(--bg-hover)]"
          @click="toggle(act.id, act)"
        >
          <component
            :is="kindIcon(act.kind)"
            class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]"
          />
          <span class="min-w-0 flex-1 truncate font-medium text-[var(--text-primary)]">
            {{ act.title }}
          </span>

          <span
            v-if="act.additions > 0 || act.deletions > 0"
            class="shrink-0 font-mono text-[11px] tabular-nums"
          >
            <span v-if="act.additions > 0" class="text-[var(--success)]">+{{ act.additions }}</span>
            <span v-if="act.deletions > 0" class="ml-1 text-[var(--danger)]">-{{ act.deletions }}</span>
          </span>

          <button
            v-if="act.file_path"
            type="button"
            class="inline-flex shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)] opacity-80 transition hover:border-[var(--accent)] hover:text-[var(--text-primary)] group-hover:opacity-100"
            title="Abrir arquivo no visualizador"
            @click="openFile(act.file_path, $event)"
          >
            <ExternalLink class="h-2.5 w-2.5" />
            Abrir
          </button>

          <component
            :is="isExpanded(act) ? ChevronDown : ChevronRight"
            v-if="act.detail || act.output_preview"
            class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]"
          />
        </button>

        <div
          v-if="isExpanded(act) && (act.detail || act.output_preview)"
          class="mt-1 ml-1.5 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11.5px] leading-relaxed"
          :class="
            act.kind === 'Thinking'
              ? 'font-sans italic text-[var(--text-secondary)]'
              : 'font-mono text-[var(--text-secondary)]'
          "
        >
          <div v-if="act.detail" class="whitespace-pre-wrap break-words text-[var(--text-muted)]">
            {{ act.detail }}
          </div>
          <pre
            v-if="act.output_preview"
            class="mt-1 max-h-48 overflow-auto whitespace-pre-wrap break-words"
            :class="act.kind === 'Thinking' ? 'font-sans text-[var(--text-secondary)]' : 'text-[var(--text-primary)]'"
          >{{ act.output_preview }}</pre>
        </div>
      </div>
    </div>
  </div>
</template>
