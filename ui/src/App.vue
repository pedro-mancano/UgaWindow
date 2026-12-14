<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import AutomationsView from './components/AutomationsView.vue';
import ChatWorkspace from './components/ChatWorkspace.vue';
import CommandPalette from './components/CommandPalette.vue';
import ContextMenu from './components/ContextMenu.vue';
import CustomizationsView from './components/CustomizationsView.vue';
import ImportHistoryModal from './components/ImportHistoryModal.vue';
import RightPanel from './components/RightPanel.vue';
import RightRail from './components/RightRail.vue';
import SettingsView from './components/SettingsView.vue';
import Sidebar from './components/Sidebar.vue';
import TitleBar from './components/TitleBar.vue';
import { ensureShiki } from './services/markdown';
import { events, ipc, platform } from './services/tauri';
import { useAppStore } from './stores/appStore';
import { useCustomizationsStore } from './stores/customizationsStore';
import { useRunnerStore } from './stores/runnerStore';
import { useSessionStore } from './stores/sessionStore';

const appStore = useAppStore();
const sessionStore = useSessionStore();
const runnerStore = useRunnerStore();
const customizationsStore = useCustomizationsStore();

const isMaximized = ref(false);
const unlisteners: UnlistenFn[] = [];

// Drag resize state
const resizingSide = ref<'left' | 'right' | null>(null);
let resizeStartX = 0;
let resizeStartWidth = 0;

function startResize(side: 'left' | 'right', e: MouseEvent) {
  resizingSide.value = side;
  resizeStartX = e.clientX;
  resizeStartWidth =
    side === 'left'
      ? appStore.settings.sidebar_width
      : appStore.settings.right_panel_width;
  document.body.style.cursor = 'col-resize';
  document.body.style.userSelect = 'none';
}

function onMouseMove(e: MouseEvent) {
  if (!resizingSide.value) return;
  const dx = e.clientX - resizeStartX;
  if (resizingSide.value === 'left') {
    appStore.settings.sidebar_width = Math.min(420, Math.max(210, resizeStartWidth + dx));
  } else {
    appStore.settings.right_panel_width = Math.min(760, Math.max(320, resizeStartWidth - dx));
  }
}

function onMouseUp() {
  if (!resizingSide.value) return;
  resizingSide.value = null;
  document.body.style.cursor = '';
  document.body.style.userSelect = '';
  void appStore.updateSettings(appStore.settings);
}

function handleNavBack() {
  const target = appStore.stepBack();
  if (target?.kind === 'session') {
    void sessionStore.selectSession(target.sessionId);
  }
}

function handleNavForward() {
  const target = appStore.stepForward();
  if (target?.kind === 'session') {
    void sessionStore.selectSession(target.sessionId);
  }
}

function handleOpenSession(sessionId: string) {
  void sessionStore.selectSession(sessionId);
  appStore.pushNav({ kind: 'session', sessionId });
}

async function handleGlobalKeydown(e: KeyboardEvent) {
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl && (e.key.toLowerCase() === 'p' || e.key.toLowerCase() === 'k')) {
    e.preventDefault();
    appStore.commandPaletteOpen = !appStore.commandPaletteOpen;
    return;
  }
  if (ctrl && e.key.toLowerCase() === 'b') {
    e.preventDefault();
    void appStore.toggleSidebar();
    return;
  }
  if (ctrl && e.shiftKey && e.key.toLowerCase() === 'd') {
    e.preventDefault();
    void appStore.toggleRightPanel('changes');
    return;
  }
  if (ctrl && e.shiftKey && e.key.toLowerCase() === 'a') {
    e.preventDefault();
    const s = sessionStore.activeSession;
    if (s) {
      const next = s.permission_mode === 'Autopilot' ? 'Manual' : 'Autopilot';
      void sessionStore.updateConfig(s.id, { permission_mode: next });
      appStore.showToast(`Modo: ${next === 'Autopilot' ? 'Autopilot' : 'Interativo'}`);
    }
    return;
  }
  if (ctrl && e.key.toLowerCase() === 'n') {
    e.preventDefault();
    const pid =
      sessionStore.activeSession?.project_id ?? sessionStore.projects[0]?.id;
    if (pid) {
      const s = await sessionStore.createSession(pid, false);
      appStore.pushNav({ kind: 'session', sessionId: s.id });
    }
    return;
  }
  if (ctrl && e.key.toLowerCase() === 'o') {
    e.preventDefault();
    const dir = await platform.pickFolder();
    if (dir) {
      const s = await sessionStore.openProjectFolder(dir);
      appStore.pushNav({ kind: 'session', sessionId: s.id });
    }
    return;
  }
  if (e.altKey && e.key === 'ArrowLeft') {
    e.preventDefault();
    const target = appStore.stepBack();
    if (target?.kind === 'session') {
      void sessionStore.selectSession(target.sessionId);
    }
    return;
  }
  if (e.altKey && e.key === 'ArrowRight') {
    e.preventDefault();
    const target = appStore.stepForward();
    if (target?.kind === 'session') {
      void sessionStore.selectSession(target.sessionId);
    }
    return;
  }
  if (e.key === 'Escape') {
    appStore.commandPaletteOpen = false;
    appStore.quotaPopoverOpen = false;
  }
}

