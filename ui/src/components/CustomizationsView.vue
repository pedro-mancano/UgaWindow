<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  Bot,
  FileText,
  FolderSearch,
  Hammer,
  Layers,
  Plug,
  Plus,
  RefreshCw,
  Save,
  Sparkles,
  Webhook,
  Wrench,
  X,
} from 'lucide-vue-next';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import type { CustomizationSection } from '../types/ipc';

const appStore = useAppStore();
const customizationsStore = useCustomizationsStore();

const refreshing = ref(false);

// Creation forms
const newSkillName = ref('');
const newSkillDesc = ref('');
const newInstrFile = ref('');
const newAgentName = ref('');
const newAgentDesc = ref('');
const newHookName = ref('');
const newMcpName = ref('');
const newMcpCmd = ref('');
const newMcpArgs = ref('');

const activeSection = computed<CustomizationSection>(() =>
  appStore.centralView.kind === 'customizations'
    ? appStore.centralView.section
    : 'Overview',
);

const sections: { id: CustomizationSection; label: string; icon: typeof Layers }[] = [
  { id: 'Overview', label: 'Visão geral', icon: Layers },
  { id: 'McpServers', label: 'MCP Servers', icon: Plug },
  { id: 'Skills', label: 'Skills', icon: Sparkles },
  { id: 'Instructions', label: 'Instructions', icon: FileText },
  { id: 'Agents', label: 'Agents', icon: Bot },
  { id: 'Hooks', label: 'Hooks', icon: Webhook },
  { id: 'Tools', label: 'Tools', icon: Wrench },
];

