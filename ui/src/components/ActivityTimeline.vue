<script setup lang="ts">
import { computed, reactive } from 'vue';
import {
  Ban,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileText,
  ListChecks,
  Loader2,
  Plug,
  Search,
  XCircle,
} from 'lucide-vue-next';
import { useSessionStore } from '../stores/sessionStore';
import type { ActivityKind, AgentActivity } from '../types/ipc';
import CommandBlock from './CommandBlock.vue';
import FileEditBlock from './FileEditBlock.vue';
import ThinkingBlock from './ThinkingBlock.vue';

const { activities } = defineProps<{
  activities: AgentActivity[];
}>();

const sessionStore = useSessionStore();
const expandedIds = reactive<Record<string, boolean>>({});

type ActivityGroup =
  | { type: 'single'; key: string; activity: AgentActivity }
  | { type: 'explore_group'; key: string; items: AgentActivity[] };

function isExploreKind(kind: ActivityKind): boolean {
  return kind === 'ReadFile' || kind === 'Search';
}

const groupedItems = computed<ActivityGroup[]>(() => {
  const result: ActivityGroup[] = [];
  let exploreBuffer: AgentActivity[] = [];

  const flushExplore = () => {
    if (exploreBuffer.length === 0) return;
    if (exploreBuffer.length >= 3 && exploreBuffer.every((a) => a.status !== 'Running')) {
      result.push({
        type: 'explore_group',
        key: `grp-${exploreBuffer[0]?.id ?? result.length}`,
        items: exploreBuffer,
      });
    } else {
      for (const item of exploreBuffer) {
        result.push({ type: 'single', key: item.id, activity: item });
      }
    }
    exploreBuffer = [];
  };

  for (const act of activities) {
    if (isExploreKind(act.kind)) {
      exploreBuffer.push(act);
    } else {
      flushExplore();
      result.push({ type: 'single', key: act.id, activity: act });
    }
  }
  flushExplore();
  return result;
});

function isExpanded(act: AgentActivity): boolean {
  const manual = expandedIds[act.id];
  if (manual !== undefined) return manual;
  return !act.collapsed && Boolean(act.output_preview || act.detail);
}

function toggle(id: string, act: AgentActivity) {
  expandedIds[id] = !isExpanded(act);
}

function isGroupExpanded(key: string): boolean {
  return Boolean(expandedIds[key]);
}

function toggleGroup(key: string) {
  expandedIds[key] = !expandedIds[key];
}

function smallIcon(kind: ActivityKind) {
  switch (kind) {
    case 'ReadFile':
      return FileText;
    case 'Search':
      return Search;
    case 'McpCall':
      return Plug;
    case 'Plan':
      return ListChecks;
    default:
      return FileText;
  }
}

function openFile(path: string, event?: MouseEvent) {
  event?.stopPropagation();
  void sessionStore.openFileInViewer(path);
}
</script>

