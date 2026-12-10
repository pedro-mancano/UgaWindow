<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import {
  Play,
  Plus,
  Send,
  Square,
  X,
} from 'lucide-vue-next';
import { useAppStore } from '../stores/appStore';
import { useRunnerStore } from '../stores/runnerStore';
import { useSessionStore } from '../stores/sessionStore';
import type { AnsiSpan } from '../types/ipc';

const appStore = useAppStore();
const sessionStore = useSessionStore();
const runnerStore = useRunnerStore();

const outputRef = ref<HTMLElement | null>(null);
const wrapLines = ref(false);

const sessionId = computed(() => sessionStore.activeSessionId);
const tabs = computed(() =>
  sessionId.value ? runnerStore.tabsBySession[sessionId.value] ?? [] : [],
);
const activeTab = computed(() =>
  sessionId.value ? runnerStore.getActiveTab(sessionId.value) : null,
);
const quickCommands = computed(() =>
  sessionId.value ? runnerStore.quickCommandsBySession[sessionId.value] ?? [] : [],
);

watch(
  sessionId,
  (sid) => {
    if (sid) {
      runnerStore.ensureTabs(sid);
      void runnerStore.loadQuickCommands(sid);
    }
  },
  { immediate: true },
);

watch(
  () => activeTab.value?.lines.length,
  () => {
    void nextTick(() => {
      if (outputRef.value) {
        outputRef.value.scrollTop = outputRef.value.scrollHeight;
      }
    });
  },
);

function spanClass(span: AnsiSpan): string {
  const bold = span.bold ? 'font-semibold ' : '';
  switch (span.color) {
    case 'red':
      return `${bold}text-[var(--danger)]`;
    case 'green':
      return `${bold}text-[var(--success)]`;
    case 'yellow':
      return `${bold}text-[var(--warning)]`;
    case 'blue':
    case 'cyan':
      return `${bold}text-[var(--accent)]`;
    case 'magenta':
      return `${bold}text-purple-400`;
    case 'muted':
      return `${bold}text-[var(--text-muted)]`;
    default:
      return `${bold}text-[var(--text-primary)]`;
  }
}

async function runCmd(cmd?: string) {
  if (!sessionId.value || !activeTab.value) return;
  const text = (cmd ?? activeTab.value.command_input).trim();
  if (!text) return;
  activeTab.value.command_input = text;
  await runnerStore.runCommand(sessionId.value, activeTab.value.id, text);
}

