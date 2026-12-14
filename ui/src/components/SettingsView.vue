<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue';
import {
  Check,
  FolderOpen,
  History,
  Monitor,
  Moon,
  Palette,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings as SettingsIcon,
  Shield,
  Sparkles,
  Sun,
  Trash2,
} from 'lucide-vue-next';
import { ipc, platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import type { AppSettings, PermissionMode } from '../types/ipc';

type SettingsSection = 'copilot' | 'appearance' | 'composer' | 'portable';

const appStore = useAppStore();

const activeSection = shallowRef<SettingsSection>('copilot');
const draft = ref<AppSettings>({
  ...appStore.settings,
  blocked_command_patterns: [...appStore.settings.blocked_command_patterns],
});
const newPattern = shallowRef('');

watch(
  () => appStore.settings,
  (val) => {
    draft.value = {
      ...val,
      blocked_command_patterns: [...val.blocked_command_patterns],
    };
  },
  { deep: true },
);

const sections: { id: SettingsSection; label: string; desc: string; icon: typeof Sparkles }[] = [
  { id: 'copilot', label: 'Copilot & Runtime', desc: 'Autenticação, conta e sidecar', icon: Sparkles },
  { id: 'appearance', label: 'Aparência', desc: 'Tema, escala e largura', icon: Palette },
  { id: 'composer', label: 'Composer & Segurança', desc: 'Envio, modo padrão e bloqueios', icon: Shield },
  { id: 'portable', label: 'Ambiente & Dados', desc: 'Editor externo e pastas AppData', icon: Monitor },
];

const authSummary = computed(() => {
  switch (appStore.auth.kind) {
    case 'authenticated':
      return { label: 'Conectado', detail: appStore.auth.detail, tone: 'ok' };
    case 'mock_mode':
      return { label: 'Modo Mock', detail: 'Simulação offline ativa (--mock)', tone: 'accent' };
    case 'checking':
      return { label: 'Verificando...', detail: 'Inspecionando runtime ACP', tone: 'neutral' };
    case 'unauthenticated':
      return { label: 'Login necessário', detail: appStore.auth.reason, tone: 'warn' };
    case 'binary_missing':
      return { label: 'Sidecar ausente', detail: 'copilot.exe não encontrado', tone: 'err' };
  }
});

async function save() {
  try {
    await appStore.updateSettings(draft.value);
    appStore.showToast('Configurações salvas');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function setTheme(mode: 'Dark' | 'Light') {
  if (draft.value.theme_mode === mode) return;
  draft.value.theme_mode = mode;
  await save();
}

async function toggleSendOnEnter() {
  draft.value.send_on_enter = !draft.value.send_on_enter;
  await save();
}

async function setDefaultPermission(mode: PermissionMode) {
  if (draft.value.default_permission_mode === mode) return;
  draft.value.default_permission_mode = mode;
  await save();
}

async function resetScale() {
  draft.value.ui_scale = 1;
  await save();
}

async function resetTimelineWidth() {
  draft.value.timeline_max_width = 820;
  await save();
}

async function pickCopilotBinary() {
  const picked = await platform.pickFile();
  if (picked) {
    draft.value.custom_copilot_path = picked;
    await save();
  }
}

function addPattern() {
  const p = newPattern.value.trim();
  if (!p) return;
  if (!draft.value.blocked_command_patterns.includes(p)) {
    draft.value.blocked_command_patterns.push(p);
    newPattern.value = '';
    void save();
  }
}

function removePattern(idx: number) {
  draft.value.blocked_command_patterns.splice(idx, 1);
  void save();
}
</script>

<template>
  <section class="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-base)]">
    <!-- Header -->
    <header class="flex h-12 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-6">
      <div class="flex items-center gap-2.5">
        <span class="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent-soft)] text-[var(--accent)]">
          <SettingsIcon class="h-4 w-4" :stroke-width="1.7" />
        </span>
        <div>
          <h2 class="text-[14px] font-semibold leading-tight text-[var(--text-primary)]">
            Configurações
          </h2>
          <p class="text-[11.5px] text-[var(--text-tertiary)]">
            Dados e configurações persistentes em <code class="font-mono">%APPDATA%\UgaWindow\</code>
          </p>
        </div>
      </div>
    </header>

    <!-- Body with category nav -->
    <div class="flex min-h-0 flex-1 overflow-hidden">
      <nav class="hidden w-56 shrink-0 flex-col gap-1 border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)]/50 p-3 md:flex">
        <button
          v-for="sec in sections"
          :key="sec.id"
          type="button"
          class="flex items-start gap-2.5 rounded-lg px-3 py-2 text-left transition"
          :class="
            activeSection === sec.id
              ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-sm ring-1 ring-[var(--border-strong)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
          "
          @click="activeSection = sec.id"
        >
          <component
            :is="sec.icon"
            class="mt-0.5 h-4 w-4 shrink-0"
            :class="activeSection === sec.id ? 'text-[var(--accent)]' : 'text-[var(--text-tertiary)]'"
            :stroke-width="1.6"
          />
          <div class="min-w-0">
            <div class="text-[12.5px] font-medium leading-snug">{{ sec.label }}</div>
            <div class="truncate text-[11px] text-[var(--text-tertiary)]">{{ sec.desc }}</div>
          </div>
        </button>
      </nav>

      <!-- Scrollable content -->
      <div class="min-w-0 flex-1 overflow-y-auto p-6">
        <!-- Mobile / narrow tabs -->
        <div class="mb-5 flex flex-wrap gap-1.5 md:hidden">
          <button
            v-for="sec in sections"
            :key="sec.id"
            type="button"
            class="inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[12px] font-medium transition"
            :class="
              activeSection === sec.id
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]'
                : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]'
            "
            @click="activeSection = sec.id"
          >
            <component :is="sec.icon" class="h-3.5 w-3.5" :stroke-width="1.6" />
            {{ sec.label }}
          </button>
        </div>

        <div class="mx-auto max-w-2xl space-y-5">
          <!-- Section 1: Copilot & Runtime -->
          <template v-if="activeSection === 'copilot'">
            <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] overflow-hidden">
              <div class="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-5 py-4">
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                      Status do GitHub Copilot
                    </span>
                    <span
                      class="rounded-full px-2 py-0.5 text-[11px] font-medium"
                      :class="
                        authSummary.tone === 'ok'
                          ? 'bg-[var(--status-green-soft)] text-[var(--status-green)]'
                          : authSummary.tone === 'accent'
                            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                            : authSummary.tone === 'warn'
                              ? 'bg-[var(--status-amber-soft)] text-[var(--status-amber)]'
                              : 'bg-[var(--status-red-soft)] text-[var(--status-red)]'
                      "
                    >
                      {{ authSummary.label }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">
                    {{ authSummary.detail }}
                  </p>
                </div>

                <div class="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)]"
                    @click="ipc.recheckAuth()"
                  >
                    <RefreshCw class="h-3.5 w-3.5" :stroke-width="1.6" />
                    Verificar Auth
                  </button>
                  <button
                    type="button"
                    class="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    @click="ipc.refreshQuota()"
                  >
                    <RefreshCw class="h-3.5 w-3.5" :stroke-width="1.6" />
                    Atualizar Cota
                  </button>
                </div>
              </div>

              <div class="p-5 space-y-3">
                <div>
                  <label class="block text-[12.5px] font-medium text-[var(--text-primary)]">
                    Caminho do binário <code class="font-mono text-[var(--accent)]">copilot.exe</code>
                  </label>
                  <p class="mt-0.5 text-[11.5px] text-[var(--text-tertiary)]">
                    Ordem padrão: <code class="font-mono">./bin/copilot.exe</code> → caminho abaixo → <code class="font-mono">PATH</code> do sistema.
                  </p>
                </div>
                <div class="flex gap-2">
                  <input
                    v-model="draft.custom_copilot_path"
                    type="text"
                    placeholder="Padrão automático (./bin/copilot.exe ou PATH)"
                    class="min-w-0 flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
                    @change="save"
                  />
                  <button
                    type="button"
                    class="shrink-0 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3.5 py-2 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)]"
                    @click="pickCopilotBinary"
                  >
                    Procurar...
                  </button>
                </div>
              </div>

              <div class="p-5 flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    Importar Histórico (VS Code &amp; Copilot CLI)
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Traga suas conversas anteriores do VS Code Copilot Agents/Chat e do CLI oficial sem sobrescrever nada.
                  </p>
                </div>
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3.5 py-2 text-[12px] font-medium text-[var(--text-primary)] transition hover:border-[var(--accent)] hover:bg-[var(--bg-hover)]"
                  @click="appStore.importHistoryModalOpen = true"
                >
                  <History class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.7" />
                  Importar conversas...
                </button>
              </div>
            </div>
          </template>

          <!-- Section 2: Appearance -->
          <template v-else-if="activeSection === 'appearance'">
            <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)]">
              <!-- Theme Cards -->
              <div class="p-5 space-y-3">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">Tema da Interface</div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Ajusta a paleta do workbench e dos blocos Shiki de código e diff.
                  </p>
                </div>

                <div class="grid grid-cols-2 gap-3">
                  <button
                    type="button"
                    class="flex items-center justify-between rounded-xl border p-3.5 text-left transition"
                    :class="
                      draft.theme_mode === 'Dark'
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)]/50'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-base)] hover:border-[var(--border-strong)]'
                    "
                    @click="setTheme('Dark')"
                  >
                    <div class="flex items-center gap-3">
                      <span class="flex h-9 w-9 items-center justify-center rounded-lg border border-[#2E374B] bg-[#0D1017] text-[#4C8BF5]">
                        <Moon class="h-4 w-4" :stroke-width="1.7" />
                      </span>
                      <div>
                        <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">Dark Modern</div>
                        <div class="text-[11px] text-[var(--text-tertiary)]">Contraste suave para foco</div>
                      </div>
                    </div>
                    <Check
                      v-if="draft.theme_mode === 'Dark'"
                      class="h-4 w-4 shrink-0 text-[var(--accent)]"
                      :stroke-width="2"
                    />
                  </button>

                  <button
                    type="button"
                    class="flex items-center justify-between rounded-xl border p-3.5 text-left transition"
                    :class="
                      draft.theme_mode === 'Light'
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)]/50'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-base)] hover:border-[var(--border-strong)]'
                    "
                    @click="setTheme('Light')"
                  >
                    <div class="flex items-center gap-3">
                      <span class="flex h-9 w-9 items-center justify-center rounded-lg border border-[#D0D7DE] bg-white text-[#2563EB]">
                        <Sun class="h-4 w-4" :stroke-width="1.7" />
                      </span>
                      <div>
                        <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">Light Clean</div>
                        <div class="text-[11px] text-[var(--text-tertiary)]">Claro e nítido para leitura</div>
                      </div>
                    </div>
                    <Check
                      v-if="draft.theme_mode === 'Light'"
                      class="h-4 w-4 shrink-0 text-[var(--accent)]"
                      :stroke-width="2"
                    />
                  </button>
                </div>
              </div>

              <!-- UI Scale -->
              <div class="flex items-center justify-between gap-6 p-5">
                <div class="min-w-0">
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">Escala da Interface</div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Dimensiona tipografia e densidade global da janela.
                  </p>
                </div>
                <div class="flex w-56 shrink-0 items-center gap-2.5">
                  <input
                    v-model.number="draft.ui_scale"
                    type="range"
                    min="0.85"
                    max="1.25"
                    step="0.05"
                    class="flex-1 accent-[var(--accent)]"
                    @change="save"
                  />
                  <span class="w-11 text-right font-mono text-[12px] font-semibold tabular-nums text-[var(--text-primary)]">
                    {{ Math.round(draft.ui_scale * 100) }}%
                  </span>
                  <button
                    v-if="Math.abs(draft.ui_scale - 1) > 0.01"
                    type="button"
                    class="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    title="Restaurar 100%"
                    @click="resetScale"
                  >
                    <RotateCcw class="h-3.5 w-3.5" :stroke-width="1.6" />
                  </button>
                </div>
              </div>

              <!-- Timeline Max Width -->
              <div class="flex items-center justify-between gap-6 p-5">
                <div class="min-w-0">
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">Largura da Timeline</div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Largura máxima da coluna central de mensagens e cards.
                  </p>
                </div>
                <div class="flex w-56 shrink-0 items-center gap-2.5">
                  <input
                    v-model.number="draft.timeline_max_width"
                    type="range"
                    min="680"
                    max="1100"
                    step="20"
                    class="flex-1 accent-[var(--accent)]"
                    @change="save"
                  />
                  <span class="w-12 text-right font-mono text-[12px] font-semibold tabular-nums text-[var(--text-primary)]">
                    {{ draft.timeline_max_width }}px
                  </span>
                  <button
                    v-if="draft.timeline_max_width !== 820"
                    type="button"
                    class="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    title="Restaurar 820px"
                    @click="resetTimelineWidth"
                  >
                    <RotateCcw class="h-3.5 w-3.5" :stroke-width="1.6" />
                  </button>
                </div>
              </div>

              <div class="p-5 flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    Importar Histórico (VS Code &amp; Copilot CLI)
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Traga suas conversas anteriores do VS Code Copilot Agents/Chat e do CLI oficial sem sobrescrever nada.
                  </p>
                </div>
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3.5 py-2 text-[12px] font-medium text-[var(--text-primary)] transition hover:border-[var(--accent)] hover:bg-[var(--bg-hover)]"
                  @click="appStore.importHistoryModalOpen = true"
                >
                  <History class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.7" />
                  Importar conversas...
                </button>
              </div>
            </div>
          </template>

          <!-- Section 3: Composer & Security -->
          <template v-else-if="activeSection === 'composer'">
            <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)]">
              <!-- Send on Enter Switch -->
              <div class="flex items-center justify-between gap-4 p-5">
                <div class="min-w-0">
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">
                    Enviar com Enter
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Quando ativo, <kbd class="font-mono">Enter</kbd> envia e <kbd class="font-mono">Shift+Enter</kbd> quebra linha.
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  :aria-checked="draft.send_on_enter"
                  class="relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition"
                  :class="
                    draft.send_on_enter
                      ? 'border-[var(--accent)] bg-[var(--accent)]'
                      : 'border-[var(--border-strong)] bg-[var(--bg-base)]'
                  "
                  @click="toggleSendOnEnter"
                >
                  <span
                    class="inline-block h-4 w-4 transform rounded-full bg-white shadow transition"
                    :class="draft.send_on_enter ? 'translate-x-6' : 'translate-x-1'"
                  />
                </button>
              </div>

              <!-- Default Permission Mode -->
              <div class="flex items-center justify-between gap-4 p-5">
                <div class="min-w-0">
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">
                    Modo de Permissão Padrão
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Define o comportamento inicial para novas sessões criadas.
                  </p>
                </div>

                <div class="inline-flex shrink-0 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] p-0.5">
                  <button
                    type="button"
                    class="rounded-md px-3 py-1 text-[12px] font-medium transition"
                    :class="
                      draft.default_permission_mode === 'Manual'
                        ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-sm'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="setDefaultPermission('Manual')"
                  >
                    Manual
                  </button>
                  <button
                    type="button"
                    class="rounded-md px-3 py-1 text-[12px] font-medium transition"
                    :class="
                      draft.default_permission_mode === 'Assisted'
                        ? 'bg-[var(--accent)]/20 text-[var(--accent)] shadow-sm'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="setDefaultPermission('Assisted')"
                  >
                    Assistido
                  </button>
                  <button
                    type="button"
                    class="rounded-md px-3 py-1 text-[12px] font-medium transition"
                    :class="
                      draft.default_permission_mode === 'Autopilot'
                        ? 'bg-[var(--accent)] text-white shadow-sm'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="setDefaultPermission('Autopilot')"
                  >
                    Aceitar tudo
                  </button>
                </div>
              </div>

              <!-- Blocked Command Patterns -->
              <div class="p-5 space-y-3">
                <div>
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">
                    Padrões de Comando Bloqueados
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Comandos que correspondam a estes termos sempre exigem aprovação explícita, mesmo em Autopilot.
                  </p>
                </div>

                <div class="flex gap-2">
                  <input
                    v-model="newPattern"
                    type="text"
                    placeholder="Ex.: rm -rf / ou git push --force"
                    class="min-w-0 flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 font-mono text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
                    @keydown.enter.prevent="addPattern"
                  />
                  <button
                    type="button"
                    :disabled="!newPattern.trim()"
                    class="inline-flex shrink-0 items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-40"
                    @click="addPattern"
                  >
                    <Plus class="h-3.5 w-3.5" :stroke-width="1.8" />
                    Adicionar
                  </button>
                </div>

                <div v-if="draft.blocked_command_patterns.length > 0" class="flex flex-wrap gap-1.5 pt-1">
                  <span
                    v-for="(pat, idx) in draft.blocked_command_patterns"
                    :key="`${pat}-${idx}`"
                    class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-base)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--text-secondary)]"
                  >
                    <span>{{ pat }}</span>
                    <button
                      type="button"
                      class="rounded p-0.5 text-[var(--text-tertiary)] hover:bg-[var(--status-red-soft)] hover:text-[var(--status-red)]"
                      title="Remover padrão"
                      @click="removePattern(idx)"
                    >
                      <Trash2 class="h-3 w-3" :stroke-width="1.6" />
                    </button>
                  </span>
                </div>
                <p v-else class="text-[11.5px] text-[var(--text-tertiary)]">
                  Nenhum padrão extra configurado (regras destrutivas nativas seguem ativas).
                </p>
              </div>
            </div>
          </template>

          <!-- Section 4: Portable & External Editor -->
          <template v-else>
            <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)]">
              <div class="p-5 space-y-2.5">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    Editor Externo (Open IDE)
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Comando opcional utilizado pelo botão <code class="font-mono">Open IDE</code> na barra superior.
                  </p>
                </div>
                <input
                  v-model="draft.external_editor_command"
                  type="text"
                  placeholder="Ex.: code --goto {file}:{line}"
                  class="w-full rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
                  @change="save"
                />
                <p v-if="appStore.externalEditorPath" class="text-[11.5px] text-[var(--text-tertiary)]">
                  Detectado no sistema: <code class="font-mono">{{ appStore.externalEditorPath }}</code>
                </p>
              </div>

              <div class="p-5 space-y-3">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    Diretórios Persistentes &amp; Binários
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Histórico, sessões e configurações ficam em <code class="font-mono">%APPDATA%\UgaWindow\</code> para sobreviver a atualizações (clique para abrir no Explorer).
                  </p>
                </div>

                <div class="grid gap-2.5 sm:grid-cols-2">
                  <button
                    v-for="item in [
                      { label: 'Dados (%APPDATA%)', path: appStore.portablePaths.data_dir },
                      { label: 'Logs (AppData/logs)', path: appStore.portablePaths.logs_dir },
                      { label: 'Binários (./bin/)', path: appStore.portablePaths.bin_dir },
                      { label: 'WebView2 (AppData/webview2)', path: appStore.portablePaths.webview2_dir },
                    ]"
                    :key="item.label"
                    type="button"
                    class="group flex min-w-0 items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] px-3.5 py-2.5 text-left transition hover:border-[var(--accent)]"
                    @click="ipc.openPathInExplorer(item.path)"
                  >
                    <div class="min-w-0 flex-1">
                      <div class="text-[12px] font-medium text-[var(--text-primary)]">
                        {{ item.label }}
                      </div>
                      <div class="mt-0.5 truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {{ item.path }}
                      </div>
                    </div>
                    <FolderOpen
                      class="h-4 w-4 shrink-0 text-[var(--text-tertiary)] transition group-hover:text-[var(--accent)]"
                      :stroke-width="1.6"
                    />
                  </button>
                </div>
              </div>

              <div class="p-5 flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    Importar Histórico (VS Code &amp; Copilot CLI)
                  </div>
                  <p class="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                    Traga suas conversas anteriores do VS Code Copilot Agents/Chat e do CLI oficial sem sobrescrever nada.
                  </p>
                </div>
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3.5 py-2 text-[12px] font-medium text-[var(--text-primary)] transition hover:border-[var(--accent)] hover:bg-[var(--bg-hover)]"
                  @click="appStore.importHistoryModalOpen = true"
                >
                  <History class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.7" />
                  Importar conversas...
                </button>
              </div>
            </div>
          </template>
        </div>
      </div>
    </div>
  </section>
</template>
