<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import {
  ArrowLeft,
  ArrowRight,
  Copy,
  ExternalLink,
  Folder,
  Minus,
  Moon,
  PanelLeft,
  PanelRight,
  Play,
  Square,
  Sun,
  TerminalSquare,
  X,
} from 'lucide-vue-next';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import { useRunnerStore } from '../stores/runnerStore';
import { ipc, platform } from '../services/tauri';
import QuotaPopover from './QuotaPopover.vue';

const emit = defineEmits<{
  back: [];
  forward: [];
  openSettings: [];
}>();

const appStore = useAppStore();
const sessionStore = useSessionStore();
const runnerStore = useRunnerStore();
const isMaximized = ref(false);
let unlistenResize: (() => void) | null = null;

onMounted(async () => {
  try {
    isMaximized.value = await platform.windowControls.isMaximized();
    unlistenResize = await platform.windowControls.onResized(async () => {
      isMaximized.value = await platform.windowControls.isMaximized();
    });
  } catch {
    // Fallback em preview browser
  }
});

onUnmounted(() => {
  unlistenResize?.();
});

const currentProjectName = computed(() => {
  const sess = sessionStore.activeSession;
  if (!sess) return 'Abrir Projeto';
  return (
    sessionStore.projects.find((p) => p.id === sess.project_id)?.name ?? 'Projeto'
  );
});

const authBadge = computed(() => {
  const q = appStore.quota;
  const pct =
    q.percent_used !== null
      ? ` · ${q.percent_used.toFixed(1)}%`
      : q.quota_used !== null && q.quota_limit && q.quota_limit > 0
        ? ` · ${((q.quota_used / q.quota_limit) * 100).toFixed(1)}%`
        : q.plan_name
          ? ` · ${q.plan_name}`
          : '';
  switch (appStore.auth.kind) {
    case 'checking':
      return { label: 'Verificando...', dot: 'var(--text-tertiary)', tone: 'neutral' };
    case 'mock_mode':
      return { label: `Mock${pct}`, dot: 'var(--accent)', tone: 'accent' };
    case 'authenticated':
      return { label: `Copilot${pct}`, dot: 'var(--status-green)', tone: 'ok' };
    case 'unauthenticated':
      return { label: 'Login Necessário', dot: 'var(--status-amber)', tone: 'warn' };
    case 'binary_missing':
      return { label: 'Sidecar Ausente', dot: 'var(--status-red)', tone: 'err' };
  }
});