function sendOutputToCopilot() {
  if (!activeTab.value) return;
  const tail = activeTab.value.lines
    .slice(-80)
    .map(([, raw]) => raw)
    .join('\n')
    .trim();
  if (!tail) return;
  const cmd = activeTab.value.last_command || 'comando';
  sessionStore.draft = `Saída do comando \`${cmd}\` (exit: ${activeTab.value.last_exit_code ?? '—'}):\n\`\`\`\n${tail}\n\`\`\`\n`;
  appStore.centralView = { kind: 'session' };
}
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden">
    <div
      v-if="!sessionId"
      class="flex flex-1 items-center justify-center p-6 text-[12.5px] text-[var(--text-muted)]"
    >
      Selecione uma sessão para usar o Runner.
    </div>

    <template v-else>
      <!-- Tabs bar -->
      <div class="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-[var(--border-subtle)] px-2 py-1.5">
        <div
          v-for="tab in tabs"
          :key="tab.id"
          class="group flex shrink-0 items-center gap-1.5 rounded px-2 py-1 text-[11.5px] cursor-pointer"
          :class="
            activeTab?.id === tab.id
              ? 'bg-[var(--bg-active)] font-medium text-[var(--text-primary)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
          "
          @click="runnerStore.activeTabBySession[sessionId] = tab.id"
        >
          <span
            class="h-1.5 w-1.5 rounded-full"
            :class="
              tab.running
                ? 'animate-pulse bg-[var(--success)]'
                : tab.last_exit_code && tab.last_exit_code !== 0
                  ? 'bg-[var(--danger)]'
                  : 'bg-[var(--text-muted)]'
            "
          />
          <span class="max-w-[90px] truncate">{{ tab.title }}</span>
          <button
            v-if="tabs.length > 1"
            type="button"
            class="rounded p-0.5 text-[var(--text-muted)] opacity-60 hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] group-hover:opacity-100"
            @click.stop="runnerStore.closeTab(sessionId, tab.id)"
          >
            <X class="h-3 w-3" />
          </button>
        </div>

        <button
          type="button"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Nova aba do Runner"
          @click="runnerStore.addTab(sessionId)"
        >
          <Plus class="h-3.5 w-3.5" />
        </button>
      </div>

      <!-- Quick commands -->
      <div
        v-if="quickCommands.length > 0"
        class="flex shrink-0 flex-wrap gap-1 border-b border-[var(--border-subtle)] px-2.5 py-1.5"
      >
        <button
          v-for="qc in quickCommands"
          :key="qc.command"
          type="button"
          class="rounded border border-[var(--border)] bg-[var(--bg-elevated)]/60 px-2 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
          :title="qc.command"
          @click="runCmd(qc.command)"
        >
          {{ qc.label }}
        </button>
      </div>

      <!-- Command input -->
      <div v-if="activeTab" class="flex shrink-0 items-center gap-1.5 border-b border-[var(--border)] p-2">
        <input
          v-model="activeTab.command_input"
          type="text"
          placeholder="Comando shell (ex.: cargo test, bun run build)..."
          class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1 font-mono text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
          @keydown.enter.prevent="runCmd()"
        />
        <button
          v-if="activeTab.running"
          type="button"
          class="inline-flex items-center gap-1 rounded-md bg-[var(--danger)] px-2.5 py-1 text-[11.5px] font-medium text-white"
          @click="runnerStore.stopTab(activeTab.id)"
        >
          <Square class="h-3 w-3 fill-current" />
          Parar
        </button>
        <button
          v-else
          type="button"
          class="inline-flex items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 text-[11.5px] font-medium text-white hover:bg-[var(--accent-hover)]"
          @click="runCmd()"
        >
          <Play class="h-3 w-3" />
          Rodar
        </button>
      </div>

      <!-- Output -->
      <div
        v-if="activeTab"
        ref="outputRef"
        class="min-w-0 flex-1 overflow-auto bg-[var(--bg-terminal)] p-2.5 font-mono text-[11.5px] leading-[1.48] select-text"
      >
        <div
          v-if="activeTab.lines.length === 0"
          class="py-8 text-center font-sans text-[12px] text-[var(--text-muted)]"
        >
          Execute um comando acima ou escolha um preset.
        </div>
        <div
          v-for="([spans], idx) in activeTab.lines"
          :key="idx"
          :class="wrapLines ? 'whitespace-pre-wrap break-words' : 'min-w-max whitespace-pre'"
        >
          <span
            v-for="(sp, sIdx) in spans"
            :key="sIdx"
            :class="spanClass(sp)"
          >{{ sp.text }}</span>
        </div>
      </div>

      <!-- Footer -->
      <div
        v-if="activeTab"
        class="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-2.5 py-1.5 text-[11px]"
      >
        <span class="font-mono text-[var(--text-muted)]">
          {{
            activeTab.running
              ? 'Em execução...'
              : activeTab.last_exit_code !== null
                ? `Exit: ${activeTab.last_exit_code}`
                : 'Pronto'
          }}
        </span>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            class="rounded border px-2 py-0.5 text-[10.5px] transition"
            :class="
              wrapLines
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
            "
            @click="wrapLines = !wrapLines"
          >
            Quebrar linha
          </button>
          <button
            type="button"
            :disabled="activeTab.lines.length === 0"
            class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-40"
            @click="sendOutputToCopilot"
          >
            <Send class="h-3 w-3" />
            Enviar ao Copilot
          </button>
        </div>
      </div>
    </template>
  </div>
</template>
