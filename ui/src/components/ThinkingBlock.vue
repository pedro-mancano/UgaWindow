<script setup lang="ts">
import { computed, onUnmounted, shallowRef, watch } from 'vue';
import { Brain, ChevronDown, ChevronRight, Sparkles } from 'lucide-vue-next';
import { renderMarkdown } from '../services/markdown';
import { useAppStore } from '../stores/appStore';
import type { AgentActivity } from '../types/ipc';

const { activity } = defineProps<{
  activity: AgentActivity;
}>();

const appStore = useAppStore();
const manualExpanded = shallowRef<boolean | null>(null);
const nowMs = shallowRef(Date.now());
const completedAtMs = shallowRef<number | null>(null);
let timer: ReturnType<typeof setInterval> | null = null;

function stopTimer() {
  if (timer) {
    clearInterval(timer);
    timer = null;
  }
}

watch(
  () => activity.status,
  (status) => {
    if (status === 'Running') {
      if (!timer) {
        timer = setInterval(() => {
          nowMs.value = Date.now();
        }, 400);
      }
    } else {
      if (completedAtMs.value === null) {
        completedAtMs.value = Date.now();
      }
      stopTimer();
    }
  },
  { immediate: true },
);

onUnmounted(stopTimer);

const isRunning = computed(() => activity.status === 'Running');

const isExpanded = computed(() => {
  if (manualExpanded.value !== null) return manualExpanded.value;
  return false;
});

const durationLabel = computed(() => {
  const start = new Date(activity.started_at).getTime();
  if (Number.isNaN(start)) return '';
  const end = isRunning.value ? nowMs.value : (completedAtMs.value ?? start);
  const secs = Math.max(1, Math.round((end - start) / 1000));
  return `${secs}s`;
});

const headings = computed<string[]>(() => {
  const text = activity.output_preview;
  if (!text) return [];
  const matches = [...text.matchAll(/\*\*([^*\n]{3,64})\*\*/g)];
  const unique: string[] = [];
  for (const m of matches) {
    const h = m[1]?.trim();
    if (h && !unique.includes(h)) unique.push(h);
    if (unique.length >= 3) break;
  }
  return unique;
});

const latestSnippet = computed(() => {
  const latestHeading = headings.value[headings.value.length - 1];
  if (latestHeading) return latestHeading;
  const clean = activity.output_preview.replace(/\*\*/g, '').replace(/\s+/g, ' ').trim();
  if (!clean) return '';
  return clean.length > 72 ? `${clean.slice(0, 72)}…` : clean;
});

const renderedHtml = computed(() => {
  if (!activity.output_preview.trim()) return '';
  return renderMarkdown(activity.output_preview, appStore.settings.theme_mode);
});

function toggle() {
  manualExpanded.value = !isExpanded.value;
}
</script>

<template>
  <div class="min-w-0 w-full max-w-full">
    <button
      type="button"
      class="group flex w-full min-w-0 items-center gap-2 rounded-lg px-2 py-1.5 text-left transition hover:bg-[var(--bg-hover)]/60"
      :aria-expanded="isExpanded"
      @click="toggle"
    >
      <span
        class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md"
        :class="
          isRunning
            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'bg-[var(--bg-elevated)] text-[var(--text-tertiary)] group-hover:text-[var(--text-secondary)]'
        "
      >
        <Sparkles v-if="isRunning" class="h-3 w-3 animate-pulse" :stroke-width="1.7" />
        <Brain v-else class="h-3 w-3" :stroke-width="1.7" />
      </span>

      <span class="shrink-0 text-[12px] font-medium text-[var(--text-secondary)]">
        {{ isRunning ? 'Pensando' : 'Raciocínio' }}
      </span>

      <span
        v-if="durationLabel"
        class="shrink-0 font-mono text-[11px] tabular-nums text-[var(--text-tertiary)]"
      >
        {{ durationLabel }}
      </span>

      <span
        v-if="!isExpanded && latestSnippet"
        class="min-w-0 flex-1 truncate text-[11.5px] text-[var(--text-tertiary)]"
      >
        · {{ latestSnippet }}
      </span>
      <span v-else class="flex-1" />

      <component
        :is="isExpanded ? ChevronDown : ChevronRight"
        v-if="activity.output_preview.trim().length > 0"
        class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)] transition group-hover:text-[var(--text-primary)]"
        :stroke-width="1.6"
      />
    </button>

    <div
      v-if="isExpanded && renderedHtml"
      class="mt-1 ml-2.5 min-w-0 border-l-2 border-[var(--border-strong)] bg-[var(--bg-thought)] pl-3.5 pr-3 py-2.5 rounded-r-lg"
    >
      <div
        class="prose-agent max-h-72 overflow-y-auto overflow-x-hidden text-[12px] leading-[1.58] text-[var(--text-secondary)] select-text"
        v-html="renderedHtml"
      />
    </div>
  </div>
</template>
