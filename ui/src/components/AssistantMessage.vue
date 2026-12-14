<script setup lang="ts">
import { computed, ref } from 'vue';
import { Check, Copy, Sparkles } from 'lucide-vue-next';
import { renderMarkdown } from '../services/markdown';
import { platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import type { AssistantBlock, ChatMessage } from '../types/ipc';
import ActivityTimeline from './ActivityTimeline.vue';

const props = defineProps<{
  message: ChatMessage;
}>();

const appStore = useAppStore();
const sessionStore = useSessionStore();
const copiedAll = ref(false);

const theme = computed(() => appStore.settings.theme_mode);

const normalizedBlocks = computed<AssistantBlock[]>(() => {
  if (props.message.blocks.length > 0) {
    return props.message.blocks;
  }
  const out: AssistantBlock[] = [];
  if (props.message.activities.length > 0) {
    out.push({ Activities: props.message.activities });
  }
  if (props.message.content.trim().length > 0) {
    out.push({ Text: props.message.content });
  }
  return out;
});

function formatTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
}

function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  const secs = ms / 1000;
  if (secs < 60) return `${secs.toFixed(1)}s`;
  const mins = Math.floor(secs / 60);
  const rem = Math.round(secs % 60);
  return `${mins}m ${rem}s`;
}

const modelDisplay = computed(() => {
  const t = props.message.telemetry;
  const base = t?.model_used || props.message.model_label || 'Copilot';
  if (t?.fusion_submodel && t.fusion_submodel !== base) {
    return `${base} (${t.fusion_submodel})`;
  }
  return base;
});

const creditsDisplay = computed(() => {
  const c = props.message.telemetry?.credits;
  if (c === null || c === undefined) return '—';
  return `${c.toFixed(2)} cr`;
});

const durationDisplay = computed(() => {
  const ms = props.message.telemetry?.duration_ms;
  if (ms === null || ms === undefined) return '—';
  return formatDuration(ms);
});

async function copyAllText() {
  const text = props.message.content.trim();
  if (!text) return;
  try {
    await platform.copyClipboard(text);
    copiedAll.value = true;
    setTimeout(() => {
      copiedAll.value = false;
    }, 1500);
  } catch {
    // ignore clipboard errors
  }
}

async function handleProseClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (!target) return;

  const copyBtn = target.closest<HTMLButtonElement>('.uga-code-copy');
  if (copyBtn) {
    const encoded = copyBtn.dataset.code ?? '';
    if (!encoded) return;
    try {
      await platform.copyClipboard(decodeURIComponent(encoded));
      const orig = copyBtn.textContent;
      copyBtn.textContent = 'Copiado';
      setTimeout(() => {
        copyBtn.textContent = orig || 'Copiar';
      }, 1400);
    } catch {
      // ignore clipboard errors
    }
    return;
  }

  const link = target.closest<HTMLAnchorElement>('a[data-uga-href]');
  if (link) {
    event.preventDefault();
    const href = link.dataset.ugaHref ?? '';
    if (!href) return;
    if (/^https?:\/\//i.test(href) || /^mailto:/i.test(href)) {
      await platform.openExternalUrl(href);
    } else {
      const [filePart, linePart] = href.split('#L');
      const lineNum = linePart ? Number.parseInt(linePart, 10) : undefined;
      if (filePart) {
        await sessionStore.openFileInViewer(
          filePart,
          Number.isFinite(lineNum) ? lineNum : undefined,
        );
      }
    }
  }
}
</script>

<template>
  <article class="group min-w-0 w-full max-w-full space-y-2">
    <!-- Fusion routing note -->
    <div
      v-if="message.telemetry?.fusion_routing_note"
      class="inline-flex max-w-full items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-[11px] text-[var(--text-secondary)]"
    >
      <Sparkles class="h-3 w-3 shrink-0 text-[var(--accent)]" :stroke-width="1.6" />
      <span class="truncate">{{ message.telemetry.fusion_routing_note }}</span>
    </div>

    <!-- Interleaved blocks -->
    <div class="min-w-0 w-full max-w-full space-y-2.5" @click="handleProseClick">
      <template v-for="(block, idx) in normalizedBlocks" :key="idx">
        <ActivityTimeline
          v-if="'Activities' in block"
          :activities="block.Activities"
        />
        <div
          v-else-if="'Text' in block && block.Text.trim().length > 0"
          class="prose-agent select-text text-[13.5px] leading-[1.62] text-[var(--text-primary)]"
          v-html="renderMarkdown(block.Text, theme)"
        />
      </template>

      <div
        v-if="message.streaming && normalizedBlocks.length === 0"
        class="flex items-center gap-2 py-1.5 text-[12.5px] text-[var(--text-secondary)]"
      >
        <span class="inline-block h-2 w-2 animate-pulse rounded-full bg-[var(--accent)]" />
        <span>Aguardando resposta do GitHub Copilot...</span>
      </div>
    </div>

    <!-- Subtle footer -->
    <div
      v-if="!message.streaming"
      class="flex items-center justify-between pt-1 text-[11px] text-[var(--text-muted)]"
    >
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-[var(--text-muted)] opacity-0 transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] group-hover:opacity-100"
        @click="copyAllText"
      >
        <Check v-if="copiedAll" class="h-3 w-3 text-[var(--success)]" />
        <Copy v-else class="h-3 w-3" />
        <span>{{ copiedAll ? 'Copiado' : 'Copiar resposta' }}</span>
      </button>

      <div class="flex items-center gap-1.5 tabular-nums">
        <span v-if="formatTime(message.timestamp)">{{ formatTime(message.timestamp) }}</span>
        <span>·</span>
        <span>{{ modelDisplay }}</span>
        <span>·</span>
        <span>{{ creditsDisplay }}</span>
        <span>·</span>
        <span>{{ durationDisplay }}</span>
      </div>
    </div>
  </article>
</template>
