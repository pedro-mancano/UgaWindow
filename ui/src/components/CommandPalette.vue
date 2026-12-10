<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import {
  FileCode2,
  FolderOpen,
  MessageSquare,
  Moon,
  Plus,
  Search,
  Settings,
  Sliders,
  Sun,
  Terminal,
  Zap,
} from 'lucide-vue-next';
import { platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';

interface PaletteItem {
  id: string;
  title: string;
  subtitle: string;
  badge: string;
  icon: typeof Search;
  run: () => void | Promise<void>;
}

const appStore = useAppStore();
const sessionStore = useSessionStore();

const query = ref('');
const selectedIdx = ref(0);
const inputRef = ref<HTMLInputElement | null>(null);

watch(
  () => appStore.commandPaletteOpen,
  (open) => {
    if (open) {
      query.value = '';
      selectedIdx.value = 0;
      void nextTick(() => inputRef.value?.focus());
    }
  },
);

const items = computed<PaletteItem[]>(() => {
  const q = query.value.trim().toLowerCase();
  const list: PaletteItem[] = [
    {
      id: 'act:new-session',
      title: 'Nova Sessão',
      subtitle: 'Criar nova sessão no projeto ativo',
      badge: 'Ctrl+N',
      icon: Plus,
      run: async () => {
        const pid =
          sessionStore.activeSession?.project_id ?? sessionStore.projects[0]?.id;
        if (pid) {
          const s = await sessionStore.createSession(pid, false);
          appStore.pushNav({ kind: 'session', sessionId: s.id });
        }
      },
    },
    {
      id: 'act:open-folder',
      title: 'Abrir Pasta de Projeto',
      subtitle: 'Selecionar diretório local',
      badge: 'Ctrl+O',
      icon: FolderOpen,
      run: async () => {
        const dir = await platform.pickFolder();
        if (dir) {
          const s = await sessionStore.openProjectFolder(dir);
          appStore.pushNav({ kind: 'session', sessionId: s.id });
        }
      },
    },
    {
      id: 'act:toggle-theme',
      title: 'Alternar Tema (Dark / Light)',
      subtitle: `Atual: ${appStore.settings.theme_mode}`,
      badge: 'Ação',
      icon: appStore.settings.theme_mode === 'Dark' ? Sun : Moon,
      run: () => appStore.toggleTheme(),
    },
    {
      id: 'act:changes',
      title: 'Painel: Changes (Diff)',
      subtitle: 'Inspecionar alterações da sessão',
      badge: 'Ctrl+Shift+D',
      icon: Terminal,
      run: () => {
        appStore.rightTab = 'changes';
        if (!appStore.settings.right_panel_visible) {
          void appStore.toggleRightPanel('changes');
        }
      },
    },
    {
      id: 'act:runner',
      title: 'Painel: Runner',
      subtitle: 'Executar comandos locais',
      badge: 'Painel',
      icon: Terminal,
      run: () => {
        appStore.rightTab = 'runner';
        if (!appStore.settings.right_panel_visible) {
          void appStore.toggleRightPanel('runner');
        }
      },
    },
    {
      id: 'act:automations',
      title: 'Automações',
      subtitle: 'Gerenciar prompts de 1 clique',
      badge: 'Tela',
      icon: Zap,
      run: () => appStore.pushNav({ kind: 'automations' }),
    },
    {
      id: 'act:customizations',
      title: 'Customizações (MCP, Skills, Agents)',
      subtitle: 'Configurações portáteis do agente',
      badge: 'Tela',
      icon: Sliders,
      run: () => appStore.pushNav({ kind: 'customizations', section: 'Overview' }),
    },
    {
      id: 'act:settings',
      title: 'Configurações',
      subtitle: 'Preferências do app e caminhos portáteis',
      badge: 'Tela',
      icon: Settings,
      run: () => appStore.pushNav({ kind: 'settings' }),
    },
  ];

  for (const s of sessionStore.sessions) {
    if (s.archived) continue;
    list.push({
      id: `sess:${s.id}`,
      title: s.title,
      subtitle: s.working_dir,
      badge: 'Sessão',
      icon: MessageSquare,
      run: async () => {
        await sessionStore.selectSession(s.id);
        appStore.pushNav({ kind: 'session', sessionId: s.id });
      },
    });
  }

  const sid = sessionStore.activeSessionId;
  const files = sid ? sessionStore.workspaceFilesBySession[sid] ?? [] : [];
  for (const f of files.slice(0, 80)) {
    list.push({
      id: `file:${f.abs_path}`,
      title: f.rel_display,
      subtitle: 'Abrir no visualizador',
      badge: 'Arquivo',
      icon: FileCode2,
      run: () => sessionStore.openFileInViewer(f.abs_path),
    });
  }

  if (!q) return list.slice(0, 14);
  return list
    .filter(
      (i) =>
        i.title.toLowerCase().includes(q) ||
        i.subtitle.toLowerCase().includes(q) ||
        i.badge.toLowerCase().includes(q),
    )
    .slice(0, 16);
});

watch(items, () => {
  selectedIdx.value = 0;
});

async function execute(item: PaletteItem) {
  appStore.commandPaletteOpen = false;
  await item.run();
}

function handleKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault();
    appStore.commandPaletteOpen = false;
    return;
  }
  if (e.key === 'ArrowDown' && items.value.length > 0) {
    e.preventDefault();
    selectedIdx.value = (selectedIdx.value + 1) % items.value.length;
    return;
  }
  if (e.key === 'ArrowUp' && items.value.length > 0) {
    e.preventDefault();
    selectedIdx.value = (selectedIdx.value - 1 + items.value.length) % items.value.length;
    return;
  }
  if (e.key === 'Enter' && items.value.length > 0) {
    e.preventDefault();
    const item = items.value[selectedIdx.value];
    if (item) void execute(item);
  }
}
</script>

