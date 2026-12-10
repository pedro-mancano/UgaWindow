<script setup lang="ts">
import { computed, shallowRef } from 'vue';
import {
  Bot,
  Eye,
  FileText,
  FolderSearch,
  Hammer,
  Layers,
  MessageSquarePlus,
  Pencil,
  Plug,
  Plus,
  RefreshCw,
  Save,
  Search,
  Sparkles,
  Webhook,
  Wrench,
  X,
} from 'lucide-vue-next';
import { renderMarkdown } from '../services/markdown';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import { useSessionStore } from '../stores/sessionStore';
import type { CustomizationSection } from '../types/ipc';

const appStore = useAppStore();
const customizationsStore = useCustomizationsStore();
const sessionStore = useSessionStore();

const refreshing = shallowRef(false);
const filterQuery = shallowRef('');
const createOpen = shallowRef(false);
const previewMarkdown = shallowRef(false);

// Creation forms
const newSkillName = shallowRef('');
const newSkillDesc = shallowRef('');
const newInstrFile = shallowRef('');
const newAgentName = shallowRef('');
const newAgentDesc = shallowRef('');
const newHookName = shallowRef('');
const newMcpName = shallowRef('');
const newMcpCmd = shallowRef('');
const newMcpArgs = shallowRef('');

const activeSection = computed<CustomizationSection>(() =>
  appStore.centralView.kind === 'customizations'
    ? appStore.centralView.section
    : 'Overview',
);

const sectionMeta = computed(() => [
  { id: 'Overview' as const, label: 'Visão geral', icon: Layers, count: null },
  {
    id: 'Skills' as const,
    label: 'Skills',
    icon: Sparkles,
    count: customizationsStore.snapshot.skills.length,
  },
  {
    id: 'McpServers' as const,
    label: 'MCP Servers',
    icon: Plug,
    count: customizationsStore.snapshot.mcp_servers.length,
  },
  {
    id: 'Instructions' as const,
    label: 'Instructions',
    icon: FileText,
    count: customizationsStore.snapshot.instructions.length,
  },
  {
    id: 'Agents' as const,
    label: 'Agents',
    icon: Bot,
    count: customizationsStore.snapshot.agents.length,
  },
  {
    id: 'Hooks' as const,
    label: 'Hooks',
    icon: Webhook,
    count: customizationsStore.snapshot.hooks.length,
  },
  {
    id: 'Tools' as const,
    label: 'Tools',
    icon: Wrench,
    count: customizationsStore.snapshot.tools.length,
  },
]);

const q = computed(() => filterQuery.value.trim().toLowerCase());

const filteredSkills = computed(() =>
  customizationsStore.snapshot.skills.filter(
    (s) =>
      !q.value ||
      s.name.toLowerCase().includes(q.value) ||
      s.description.toLowerCase().includes(q.value) ||
      s.scope.toLowerCase().includes(q.value),
  ),
);

const filteredMcps = computed(() =>
  customizationsStore.snapshot.mcp_servers.filter(
    (m) =>
      !q.value ||
      m.name.toLowerCase().includes(q.value) ||
      m.command_or_url.toLowerCase().includes(q.value),
  ),
);

const filteredInstructions = computed(() =>
  customizationsStore.snapshot.instructions.filter(
    (i) => !q.value || i.name.toLowerCase().includes(q.value) || i.path.toLowerCase().includes(q.value),
  ),
);

const filteredAgents = computed(() =>
  customizationsStore.snapshot.agents.filter(
    (a) =>
      !q.value ||
      a.name.toLowerCase().includes(q.value) ||
      a.description.toLowerCase().includes(q.value),
  ),
);

const filteredHooks = computed(() =>
  customizationsStore.snapshot.hooks.filter(
    (h) => !q.value || h.name.toLowerCase().includes(q.value) || h.summary.toLowerCase().includes(q.value),
  ),
);

const filteredTools = computed(() =>
  customizationsStore.snapshot.tools.filter(
    (t) => !q.value || t.name.toLowerCase().includes(q.value) || t.description.toLowerCase().includes(q.value),
  ),
);

