<script setup lang="ts">
import { ref, watch } from 'vue';
import {
  FolderOpen,
  Monitor,
  Palette,
  Plus,
  RefreshCw,
  Settings as SettingsIcon,
  Shield,
  Trash2,
} from 'lucide-vue-next';
import { ipc, platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import type { AppSettings } from '../types/ipc';

const appStore = useAppStore();

const draft = ref<AppSettings>({ ...appStore.settings, blocked_command_patterns: [...appStore.settings.blocked_command_patterns] });
const newPattern = ref('');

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

async function save() {
  try {
    await appStore.updateSettings(draft.value);
    appStore.showToast('Configurações salvas');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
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
  <section class="flex-1 overflow-y-auto bg-[var(--bg-base)] p-6">
    <div class="mx-auto max-w-3xl space-y-6">
      <div class="flex items-center justify-between">
        <div>
          <h2 class="flex items-center gap-2 text-[17px] font-semibold text-[var(--text-primary)]">
            <SettingsIcon class="h-4.5 w-4.5 text-[var(--accent)]" />
            Configurações do UgaWindow
          </h2>
          <p class="mt-1 text-[12.5px] text-[var(--text-secondary)]">
            Todas as preferências são salvas de forma 100% portátil em <code class="font-mono">./data/settings.json</code>.
          </p>
        </div>
      </div>

      <!-- Copilot & Sidecar -->
      <div class="rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
        <div class="flex items-center justify-between">
          <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
            GitHub Copilot & Sidecar Portátil
          </div>
          <div class="flex items-center gap-2">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="ipc.recheckAuth()"
            >
              <RefreshCw class="h-3 w-3" />
              Verificar Auth
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="ipc.refreshQuota()"
            >
              <RefreshCw class="h-3 w-3" />
              Atualizar Cota
            </button>
          </div>
        </div>

        <div>
          <label class="mb-1 block text-[12px] text-[var(--text-secondary)]">
            Caminho customizado do binário <code class="font-mono">copilot.exe</code> (opcional)
          </label>
          <div class="flex gap-2">
            <input
              v-model="draft.custom_copilot_path"
              type="text"
              placeholder="Padrão: ./bin/copilot.exe ou PATH"
              class="flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 font-mono text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              @change="save"
            />
            <button
              type="button"
              class="rounded-md border border-[var(--border)] px-3 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              @click="pickCopilotBinary"
            >
              Procurar...
            </button>
          </div>
        </div>
      </div>

      <!-- Aparência -->
      <div class="rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-4">
        <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
          <Palette class="h-4 w-4 text-[var(--accent)]" />
          Aparência & Escala
        </div>

        <div class="grid gap-4 sm:grid-cols-3">
          <div>
            <label class="mb-1 block text-[12px] text-[var(--text-secondary)]">Tema</label>
            <select
              v-model="draft.theme_mode"
              class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[12.5px] text-[var(--text-primary)] focus:outline-none"
              @change="save"
            >
              <option value="Dark">Dark Modern</option>
              <option value="Light">Light Clean</option>
            </select>
          </div>

          <div>
            <label class="mb-1 block text-[12px] text-[var(--text-secondary)]">
              Escala UI ({{ Math.round(draft.ui_scale * 100) }}%)
            </label>
            <input
              v-model.number="draft.ui_scale"
              type="range"
              min="0.85"
              max="1.25"
              step="0.05"
              class="w-full accent-[var(--accent)]"
              @change="save"
            />
          </div>

          <div>
            <label class="mb-1 block text-[12px] text-[var(--text-secondary)]">
              Largura Timeline ({{ draft.timeline_max_width }}px)
            </label>
            <input
              v-model.number="draft.timeline_max_width"
              type="range"
              min="680"
              max="1100"
              step="20"
              class="w-full accent-[var(--accent)]"
              @change="save"
            />
          </div>
        </div>
      </div>

      <!-- Composer & Permissões -->
      <div class="rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-4">
        <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
          <Shield class="h-4 w-4 text-[var(--accent)]" />
          Composer & Permissões
        </div>

        <div class="flex flex-wrap items-center justify-between gap-4">
          <label class="inline-flex items-center gap-2 text-[12.5px] text-[var(--text-primary)] cursor-pointer">
            <input
              v-model="draft.send_on_enter"
              type="checkbox"
              class="accent-[var(--accent)]"
              @change="save"
            />
            Enviar mensagem ao pressionar Enter (Shift+Enter para quebra de linha)
          </label>

          <div class="flex items-center gap-2">
            <span class="text-[12px] text-[var(--text-secondary)]">Modo padrão:</span>
            <select
              v-model="draft.default_permission_mode"
              class="rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1 text-[12px] text-[var(--text-primary)] focus:outline-none"
              @change="save"
            >
              <option value="Manual">Interativo</option>
              <option value="Autopilot">Autopilot</option>
            </select>
          </div>
        </div>

        <div>
          <label class="mb-1.5 block text-[12px] text-[var(--text-secondary)]">
            Padrões de comando bloqueados automaticamente (mesmo em Autopilot)
          </label>
          <div class="flex gap-2">
            <input
              v-model="newPattern"
              type="text"
              placeholder="Ex.: rm -rf /"
              class="flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1 font-mono text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              @keydown.enter.prevent="addPattern"
            />
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1 text-[12px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
              @click="addPattern"
            >
              <Plus class="h-3.5 w-3.5" />
              Adicionar
            </button>
          </div>
          <div class="mt-2 flex flex-wrap gap-1.5">
            <span
              v-for="(pat, idx) in draft.blocked_command_patterns"
              :key="`${pat}-${idx}`"
              class="inline-flex items-center gap-1.5 rounded border border-[var(--border)] bg-[var(--bg-base)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]"
            >
              {{ pat }}
              <button
                type="button"
                class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                @click="removePattern(idx)"
              >
                <Trash2 class="h-3 w-3" />
              </button>
            </span>
          </div>
        </div>
      </div>

      <!-- Editor Externo & Pastas Portáteis -->
      <div class="rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
        <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
          <Monitor class="h-4 w-4 text-[var(--accent)]" />
          Editor Externo & Pastas Portáteis
        </div>

        <div>
          <label class="mb-1 block text-[12px] text-[var(--text-secondary)]">
            Comando do Editor Externo (Open IDE)
          </label>
          <input
            v-model="draft.external_editor_command"
            type="text"
            placeholder="Ex.: code --goto {file}:{line}"
            class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-2.5 py-1.5 font-mono text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            @change="save"
          />
          <p v-if="appStore.externalEditorPath" class="mt-1 text-[11px] text-[var(--text-muted)]">
            Detectado: {{ appStore.externalEditorPath }}
          </p>
        </div>

        <div class="grid gap-2 pt-1 sm:grid-cols-2">
          <button
            v-for="item in [
              { label: 'Pasta ./data/', path: appStore.portablePaths.data_dir },
              { label: 'Logs ./data/logs/', path: appStore.portablePaths.logs_dir },
              { label: 'Binários ./bin/', path: appStore.portablePaths.bin_dir },
              { label: 'WebView2 ./data/webview2/', path: appStore.portablePaths.webview2_dir },
            ]"
            :key="item.label"
            type="button"
            class="flex items-center justify-between rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-3 py-2 text-left text-[12px] hover:border-[var(--accent)]"
            @click="ipc.openPathInExplorer(item.path)"
          >
            <div class="min-w-0">
              <div class="font-medium text-[var(--text-primary)]">{{ item.label }}</div>
              <div class="truncate font-mono text-[10.5px] text-[var(--text-muted)]">{{ item.path }}</div>
            </div>
            <FolderOpen class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
