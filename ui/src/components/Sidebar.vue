<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  Archive,
  CalendarClock,
  ChevronDown,
  ChevronRight,
  Filter,
  Folder,
  FolderOpen,
  FolderPlus,
  GitBranch,
  GitFork,
  History,
  Loader2,
  MessageSquare,
  Pencil,
  Plus,
  Search,
  Settings,
  Trash2,
  Undo2,
  Wrench,
  X,
} from 'lucide-vue-next';
import { useAppStore } from '../stores/appStore';
import { NIL_PROJECT_ID, useSessionStore } from '../stores/sessionStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import { ipc, platform } from '../services/tauri';
import type { Session } from '../types/ipc';

const emit = defineEmits<{
  openSession: [sessionId: string];
  openAutomations: [];
  openCustomizations: [];
  openSettings: [];
}>();

const appStore = useAppStore();
const sessionStore = useSessionStore();
const custStore = useCustomizationsStore();

const showSearch = ref(false);
const searchQuery = ref('');
const showFilters = ref(false);
const filterMode = ref<'all' | 'active' | 'approval'>('all');
const doneExpanded = ref(false);
const renamingId = ref<string | null>(null);
const renameDraft = ref('');

function relativeTime(iso: string): string {
  const diff = Math.max(0, Math.floor((Date.now() - new Date(iso).getTime()) / 1000));
  if (diff < 60) return 'agora';
  if (diff < 3600) return `${Math.floor(diff / 60)}m`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h`;
  return `${Math.floor(diff / 86400)}d`;
}

function sessionStatusKind(sess: Session): 'idle' | 'working' | 'approval' | 'done' | 'error' {
  if (sess.status === 'Idle') return 'idle';
  if (sess.status === 'Done') return 'done';
  if (typeof sess.status === 'object') {
    if ('Working' in sess.status) return 'working';
    if ('AwaitingPermission' in sess.status) return 'approval';
    if ('Error' in sess.status) return 'error';
  }
  return 'idle';
}

function filteredProjectSessions(projectId: string): Session[] {
  const q = searchQuery.value.trim().toLowerCase();
  return sessionStore.sessions
    .filter((s) => s.project_id === projectId && !s.archived)
    .filter((s) => {
      const k = sessionStatusKind(s);
      if (filterMode.value === 'active') return k === 'working' || k === 'approval';
      if (filterMode.value === 'approval') return k === 'approval';
      return true;
    })
    .filter((s) => !q || s.title.toLowerCase().includes(q))
    .sort((a, b) => new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime());
}

const doneSessions = computed(() => sessionStore.sessions.filter((s) => s.archived));
const chatSessions = computed(() => filteredProjectSessions(NIL_PROJECT_ID));

async function quickNewChat() {
  try {
    const sess = await sessionStore.createChatSession();
    emit('openSession', sess.id);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function pickFolder() {
  try {
    const folder = await platform.pickFolder();
    if (!folder) return;
    const sess = await sessionStore.openProjectFolder(folder);
    emit('openSession', sess.id);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function quickNewSession() {
  const pid =
    sessionStore.activeSession?.project_id ?? sessionStore.projects[0]?.id ?? null;
  if (!pid) {
    await pickFolder();
    return;
  }
  const sess = await sessionStore.createSession(pid, false);
  emit('openSession', sess.id);
}

async function createInProject(projectId: string, useWorktree: boolean) {
  const sess = await sessionStore.createSession(projectId, useWorktree);
  emit('openSession', sess.id);
}

async function fork(sessionId: string) {
  try {
    const forked = await sessionStore.forkSession(sessionId, null, false);
    emit('openSession', forked.id);
    appStore.showToast(`Fork criado: ${forked.title}`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function removeProject(projectId: string) {
  await ipc.removeProject(projectId);
  sessionStore.projects = sessionStore.projects.filter((p) => p.id !== projectId);
}

function startRename(sess: Session) {
  renamingId.value = sess.id;
  renameDraft.value = sess.title;
}

async function commitRename(sessionId: string) {
  const trimmed = renameDraft.value.trim();
  renamingId.value = null;
  if (!trimmed) return;
  await ipc.renameSession(sessionId, trimmed);
  const s = sessionStore.sessions.find((x) => x.id === sessionId);
  if (s) s.title = trimmed;
}

async function archive(sessionId: string) {
  const nextActive = await ipc.archiveSession(sessionId);
  const s = sessionStore.sessions.find((x) => x.id === sessionId);
  if (s) s.archived = true;
  if (sessionStore.activeSessionId === sessionId) {
    sessionStore.activeSessionId = nextActive;
  }
}

async function unarchive(sessionId: string) {
  await ipc.unarchiveSession(sessionId);
  const s = sessionStore.sessions.find((x) => x.id === sessionId);
  if (s) s.archived = false;
  emit('openSession', sessionId);
}

async function removeSession(sessionId: string) {
  const nextActive = await ipc.deleteSession(sessionId);
  sessionStore.sessions = sessionStore.sessions.filter((x) => x.id !== sessionId);
  if (sessionStore.activeSessionId === sessionId) {
    sessionStore.activeSessionId = nextActive;
  }
}
</script>

<template>
  <aside
    class="flex h-full shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)] p-2.5"
    :style="{ width: `${appStore.settings.sidebar_width}px` }"
  >
    <!-- Topo fixo -->
    <div class="space-y-1">
      <div class="flex items-center gap-1.5">
        <button
          class="flex min-w-0 flex-1 items-center justify-between rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)]"
          style="box-shadow: var(--shadow-card)"
          @click="quickNewSession"
        >
          <span class="flex items-center gap-1.5 truncate">
            <Plus class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" :stroke-width="1.7" />
            <span class="truncate">Nova Sessão</span>
          </span>
          <kbd
            class="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-1 py-0.5 font-mono text-[9.5px] text-[var(--text-tertiary)]"
          >
            Ctrl+N
          </kbd>
        </button>

        <button
          class="flex shrink-0 items-center gap-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:border-[var(--accent)]/60 hover:bg-[var(--bg-hover)]"
          style="box-shadow: var(--shadow-card)"
          title="Iniciar chat rápido sem pasta de projeto"
          @click="quickNewChat"
        >
          <MessageSquare class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.7" />
          <span>Chat</span>
        </button>
      </div>

      <button
        class="flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-[12px] font-medium transition hover:bg-[var(--bg-hover)]"
        :class="
          appStore.centralView.kind === 'automations'
            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)]'
        "
        @click="emit('openAutomations')"
      >
        <span class="flex items-center gap-2">
          <CalendarClock class="h-3.5 w-3.5" :stroke-width="1.6" />
          <span>Automações</span>
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-tertiary)]">
          {{ custStore.automations.length }}
        </span>
      </button>

      <button
        class="flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-[12px] font-medium transition hover:bg-[var(--bg-hover)]"
        :class="
          appStore.centralView.kind === 'customizations'
            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)]'
        "
        @click="emit('openCustomizations')"
      >
        <span class="flex items-center gap-2">
          <Wrench class="h-3.5 w-3.5" :stroke-width="1.6" />
          <span>Customizations</span>
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-tertiary)]">
          {{ custStore.totalCount }}
        </span>
      </button>

      <button
        class="flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        title="Importar conversas antigas do VS Code Agents e Copilot CLI"
        @click="appStore.importHistoryModalOpen = true"
      >
        <span class="flex items-center gap-2">
          <History class="h-3.5 w-3.5" :stroke-width="1.6" />
          <span>Importar do VS Code</span>
        </span>
      </button>
    </div>

    <div class="my-2.5 border-t border-[var(--border-subtle)]" />

    <!-- Header Sessões -->
    <div class="flex items-center justify-between px-1 pb-1.5">
      <span class="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-tertiary)]">
        Sessões
      </span>
      <div class="flex items-center gap-0.5">
        <button
          class="rounded p-1 transition hover:bg-[var(--bg-hover)]"
          :class="showFilters || filterMode !== 'all' ? 'text-[var(--accent)]' : 'text-[var(--text-secondary)]'"
          title="Filtrar sessões"
          @click="showFilters = !showFilters"
        >
          <Filter class="h-3.5 w-3.5" :stroke-width="1.6" />
        </button>
        <button
          class="rounded p-1 transition hover:bg-[var(--bg-hover)]"
          :class="showSearch ? 'text-[var(--accent)]' : 'text-[var(--text-secondary)]'"
          title="Buscar sessões"
          @click="showSearch = !showSearch"
        >
          <Search class="h-3.5 w-3.5" :stroke-width="1.6" />
        </button>
        <button
          class="rounded p-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Abrir pasta de projeto (Ctrl+O)"
          @click="pickFolder"
        >
          <FolderPlus class="h-3.5 w-3.5" :stroke-width="1.6" />
        </button>
      </div>
    </div>

    <div v-if="showSearch" class="mb-2">
      <input
        v-model="searchQuery"
        type="text"
        placeholder="Filtrar sessões..."
        class="w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-base)] px-2.5 py-1 text-[12px] text-[var(--text-primary)] outline-none focus:border-[var(--border-focus)]"
      />
    </div>

    <div
      v-if="showFilters"
      class="mb-2 grid grid-cols-3 gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-base)] p-0.5"
    >
      <button
        v-for="f in [
          { id: 'all', label: 'Todas' },
          { id: 'active', label: 'Ativas' },
          { id: 'approval', label: 'Aprovação' },
        ] as const"
        :key="f.id"
        class="rounded py-1 text-[11px] font-medium transition"
        :class="
          filterMode === f.id
            ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
        "
        @click="filterMode = f.id"
      >
        {{ f.label }}
      </button>
    </div>

    <!-- Lista scrollável de Projetos + Sessões + Done -->
    <div class="min-h-0 flex-1 space-y-2.5 overflow-y-auto pr-0.5">
      <!-- Chats sem projeto -->
      <div v-if="chatSessions.length > 0" class="space-y-0.5">
        <div class="flex items-center justify-between px-1 py-0.5">
          <span class="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
            <MessageSquare class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.6" />
            <span>Chats livres</span>
          </span>
          <button
            class="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            title="Novo chat sem projeto"
            @click="quickNewChat"
          >
            <Plus class="h-3 w-3" :stroke-width="1.6" />
          </button>
        </div>
        <div class="ml-2.5 space-y-0.5 border-l border-[var(--border-subtle)] pl-2">
          <div
            v-for="sess in chatSessions"
            :key="sess.id"
            class="group relative cursor-pointer rounded-md px-2 py-1 transition"
            :class="
              sessionStore.activeSessionId === sess.id &&
              appStore.centralView.kind === 'session'
                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
            "
            @click="emit('openSession', sess.id)"
          >
            <div
              v-if="
                sessionStore.activeSessionId === sess.id &&
                appStore.centralView.kind === 'session'
              "
              class="absolute bottom-1 left-0 top-1 w-[2px] rounded-r bg-[var(--accent)]"
            />
            <div class="flex items-center justify-between gap-2">
              <span class="min-w-0 flex-1 truncate text-[11.5px] font-medium text-[var(--text-primary)]">
                {{ sess.title }}
              </span>
              <span class="shrink-0 tabular-nums text-[10px] text-[var(--text-tertiary)]">
                {{ relativeTime(sess.updated_at) }}
              </span>
            </div>
          </div>
        </div>
      </div>

      <div
        v-if="sessionStore.projects.length === 0 && chatSessions.length === 0"
        class="flex flex-col items-center justify-center py-8 text-center"
      >
        <FolderOpen class="h-6 w-6 text-[var(--text-tertiary)]" :stroke-width="1.5" />
        <p class="mt-2 text-[12px] text-[var(--text-secondary)]">Nenhuma pasta aberta</p>
        <div class="mt-2 flex gap-1.5">
          <button
            class="rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            @click="pickFolder"
          >
            + Abrir Pasta
          </button>
          <button
            class="rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--accent)] hover:bg-[var(--bg-hover)]"
            @click="quickNewChat"
          >
            + Chat
          </button>
        </div>
      </div>

      <div v-for="proj in sessionStore.projects" :key="proj.id" class="space-y-0.5">
        <div class="group flex items-center justify-between rounded-md px-1 py-1 hover:bg-[var(--bg-hover)]/50">
          <button
            class="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[12.5px] font-semibold text-[var(--text-primary)]"
            @click="proj.expanded = !proj.expanded"
          >
            <ChevronDown
              v-if="proj.expanded"
              class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
              :stroke-width="1.7"
            />
            <ChevronRight
              v-else
              class="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]"
              :stroke-width="1.7"
            />
            <Folder class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]/80" :stroke-width="1.7" />
            <span class="truncate">{{ proj.name }}</span>
          </button>

          <div class="flex shrink-0 items-center gap-0.5 opacity-0 transition group-hover:opacity-100">
            <button
              class="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              title="Nova sessão neste projeto"
              @click="createInProject(proj.id, false)"
            >
              <Plus class="h-3 w-3" :stroke-width="1.6" />
            </button>
            <button
              v-if="appStore.gitAvailable"
              class="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent)]"
              title="Nova sessão em Git Worktree"
              @click="createInProject(proj.id, true)"
            >
              <GitBranch class="h-3 w-3" :stroke-width="1.6" />
            </button>
            <button
              class="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--status-red)]"
              title="Remover projeto da lista"
              @click="removeProject(proj.id)"
            >
              <X class="h-3 w-3" :stroke-width="1.6" />
            </button>
          </div>
        </div>

        <div v-if="proj.expanded" class="ml-2.5 space-y-0.5 border-l border-[var(--border-subtle)] pl-2">
          <div
            v-for="sess in filteredProjectSessions(proj.id)"
            :key="sess.id"
            class="group relative cursor-pointer rounded-md px-2 py-1 transition"
            :class="
              sessionStore.activeSessionId === sess.id &&
              appStore.centralView.kind === 'session'
                ? 'bg-[var(--bg-elevated)]'
                : 'hover:bg-[var(--bg-hover)]'
            "
            @click="emit('openSession', sess.id)"
          >
            <div
              v-if="
                sessionStore.activeSessionId === sess.id &&
                appStore.centralView.kind === 'session'
              "
              class="absolute bottom-1 left-0 top-1 w-[2px] rounded-r bg-[var(--accent)]"
            />

            <div v-if="renamingId === sess.id" @click.stop>
              <input
                v-model="renameDraft"
                type="text"
                class="w-full rounded border border-[var(--border-focus)] bg-[var(--bg-base)] px-1.5 py-0.5 text-[11.5px] text-[var(--text-primary)] outline-none"
                autofocus
                @keydown.enter="commitRename(sess.id)"
                @blur="commitRename(sess.id)"
              />
            </div>

            <template v-else>
              <div class="flex items-center justify-between gap-2">
                <span
                  class="min-w-0 flex-1 truncate text-[11.5px]"
                  :class="
                    sessionStore.activeSessionId === sess.id
                      ? 'font-medium text-[var(--text-primary)]'
                      : 'text-[var(--text-secondary)]'
                  "
                >
                  {{ sess.title }}
                </span>
                <span class="shrink-0 tabular-nums text-[10px] text-[var(--text-tertiary)]">
                  {{ relativeTime(sess.updated_at) }}
                </span>
              </div>

              <div class="mt-0.5 flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5">
                  <Loader2
                    v-if="sessionStatusKind(sess) === 'working'"
                    class="h-3 w-3 animate-spin text-[var(--accent)]"
                    :stroke-width="1.8"
                  />
                  <span
                    v-else-if="sessionStatusKind(sess) === 'approval'"
                    class="rounded-full bg-[var(--status-amber-soft)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--status-amber)]"
                  >
                    Aprovação
                  </span>
                  <span
                    v-else-if="sessionStatusKind(sess) === 'done'"
                    class="h-1.5 w-1.5 rounded-full bg-[var(--status-green)]"
                  />
                  <span
                    v-else-if="sessionStatusKind(sess) === 'error'"
                    class="h-1.5 w-1.5 rounded-full bg-[var(--status-red)]"
                  />
                  <span v-else class="h-1.5 w-1.5 rounded-full bg-[var(--text-tertiary)]" />

                  <span
                    v-if="sess.diff_summary.files_changed > 0"
                    class="tabular-nums text-[10.5px]"
                  >
                    <span class="text-[var(--status-green)]">+{{ sess.diff_summary.additions }}</span>
                    <span class="ml-1 text-[var(--status-red)]">-{{ sess.diff_summary.deletions }}</span>
                  </span>
                </div>

                <div
                  class="flex items-center gap-0.5 opacity-0 transition group-hover:opacity-100"
                  @click.stop
                >
                  <button
                    class="rounded p-0.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-active)] hover:text-[var(--text-primary)]"
                    title="Fork (duplicar sessão)"
                    @click="fork(sess.id)"
                  >
                    <GitFork class="h-3 w-3" :stroke-width="1.6" />
                  </button>
                  <button
                    class="rounded p-0.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-active)] hover:text-[var(--text-primary)]"
                    title="Renomear"
                    @click="startRename(sess)"
                  >
                    <Pencil class="h-3 w-3" :stroke-width="1.6" />
                  </button>
                  <button
                    class="rounded p-0.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-active)] hover:text-[var(--text-primary)]"
                    title="Mover para Done"
                    @click="archive(sess.id)"
                  >
                    <Archive class="h-3 w-3" :stroke-width="1.6" />
                  </button>
                </div>
              </div>
            </template>
          </div>
        </div>
      </div>

      <!-- Done (arquivadas) -->
      <div v-if="doneSessions.length > 0" class="pt-2">
        <button
          class="flex w-full items-center gap-1 px-1 py-1 text-[11.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          @click="doneExpanded = !doneExpanded"
        >
          <ChevronDown v-if="doneExpanded" class="h-3.5 w-3.5" :stroke-width="1.6" />
          <ChevronRight v-else class="h-3.5 w-3.5" :stroke-width="1.6" />
          <span>Done ({{ doneSessions.length }})</span>
        </button>

        <div v-if="doneExpanded" class="mt-1 space-y-1 pl-3">
          <div
            v-for="sess in doneSessions"
            :key="sess.id"
            class="flex items-center justify-between gap-1 rounded px-2 py-1 text-[11.5px] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)]"
          >
            <span class="min-w-0 flex-1 truncate">{{ sess.title }}</span>
            <button
              class="rounded p-0.5 hover:text-[var(--accent)]"
              title="Reabrir sessão"
              @click="unarchive(sess.id)"
            >
              <Undo2 class="h-3 w-3" :stroke-width="1.6" />
            </button>
            <button
              class="rounded p-0.5 hover:text-[var(--status-red)]"
              title="Excluir sessão"
              @click="removeSession(sess.id)"
            >
              <Trash2 class="h-3 w-3" :stroke-width="1.6" />
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Rodapé fixo: Settings -->
    <div class="mt-2 border-t border-[var(--border-subtle)] pt-2">
      <button
        class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-[12px] font-medium transition hover:bg-[var(--bg-hover)]"
        :class="
          appStore.centralView.kind === 'settings'
            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)]'
        "
        @click="emit('openSettings')"
      >
        <Settings class="h-3.5 w-3.5" :stroke-width="1.6" />
        <span>Settings</span>
      </button>
    </div>
  </aside>
</template>
