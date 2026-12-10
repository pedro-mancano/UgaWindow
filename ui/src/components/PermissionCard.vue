<script setup lang="ts">
import { computed, shallowRef } from 'vue';
import {
  AlertTriangle,
  Check,
  FileEdit,
  Globe,
  ShieldAlert,
  Terminal,
  X,
} from 'lucide-vue-next';
import { useSessionStore } from '../stores/sessionStore';
import type { PermissionRequest } from '../types/ipc';

const { request } = defineProps<{
  request: PermissionRequest;
}>();

const sessionStore = useSessionStore();
const rejectNote = shallowRef('');
const showRejectInput = shallowRef(false);
const submitting = shallowRef(false);

interface ParsedPreview {
  kind: 'command' | 'diff' | 'url' | 'raw';
  text: string;
  fileTarget?: string;
}

const preview = computed<ParsedPreview>(() => {
  let raw = request.command_or_diff.trim();
  let fileTarget: string | undefined;

  if (raw.startsWith('{')) {
    try {
      const obj = JSON.parse(raw) as Record<string, unknown>;
      if (typeof obj.fileName === 'string') fileTarget = obj.fileName;
      else if (typeof obj.path === 'string') fileTarget = obj.path;
      if (typeof obj.diff === 'string') {
        raw = obj.diff;
      } else if (typeof obj.command === 'string') {
        return { kind: 'command', text: obj.command, fileTarget };
      } else if (typeof obj.url === 'string') {
        return { kind: 'url', text: obj.url, fileTarget };
      }
    } catch {
      // keep raw
    }
  }

  const isDiff =
    raw.includes('diff --git') ||
    raw.includes('\n@@ ') ||
    raw.startsWith('@@ ') ||
    (raw.includes('\n+') && raw.includes('\n-'));
  if (isDiff) {
    return { kind: 'diff', text: raw, fileTarget };
  }

  const toolLow = request.tool_name.toLowerCase();
  if (toolLow === 'execute' || toolLow === 'shell' || toolLow === 'run') {
    return { kind: 'command', text: raw, fileTarget };
  }

  return { kind: 'raw', text: raw, fileTarget };
});

const kindBadgeLabel = computed(() => {
  switch (preview.value.kind) {
    case 'command':
      return 'Comando Shell';
    case 'diff':
      return 'Edição de Arquivo';
    case 'url':
      return 'Acesso Web';
    default:
      return request.tool_name;
  }
});

const displayTitle = computed(() => {
  if (
    preview.value.kind === 'command' &&
    request.title.trim() === preview.value.text.trim()
  ) {
    return 'Executar comando no terminal';
  }
  return request.title;
});

const displayTarget = computed(() => {
  const t = (preview.value.fileTarget || request.target || '').trim();
  if (!t || t === displayTitle.value.trim() || t === preview.value.text.trim()) {
    return '';
  }
  return t;
});

const diffLines = computed(() =>
  preview.value.text
    .split(/\r?\n/)
    .filter(
      (line) =>
        !line.startsWith('diff --git ') &&
        !line.startsWith('index ') &&
        !line.startsWith('--- ') &&
        !line.startsWith('+++ '),
    ),
);

