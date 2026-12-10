<script setup lang="ts">
import { computed, ref } from 'vue';
import { AlertTriangle, Check, Globe, ShieldAlert, Terminal, X } from 'lucide-vue-next';
import { useSessionStore } from '../stores/sessionStore';
import type { PermissionRequest } from '../types/ipc';

const props = defineProps<{
  request: PermissionRequest;
}>();

const sessionStore = useSessionStore();
const rejectNote = ref('');
const showRejectInput = ref(false);
const submitting = ref(false);

interface ParsedPreview {
  kind: 'command' | 'diff' | 'url' | 'raw';
  text: string;
  fileTarget?: string;
}

const preview = computed<ParsedPreview>(() => {
  let raw = props.request.command_or_diff.trim();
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

  const toolLow = props.request.tool_name.toLowerCase();
  if (toolLow === 'execute' || toolLow === 'shell' || toolLow === 'run') {
    return { kind: 'command', text: raw, fileTarget };
  }

  return { kind: 'raw', text: raw, fileTarget };
});

const displayTitle = computed(() => {
  if (
    preview.value.kind === 'command' &&
    props.request.title.trim() === preview.value.text.trim()
  ) {
    return 'Executar comando no terminal';
  }
  return props.request.title;
});

const displayTarget = computed(() => {
  const t = (preview.value.fileTarget || props.request.target || '').trim();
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
      await sessionStore.respondPermission(props.request.session_id, props.request.id, {
        kind: 'reject',
        instruction: rejectNote.value.trim() || null,
      });
    } else {
      await sessionStore.respondPermission(props.request.session_id, props.request.id, {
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
    class="rounded-lg border border-[var(--warning)]/50 bg-[var(--warning)]/8 p-3.5 shadow-sm"
  >
    <div class="flex items-start justify-between gap-3">
      <div class="flex items-start gap-2.5">
        <div
          class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--warning)]/15 text-[var(--warning)]"
        >
          <AlertTriangle v-if="request.is_destructive" class="h-4 w-4" />
          <ShieldAlert v-else class="h-4 w-4" />
        </div>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-[13px] font-semibold text-[var(--text-primary)]">
              {{ displayTitle }}
            </span>
            <span
              class="rounded bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]"
            >
              {{ request.tool_name }}
            </span>
          </div>
          <p
            v-if="displayTarget"
            class="mt-0.5 break-all font-mono text-[11.5px] text-[var(--text-secondary)]"
          >
            {{ displayTarget }}
          </p>
          <p v-if="request.reason" class="mt-1 text-[12px] text-[var(--text-muted)]">
            {{ request.reason }}
          </p>
        </div>
      </div>
    </div>

    <!-- Clean Command Preview -->
    <div
      v-if="preview.text && preview.kind === 'command'"
      class="mt-2.5 flex items-start gap-2 overflow-x-auto rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] select-text"
    >
      <Terminal class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
      <span class="whitespace-pre-wrap break-all">$ {{ preview.text }}</span>
    </div>

    <!-- Clean URL Preview (fetch) -->
    <div
      v-else-if="preview.text && preview.kind === 'url'"
      class="mt-2.5 flex items-center gap-2 overflow-x-auto rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-3 py-2 font-mono text-[12px] text-[var(--accent)] select-text"
    >
      <Globe class="h-3.5 w-3.5 shrink-0" />
      <span class="break-all">{{ preview.text }}</span>
    </div>

    <!-- Clean Colored Diff Preview -->
    <div
      v-else-if="preview.text && preview.kind === 'diff'"
      class="mt-2.5 max-h-56 overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg-base)] py-1.5 font-mono text-[11.5px] leading-[1.45] select-text"
    >
      <div
        v-for="(line, idx) in diffLines"
        :key="idx"
        class="whitespace-pre px-3"
        :style="{
          background:
            line.startsWith('+') && !line.startsWith('+++')
              ? 'var(--diff-add-bg)'
              : line.startsWith('-') && !line.startsWith('---')
                ? 'var(--diff-del-bg)'
                : line.startsWith('@@')
                  ? 'var(--diff-hunk-bg)'
                  : 'transparent',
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

    <!-- Fallback Raw Preview -->
    <pre
      v-else-if="preview.text"
      class="mt-2.5 max-h-48 overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg-base)] p-2.5 font-mono text-[11.5px] leading-relaxed text-[var(--text-primary)] select-text"
    >{{ preview.text }}</pre>

    <div v-if="showRejectInput" class="mt-2.5">
      <input
        v-model="rejectNote"
        type="text"
        placeholder="Instrução opcional para o Copilot ao rejeitar (ex.: use outro comando)..."
        class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        @keydown.enter.prevent="decide('reject')"
      />
    </div>

    <div class="mt-3 flex flex-wrap items-center gap-2">
      <button
        type="button"
        :disabled="submitting"
        class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-50"
        @click="decide('allow_once')"
      >
        <Check class="h-3.5 w-3.5" />
        Permitir
      </button>
      <button
        type="button"
        :disabled="submitting"
        class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)] disabled:opacity-50"
        @click="decide('allow_session')"
      >
        Permitir nesta sessão
      </button>
      <button
        v-if="!showRejectInput"
        type="button"
        :disabled="submitting"
        class="inline-flex items-center gap-1.5 rounded-md border border-[var(--danger)]/40 bg-[var(--danger)]/10 px-3 py-1.5 text-[12px] font-medium text-[var(--danger)] transition hover:bg-[var(--danger)]/20 disabled:opacity-50"
        @click="showRejectInput = true"
      >
        <X class="h-3.5 w-3.5" />
        Rejeitar
      </button>
      <button
        v-else
        type="button"
        :disabled="submitting"
        class="inline-flex items-center gap-1.5 rounded-md bg-[var(--danger)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:opacity-90 disabled:opacity-50"
        @click="decide('reject')"
      >
        <X class="h-3.5 w-3.5" />
        Confirmar rejeição
      </button>
    </div>
  </div>
</template>
