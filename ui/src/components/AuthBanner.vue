<script setup lang="ts">
import { AlertTriangle, Check, Copy, ExternalLink, KeyRound, RefreshCw } from 'lucide-vue-next';
import { ref } from 'vue';
import { useAppStore } from '../stores/appStore';
import { ipc, platform } from '../services/tauri';

const appStore = useAppStore();
const copied = ref(false);

async function startLogin(mode: 'device' | 'web') {
  appStore.loginInProgress = true;
  appStore.loginStatusLines = [];
  appStore.loginUserCode = null;
  await ipc.startLogin(mode);
}

async function copyCode() {
  if (!appStore.loginUserCode) return;
  try {
    await platform.copyClipboard(appStore.loginUserCode);
    copied.value = true;
    window.setTimeout(() => (copied.value = false), 1800);
  } catch {
    // ignore clipboard errors
  }
}
</script>

<template>
  <div
    v-if="appStore.auth.kind === 'binary_missing' || appStore.auth.kind === 'unauthenticated'"
    class="mx-auto mb-3 w-full max-w-[var(--timeline-max-w)] rounded-xl border border-[var(--status-amber)] bg-[var(--bg-elevated)] p-4"
    style="box-shadow: var(--shadow-card)"
  >
    <template v-if="appStore.auth.kind === 'binary_missing'">
      <div class="flex items-center gap-2 font-semibold text-[var(--status-red)]">
        <AlertTriangle class="h-4 w-4" :stroke-width="1.6" />
        <span>Sidecar do GitHub Copilot não encontrado</span>
      </div>
      <p class="mt-1 text-[12px] text-[var(--text-secondary)]">
        Coloque <code class="font-mono">copilot.exe</code> em <code class="font-mono">./bin/</code> ao lado do executável.
      </p>
      <button
        class="mt-3 flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        @click="ipc.recheckAuth()"
      >
        <RefreshCw class="h-3.5 w-3.5" :stroke-width="1.6" />
        <span>Verificar novamente</span>
      </button>
    </template>

    <template v-else>
      <div class="flex items-center gap-2 font-semibold text-[var(--text-primary)]">
        <KeyRound class="h-4 w-4 text-[var(--accent)]" :stroke-width="1.6" />
        <span>Conecte sua conta GitHub Copilot</span>
      </div>
      <p class="mt-1 text-[12px] text-[var(--text-secondary)]">
        {{ appStore.auth.reason }}
      </p>

      <div class="mt-3 flex flex-wrap items-center gap-2">
        <button
          class="rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-60"
          :disabled="appStore.loginInProgress"
          @click="startLogin('device')"
        >
          Entrar com Código de Dispositivo
        </button>
        <button
          class="rounded-md border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)] disabled:opacity-60"
          :disabled="appStore.loginInProgress"
          @click="startLogin('web')"
        >
          Entrar via Navegador
        </button>
        <button
          class="rounded-md border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          @click="ipc.recheckAuth()"
        >
          Verificar Autenticação
        </button>
      </div>

      <div
        v-if="appStore.loginUserCode"
        class="mt-3 flex flex-wrap items-center gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-base)] px-3 py-2"
      >
        <span class="font-mono text-[13px] font-semibold text-[var(--status-amber)]">
          {{ appStore.loginUserCode }}
        </span>
        <button
          class="flex items-center gap-1 rounded border border-[var(--border-strong)] px-2 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="copyCode"
        >
          <Check v-if="copied" class="h-3 w-3 text-[var(--status-green)]" :stroke-width="1.6" />
          <Copy v-else class="h-3 w-3" :stroke-width="1.6" />
          <span>{{ copied ? 'Copiado' : 'Copiar Código' }}</span>
        </button>
        <button
          class="flex items-center gap-1 text-[11.5px] font-medium text-[var(--accent)] hover:underline"
          @click="
            platform.openExternalUrl(
              appStore.loginVerificationUri ?? 'https://github.com/login/device',
            )
          "
        >
          <span>Abrir GitHub</span>
          <ExternalLink class="h-3 w-3" :stroke-width="1.6" />
        </button>
      </div>

      <p
        v-if="appStore.loginStatusLines.length > 0"
        class="mt-2 text-[11.5px] text-[var(--text-tertiary)]"
      >
        {{ appStore.loginStatusLines[appStore.loginStatusLines.length - 1] }}
      </p>
    </template>
  </div>
</template>