async function openCurrentInIde() {
  const dir = sessionStore.activeSession?.working_dir;
  if (!dir) return;
  try {
    await ipc.openInIde(dir);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function runDefaultCommand() {
  const sess = sessionStore.activeSession;
  if (!sess) {
    appStore.showToast('Abra uma sessão primeiro.', true);
    return;
  }
  await appStore.toggleRightPanel('runner');
  const cmds = await ipc.runnerDetectQuickCommands(sess.id);
  const cmd = cmds[0]?.command ?? 'git status';
  const tab = runnerStore.getActiveTab(sess.id);
  tab.command_input = cmd;
  await runnerStore.runCommand(sess.id, tab.id, cmd);
}
</script>

<template>
  <header
    data-tauri-drag-region
    class="relative flex h-[40px] shrink-0 items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-2.5"
    @dblclick.self="platform.windowControls.toggleMaximize()"
  >
    <!-- Esquerda -->
    <div class="flex items-center gap-1.5" data-tauri-drag-region>
      <div class="flex items-center gap-1.5 px-1.5" data-tauri-drag-region>
        <TerminalSquare class="h-4 w-4 text-[var(--accent)]" :stroke-width="1.7" />
        <span class="text-[12.5px] font-semibold tracking-tight text-[var(--text-primary)]">
          UgaWindow
        </span>
      </div>

      <button
        class="rounded-md p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        :class="{ 'text-[var(--text-primary)]': appStore.settings.sidebar_visible }"
        title="Alternar barra lateral (Ctrl+B)"
        @click="appStore.toggleSidebar()"
      >
        <PanelLeft class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>

      <div class="flex items-center gap-0.5">
        <button
          class="rounded-md p-1 transition hover:bg-[var(--bg-hover)] disabled:opacity-35"
          :disabled="!appStore.canBack"
          title="Voltar (Alt+Left)"
          @click="emit('back')"
        >
          <ArrowLeft class="h-3.5 w-3.5 text-[var(--text-secondary)]" :stroke-width="1.6" />
        </button>
        <button
          class="rounded-md p-1 transition hover:bg-[var(--bg-hover)] disabled:opacity-35"
          :disabled="!appStore.canForward"
          title="Avançar (Alt+Right)"
          @click="emit('forward')"
        >
          <ArrowRight class="h-3.5 w-3.5 text-[var(--text-secondary)]" :stroke-width="1.6" />
        </button>
      </div>
    </div>

    <!-- Centro -->
    <div class="flex items-center gap-1.5" data-tauri-drag-region>
      <button
        class="flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1 text-[12px] font-medium text-[var(--text-primary)] transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
        title="Busca rápida / Command Palette (Ctrl+P)"
        @click="appStore.commandPaletteOpen = true"
      >
        <Folder class="h-3.5 w-3.5 text-[var(--text-secondary)]" :stroke-width="1.6" />
        <span class="max-w-[180px] truncate">{{ currentProjectName }}</span>
        <kbd
          class="ml-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-1 text-[10px] text-[var(--text-tertiary)]"
        >
          Ctrl+P
        </kbd>
      </button>

      <button
        class="flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11.5px] font-medium transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)] disabled:cursor-not-allowed disabled:opacity-45"
        :disabled="!appStore.externalEditorAvailable || !sessionStore.activeSession"
        :title="
          appStore.externalEditorAvailable
            ? 'Abrir pasta da sessão no editor externo (Open IDE)'
            : 'Nenhum editor externo detectado ou configurado em Settings'
        "
        @click="openCurrentInIde"
      >
        <ExternalLink class="h-3 w-3 text-[var(--text-secondary)]" :stroke-width="1.6" />
        <span class="text-[var(--text-primary)]">Open IDE</span>
      </button>

      <button
        class="rounded-full p-1.5 text-[var(--status-green)] transition hover:bg-[var(--bg-hover)]"
        title="Executar comando padrão no Runner"
        @click="runDefaultCommand"
      >
        <Play class="h-3.5 w-3.5" :stroke-width="1.7" />
      </button>
    </div>

    <!-- Direita -->
    <div class="flex items-center gap-1" data-tauri-drag-region>
      <button
        class="flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
        title="Ver plano, cota mensal e métricas da conta Copilot"
        @click="appStore.quotaPopoverOpen = !appStore.quotaPopoverOpen"
      >
        <span
          class="h-2 w-2 rounded-full"
          :style="{ backgroundColor: authBadge.dot }"
        />
        <span class="tabular-nums">{{ authBadge.label }}</span>
      </button>

      <button
        class="rounded-md p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Alternar tema Dark / Light"
        @click="appStore.toggleTheme()"
      >
        <Sun v-if="appStore.settings.theme_mode === 'Dark'" class="h-3.5 w-3.5" :stroke-width="1.6" />
        <Moon v-else class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>

      <button
        class="rounded-md p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        :class="{ 'text-[var(--text-primary)]': appStore.settings.right_panel_visible }"
        title="Alternar painel direito (Ctrl+Shift+D)"
        @click="appStore.toggleRightPanel()"
      >
        <PanelRight class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>

      <div class="mx-1 h-4 w-[1px] bg-[var(--border-subtle)]" />

      <!-- Controles nativos da janela -->
      <button
        class="flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Minimizar"
        @click="platform.windowControls.minimize()"
      >
        <Minus class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>
      <button
        class="flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        :title="isMaximized ? 'Restaurar' : 'Maximizar'"
        @click="platform.windowControls.toggleMaximize()"
      >
        <Copy v-if="isMaximized" class="h-3 w-3" :stroke-width="1.6" />
        <Square v-else class="h-3 w-3" :stroke-width="1.6" />
      </button>
      <button
        class="flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-[#E81123] hover:text-white"
        title="Fechar"
        @click="platform.windowControls.close()"
      >
        <X class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>
    </div>

    <QuotaPopover
      v-if="appStore.quotaPopoverOpen"
      @close="appStore.quotaPopoverOpen = false"
      @open-settings="
        appStore.quotaPopoverOpen = false;
        emit('openSettings');
      "
    />
  </header>
</template>
