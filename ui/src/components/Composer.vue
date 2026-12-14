<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  Bot,
  Check,
  ChevronDown,
  Compass,
  CornerDownRight,
  Cpu,
  FolderGit2,
  ListPlus,
  MessageSquare,
  Monitor,
  Paperclip,
  Plus,
  Send,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Square,
  X,
} from 'lucide-vue-next';
import { ipc, platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import { NIL_PROJECT_ID, useSessionStore } from '../stores/sessionStore';
import type { ContextTier, EffortLevel, IndexedFile, PermissionMode } from '../types/ipc';

interface SlashOption {
  name: string;
  description: string;
  badge: string;
  action: () => void | Promise<void>;
}

const appStore = useAppStore();
const sessionStore = useSessionStore();
const customizationsStore = useCustomizationsStore();

const composerRootRef = ref<HTMLElement | null>(null);
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const contextPopoverOpen = ref(false);
const modeMenuOpen = ref(false);
const permMenuOpen = ref(false);
const modelMenuOpen = ref(false);

function closeAllMenus(e: MouseEvent) {
  const root = composerRootRef.value;
  if (root && !root.contains(e.target as Node)) {
    contextPopoverOpen.value = false;
    modeMenuOpen.value = false;
    permMenuOpen.value = false;
    modelMenuOpen.value = false;
  }
}

onMounted(() => {
  window.addEventListener('mousedown', closeAllMenus);
});

onUnmounted(() => {
  window.removeEventListener('mousedown', closeAllMenus);
});

// Popup states for @ and /
const popupMode = ref<'none' | 'at' | 'slash'>('none');
const popupAnchorIdx = ref(0);
const popupSelectedIdx = ref(0);
const atFiles = ref<IndexedFile[]>([]);
const slashQuery = ref('');

const session = computed(() => sessionStore.activeSession);
const isFreeChat = computed(() => session.value?.project_id === NIL_PROJECT_ID);
const isBusy = computed(() =>
  session.value ? sessionStore.isSessionBusy(session.value) : false,
);

const catalogModels = computed(() => {
  const out = [] as typeof appStore.catalog.models;
  const seenIds = new Set<string>();
  let seenFusion = false;
  for (const m of appStore.catalog.models) {
    const idKey = m.id.toLowerCase();
    if (seenIds.has(idKey)) continue;
    if (m.is_fusion || m.name.toLowerCase().includes('fusion')) {
      if (seenFusion) continue;
      seenFusion = true;
    }
    seenIds.add(idKey);
    out.push(m);
  }
  return out;
});

const selectedModel = computed(() => {
  const id = session.value?.selected_model_id ?? appStore.settings.last_model_id;
  return catalogModels.value.find((m) => m.id === id) ?? catalogModels.value[0];
});

const availableEfforts = computed<EffortLevel[]>(() => {
  const m = selectedModel.value;
  if (m?.is_fusion) {
    return m.supported_efforts.length > 0
      ? m.supported_efforts
      : ['Standard', 'High', 'Max'];
  }
  if (m && m.supported_efforts.length > 0) {
    return m.supported_efforts;
  }
  return ['Low', 'Medium', 'High', 'Max'];
});

const availableContexts = computed<ContextTier[]>(() => {
  const ctxs = selectedModel.value?.supported_contexts;
  return ctxs && ctxs.length > 0 ? ctxs : ['default'];
});

const hasContextSelection = computed(() => availableContexts.value.length > 1);

function contextTierLabel(tier: ContextTier): string {
  return tier === 'long_context' ? 'Longo (1M)' : 'Padrão';
}

interface AgentModeOption {
  id: string;
  label: string;
  description: string;
}

const agentModeOptions = computed<AgentModeOption[]>(() => {
  const base: AgentModeOption[] = [
    {
      id: 'Agent',
      label: 'Agent',
      description: 'Executa edições, comandos e ferramentas',
    },
    {
      id: 'Plan',
      label: 'Plan',
      description: 'Analisa e planeja antes de alterar arquivos',
    },
  ];
  const custom: AgentModeOption[] = customizationsStore.snapshot.agents
    .filter((a) => a.name !== 'Agent' && a.name !== 'Plan')
    .map((a) => ({
      id: a.name,
      label: a.name,
      description: a.description || 'Agente customizado',
    }));
  return [...base, ...custom];
});

async function selectAgentMode(modeId: string) {
  if (!session.value) return;
  modeMenuOpen.value = false;
  await sessionStore.updateConfig(session.value.id, { agent_mode: modeId });
}

interface PermissionModeOption {
  id: PermissionMode;
  label: string;
  description: string;
}

const permissionModeOptions: PermissionModeOption[] = [
  {
    id: 'Manual',
    label: 'Manual',
    description: 'Pergunta antes de executar comandos e editar arquivos',
  },
  {
    id: 'Assisted',
    label: 'Assistido',
    description: 'Aprova leituras, edições no workspace e comandos read-only seguros',
  },
  {
    id: 'Autopilot',
    label: 'Aceitar tudo',
    description: 'Autopilot completo (mantém bloqueio contra comandos destrutivos)',
  },
];

function permissionModeLabel(mode: PermissionMode): string {
  if (mode === 'Autopilot') return 'Aceitar tudo';
  if (mode === 'Assisted') return 'Assistido';
  return 'Manual';
}

async function selectPermissionMode(mode: PermissionMode) {
  if (!session.value) return;
  permMenuOpen.value = false;
  await sessionStore.updateConfig(session.value.id, { permission_mode: mode });
}

async function selectModel(modelId: string) {
  if (!session.value) return;
  const target = appStore.catalog.models.find((m) => m.id === modelId);
  const nextEfforts: EffortLevel[] = target?.is_fusion
    ? target.supported_efforts.length > 0
      ? target.supported_efforts
      : ['Standard', 'High', 'Max']
    : target && target.supported_efforts.length > 0
      ? target.supported_efforts
      : ['Low', 'Medium', 'High', 'Max'];

  const curEffort = session.value.selected_effort;
  const nextEffort = nextEfforts.includes(curEffort)
    ? curEffort
    : (target?.default_effort ?? nextEfforts[0] ?? 'Standard');

  const nextContexts: ContextTier[] =
    target?.supported_contexts && target.supported_contexts.length > 0
      ? target.supported_contexts
      : ['default'];
  const curContext = session.value.selected_context ?? 'default';
  const nextContext: ContextTier = nextContexts.includes(curContext)
    ? curContext
    : (nextContexts[0] ?? 'default');

  await sessionStore.updateConfig(session.value.id, {
    selected_model_id: modelId,
    selected_effort: nextEffort,
    selected_context: nextContext,
  });
}

async function selectEffort(effort: EffortLevel) {
  if (!session.value) return;
  await sessionStore.updateConfig(session.value.id, { selected_effort: effort });
}

async function selectContext(tier: ContextTier) {
  if (!session.value) return;
  await sessionStore.updateConfig(session.value.id, { selected_context: tier });
}

const contextPercent = computed(() => {
  const u = session.value?.usage;
  if (!u || !u.context_used || !u.context_limit || u.context_limit <= 0) return null;
  return Math.min(100, Math.round((u.context_used / u.context_limit) * 100));
});

async function rewindLastTurn() {
  if (!session.value) return;
  const msgs = session.value.messages;
  for (let i = msgs.length - 1; i >= 0; i--) {
    if (msgs[i]?.role === 'User') {
      await sessionStore.restoreToMessage(session.value.id, msgs[i]!.id);
      appStore.showToast('Conversa e arquivos restaurados para o último checkpoint');
      return;
    }
  }
  appStore.showToast('Nenhum turno para restaurar', true);
}

const slashOptions = computed<SlashOption[]>(() => {
  const q = slashQuery.value.toLowerCase();
  const builtins: SlashOption[] = [
    {
      name: '/plan',
      description: 'Alternar modo Plan',
      badge: 'Modo',
      action: async () => {
        if (session.value) {
          await sessionStore.updateConfig(session.value.id, { agent_mode: 'Plan' });
        }
      },
    },
    {
      name: '/agent',
      description: 'Alternar modo Agent',
      badge: 'Modo',
      action: async () => {
        if (session.value) {
          await sessionStore.updateConfig(session.value.id, { agent_mode: 'Agent' });
        }
      },
    },
    {
      name: '/new',
      description: 'Criar nova sessão no projeto atual',
      badge: 'Sessão',
      action: async () => {
        if (session.value) {
          await sessionStore.createSession(session.value.project_id, false);
        }
      },
    },
    {
      name: '/fork',
      description: 'Criar Fork (ramificar conversa atual em nova sessão)',
      badge: 'Copilot',
      action: async () => {
        if (session.value) {
          const forked = await sessionStore.forkSession(session.value.id, null, false);
          appStore.pushNav({ kind: 'session', sessionId: forked.id });
          appStore.showToast(`Fork criado: ${forked.title}`);
        }
      },
    },
    {
      name: '/rewind',
      description: 'Desfazer último turno e restaurar arquivos do checkpoint',
      badge: 'Copilot',
      action: rewindLastTurn,
    },
    {
      name: '/restore',
      description: 'Alias de /rewind — restaurar conversa e arquivos',
      badge: 'Copilot',
      action: rewindLastTurn,
    },
    {
      name: '/usage',
      description: 'Consultar cota e uso de tokens da conta Copilot',
      badge: 'Copilot',
      action: async () => {
        void ipc.refreshQuota();
        if (session.value) {
          await ipc.sendPrompt(session.value.id, '/usage', []);
        }
      },
    },
    {
      name: '/context',
      description: 'Alternar janela de contexto (Padrão vs Longo 1M)',
      badge: 'Modelo',
      action: async () => {
        if (!session.value) return;
        const next =
          (session.value.selected_context ?? 'default') === 'long_context'
            ? 'default'
            : 'long_context';
        if (availableContexts.value.includes(next)) {
          await selectContext(next);
          appStore.showToast(`Contexto alterado para ${contextTierLabel(next)}`);
        } else {
          modelMenuOpen.value = true;
        }
      },
    },
    {
      name: '/clear',
      description: 'Recomeçar sessão atual',
      badge: 'Sessão',
      action: async () => {
        if (session.value) {
          const restarted = await ipc.restartSession(session.value.id);
          sessionStore.upsertSession(restarted);
        }
      },
    },
    {
      name: '/diff',
      description: 'Abrir painel de alterações (Changes)',
      badge: 'Painel',
      action: () => {
        appStore.rightTab = 'changes';
        if (!appStore.settings.right_panel_visible) {
          void appStore.toggleRightPanel('changes');
        }
      },
    },
    {
      name: '/review',
      description: 'Revisão de código das alterações do workspace',
      badge: 'Copilot',
      action: () => {
        sessionStore.draft = '/review ';
      },
    },
    {
      name: '/security-review',
      description: 'Auditoria de segurança nas alterações e dependências',
      badge: 'Copilot',
      action: () => {
        sessionStore.draft = '/security-review ';
      },
    },
    {
      name: '/research',
      description: 'Pesquisa técnica profunda antes de propor mudanças',
      badge: 'Copilot',
      action: () => {
        sessionStore.draft = '/research ';
      },
    },
    {
      name: '/fleet',
      description: 'Paralelizar subtarefas independentes no Copilot',
      badge: 'Copilot',
      action: () => {
        sessionStore.draft = '/fleet ';
      },
    },
    {
      name: '/compact',
      description: 'Solicitar resumo compacto do contexto',
      badge: 'Copilot',
      action: () => {
        sessionStore.draft = 'Resuma de forma compacta o estado atual desta tarefa para continuar com menos contexto.';
      },
    },
    {
      name: '/settings',
      description: 'Abrir configurações',
      badge: 'App',
      action: () => {
        appStore.pushNav({ kind: 'settings' });
      },
    },
  ];

  const skillCmds: SlashOption[] = customizationsStore.snapshot.skills.map((s) => ({
    name: `/${s.name}`,
    description: s.description || 'Skill personalizada',
    badge: 'Skill',
    action: () => {
      sessionStore.draft = `/${s.name} `;
    },
  }));

  const autoCmds: SlashOption[] = customizationsStore.automations.map((a) => ({
    name: `/${a.title.toLowerCase().replace(/\s+/g, '-')}`,
    description: `Automação: ${a.title}`,
    badge: 'Auto',
    action: () => {
      sessionStore.draft = a.prompt;
    },
  }));

  const acpCmds: SlashOption[] = appStore.catalog.available_commands
    .filter(
      (c) =>
        !builtins.some((b) => b.name === `/${c.name}`) &&
        !skillCmds.some((s) => s.name === `/${c.name}`),
    )
    .map((c) => ({
      name: `/${c.name}`,
      description: c.description,
      badge: 'ACP',
      action: () => {
        sessionStore.draft = `/${c.name} `;
      },
    }));

  const all = [...builtins, ...acpCmds, ...skillCmds, ...autoCmds];
  if (!q) return all.slice(0, 12);
  return all
    .filter(
      (o) =>
        o.name.toLowerCase().includes(q) || o.description.toLowerCase().includes(q),
    )
    .slice(0, 12);
});

function resizeTextarea() {
  const el = textareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  const maxPx = 8 * 22;
  el.style.height = `${Math.min(el.scrollHeight, maxPx)}px`;
}

watch(
  () => sessionStore.draft,
  () => {
    void nextTick(resizeTextarea);
  },
);

async function detectTrigger() {
  const el = textareaRef.value;
  if (!el) return;
  const pos = el.selectionStart ?? sessionStore.draft.length;
  const before = sessionStore.draft.slice(0, pos);

  const atMatch = /(^|\s)@([^\s]*)$/.exec(before);
  if (atMatch && session.value) {
    const query = atMatch[2] ?? '';
    popupMode.value = 'at';
    popupAnchorIdx.value = pos - query.length - 1;
    popupSelectedIdx.value = 0;
    try {
      atFiles.value = await ipc.fuzzySearchFiles(session.value.id, query, 12);
    } catch {
      atFiles.value = [];
    }
    return;
  }

  const slashMatch = /(^|\s)\/([^\s]*)$/.exec(before);
  if (slashMatch) {
    slashQuery.value = slashMatch[2] ?? '';
    popupMode.value = 'slash';
    popupAnchorIdx.value = pos - slashQuery.value.length - 1;
    popupSelectedIdx.value = 0;
    return;
  }

  popupMode.value = 'none';
}

function selectAtFile(file: IndexedFile) {
  const el = textareaRef.value;
  const pos = el?.selectionStart ?? sessionStore.draft.length;
  const before = sessionStore.draft.slice(0, popupAnchorIdx.value);
  const after = sessionStore.draft.slice(pos);
  sessionStore.draft = `${before}@${file.rel_display} ${after}`;

  if (!sessionStore.attachments.some((a) => a.abs_path === file.abs_path)) {
    sessionStore.attachments.push({
      display_name: file.rel_display.split(/[/\\]/).pop() ?? file.rel_display,
      rel_path: file.rel_path,
      abs_path: file.abs_path,
      inline_content: null,
    });
  }
  popupMode.value = 'none';
  void nextTick(() => textareaRef.value?.focus());
}

async function selectSlashOption(opt: SlashOption) {
  const el = textareaRef.value;
  const pos = el?.selectionStart ?? sessionStore.draft.length;
  const before = sessionStore.draft.slice(0, popupAnchorIdx.value);
  const after = sessionStore.draft.slice(pos);
  sessionStore.draft = `${before}${after}`.trimStart();
  popupMode.value = 'none';
  await opt.action();
  void nextTick(() => textareaRef.value?.focus());
}

function removeAttachment(idx: number) {
  sessionStore.attachments.splice(idx, 1);
}

async function addAttachmentFromPicker() {
  const picked = await platform.pickFile();
  if (!picked) return;
  const name = picked.split(/[/\\]/).pop() ?? picked;
  if (!sessionStore.attachments.some((a) => a.abs_path === picked)) {
    sessionStore.attachments.push({
      display_name: name,
      rel_path: name,
      abs_path: picked,
      inline_content: null,
    });
  }
}

async function switchProject(event: Event) {
  const target = event.target as HTMLSelectElement;
  const pid = target.value;
  const existing = sessionStore.sessions.find((s) => s.project_id === pid && !s.archived);
  if (existing) {
    await sessionStore.selectSession(existing.id);
  } else {
    await sessionStore.createSession(pid, false);
  }
}

async function submit(mode: 'send' | 'queue' | 'steer' = 'send') {
  if (!session.value) return;
  const text = sessionStore.draft.trim();
  if (!text && sessionStore.attachments.length === 0) return;

  const atts = [...sessionStore.attachments];
  sessionStore.draft = '';
  sessionStore.attachments = [];
  popupMode.value = 'none';

  const sid = session.value.id;
  const wasBusy = isBusy.value;
  try {
    if (wasBusy) {
      if (mode === 'steer') {
        await ipc.steerPrompt(sid, text, atts);
      } else {
        const nextQueue = await ipc.enqueuePrompt(sid, text, atts);
        sessionStore.queues[sid] = nextQueue;
      }
    } else {
      sessionStore.beginOptimisticTurn(sid, text, atts);
      await ipc.sendPrompt(sid, text, atts);
    }
  } catch (err) {
    if (!wasBusy) {
      sessionStore.rollbackOptimisticTurn(sid);
      sessionStore.draft = text;
      sessionStore.attachments = atts;
    }
    appStore.showToast(String(err), true);
  }
}

function handleKeydown(e: KeyboardEvent) {
  if (popupMode.value !== 'none') {
    const listLen =
      popupMode.value === 'at' ? atFiles.value.length : slashOptions.value.length;
    if (e.key === 'ArrowDown' && listLen > 0) {
      e.preventDefault();
      popupSelectedIdx.value = (popupSelectedIdx.value + 1) % listLen;
      return;
    }
    if (e.key === 'ArrowUp' && listLen > 0) {
      e.preventDefault();
      popupSelectedIdx.value = (popupSelectedIdx.value - 1 + listLen) % listLen;
      return;
    }
    if ((e.key === 'Tab' || e.key === 'Enter') && listLen > 0) {
      e.preventDefault();
      if (popupMode.value === 'at') {
        const item = atFiles.value[popupSelectedIdx.value];
        if (item) selectAtFile(item);
      } else {
        const opt = slashOptions.value[popupSelectedIdx.value];
        if (opt) void selectSlashOption(opt);
      }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      popupMode.value = 'none';
      return;
    }
  }

  const sendOnEnter = appStore.settings.send_on_enter;
  if (e.key === 'Enter') {
    if (sendOnEnter && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      void submit(isBusy.value ? 'queue' : 'send');
    } else if (!sendOnEnter && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void submit(isBusy.value ? 'queue' : 'send');
    }
  }
}
</script>

<template>
  <div
    ref="composerRootRef"
    class="relative rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-sm transition focus-within:border-[var(--accent)]/70"
  >
    <!-- Floating @ / / Popup -->
    <div
      v-if="popupMode === 'at' && atFiles.length > 0"
      class="absolute bottom-full left-0 z-30 mb-1.5 max-h-60 w-full max-w-md overflow-y-auto rounded-lg border border-[var(--border)] bg-[var(--bg-elevated)] p-1 shadow-xl"
    >
      <div class="px-2 py-1 text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
        Arquivos do Workspace
      </div>
      <button
        v-for="(file, idx) in atFiles"
        :key="file.abs_path"
        type="button"
        class="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[12px]"
        :class="
          idx === popupSelectedIdx
            ? 'bg-[var(--accent)]/15 text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
        "
        @click="selectAtFile(file)"
      >
        <Paperclip class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
        <span class="truncate font-mono text-[11.5px]">{{ file.rel_display }}</span>
      </button>
    </div>

    <div
      v-if="popupMode === 'slash' && slashOptions.length > 0"
      class="absolute bottom-full left-0 z-30 mb-1.5 max-h-64 w-full max-w-md overflow-y-auto rounded-lg border border-[var(--border)] bg-[var(--bg-elevated)] p-1 shadow-xl"
    >
      <div class="px-2 py-1 text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
        Comandos & Skills
      </div>
      <button
        v-for="(opt, idx) in slashOptions"
        :key="opt.name"
        type="button"
        class="flex w-full items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-[12px]"
        :class="
          idx === popupSelectedIdx
            ? 'bg-[var(--accent)]/15 text-[var(--text-primary)]'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
        "
        @click="selectSlashOption(opt)"
      >
        <div class="min-w-0">
          <span class="font-mono font-medium text-[var(--text-primary)]">{{ opt.name }}</span>
          <span class="ml-2 truncate text-[11.5px] text-[var(--text-muted)]">
            {{ opt.description }}
          </span>
        </div>
        <span class="shrink-0 rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-muted)]">
          {{ opt.badge }}
        </span>
      </button>
    </div>

    <!-- Top context bar -->
    <div
      v-if="session"
      class="flex flex-wrap items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-1.5 text-[11.5px] text-[var(--text-secondary)]"
    >
      <span class="inline-flex items-center gap-1 text-[var(--text-muted)]">
        <Monitor class="h-3 w-3" />
        Este Computador
      </span>
      <span class="text-[var(--text-muted)]">·</span>
      <span
        v-if="isFreeChat"
        class="inline-flex items-center gap-1 font-medium text-[var(--text-primary)]"
      >
        <MessageSquare class="h-3 w-3 text-[var(--accent)]" />
        Chat livre (sem projeto)
      </span>
      <select
        v-else
        :value="session.project_id"
        class="max-w-[160px] truncate rounded bg-transparent font-medium text-[var(--text-primary)] focus:outline-none"
        @change="switchProject"
      >
        <option
          v-for="p in sessionStore.projects"
          :key="p.id"
          :value="p.id"
          class="bg-[var(--bg-elevated)] text-[var(--text-primary)]"
        >
          {{ p.name }}
        </option>
      </select>
      <template v-if="sessionStore.activeBranch || session.worktree_branch">
        <span class="text-[var(--text-muted)]">·</span>
        <span class="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-muted)]">
          <FolderGit2 class="h-3 w-3" />
          {{ session.worktree_branch || sessionStore.activeBranch }}
        </span>
      </template>
      <span class="ml-auto inline-flex items-center gap-1 font-medium text-[var(--accent)]">
        <Sparkles class="h-3 w-3" />
        Copilot
      </span>
    </div>

    <!-- Attached files -->
    <div
      v-if="sessionStore.attachments.length > 0"
      class="flex flex-wrap gap-1.5 px-3 pt-2"
    >
      <span
        v-for="(att, idx) in sessionStore.attachments"
        :key="att.abs_path"
        class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--text-primary)]"
      >
        <Paperclip class="h-3 w-3 text-[var(--text-muted)]" />
        <span class="max-w-[180px] truncate font-mono">{{ att.display_name }}</span>
        <button
          type="button"
          class="ml-0.5 text-[var(--text-muted)] hover:text-[var(--danger)]"
          @click="removeAttachment(idx)"
        >
          <X class="h-3 w-3" />
        </button>
      </span>
    </div>

    <!-- Textarea -->
    <textarea
      ref="textareaRef"
      v-model="sessionStore.draft"
      rows="2"
      :disabled="!session"
      placeholder="Peça ao Copilot para investigar, editar ou executar algo... (@ arquivos, / comandos)"
      class="w-full resize-none bg-transparent px-3.5 py-2.5 text-[13.5px] leading-[1.45] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none disabled:opacity-50"
      @input="detectTrigger"
      @keydown="handleKeydown"
    />

    <!-- Footer controls -->
    <div
      v-if="session"
      class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-2.5 py-1.5"
    >
      <div class="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          class="inline-flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Anexar arquivo"
          @click="addAttachmentFromPicker"
        >
          <Plus class="h-4 w-4" />
        </button>

        <!-- Agent / Plan / Custom Agent Dropdown -->
        <div class="relative">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-elevated)]/70 px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-primary)] transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
            @click="
              modeMenuOpen = !modeMenuOpen;
              permMenuOpen = false;
              modelMenuOpen = false;
              contextPopoverOpen = false;
            "
          >
            <Compass
              v-if="session.agent_mode === 'Plan'"
              class="h-3.5 w-3.5 text-[var(--accent)]"
            />
            <Bot v-else class="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>{{ session.agent_mode }}</span>
            <ChevronDown class="h-3 w-3 text-[var(--text-muted)]" />
          </button>

          <div
            v-if="modeMenuOpen"
            class="absolute bottom-full left-0 z-40 mb-2 w-64 rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1.5 shadow-2xl"
          >
            <div class="px-2 py-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
              Modo do Agente
            </div>
            <button
              v-for="opt in agentModeOptions"
              :key="opt.id"
              type="button"
              class="flex w-full items-start justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition"
              :class="
                session.agent_mode === opt.id
                  ? 'bg-[var(--accent)]/12 text-[var(--text-primary)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
              "
              @click="selectAgentMode(opt.id)"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-1.5 text-[12px] font-medium text-[var(--text-primary)]">
                  <Compass v-if="opt.id === 'Plan'" class="h-3.5 w-3.5 text-[var(--accent)]" />
                  <Bot v-else class="h-3.5 w-3.5 text-[var(--accent)]" />
                  <span>{{ opt.label }}</span>
                </div>
                <p class="mt-0.5 text-[11px] text-[var(--text-muted)]">
                  {{ opt.description }}
                </p>
              </div>
              <Check
                v-if="session.agent_mode === opt.id"
                class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent)]"
              />
            </button>
          </div>
        </div>

        <!-- Permission mode (Manual / Assistido / Aceitar tudo) -->
        <div class="relative">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11.5px] font-medium transition"
            :class="
              session.permission_mode === 'Autopilot'
                ? 'border-[var(--accent)]/40 bg-[var(--accent)]/10 text-[var(--accent)]'
                : session.permission_mode === 'Assisted'
                  ? 'border-[var(--status-green)]/40 bg-[var(--status-green-soft)] text-[var(--status-green)]'
                  : 'border-[var(--border)] bg-[var(--bg-elevated)]/60 text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            "
            title="Modo de aprovação de comandos e ferramentas"
            @click="
              permMenuOpen = !permMenuOpen;
              modeMenuOpen = false;
              modelMenuOpen = false;
              contextPopoverOpen = false;
            "
          >
            <ShieldCheck v-if="session.permission_mode === 'Autopilot'" class="h-3 w-3" />
            <ShieldAlert v-else-if="session.permission_mode === 'Assisted'" class="h-3 w-3" />
            <Shield v-else class="h-3 w-3" />
            <span>{{ permissionModeLabel(session.permission_mode) }}</span>
            <ChevronDown class="h-3 w-3 opacity-70" />
          </button>

          <div
            v-if="permMenuOpen"
            class="absolute bottom-full left-0 z-40 mb-2 w-72 rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1.5 shadow-2xl"
          >
            <div class="px-2 py-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
              Aprovação de Ferramentas
            </div>
            <button
              v-for="opt in permissionModeOptions"
              :key="opt.id"
              type="button"
              class="flex w-full items-start justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition"
              :class="
                session.permission_mode === opt.id
                  ? 'bg-[var(--accent)]/12 text-[var(--text-primary)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
              "
              @click="selectPermissionMode(opt.id)"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-1.5 text-[12px] font-medium text-[var(--text-primary)]">
                  <ShieldCheck v-if="opt.id === 'Autopilot'" class="h-3.5 w-3.5 text-[var(--accent)]" />
                  <ShieldAlert v-else-if="opt.id === 'Assisted'" class="h-3.5 w-3.5 text-[var(--status-green)]" />
                  <Shield v-else class="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                  <span>{{ opt.label }}</span>
                </div>
                <p class="mt-0.5 text-[11px] text-[var(--text-muted)]">
                  {{ opt.description }}
                </p>
              </div>
              <Check
                v-if="session.permission_mode === opt.id"
                class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent)]"
              />
            </button>
          </div>
        </div>

        <!-- Advanced Dynamic Model & Effort Dropdown -->
        <div class="relative">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-elevated)]/70 px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-primary)] transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
            @click="
              modelMenuOpen = !modelMenuOpen;
              modeMenuOpen = false;
              permMenuOpen = false;
              contextPopoverOpen = false;
            "
          >
            <Sparkles
              v-if="selectedModel?.is_fusion"
              class="h-3.5 w-3.5 text-[var(--accent)]"
            />
            <Cpu v-else class="h-3.5 w-3.5 text-[var(--accent)]" />
            <span class="max-w-[145px] truncate">
              {{ selectedModel?.name ?? session.selected_model_id }}
            </span>
            <span class="rounded bg-[var(--bg-active)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
              {{ session.selected_effort }}
            </span>
            <span
              v-if="session.selected_context === 'long_context'"
              class="rounded bg-[var(--accent)]/15 px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent)]"
              title="Janela de contexto longa (1M)"
            >
              1M
            </span>
            <ChevronDown class="h-3 w-3 text-[var(--text-muted)]" />
          </button>

          <div
            v-if="modelMenuOpen"
            class="absolute bottom-full left-0 z-40 mb-2 w-80 rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-2 shadow-2xl"
          >
            <div class="px-2 py-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
              Modelo do GitHub Copilot
            </div>

            <div class="max-h-56 space-y-0.5 overflow-y-auto pr-0.5">
              <button
                v-for="m in catalogModels"
                :key="m.id"
                type="button"
                class="flex w-full items-start justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition"
                :class="
                  session.selected_model_id === m.id
                    ? 'bg-[var(--accent)]/12 text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                "
                @click="selectModel(m.id)"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <Sparkles v-if="m.is_fusion" class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                    <Cpu v-else class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                    <span class="truncate text-[12px] font-medium text-[var(--text-primary)]">
                      {{ m.name }}
                    </span>
                    <span
                      v-if="m.badge"
                      class="rounded bg-[var(--accent)]/15 px-1.5 py-0.5 text-[9.5px] font-medium text-[var(--accent)]"
                    >
                      {{ m.badge }}
                    </span>
                    <span
                      v-if="m.supported_contexts?.includes('long_context')"
                      class="rounded bg-[var(--bg-active)] px-1 py-0.5 text-[9px] font-medium text-[var(--text-secondary)]"
                      title="Suporta janela de contexto longa (1M)"
                    >
                      1M
                    </span>
                  </div>
                  <p v-if="m.description" class="mt-0.5 line-clamp-2 text-[11px] text-[var(--text-muted)]">
                    {{ m.description }}
                  </p>
                </div>
                <Check
                  v-if="session.selected_model_id === m.id"
                  class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent)]"
                />
              </button>
            </div>

            <!-- Integrated Effort Segmented Control -->
            <div class="mt-2 border-t border-[var(--border-subtle)] pt-2">
              <div class="mb-1.5 flex items-center justify-between px-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                <span>{{ selectedModel?.is_fusion ? 'Copilot Fusion Tier' : 'Esforço / Reasoning' }}</span>
                <span class="font-mono text-[10px] font-normal normal-case text-[var(--text-secondary)]">
                  {{ session.selected_effort }}
                </span>
              </div>
              <div
                class="grid gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] p-1"
                :style="{ gridTemplateColumns: `repeat(${availableEfforts.length}, minmax(0, 1fr))` }"
              >
                <button
                  v-for="ef in availableEfforts"
                  :key="ef"
                  type="button"
                  class="rounded-md py-1 text-[11px] font-medium transition"
                  :class="
                    session.selected_effort === ef
                      ? 'bg-[var(--bg-active)] text-[var(--text-primary)] shadow-sm'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  "
                  @click="selectEffort(ef)"
                >
                  {{ ef }}
                </button>
              </div>
            </div>

            <!-- Context Window Selector (when supported by selected model) -->
            <div v-if="hasContextSelection" class="mt-2 border-t border-[var(--border-subtle)] pt-2">
              <div class="mb-1.5 flex items-center justify-between px-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                <span>Janela de Contexto</span>
                <span class="font-mono text-[10px] font-normal normal-case text-[var(--text-secondary)]">
                  {{ contextTierLabel(session.selected_context ?? 'default') }}
                </span>
              </div>
              <div
                class="grid gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] p-1"
                :style="{ gridTemplateColumns: `repeat(${availableContexts.length}, minmax(0, 1fr))` }"
              >
                <button
                  v-for="ctx in availableContexts"
                  :key="ctx"
                  type="button"
                  class="rounded-md py-1 text-[11px] font-medium transition"
                  :class="
                    (session.selected_context ?? 'default') === ctx
                      ? 'bg-[var(--bg-active)] text-[var(--text-primary)] shadow-sm'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  "
                  @click="selectContext(ctx)"
                >
                  {{ contextTierLabel(ctx) }}
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- Right side: Context Ring + Send/Queue/Steer/Stop -->
      <div class="flex items-center gap-2">
        <div class="relative">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] tabular-nums text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            title="Uso de contexto e tokens da sessão"
            @click="contextPopoverOpen = !contextPopoverOpen"
          >
            <span
              class="inline-block h-2.5 w-2.5 rounded-full border-2"
              :class="
                contextPercent !== null && contextPercent > 80
                  ? 'border-[var(--warning)]'
                  : 'border-[var(--accent)]'
              "
            />
            <span>{{ contextPercent !== null ? `${contextPercent}%` : '—' }}</span>
          </button>

          <div
            v-if="contextPopoverOpen"
            class="absolute bottom-full right-0 z-30 mb-2 w-60 rounded-lg border border-[var(--border)] bg-[var(--bg-elevated)] p-3 text-[11.5px] shadow-xl"
          >
            <div class="mb-1.5 font-semibold text-[var(--text-primary)]">Uso da Sessão</div>
            <div class="space-y-1 text-[var(--text-secondary)]">
              <template v-if="session.usage.has_token_data">
                <div class="flex justify-between">
                  <span>Input tokens:</span>
                  <span class="font-mono tabular-nums">
                    {{ session.usage.total_input_tokens.toLocaleString() }}
                  </span>
                </div>
                <div class="flex justify-between">
                  <span>Output tokens:</span>
                  <span class="font-mono tabular-nums">
                    {{ session.usage.total_output_tokens.toLocaleString() }}
                  </span>
                </div>
              </template>
              <div v-if="session.usage.total_cached_tokens !== null" class="flex justify-between">
                <span>Cache read:</span>
                <span class="font-mono tabular-nums">
                  {{ session.usage.total_cached_tokens.toLocaleString() }}
                </span>
              </div>
              <div class="flex justify-between">
                <span>Contexto:</span>
                <span class="font-mono tabular-nums">
                  {{
                    session.usage.context_used !== null && session.usage.context_limit !== null
                      ? `${session.usage.context_used.toLocaleString()} / ${session.usage.context_limit.toLocaleString()}`
                      : '—'
                  }}
                </span>
              </div>
              <div class="flex justify-between">
                <span>Créditos / Req.:</span>
                <span class="font-mono tabular-nums">
                  {{
                    session.usage.total_credits !== null
                      ? `${session.usage.total_credits.toFixed(2)} cr`
                      : '—'
                  }}
                </span>
              </div>
              <div v-if="session.usage.last_fusion_submodel" class="flex justify-between">
                <span>Modelo ativo:</span>
                <span class="font-mono text-[var(--accent)]">
                  {{ session.usage.last_fusion_submodel }}
                </span>
              </div>
              <p
                v-if="!session.usage.has_token_data"
                class="pt-1 text-[10.5px] leading-snug text-[var(--text-muted)]"
              >
                Esta versão do Copilot CLI reporta contexto e créditos, sem detalhar Input/Output separados.
              </p>
            </div>
          </div>
        </div>

        <template v-if="isBusy">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[12px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            title="Adicionar à fila"
            @click="submit('queue')"
          >
            <ListPlus class="h-3.5 w-3.5" />
            Queue
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent)]/15 px-2.5 py-1 text-[12px] font-medium text-[var(--accent)] hover:bg-[var(--accent)]/25"
            title="Interromper turno atual e enviar agora"
            @click="submit('steer')"
          >
            <CornerDownRight class="h-3.5 w-3.5" />
            Steer
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md bg-[var(--danger)] px-2.5 py-1 text-[12px] font-medium text-white hover:opacity-90"
            @click="ipc.cancelTurn(session.id)"
          >
            <Square class="h-3 w-3 fill-current" />
            Parar
          </button>
        </template>
        <button
          v-else
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-40"
          :disabled="!sessionStore.draft.trim() && sessionStore.attachments.length === 0"
          @click="submit('send')"
        >
          <Send class="h-3.5 w-3.5" />
          Enviar
        </button>
      </div>
    </div>
  </div>
</template>