const canCreateInSection = computed(() =>
  ['Skills', 'McpServers', 'Instructions', 'Agents', 'Hooks'].includes(activeSection.value),
);

const isMarkdownDoc = computed(() =>
  (customizationsStore.editorPath ?? '').toLowerCase().endsWith('.md'),
);

const renderedDocPreview = computed(() => {
  if (!previewMarkdown.value || !isMarkdownDoc.value) return '';
  return renderMarkdown(customizationsStore.editorContent, appStore.settings.theme_mode);
});

function setSection(sec: CustomizationSection) {
  createOpen.value = false;
  appStore.pushNav({ kind: 'customizations', section: sec });
}

async function refresh() {
  refreshing.value = true;
  try {
    customizationsStore.snapshot = await ipc.refreshCustomizations();
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    refreshing.value = false;
  }
}

async function openEditor(path: string, title: string) {
  try {
    previewMarkdown.value = false;
    await customizationsStore.openDoc(path, title);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function saveEditor() {
  try {
    await customizationsStore.saveDoc();
    appStore.showToast('Arquivo salvo');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

function closeEditor() {
  customizationsStore.editorPath = null;
  customizationsStore.editorTitle = '';
  customizationsStore.editorContent = '';
  customizationsStore.editorDirty = false;
  previewMarkdown.value = false;
}

function insertSkillIntoChat(skillName: string) {
  sessionStore.draft = `Use a skill "${skillName}": `;
  appStore.centralView = { kind: 'session' };
  appStore.showToast(`Skill "${skillName}" inserida no Composer`);
}

async function toggleMcp(configPath: string, name: string, enabled: boolean) {
  try {
    customizationsStore.snapshot = await ipc.toggleMcp(configPath, name, enabled);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function addMcp() {
  const name = newMcpName.value.trim();
  const cmd = newMcpCmd.value.trim();
  if (!name || !cmd) return;
  const args = newMcpArgs.value
    .split(/\s+/)
    .map((s) => s.trim())
    .filter(Boolean);
  try {
    customizationsStore.snapshot = await ipc.upsertMcp(name, cmd, args);
    newMcpName.value = '';
    newMcpCmd.value = '';
    newMcpArgs.value = '';
    createOpen.value = false;
    appStore.showToast(`MCP "${name}" configurado`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function createSkill() {
  const name = newSkillName.value.trim();
  if (!name) return;
  try {
    customizationsStore.snapshot = await ipc.createSkill(
      name,
      newSkillDesc.value.trim() || 'Skill personalizada',
    );
    newSkillName.value = '';
    newSkillDesc.value = '';
    createOpen.value = false;
    appStore.showToast(`Skill "${name}" criada`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function createInstruction() {
  const filename = newInstrFile.value.trim();
  if (!filename) return;
  try {
    customizationsStore.snapshot = await ipc.createInstruction(filename);
    newInstrFile.value = '';
    createOpen.value = false;
    appStore.showToast(`Instruction "${filename}" criada`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function createAgent() {
  const name = newAgentName.value.trim();
  if (!name) return;
  try {
    customizationsStore.snapshot = await ipc.createAgent(
      name,
      newAgentDesc.value.trim() || 'Agente personalizado',
    );
    newAgentName.value = '';
    newAgentDesc.value = '';
    createOpen.value = false;
    appStore.showToast(`Agent "${name}" criado`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function createHook() {
  const name = newHookName.value.trim();
  if (!name) return;
  try {
    customizationsStore.snapshot = await ipc.createHook(name);
    newHookName.value = '';
    createOpen.value = false;
    appStore.showToast(`Hook "${name}" criado`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

function handleEditorKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
    e.preventDefault();
    void saveEditor();
  }
}

function scopeBadgeClass(scope: string): string {
  switch (scope) {
    case 'Project':
      return 'bg-[var(--accent-soft)] text-[var(--accent)]';
    case 'Portable':
      return 'bg-[var(--status-green-soft)] text-[var(--status-green)]';
    default:
      return 'bg-[var(--bg-elevated)] text-[var(--text-secondary)]';
  }
}
</script>

<template>
  <section class="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-base)]">
    <!-- Top Tabs Bar -->
    <header class="flex h-12 shrink-0 items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-5">
      <div class="flex min-w-0 items-center gap-1 overflow-x-auto py-1">
        <button
          v-for="sec in sectionMeta"
          :key="sec.id"
          type="button"
          class="inline-flex shrink-0 items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-[12px] font-medium transition"
          :class="
            activeSection === sec.id
              ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] ring-1 ring-[var(--border-strong)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
          "
          @click="setSection(sec.id)"
        >
          <component
            :is="sec.icon"
            class="h-3.5 w-3.5"
            :class="activeSection === sec.id ? 'text-[var(--accent)]' : 'text-[var(--text-tertiary)]'"
            :stroke-width="1.6"
          />
          <span>{{ sec.label }}</span>
          <span
            v-if="sec.count !== null"
            class="rounded-full bg-[var(--bg-base)] px-1.5 py-0.2 font-mono text-[10px] tabular-nums text-[var(--text-tertiary)]"
          >
            {{ sec.count }}
          </span>
        </button>
      </div>

      <button
        type="button"
        class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11.5px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        @click="refresh"
      >
        <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': refreshing }" :stroke-width="1.6" />
        Atualizar
      </button>
    </header>

    <div class="flex min-h-0 flex-1 overflow-hidden">
      <!-- Content area -->
      <div class="min-w-0 flex-1 overflow-y-auto p-6">
        <div class="mx-auto min-w-0 max-w-3xl space-y-5">
          <!-- Search & Create Bar (for item sections) -->
          <div
            v-if="activeSection !== 'Overview'"
            class="flex flex-wrap items-center justify-between gap-2.5"
          >
            <div class="relative min-w-[200px] flex-1">
              <Search class="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-tertiary)]" :stroke-width="1.6" />
              <input
                v-model="filterQuery"
                type="text"
                placeholder="Filtrar por nome, descrição ou escopo..."
                class="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] py-1.5 pl-8.5 pr-8 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
              />
              <button
                v-if="filterQuery"
                type="button"
                class="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
                @click="filterQuery = ''"
              >
                <X class="h-3.5 w-3.5" />
              </button>
            </div>

            <button
              v-if="canCreateInSection"
              type="button"
              class="inline-flex shrink-0 items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)]"
              @click="createOpen = !createOpen"
            >
              <Plus class="h-3.5 w-3.5" :stroke-width="1.8" />
              {{ createOpen ? 'Fechar formulário' : 'Novo item' }}
            </button>
          </div>

          <!-- Overview -->
          <template v-if="activeSection === 'Overview'">
            <div>
              <h2 class="text-[16px] font-semibold text-[var(--text-primary)]">
                Customizações Portáteis
              </h2>
              <p class="mt-1 text-[12.5px] text-[var(--text-secondary)]">
                Skills, servidores MCP, instructions, agents, hooks e tools descobertos no workspace ativo e na pasta portátil.
              </p>
            </div>

            <div class="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <button
                v-for="card in sectionMeta.filter((s) => s.id !== 'Overview')"
                :key="card.id"
                type="button"
                class="group rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-left transition hover:border-[var(--accent)] hover:bg-[var(--bg-elevated)]"
                @click="setSection(card.id)"
              >
                <div class="flex items-center justify-between">
                  <span class="text-[12px] font-medium text-[var(--text-secondary)]">
                    {{ card.label }}
                  </span>
                  <component
                    :is="card.icon"
                    class="h-4 w-4 text-[var(--text-tertiary)] transition group-hover:text-[var(--accent)]"
                    :stroke-width="1.6"
                  />
                </div>
                <div class="mt-2 text-[22px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ card.count }}
                </div>
              </button>
            </div>

            <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <div class="mb-2.5 flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
                <FolderSearch class="h-4 w-4 text-[var(--accent)]" :stroke-width="1.6" />
                Caminhos escaneados
              </div>
              <ul class="space-y-1 font-mono text-[11.5px] text-[var(--text-secondary)]">
                <li
                  v-for="p in customizationsStore.snapshot.scanned_paths"
                  :key="p"
                  class="truncate rounded bg-[var(--bg-base)] px-2.5 py-1"
                >
                  {{ p }}
                </li>
              </ul>
            </div>
          </template>

          <!-- MCP Servers -->
          <template v-else-if="activeSection === 'McpServers'">
            <div
              v-if="createOpen"
              class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4 space-y-3"
            >
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Adicionar / Atualizar Servidor MCP
              </div>
              <div class="grid gap-2.5 sm:grid-cols-3">
                <input
                  v-model="newMcpName"
                  type="text"
                  placeholder="Nome (ex.: github)"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <input
                  v-model="newMcpCmd"
                  type="text"
                  placeholder="Comando (ex.: npx)"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <input
                  v-model="newMcpArgs"
                  type="text"
                  placeholder="Args (ex.: -y @pkg/server)"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
              </div>
              <div class="flex justify-end gap-2">
                <button
                  type="button"
                  class="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  @click="createOpen = false"
                >
                  Cancelar
                </button>
                <button
                  type="button"
                  :disabled="!newMcpName.trim() || !newMcpCmd.trim()"
                  class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                  @click="addMcp"
                >
                  <Plus class="h-3.5 w-3.5" />
                  Salvar MCP
                </button>
              </div>
            </div>

            <div
              v-if="filteredMcps.length === 0"
              class="rounded-xl border border-dashed border-[var(--border-strong)] p-8 text-center text-[12.5px] text-[var(--text-tertiary)]"
            >
              Nenhum servidor MCP encontrado.
            </div>

            <div class="space-y-2.5">
              <div
                v-for="mcp in filteredMcps"
                :key="`${mcp.config_path}:${mcp.name}`"
                class="flex min-w-0 items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                      {{ mcp.name }}
                    </span>
                    <span
                      class="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                      :class="scopeBadgeClass(mcp.scope)"
                    >
                      {{ mcp.scope }}
                    </span>
                  </div>
                  <div class="mt-1 truncate font-mono text-[11.5px] text-[var(--text-secondary)]">
                    {{ mcp.command_or_url }}
                  </div>
                </div>

                <div class="flex shrink-0 items-center gap-2.5">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    @click="openEditor(mcp.config_path, `MCP: ${mcp.name}`)"
                  >
                    <Pencil class="h-3 w-3" :stroke-width="1.6" />
                    JSON
                  </button>

                  <button
                    type="button"
                    role="switch"
                    :aria-checked="mcp.enabled"
                    class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition"
                    :class="
                      mcp.enabled
                        ? 'border-[var(--status-green)] bg-[var(--status-green)]'
                        : 'border-[var(--border-strong)] bg-[var(--bg-base)]'
                    "
                    :title="mcp.enabled ? 'Desativar MCP' : 'Ativar MCP'"
                    @click="toggleMcp(mcp.config_path, mcp.name, !mcp.enabled)"
                  >
                    <span
                      class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow transition"
                      :class="mcp.enabled ? 'translate-x-4.5' : 'translate-x-0.5'"
                    />
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- Skills -->
          <template v-else-if="activeSection === 'Skills'">
            <div
              v-if="createOpen"
              class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4 space-y-3"
            >
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Criar Nova Skill
              </div>
              <div class="grid gap-2.5 sm:grid-cols-2">
                <input
                  v-model="newSkillName"
                  type="text"
                  placeholder="Nome da skill (ex.: review-vue)"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <input
                  v-model="newSkillDesc"
                  type="text"
                  placeholder="Descrição curta de quando usar"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
              </div>
              <div class="flex justify-end gap-2">
                <button
                  type="button"
                  class="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  @click="createOpen = false"
                >
                  Cancelar
                </button>
                <button
                  type="button"
                  :disabled="!newSkillName.trim()"
                  class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                  @click="createSkill"
                >
                  <Plus class="h-3.5 w-3.5" />
                  Criar Skill
                </button>
              </div>
            </div>

            <div
              v-if="filteredSkills.length === 0"
              class="rounded-xl border border-dashed border-[var(--border-strong)] p-8 text-center text-[12.5px] text-[var(--text-tertiary)]"
            >
              Nenhuma skill encontrada para este filtro.
            </div>

            <div class="space-y-2.5">
              <div
                v-for="skill in filteredSkills"
                :key="skill.path"
                class="flex min-w-0 flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 transition hover:border-[var(--border-strong)] sm:flex-row sm:items-center sm:justify-between"
              >
                <div class="min-w-0 flex-1 space-y-1">
                  <div class="flex items-center gap-2">
                    <Sparkles class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" :stroke-width="1.7" />
                    <span class="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                      {{ skill.name }}
                    </span>
                    <span
                      class="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                      :class="scopeBadgeClass(skill.scope)"
                    >
                      {{ skill.scope }}
                    </span>
                  </div>
                  <p class="line-clamp-2 text-[12px] leading-relaxed text-[var(--text-secondary)]">
                    {{ skill.description || 'Sem descrição.' }}
                  </p>
                  <div class="truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                    {{ skill.path }}
                  </div>
                </div>

                <div class="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[11.5px] font-medium text-[var(--text-primary)] transition hover:border-[var(--accent)] hover:bg-[var(--bg-hover)]"
                    title="Inserir skill no Composer"
                    @click="insertSkillIntoChat(skill.name)"
                  >
                    <MessageSquarePlus class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.6" />
                    Usar
                  </button>
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-[11.5px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    @click="openEditor(skill.path, skill.name)"
                  >
                    <Pencil class="h-3 w-3" :stroke-width="1.6" />
                    Editar
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- Instructions -->
          <template v-else-if="activeSection === 'Instructions'">
            <div
              v-if="createOpen"
              class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4 space-y-3"
            >
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Nova Instruction
              </div>
              <div class="flex gap-2">
                <input
                  v-model="newInstrFile"
                  type="text"
                  placeholder="Nome do arquivo (ex.: vue.instructions.md)"
                  class="min-w-0 flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <button
                  type="button"
                  :disabled="!newInstrFile.trim()"
                  class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                  @click="createInstruction"
                >
                  <Plus class="h-3.5 w-3.5" />
                  Criar
                </button>
              </div>
            </div>

            <div class="space-y-2.5">
              <div
                v-for="inst in filteredInstructions"
                :key="inst.path"
                class="flex min-w-0 items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                      {{ inst.name }}
                    </span>
                    <span
                      class="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                      :class="scopeBadgeClass(inst.scope)"
                    >
                      {{ inst.scope }}
                    </span>
                  </div>
                  <div class="mt-0.5 truncate font-mono text-[11px] text-[var(--text-tertiary)]">
                    {{ inst.path }}
                  </div>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(inst.path, inst.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Agents -->
          <template v-else-if="activeSection === 'Agents'">
            <div
              v-if="createOpen"
              class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4 space-y-3"
            >
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Criar Novo Agent
              </div>
              <div class="grid gap-2.5 sm:grid-cols-2">
                <input
                  v-model="newAgentName"
                  type="text"
                  placeholder="Nome do agent (ex.: reviewer)"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <input
                  v-model="newAgentDesc"
                  type="text"
                  placeholder="Descrição"
                  class="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
              </div>
              <div class="flex justify-end gap-2">
                <button
                  type="button"
                  class="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  @click="createOpen = false"
                >
                  Cancelar
                </button>
                <button
                  type="button"
                  :disabled="!newAgentName.trim()"
                  class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                  @click="createAgent"
                >
                  <Plus class="h-3.5 w-3.5" />
                  Criar Agent
                </button>
              </div>
            </div>

            <div class="space-y-2.5">
              <div
                v-for="ag in filteredAgents"
                :key="ag.path"
                class="flex min-w-0 items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                      {{ ag.name }}
                    </span>
                    <span
                      class="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                      :class="scopeBadgeClass(ag.scope)"
                    >
                      {{ ag.scope }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ ag.description }}
                  </p>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(ag.path, ag.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Hooks -->
          <template v-else-if="activeSection === 'Hooks'">
            <div
              v-if="createOpen"
              class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4 space-y-3"
            >
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Novo Hook
              </div>
              <div class="flex gap-2">
                <input
                  v-model="newHookName"
                  type="text"
                  placeholder="Nome do hook (ex.: pre-commit)"
                  class="min-w-0 flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)]"
                />
                <button
                  type="button"
                  :disabled="!newHookName.trim()"
                  class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                  @click="createHook"
                >
                  <Plus class="h-3.5 w-3.5" />
                  Criar
                </button>
              </div>
            </div>

            <div class="space-y-2.5">
              <div
                v-for="hk in filteredHooks"
                :key="hk.path"
                class="flex min-w-0 items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                      {{ hk.name }}
                    </span>
                    <span
                      class="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
                      :class="scopeBadgeClass(hk.scope)"
                    >
                      {{ hk.scope }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ hk.summary }}
                  </p>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(hk.path, hk.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Tools -->
          <template v-else>
            <div class="space-y-2.5">
              <div
                v-for="tool in filteredTools"
                :key="tool.name"
                class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="inline-flex items-center gap-1.5 font-mono text-[12.5px] font-semibold text-[var(--text-primary)]">
                    <Hammer class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.6" />
                    {{ tool.name }}
                  </span>
                  <span class="rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10.5px] text-[var(--text-secondary)]">
                    {{ tool.source }}
                  </span>
                </div>
                <p class="mt-1 text-[12px] text-[var(--text-secondary)]">
                  {{ tool.description }}
                </p>
              </div>
            </div>
          </template>
        </div>
      </div>

      <!-- Slide-over Doc Editor Drawer -->
      <aside
        v-if="customizationsStore.editorPath"
        class="flex w-[460px] max-w-[52%] shrink-0 flex-col border-l border-[var(--border-strong)] bg-[var(--bg-surface)]"
      >
        <div class="flex h-12 shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3.5">
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5 font-mono text-[12px] font-semibold text-[var(--text-primary)]">
              <span class="truncate">{{ customizationsStore.editorTitle }}</span>
              <span v-if="customizationsStore.editorDirty" class="text-[var(--status-amber)]">●</span>
            </div>
            <div class="truncate font-mono text-[10px] text-[var(--text-tertiary)]">
              {{ customizationsStore.editorPath }}
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <button
              v-if="isMarkdownDoc"
              type="button"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] px-2 py-1 text-[11px] font-medium transition"
              :class="
                previewMarkdown
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
              "
              @click="previewMarkdown = !previewMarkdown"
            >
              <Eye class="h-3 w-3" :stroke-width="1.6" />
              Preview
            </button>
            <button
              type="button"
              :disabled="!customizationsStore.editorDirty"
              class="inline-flex items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-40"
              title="Salvar (Ctrl+S)"
              @click="saveEditor"
            >
              <Save class="h-3 w-3" :stroke-width="1.7" />
              Salvar
            </button>
            <button
              type="button"
              class="rounded-md p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="closeEditor"
            >
              <X class="h-3.5 w-3.5" :stroke-width="1.6" />
            </button>
          </div>
        </div>

        <div
          v-if="previewMarkdown && isMarkdownDoc"
          class="prose-agent flex-1 overflow-y-auto bg-[var(--bg-base)] p-4 select-text"
          v-html="renderedDocPreview"
        />
        <textarea
          v-else
          v-model="customizationsStore.editorContent"
          spellcheck="false"
          class="flex-1 resize-none bg-[var(--bg-base)] p-4 font-mono text-[12px] leading-[1.55] text-[var(--text-primary)] focus:outline-none"
          @input="customizationsStore.editorDirty = true"
          @keydown="handleEditorKeydown"
        />
      </aside>
    </div>
  </section>
</template>