function setSection(sec: CustomizationSection) {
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
</script>

<template>
  <section class="flex min-w-0 flex-1 flex-col bg-[var(--bg-base)]">
    <!-- Top bar -->
    <div class="flex h-11 shrink-0 items-center justify-between border-b border-[var(--border)] px-5">
      <div class="flex items-center gap-1 overflow-x-auto">
        <button
          v-for="sec in sections"
          :key="sec.id"
          type="button"
          class="inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1 text-[12px] font-medium transition"
          :class="
            activeSection === sec.id
              ? 'bg-[var(--bg-active)] text-[var(--text-primary)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
          "
          @click="setSection(sec.id)"
        >
          <component :is="sec.icon" class="h-3.5 w-3.5" />
          {{ sec.label }}
        </button>
      </div>

      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        @click="refresh"
      >
        <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': refreshing }" />
        Atualizar
      </button>
    </div>

    <div class="flex min-h-0 flex-1 overflow-hidden">
      <!-- Content area -->
      <div class="flex-1 overflow-y-auto p-6">
        <div class="mx-auto max-w-3xl space-y-6">
          <!-- Overview -->
          <template v-if="activeSection === 'Overview'">
            <div>
              <h2 class="text-[16px] font-semibold text-[var(--text-primary)]">
                Customizações Portáteis
              </h2>
              <p class="mt-1 text-[12.5px] text-[var(--text-secondary)]">
                Servidores MCP, Skills, Instructions, Agents, Hooks e Tools descobertos no projeto ativo e na pasta portátil.
              </p>
            </div>

            <div class="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('McpServers')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">MCP Servers</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.mcp_servers.length }}
                </div>
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('Skills')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">Skills</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.skills.length }}
                </div>
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('Instructions')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">Instructions</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.instructions.length }}
                </div>
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('Agents')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">Agents</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.agents.length }}
                </div>
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('Hooks')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">Hooks</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.hooks.length }}
                </div>
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 text-left hover:border-[var(--accent)]"
                @click="setSection('Tools')"
              >
                <div class="text-[11.5px] text-[var(--text-muted)]">Tools</div>
                <div class="mt-1 text-[20px] font-semibold tabular-nums text-[var(--text-primary)]">
                  {{ customizationsStore.snapshot.tools.length }}
                </div>
              </button>
            </div>

            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-4">
              <div class="mb-2 flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
                <FolderSearch class="h-3.5 w-3.5 text-[var(--accent)]" />
                Caminhos escaneados
              </div>
              <ul class="space-y-1 font-mono text-[11.5px] text-[var(--text-secondary)]">
                <li v-for="p in customizationsStore.snapshot.scanned_paths" :key="p" class="truncate">
                  {{ p }}
                </li>
              </ul>
            </div>
          </template>

          <!-- MCP Servers -->
          <template v-else-if="activeSection === 'McpServers'">
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">
                Adicionar / Atualizar Servidor MCP
              </div>
              <div class="grid gap-2 sm:grid-cols-3">
                <input
                  v-model="newMcpName"
                  type="text"
                  placeholder="Nome (ex.: github)"
                  class="rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <input
                  v-model="newMcpCmd"
                  type="text"
                  placeholder="Comando (ex.: npx)"
                  class="rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <input
                  v-model="newMcpArgs"
                  type="text"
                  placeholder="Args (ex.: -y @pkg/server)"
                  class="rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
              </div>
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
                @click="addMcp"
              >
                <Plus class="h-3.5 w-3.5" />
                Salvar MCP
              </button>
            </div>

            <div class="space-y-2">
              <div
                v-for="mcp in customizationsStore.snapshot.mcp_servers"
                :key="`${mcp.config_path}:${mcp.name}`"
                class="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium text-[13px] text-[var(--text-primary)]">{{ mcp.name }}</span>
                    <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
                      {{ mcp.scope }}
                    </span>
                  </div>
                  <div class="mt-0.5 truncate font-mono text-[11.5px] text-[var(--text-secondary)]">
                    {{ mcp.command_or_url }}
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    class="rounded border border-[var(--border)] px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    @click="openEditor(mcp.config_path, `MCP: ${mcp.name}`)"
                  >
                    Editar JSON
                  </button>
                  <button
                    type="button"
                    class="rounded px-2.5 py-1 text-[11.5px] font-medium"
                    :class="
                      mcp.enabled
                        ? 'bg-[var(--success)]/15 text-[var(--success)]'
                        : 'bg-[var(--bg-elevated)] text-[var(--text-muted)]'
                    "
                    @click="toggleMcp(mcp.config_path, mcp.name, !mcp.enabled)"
                  >
                    {{ mcp.enabled ? 'Ativo' : 'Desativado' }}
                  </button>
                </div>
              </div>
            </div>
          </template>

          <!-- Skills -->
          <template v-else-if="activeSection === 'Skills'">
            <div class="flex flex-wrap gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5">
              <input
                v-model="newSkillName"
                type="text"
                placeholder="Nome da skill (ex.: review-rust)"
                class="min-w-[160px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <input
                v-model="newSkillDesc"
                type="text"
                placeholder="Descrição curta"
                class="min-w-[200px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
                @click="createSkill"
              >
                <Plus class="h-3.5 w-3.5" />
                Criar Skill
              </button>
            </div>

            <div class="space-y-2">
              <div
                v-for="skill in customizationsStore.snapshot.skills"
                :key="skill.path"
                class="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium text-[13px] text-[var(--text-primary)]">{{ skill.name }}</span>
                    <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
                      {{ skill.scope }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ skill.description }}
                  </p>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(skill.path, skill.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Instructions -->
          <template v-else-if="activeSection === 'Instructions'">
            <div class="flex flex-wrap gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5">
              <input
                v-model="newInstrFile"
                type="text"
                placeholder="Nome do arquivo (ex.: rust.instructions.md)"
                class="flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
                @click="createInstruction"
              >
                <Plus class="h-3.5 w-3.5" />
                Criar Instruction
              </button>
            </div>

            <div class="space-y-2">
              <div
                v-for="inst in customizationsStore.snapshot.instructions"
                :key="inst.path"
                class="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium text-[13px] text-[var(--text-primary)]">{{ inst.name }}</span>
                    <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
                      {{ inst.scope }}
                    </span>
                  </div>
                  <div class="mt-0.5 truncate font-mono text-[11px] text-[var(--text-muted)]">
                    {{ inst.path }}
                  </div>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(inst.path, inst.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Agents -->
          <template v-else-if="activeSection === 'Agents'">
            <div class="flex flex-wrap gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5">
              <input
                v-model="newAgentName"
                type="text"
                placeholder="Nome do agent (ex.: reviewer)"
                class="min-w-[150px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <input
                v-model="newAgentDesc"
                type="text"
                placeholder="Descrição"
                class="min-w-[180px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
                @click="createAgent"
              >
                <Plus class="h-3.5 w-3.5" />
                Criar Agent
              </button>
            </div>

            <div class="space-y-2">
              <div
                v-for="ag in customizationsStore.snapshot.agents"
                :key="ag.path"
                class="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium text-[13px] text-[var(--text-primary)]">{{ ag.name }}</span>
                    <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
                      {{ ag.scope }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ ag.description }}
                  </p>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(ag.path, ag.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Hooks -->
          <template v-else-if="activeSection === 'Hooks'">
            <div class="flex flex-wrap gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5">
              <input
                v-model="newHookName"
                type="text"
                placeholder="Nome do hook (ex.: pre-commit)"
                class="flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
                @click="createHook"
              >
                <Plus class="h-3.5 w-3.5" />
                Criar Hook
              </button>
            </div>

            <div class="space-y-2">
              <div
                v-for="hk in customizationsStore.snapshot.hooks"
                :key="hk.path"
                class="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium text-[13px] text-[var(--text-primary)]">{{ hk.name }}</span>
                    <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
                      {{ hk.scope }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ hk.summary }}
                  </p>
                </div>
                <button
                  type="button"
                  class="shrink-0 rounded border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  @click="openEditor(hk.path, hk.name)"
                >
                  Editar
                </button>
              </div>
            </div>
          </template>

          <!-- Tools -->
          <template v-else>
            <div class="space-y-2">
              <div
                v-for="tool in customizationsStore.snapshot.tools"
                :key="tool.name"
                class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="inline-flex items-center gap-1.5 font-mono text-[12.5px] font-semibold text-[var(--text-primary)]">
                    <Hammer class="h-3.5 w-3.5 text-[var(--accent)]" />
                    {{ tool.name }}
                  </span>
                  <span class="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10.5px] text-[var(--text-muted)]">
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

      <!-- Inline Doc Editor Drawer -->
      <div
        v-if="customizationsStore.editorPath"
        class="flex w-[420px] shrink-0 flex-col border-l border-[var(--border)] bg-[var(--bg-surface)]"
      >
        <div class="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3">
          <span class="truncate font-mono text-[12px] font-medium text-[var(--text-primary)]">
            {{ customizationsStore.editorTitle }}
            <span v-if="customizationsStore.editorDirty" class="text-[var(--warning)]">●</span>
          </span>
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              :disabled="!customizationsStore.editorDirty"
              class="inline-flex items-center gap-1 rounded bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white disabled:opacity-40"
              @click="saveEditor"
            >
              <Save class="h-3 w-3" />
              Salvar
            </button>
            <button
              type="button"
              class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="closeEditor"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
        <textarea
          v-model="customizationsStore.editorContent"
          spellcheck="false"
          class="flex-1 resize-none bg-[var(--bg-base)] p-3 font-mono text-[12px] leading-[1.5] text-[var(--text-primary)] focus:outline-none"
          @input="customizationsStore.editorDirty = true"
          @keydown="handleEditorKeydown"
        />
      </div>
    </div>
  </section>
</template>