async function decide(kind: 'allow_once' | 'allow_session' | 'reject') {
  if (submitting.value) return;
  submitting.value = true;
  try {
    if (kind === 'reject') {
      await sessionStore.respondPermission(request.session_id, request.id, {
        kind: 'reject',
        instruction: rejectNote.value.trim() || null,
      });
    } else {
      await sessionStore.respondPermission(request.session_id, request.id, {
        kind,
      });
    }
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <div
    class="min-w-0 w-full max-w-full overflow-hidden rounded-xl border bg-[var(--bg-elevated)]"
    :class="
      request.is_destructive
        ? 'border-[var(--status-red)]/60'
        : 'border-[var(--status-amber)]/55'
    "
    style="box-shadow: var(--shadow-card)"
  >
    <!-- Header -->
    <div
      class="flex min-w-0 items-start justify-between gap-3 border-b border-[var(--border-subtle)] px-4 py-3"
      :class="request.is_destructive ? 'bg-[var(--status-red-soft)]' : 'bg-[var(--status-amber-soft)]'"
    >
      <div class="flex min-w-0 items-start gap-2.5">
        <div
          class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg"
          :class="
            request.is_destructive
              ? 'bg-[var(--status-red)]/20 text-[var(--status-red)]'
              : 'bg-[var(--status-amber)]/20 text-[var(--status-amber)]'
          "
        >
          <AlertTriangle v-if="request.is_destructive" class="h-4 w-4" :stroke-width="1.8" />
          <Terminal v-else-if="preview.kind === 'command'" class="h-4 w-4" :stroke-width="1.8" />
          <FileEdit v-else-if="preview.kind === 'diff'" class="h-4 w-4" :stroke-width="1.8" />
          <ShieldAlert v-else class="h-4 w-4" :stroke-width="1.8" />
        </div>

        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-[13px] font-semibold text-[var(--text-primary)]">
              {{ displayTitle }}
            </span>
            <span class="rounded-full border border-[var(--border-strong)] bg-[var(--bg-base)]/80 px-2 py-0.5 font-mono text-[10.5px] font-medium text-[var(--text-secondary)]">
              {{ kindBadgeLabel }}
            </span>
            <span
              v-if="request.is_destructive"
              class="rounded-full bg-[var(--status-red)]/20 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--status-red)]"
            >
              Alto risco
            </span>
          </div>

          <p
            v-if="displayTarget"
            class="mt-1 break-all font-mono text-[11.5px] text-[var(--text-secondary)]"
          >
            {{ displayTarget }}
          </p>
          <p v-if="request.reason" class="mt-1 text-[12px] text-[var(--text-secondary)]">
            {{ request.reason }}
          </p>
        </div>
      </div>
    </div>

    <!-- Body -->
    <div class="min-w-0 p-3.5 space-y-3">
      <!-- Command Preview -->
      <div
        v-if="preview.text && preview.kind === 'command'"
        class="min-w-0 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-terminal)]"
      >
        <div class="w-full overflow-x-auto px-3 py-2.5 font-mono text-[12px] text-[var(--text-primary)] select-text">
          <pre class="w-max min-w-full whitespace-pre"><span class="text-[var(--accent)]">$ </span>{{ preview.text }}</pre>
        </div>
      </div>

      <!-- URL Preview -->
      <div
        v-else-if="preview.text && preview.kind === 'url'"
        class="flex min-w-0 items-center gap-2 overflow-x-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-code)] px-3 py-2 font-mono text-[12px] text-[var(--accent)] select-text"
      >
        <Globe class="h-3.5 w-3.5 shrink-0" :stroke-width="1.6" />
        <span class="break-all">{{ preview.text }}</span>
      </div>

      <!-- Colored Diff Preview -->
      <div
        v-else-if="preview.text && preview.kind === 'diff'"
        class="min-w-0 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-code)]"
      >
        <div class="max-h-60 w-full overflow-auto py-1.5 font-mono text-[11.5px] leading-[1.48] select-text">
          <div
            v-for="(line, idx) in diffLines"
            :key="idx"
            class="min-w-max whitespace-pre px-3"
            :style="{
              background:
                line.startsWith('+') && !line.startsWith('+++')
                  ? 'var(--diff-add-bg)'
                  : line.startsWith('-') && !line.startsWith('---')
                    ? 'var(--diff-del-bg)'
                    : line.startsWith('@@')
                      ? 'var(--diff-hunk-bg)'
                      : 'transparent',
              borderLeft:
                line.startsWith('+') && !line.startsWith('+++')
                  ? '2px solid var(--diff-add-bar)'
                  : line.startsWith('-') && !line.startsWith('---')
                    ? '2px solid var(--diff-del-bar)'
                    : '2px solid transparent',
            }"
            :class="
              line.startsWith('+') && !line.startsWith('+++')
                ? 'text-[var(--status-green)]'
                : line.startsWith('-') && !line.startsWith('---')
                  ? 'text-[var(--status-red)]'
                  : line.startsWith('@@') || line.startsWith('diff ')
                    ? 'text-[var(--accent)]'
                    : 'text-[var(--text-secondary)]'
            "
          >{{ line }}</div>
        </div>
      </div>

      <!-- Fallback Raw Preview -->
      <div
        v-else-if="preview.text"
        class="max-h-48 w-full overflow-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-code)] p-2.5 font-mono text-[11.5px] leading-relaxed text-[var(--text-primary)] select-text"
      >
        <pre class="w-max min-w-full whitespace-pre">{{ preview.text }}</pre>
      </div>

      <!-- Reject instruction -->
      <div v-if="showRejectInput" class="flex items-center gap-2">
        <input
          v-model="rejectNote"
          type="text"
          autofocus
          placeholder="Instrução opcional para o Copilot (ex.: use outro comando ou arquivo)..."
          class="min-w-0 flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
          @keydown.enter.prevent="decide('reject')"
          @keydown.esc.prevent="showRejectInput = false"
        />
      </div>

      <!-- Actions -->
      <div class="flex flex-wrap items-center justify-between gap-2 pt-0.5">
        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            :disabled="submitting"
            class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-50"
            @click="decide('allow_once')"
          >
            <Check class="h-3.5 w-3.5" :stroke-width="2" />
            Permitir uma vez
          </button>
          <button
            type="button"
            :disabled="submitting"
            class="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)] disabled:opacity-50"
            @click="decide('allow_session')"
          >
            Permitir nesta sessão
          </button>
        </div>

        <div class="flex items-center gap-1.5">
          <button
            v-if="showRejectInput"
            type="button"
            :disabled="submitting"
            class="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
            @click="showRejectInput = false"
          >
            Voltar
          </button>
          <button
            v-if="!showRejectInput"
            type="button"
            :disabled="submitting"
            class="inline-flex items-center gap-1.5 rounded-lg border border-[var(--danger)]/40 bg-[var(--danger)]/10 px-3 py-1.5 text-[12px] font-medium text-[var(--danger)] transition hover:bg-[var(--danger)]/20 disabled:opacity-50"
            @click="showRejectInput = true"
          >
            <X class="h-3.5 w-3.5" :stroke-width="2" />
            Rejeitar
          </button>
          <button
            v-else
            type="button"
            :disabled="submitting"
            class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--danger)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:opacity-90 disabled:opacity-50"
            @click="decide('reject')"
          >
            <X class="h-3.5 w-3.5" :stroke-width="2" />
            Confirmar rejeição
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