<template>
  <div
    v-if="appStore.commandPaletteOpen"
    class="fixed inset-0 z-50 flex items-start justify-center bg-black/55 px-4 pt-20 backdrop-blur-[2px]"
    @click.self="appStore.commandPaletteOpen = false"
  >
    <div
      class="w-full max-w-xl overflow-hidden rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elevated)]"
      style="box-shadow: var(--shadow-popover)"
      @keydown="handleKeydown"
    >
      <div class="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-4 py-3">
        <Search class="h-4 w-4 shrink-0 text-[var(--accent)]" :stroke-width="1.7" />
        <input
          ref="inputRef"
          v-model="query"
          type="text"
          placeholder="Buscar sessões, arquivos ou ações..."
          class="min-w-0 flex-1 bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:outline-none"
        />
        <kbd class="rounded border border-[var(--border-subtle)] bg-[var(--bg-base)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-tertiary)]">
          ESC
        </kbd>
      </div>

      <div class="max-h-80 overflow-y-auto p-1.5">
        <div
          v-if="items.length === 0"
          class="p-6 text-center text-[12.5px] text-[var(--text-tertiary)]"
        >
          Nenhum resultado encontrado.
        </div>
        <button
          v-for="(item, idx) in items"
          :key="item.id"
          type="button"
          class="flex w-full min-w-0 items-center justify-between gap-3 rounded-lg px-3 py-2 text-left transition"
          :class="
            idx === selectedIdx
              ? 'bg-[var(--accent-soft)] text-[var(--text-primary)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
          "
          @mouseenter="selectedIdx = idx"
          @click="execute(item)"
        >
          <div class="flex min-w-0 items-center gap-2.5">
            <component
              :is="item.icon"
              class="h-4 w-4 shrink-0"
              :class="idx === selectedIdx ? 'text-[var(--accent)]' : 'text-[var(--text-tertiary)]'"
              :stroke-width="1.6"
            />
            <div class="min-w-0">
              <div class="truncate text-[13px] font-medium text-[var(--text-primary)]">
                {{ item.title }}
              </div>
              <div class="truncate text-[11px] text-[var(--text-tertiary)]">
                {{ item.subtitle }}
              </div>
            </div>
          </div>
          <kbd class="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-base)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
            {{ item.badge }}
          </kbd>
        </button>
      </div>

      <div class="flex items-center justify-between border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)]/60 px-4 py-1.5 text-[10.5px] text-[var(--text-tertiary)]">
        <span>↑↓ navegar · Enter abrir</span>
        <span>Ctrl+P / Ctrl+K</span>
      </div>
    </div>
  </div>
</template>