watch(
  () => sessionStore.viewer.absPath,
  (absPath) => {
    if (absPath) {
      appStore.rightTab = 'files';
      if (!appStore.settings.right_panel_visible) {
        void appStore.toggleRightPanel('files');
      }
    }
  },
);

function onWindowError(e: ErrorEvent) {
  const msg = e.error instanceof Error ? e.error.message : e.message;
  if (msg) {
    appStore.showToast(`Erro de UI: ${msg}`, true);
    void ipc.logFrontendError('window.error', msg).catch(() => {});
  }
}

function onUnhandledRejection(e: PromiseRejectionEvent) {
  const reason = e.reason instanceof Error ? e.reason.message : String(e.reason);
  if (reason) {
    appStore.showToast(`Erro assíncrono: ${reason}`, true);
    void ipc.logFrontendError('unhandledrejection', reason).catch(() => {});
  }
}

onMounted(async () => {
  window.addEventListener('mousemove', onMouseMove);
  window.addEventListener('mouseup', onMouseUp);
  window.addEventListener('keydown', handleGlobalKeydown);
  window.addEventListener('error', onWindowError);
  window.addEventListener('unhandledrejection', onUnhandledRejection);

  void ensureShiki();

  try {
    isMaximized.value = await platform.windowControls.isMaximized();
    const unlistenResize = await platform.windowControls.onResized(async () => {
      isMaximized.value = await platform.windowControls.isMaximized();
    });
    unlisteners.push(unlistenResize);
  } catch {
    // ignore outside tauri window
  }

  unlisteners.push(
    await events.onAuth((val) => {
      appStore.auth = val;
    }),
    await events.onCatalog((val) => {
      appStore.catalog = val;
    }),
    await events.onQuota((val) => {
      appStore.quota = val;
    }),
    await events.onLogin((val) => {
      appStore.handleLoginEvent(val);
    }),
    await events.onProjects((val) => {
      sessionStore.projects = val;
    }),
    await events.onSessionUpdated((val) => {
      sessionStore.upsertSession(val);
    }),
    await events.onSessionEvent((val) => {
      sessionStore.handleStreamEvent(val);
    }),
    await events.onChangesUpdated((val) => {
      sessionStore.handleChangesUpdated(val);
    }),
    await events.onWorkspaceFilesUpdated((val) => {
      sessionStore.handleWorkspaceFilesUpdated(val);
    }),
    await events.onRunnerOutput((val) => {
      runnerStore.handleOutput(val);
    }),
    await events.onRunnerStatus((val) => {
      runnerStore.handleStatus(val);
    }),
    await events.onCustomizations((val) => {
      customizationsStore.snapshot = val;
    }),
    await events.onToast((val) => {
      appStore.showToast(val.message, val.is_error);
    }),
  );

  try {
    const boot = await ipc.bootstrapState();
    appStore.auth = boot.auth;
    appStore.catalog = boot.catalog;
    appStore.quota = boot.quota;
    appStore.settings = boot.settings;
    appStore.gitAvailable = boot.git_available;
    appStore.externalEditorAvailable = boot.external_editor_available;
    appStore.externalEditorPath = boot.external_editor_path;
    appStore.portablePaths = boot.portable_paths;
    appStore.applyDocumentTheme();

    sessionStore.projects = boot.projects;
    sessionStore.sessions = boot.sessions;
    sessionStore.activeSessionId = boot.active_session_id;
    sessionStore.branches = boot.branches;
    sessionStore.changesBySession = boot.changes_by_session;
    sessionStore.queues = boot.queues;
    sessionStore.pendingPermissions = boot.pending_permissions;

    runnerStore.tabsBySession = boot.runner_tabs;
    runnerStore.activeTabBySession = boot.active_runner_tab;

    customizationsStore.automations = boot.automations;
    customizationsStore.snapshot = boot.customizations;

    if (boot.active_session_id) {
      appStore.pushNav({ kind: 'session', sessionId: boot.active_session_id });
      runnerStore.ensureTabs(boot.active_session_id);
      void ipc.listWorkspaceFiles(boot.active_session_id).then((files) => {
        if (files.length > 0 || !sessionStore.workspaceFilesBySession[boot.active_session_id!]) {
          sessionStore.workspaceFilesBySession[boot.active_session_id!] = files;
        }
      });
    }
  } catch (err) {
    appStore.showToast(`Falha ao inicializar: ${String(err)}`, true);
  }
});