<template>
  <div v-if="activities.length > 0" class="my-1.5 min-w-0 w-full max-w-full space-y-2">
    <template v-for="entry in groupedItems" :key="entry.key">
      <!-- Dedicated Thinking Block -->
      <ThinkingBlock
        v-if="entry.type === 'single' && entry.activity.kind === 'Thinking'"
        :activity="entry.activity"
      />

      <!-- Dedicated Command Block -->
      <CommandBlock
        v-else-if="entry.type === 'single' && entry.activity.kind === 'RunCommand'"
        :activity="entry.activity"
      />

      <!-- Dedicated File Edit / Diff Block -->
      <FileEditBlock
        v-else-if="entry.type === 'single' && entry.activity.kind === 'EditFile'"
        :activity="entry.activity"
        @open-file="openFile"
      />

      <!-- Grouped Read / Search steps -->
      <div
        v-else-if="entry.type === 'explore_group'"
        class="min-w-0 w-full max-w-full overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70"
      >
        <button
          type="button"
          class="flex w-full min-w-0 items-center gap-2 px-3 py-1.5 text-left text-[12px] transition hover:bg-[var(--bg-hover)]/60"
          @click="toggleGroup(entry.key)"
        >
          <span class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--status-green-soft)] text-[var(--status-green)]">
            <Check class="h-2.5 w-2.5" :stroke-width="2.2" />
          </span>
          <Search class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" :stroke-width="1.6" />
          <span class="min-w-0 flex-1 truncate font-medium text-[var(--text-secondary)]">
            Explorou {{ entry.items.length }} itens do workspace
          </span>
          <component
            :is="isGroupExpanded(entry.key) ? ChevronDown : ChevronRight"
            class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
            :stroke-width="1.6"
          />
        </button>

        <div
          v-if="isGroupExpanded(entry.key)"
          class="divide-y divide-[var(--border-subtle)]/60 border-t border-[var(--border-subtle)] px-2 py-1"
        >
          <div
            v-for="item in entry.items"
            :key="item.id"
            class="flex min-w-0 items-center gap-2 py-1 px-1 text-[11.5px]"
          >
            <component
              :is="smallIcon(item.kind)"
              class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
              :stroke-width="1.6"
            />
            <span class="min-w-0 flex-1 truncate text-[var(--text-secondary)]">
              {{ item.title }}
            </span>
            <button
              v-if="item.file_path"
              type="button"
              class="inline-flex shrink-0 items-center gap-1 rounded border border-[var(--border-subtle)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
              @click="openFile(item.file_path, $event)"
            >
              <ExternalLink class="h-2.5 w-2.5" :stroke-width="1.6" />
              Abrir
            </button>
          </div>
        </div>
      </div>

      <!-- Single Read / Search / MCP / Plan Step -->
      <div
        v-else
        class="min-w-0 w-full max-w-full overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/80"
      >
        <div
          role="button"
          tabindex="0"
          class="flex w-full min-w-0 cursor-pointer items-center gap-2 px-3 py-1.5 text-left text-[12px] transition hover:bg-[var(--bg-hover)]/60"
          @click="(entry.activity.detail || entry.activity.output_preview) && toggle(entry.activity.id, entry.activity)"
        >
          <span class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full">
            <Loader2
              v-if="entry.activity.status === 'Running'"
              class="h-3.5 w-3.5 animate-spin text-[var(--accent)]"
              :stroke-width="1.8"
            />
            <span
              v-else-if="entry.activity.status === 'Completed'"
              class="flex h-4 w-4 items-center justify-center rounded-full bg-[var(--status-green-soft)] text-[var(--status-green)]"
            >
              <Check class="h-2.5 w-2.5" :stroke-width="2.2" />
            </span>
            <Ban
              v-else-if="entry.activity.status === 'Denied'"
              class="h-3.5 w-3.5 text-[var(--status-amber)]"
              :stroke-width="1.8"
            />
            <XCircle
              v-else
              class="h-3.5 w-3.5 text-[var(--status-red)]"
              :stroke-width="1.8"
            />
          </span>

          <component
            :is="smallIcon(entry.activity.kind)"
            class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
            :stroke-width="1.6"
          />

          <span class="min-w-0 flex-1 truncate font-medium text-[var(--text-primary)]">
            {{ entry.activity.title }}
          </span>

          <button
            v-if="entry.activity.file_path"
            type="button"
            class="inline-flex shrink-0 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-base)] px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)] transition hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
            title="Abrir arquivo no visualizador"
            @click="openFile(entry.activity.file_path, $event)"
          >
            <ExternalLink class="h-2.5 w-2.5" :stroke-width="1.6" />
            Abrir
          </button>

          <component
            :is="isExpanded(entry.activity) ? ChevronDown : ChevronRight"
            v-if="entry.activity.detail || entry.activity.output_preview"
            class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
            :stroke-width="1.6"
          />
        </div>

        <div
          v-if="isExpanded(entry.activity) && (entry.activity.detail || entry.activity.output_preview)"
          class="min-w-0 border-t border-[var(--border-subtle)] bg-[var(--bg-code)] px-3 py-2 font-mono text-[11.5px] leading-relaxed select-text"
        >
          <div
            v-if="entry.activity.detail"
            class="break-all text-[var(--text-secondary)]"
          >
            {{ entry.activity.detail }}
          </div>
          <div
            v-if="entry.activity.output_preview"
            class="mt-1 max-h-48 w-full overflow-auto"
          >
            <pre class="w-max min-w-full text-[var(--text-primary)]">{{ entry.activity.output_preview }}</pre>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>
