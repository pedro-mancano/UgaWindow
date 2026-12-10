<script setup lang="ts">
import { computed } from 'vue';
import { RefreshCw, Settings, Sparkles, X } from 'lucide-vue-next';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import { ipc } from '../services/tauri';

const emit = defineEmits<{
  close: [];
  openSettings: [];
}>();

const appStore = useAppStore();
const sessionStore = useSessionStore();

const quotaRatio = computed<number | null>(() => {
  const q = appStore.quota;
  if (q.percent_used !== null) return Math.min(1, Math.max(0, q.percent_used / 100));
  if (q.quota_used !== null && q.quota_limit && q.quota_limit > 0) {
    return Math.min(1, Math.max(0, q.quota_used / q.quota_limit));
  }
  return null;
});

const quotaBarColor = computed(() => {
  const r = quotaRatio.value;
  if (r === null) return 'var(--accent)';
  if (r >= 0.9) return 'var(--status-red)';
  if (r >= 0.75) return 'var(--status-amber)';
  return 'var(--accent)';
});

const quotaLabel = computed(() => {
  const q = appStore.quota;
  const r = quotaRatio.value;
  if (q.quota_used !== null && q.quota_limit !== null && r !== null) {
    const unit = q.quota_unit ?? 'créditos';
    return `${q.quota_used.toFixed(2)} / ${q.quota_limit.toFixed(2)} ${unit} (${(r * 100).toFixed(1)}%)`;
  }
  if (r !== null) return `${(r * 100).toFixed(1)}% usado`;
  return 'Não reportado pelo runtime';
});

const contextRatio = computed<number | null>(() => {
  const u = sessionStore.activeSession?.usage;
  if (!u || u.context_used === null || !u.context_limit || u.context_limit <= 0) return null;
  return Math.min(1, Math.max(0, u.context_used / u.context_limit));
});

function fmtNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

async function refresh() {
  await ipc.refreshQuota();
}
</script>

<template>
  <div
    class="fixed right-3 top-11 z-50 w-[320px] rounded-[10px] border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-3.5 text-[12px]"
    style="box-shadow: var(--shadow-popover)"
  >
    <div class="flex items-center justify-between">
      <div class="flex items-center gap-1.5 font-semibold text-[13px] text-[var(--text-primary)]">
        <Sparkles class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.6" />
        <span>Plano &amp; Cota GitHub Copilot</span>
      </div>
      <button
        class="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        @click="emit('close')"
      >
        <X class="h-3.5 w-3.5" :stroke-width="1.6" />
      </button>
    </div>

    <div class="mt-2.5 space-y-1 text-[11.5px]">
      <div class="flex justify-between gap-2">
        <span class="text-[var(--text-secondary)]">Conta</span>
        <span class="truncate font-medium text-[var(--text-primary)]">
          {{ appStore.quota.account_login ?? 'Não reportado pelo runtime' }}
        </span>
      </div>
      <div class="flex justify-between gap-2">
        <span class="text-[var(--text-secondary)]">Plano</span>
        <span class="truncate font-medium text-[var(--text-primary)]">
          {{ appStore.quota.plan_name ?? 'Não reportado pelo runtime' }}
        </span>
      </div>
    </div>

    <div class="mt-3">
      <div class="flex items-center justify-between text-[11.5px]">
        <span class="text-[var(--text-secondary)]">Cota Mensal</span>
        <span class="tabular-nums font-medium text-[var(--text-primary)]">{{ quotaLabel }}</span>
      </div>
      <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-hover)]">
        <div
          class="h-full rounded-full transition-all duration-150"
          :style="{
            width: `${(quotaRatio ?? 0) * 100}%`,
            backgroundColor: quotaBarColor,
          }"
        />
      </div>
      <div v-if="appStore.quota.reset_date" class="mt-1 text-[11px] text-[var(--text-tertiary)]">
        Renovação: {{ appStore.quota.reset_date }}
      </div>
      <div
        v-if="appStore.quota.fusion_discount_note"
        class="mt-0.5 text-[11px] text-[var(--text-tertiary)]"
      >
        {{ appStore.quota.fusion_discount_note }}
      </div>
    </div>

    <div v-if="sessionStore.activeSession" class="mt-3 border-t border-[var(--border-subtle)] pt-2.5">
      <div class="mb-1.5 text-[11px] font-medium uppercase tracking-wide text-[var(--text-tertiary)]">
        Sessão Atual
      </div>
      <div class="space-y-1 text-[11.5px]">
        <div class="flex justify-between">
          <span class="text-[var(--text-secondary)]">Contexto</span>
          <span class="tabular-nums text-[var(--text-primary)]">
            <template
              v-if="
                sessionStore.activeSession.usage.context_used !== null &&
                sessionStore.activeSession.usage.context_limit
              "
            >
              {{ fmtNum(sessionStore.activeSession.usage.context_used) }} /
              {{ fmtNum(sessionStore.activeSession.usage.context_limit) }}
              ({{ Math.round((contextRatio ?? 0) * 100) }}%)
            </template>
            <template v-else>—</template>
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-secondary)]">Tokens (In / Out)</span>
          <span class="tabular-nums text-[var(--text-primary)]">
            <template v-if="sessionStore.activeSession.usage.has_token_data">
              {{ fmtNum(sessionStore.activeSession.usage.total_input_tokens) }} /
              {{ fmtNum(sessionStore.activeSession.usage.total_output_tokens) }}
            </template>
            <template v-else>—</template>
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-secondary)]">Créditos na sessão</span>
          <span class="tabular-nums text-[var(--text-primary)]">
            {{
              sessionStore.activeSession.usage.total_credits !== null
                ? `${sessionStore.activeSession.usage.total_credits.toFixed(2)} créditos`
                : '—'
            }}
          </span>
        </div>
      </div>
    </div>

    <div class="mt-3 flex items-center gap-2 border-t border-[var(--border-subtle)] pt-2.5">
      <button
        class="flex flex-1 items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 text-[11.5px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-60"
        :disabled="appStore.quota.loading"
        @click="refresh"
      >
        <RefreshCw
          class="h-3 w-3"
          :class="{ 'animate-spin': appStore.quota.loading }"
          :stroke-width="1.6"
        />
        <span>{{ appStore.quota.loading ? 'Atualizando...' : 'Atualizar' }}</span>
      </button>
      <button
        class="flex items-center gap-1 rounded-md border border-[var(--border-strong)] bg-[var(--bg-base)] px-2.5 py-1.5 text-[11.5px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-hover)]"
        @click="emit('openSettings')"
      >
        <Settings class="h-3 w-3" :stroke-width="1.6" />
        <span>Conta</span>
      </button>
    </div>
  </div>
</template>