onUnmounted(() => {
  window.removeEventListener('mousemove', onMouseMove);
  window.removeEventListener('mouseup', onMouseUp);
  window.removeEventListener('keydown', handleGlobalKeydown);
  window.removeEventListener('error', onWindowError);
  window.removeEventListener('unhandledrejection', onUnhandledRejection);
  for (const unlisten of unlisteners) {
    unlisten();
  }
});
</script>

<template>
  <div
    class="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-base)] text-[var(--text-primary)]"
    :class="isMaximized ? '' : 'border border-[var(--border)]'"
  >
    <TitleBar
      @back="handleNavBack"
      @forward="handleNavForward"
      @open-settings="appStore.pushNav({ kind: 'settings' })"
    />

    <div class="flex min-h-0 flex-1 overflow-hidden">
      <template v-if="appStore.settings.sidebar_visible">
        <Sidebar
          @open-session="handleOpenSession"
          @open-automations="appStore.pushNav({ kind: 'automations' })"
          @open-customizations="appStore.pushNav({ kind: 'customizations', section: 'Overview' })"
          @open-settings="appStore.pushNav({ kind: 'settings' })"
        />
        <div
          class="w-1 shrink-0 cursor-col-resize bg-transparent transition hover:bg-[var(--accent)]/50"
          @mousedown="startResize('left', $event)"
        />
      </template>

      <main class="flex min-w-0 flex-1 overflow-hidden">
        <ChatWorkspace v-if="appStore.centralView.kind === 'session'" />
        <CustomizationsView v-else-if="appStore.centralView.kind === 'customizations'" />
        <AutomationsView v-else-if="appStore.centralView.kind === 'automations'" />
        <SettingsView v-else />
      </main>

      <template v-if="appStore.settings.right_panel_visible">
        <div
          class="w-1 shrink-0 cursor-col-resize bg-transparent transition hover:bg-[var(--accent)]/50"
          @mousedown="startResize('right', $event)"
        />
        <RightPanel />
      </template>

      <RightRail />
    </div>

    <CommandPalette />
    <ImportHistoryModal />
    <ContextMenu />

    <!-- Toast Stack -->
    <div class="pointer-events-none fixed bottom-4 right-14 z-50 flex max-w-md flex-col gap-2">
      <div
        v-for="toast in appStore.toasts"
        :key="toast.id"
        class="pointer-events-auto flex items-start gap-2.5 rounded-lg border px-3.5 py-2.5 text-[12.5px] font-medium shadow-xl"
        :class="
          toast.isError
            ? 'border-[var(--danger)]/60 bg-[var(--bg-elevated)] text-[var(--danger)]'
            : 'border-[var(--border)] bg-[var(--bg-elevated)] text-[var(--text-primary)]'
        "
      >
        <span class="min-w-0 flex-1 select-text whitespace-pre-wrap break-words">
          {{ toast.message }}
        </span>
        <div class="flex shrink-0 items-center gap-1">
          <button
            v-if="toast.isError"
            type="button"
            class="rounded border border-[var(--border)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            @click="platform.copyClipboard(toast.message).then(() => appStore.showToast('Mensagem copiada')).catch(() => {})"
          >
            Copiar
          </button>
          <button
            type="button"
            class="rounded px-1.5 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            @click="appStore.dismissToast(toast.id)"
          >
            ×
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
