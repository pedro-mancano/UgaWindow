<script setup lang="ts">
import { computed, shallowRef } from 'vue';
import {
  Ban,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Loader2,
  Terminal,
  XCircle,
} from 'lucide-vue-next';
import { platform } from '../services/tauri';
import type { AgentActivity } from '../types/ipc';
import { getApprovalMeta } from '../utils/approval';

const { activity } = defineProps<{
  activity: AgentActivity;
}>();

const manualExpanded = shallowRef<boolean | null>(null);
const copiedCmd = shallowRef(false);
const copiedOut = shallowRef(false);

const parsedShell = computed(() => {
  const raw = activity.output_preview || '';
  const exitMatch = /<shellId:\s*\d+\s+completed with exit code\s+(-?\d+)>/i.exec(raw);
  const exitCode = exitMatch ? Number.parseInt(exitMatch[1] ?? '0', 10) : null;
  const cleanedOutput = raw
    .replace(/\r?\n?<shellId:\s*\d+\s+completed with exit code\s+-?\d+>/gi, '')
    .trimEnd();
  return { exitCode, cleanedOutput };
});

const commandText = computed(() => {
  const detail = activity.detail.trim();
  if (detail) return detail;
  return activity.title;
});

const hasDistinctTitle = computed(() => {
  const cmd = activity.detail.trim();
  return Boolean(cmd && activity.title.trim() && activity.title.trim() !== cmd);
});

const isFailed = computed(
  () =>
    activity.status === 'Failed' ||
    (parsedShell.value.exitCode !== null && parsedShell.value.exitCode !== 0),
);

const isExpanded = computed(() => {
  if (manualExpanded.value !== null) return manualExpanded.value;
  return (
    activity.status === 'Running' ||
    isFailed.value ||
    activity.status === 'Denied'
  );
});

const statusMeta = computed(() => {
  if (activity.status === 'Running') {
    return {
      label: 'Executando',
      badgeCls: 'bg-[var(--accent-soft)] text-[var(--accent)]',
      borderCls: 'border-[var(--accent)]/40',
    };
  }
  if (activity.status === 'Denied') {
    return {
      label: 'Negado',
      badgeCls: 'bg-[var(--status-amber-soft)] text-[var(--status-amber)]',
      borderCls: 'border-[var(--status-amber)]/45',
    };
  }
  if (isFailed.value) {
    const code = parsedShell.value.exitCode;
    return {
      label: code !== null ? `exit ${code}` : 'Falhou',
      badgeCls: 'bg-[var(--status-red-soft)] text-[var(--status-red)]',
      borderCls: 'border-[var(--status-red)]/45',
    };
  }
  return {
    label: parsedShell.value.exitCode !== null ? `exit ${parsedShell.value.exitCode}` : 'Concluído',
    badgeCls: 'bg-[var(--status-green-soft)] text-[var(--status-green)]',
    borderCls: 'border-[var(--border-subtle)]',
  };
});

const approvalMeta = computed(() => getApprovalMeta(activity.approval_status));

async function copyCmd(e: MouseEvent) {
  e.stopPropagation();
  try {
    await platform.copyClipboard(commandText.value);
    copiedCmd.value = true;
    setTimeout(() => {
      copiedCmd.value = false;
    }, 1400);
  } catch {
    // ignore clipboard errors
  }
}

async function copyOutput(e: MouseEvent) {
  e.stopPropagation();
  if (!parsedShell.value.cleanedOutput) return;
  try {
    await platform.copyClipboard(parsedShell.value.cleanedOutput);
    copiedOut.value = true;
    setTimeout(() => {
      copiedOut.value = false;
    }, 1400);
  } catch {
    // ignore clipboard errors
  }
}
</script>

<template>
  <div
    class="min-w-0 w-full max-w-full overflow-hidden rounded-lg border bg-[var(--bg-surface)]"
    :class="statusMeta.borderCls"
  >
    <!-- Header -->
    <div
      role="button"
      tabindex="0"
      class="flex w-full min-w-0 cursor-pointer items-center gap-2 px-3 py-2 transition hover:bg-[var(--bg-hover)]/60"
      :aria-expanded="isExpanded"
      @click="manualExpanded = !isExpanded"
      @keydown.enter.prevent="manualExpanded = !isExpanded"
      @keydown.space.prevent="manualExpanded = !isExpanded"
    >
      <span class="flex h-5 w-5 shrink-0 items-center justify-center rounded bg-[var(--bg-terminal)] text-[var(--text-secondary)]">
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
          v-else-if="isFailed"
          class="h-3.5 w-3.5 text-[var(--status-red)]"
          :stroke-width="1.8"
        />
        <Terminal v-else class="h-3.5 w-3.5 text-[var(--status-green)]" :stroke-width="1.8" />
      </span>

      <div class="min-w-0 flex-1">
        <div class="flex min-w-0 items-center gap-2">
          <span
            v-if="hasDistinctTitle"
            class="shrink-0 text-[12px] font-medium text-[var(--text-primary)]"
          >
            {{ activity.title }}
          </span>
          <code
            class="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--text-secondary)]"
            :title="commandText"
          >
            $ {{ commandText }}
          </code>
        </div>
      </div>

      <span
        v-if="approvalMeta"
        class="inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-medium"
        :class="approvalMeta.cls"
      >
        <component :is="approvalMeta.icon" class="h-2.5 w-2.5" :stroke-width="2" />
        {{ approvalMeta.label }}
      </span>

      <span
        class="shrink-0 rounded-full px-2 py-0.5 font-mono text-[10.5px] font-medium tabular-nums"
        :class="statusMeta.badgeCls"
      >
        {{ statusMeta.label }}
      </span>

      <button
        type="button"
        class="shrink-0 rounded p-1 text-[var(--text-tertiary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Copiar comando"
        @click="copyCmd"
      >
        <Check v-if="copiedCmd" class="h-3 w-3 text-[var(--status-green)]" :stroke-width="1.8" />
        <Copy v-else class="h-3 w-3" :stroke-width="1.6" />
      </button>

      <component
        :is="isExpanded ? ChevronDown : ChevronRight"
        class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
        :stroke-width="1.6"
      />
    </div>

    <!-- Terminal output body -->
    <div
      v-if="isExpanded"
      class="min-w-0 border-t border-[var(--border-subtle)] bg-[var(--bg-terminal)]"
    >
      <div class="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)]/60 px-3 py-1">
        <code class="min-w-0 flex-1 truncate font-mono text-[11px] text-[var(--text-secondary)] select-text">
          $ {{ commandText }}
        </code>
        <button
          v-if="parsedShell.cleanedOutput"
          type="button"
          class="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[10.5px] text-[var(--text-tertiary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          @click="copyOutput"
        >
          <Check v-if="copiedOut" class="h-3 w-3 text-[var(--status-green)]" :stroke-width="1.8" />
          <Copy v-else class="h-3 w-3" :stroke-width="1.6" />
          <span>{{ copiedOut ? 'Copiado' : 'Saída' }}</span>
        </button>
      </div>

      <div
        v-if="parsedShell.cleanedOutput"
        class="max-h-64 w-full overflow-auto select-text"
      >
        <pre class="w-max min-w-full px-3 py-2 font-mono text-[11.5px] leading-[1.5] text-[var(--text-primary)]">{{ parsedShell.cleanedOutput }}</pre>
      </div>
      <div
        v-else
        class="px-3 py-2 font-mono text-[11px] text-[var(--text-tertiary)]"
      >
        {{ activity.status === 'Running' ? 'Aguardando saída do comando...' : 'Sem saída registrada.' }}
      </div>
    </div>
  </div>
</template>
