<script setup lang="ts">
import { shallowRef } from 'vue';
import { Loader2, Play, Plus, ShieldCheck, Trash2, Zap } from 'lucide-vue-next';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import { useSessionStore } from '../stores/sessionStore';

const appStore = useAppStore();
const customizationsStore = useCustomizationsStore();
const sessionStore = useSessionStore();

const showForm = shallowRef(false);
const title = shallowRef('');
const prompt = shallowRef('');
const autopilot = shallowRef(true);
const creating = shallowRef(false);
const runningId = shallowRef<string | null>(null);

async function create() {
  const t = title.value.trim();
  const p = prompt.value.trim();
  if (!t || !p || creating.value) return;
  creating.value = true;
  try {
    customizationsStore.automations = await ipc.createAutomation(t, p, autopilot.value);
    title.value = '';
    prompt.value = '';
    showForm.value = false;
    appStore.showToast(`Automação "${t}" criada`);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    creating.value = false;
  }
}

async function runNow(id: string) {
  if (runningId.value) return;
  runningId.value = id;
  try {
    const sess = await ipc.runAutomation(id);
    sessionStore.upsertSession(sess);
    sessionStore.activeSessionId = sess.id;
    appStore.pushNav({ kind: 'session', sessionId: sess.id });
    appStore.showToast(`Automação "${sess.title}" iniciada`);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    runningId.value = null;
  }
}

async function remove(id: string) {
  try {
    customizationsStore.automations = await ipc.deleteAutomation(id);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}
</script>

<template>
  <section class="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-base)]">
    <header class="flex h-12 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-6">
      <div class="flex items-center gap-2.5">
        <span class="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent-soft)] text-[var(--accent)]">
          <Zap class="h-4 w-4" :stroke-width="1.7" />
        </span>
        <div>
          <h2 class="text-[14px] font-semibold leading-tight text-[var(--text-primary)]">
            Automações (1-Clique)
          </h2>
          <p class="text-[11.5px] text-[var(--text-tertiary)]">
            Rotinas reutilizáveis que disparam novas sessões do Copilot instantaneamente
          </p>
        </div>
      </div>

      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)]"
        @click="showForm = !showForm"
      >
        <Plus class="h-3.5 w-3.5" :stroke-width="1.8" />
        {{ showForm ? 'Fechar' : 'Nova Automação' }}
      </button>
    </header>

    <div class="min-w-0 flex-1 overflow-y-auto p-6">
      <div class="mx-auto max-w-3xl space-y-4">
        <!-- Create form -->
        <div
          v-if="showForm"
          class="rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-5 space-y-3"
        >
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">
            Nova Automação
          </div>
          <input
            v-model="title"
            type="text"
            placeholder="Título (ex.: Auditoria de Segurança e Testes)"
            class="w-full rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-2 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
          />
          <textarea
            v-model="prompt"
            rows="3"
            placeholder="Prompt completo que será enviado ao Copilot..."
            class="w-full resize-y rounded-lg border border-[var(--border-strong)] bg-[var(--bg-base)] px-3 py-2 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)]"
          />
          <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
            <button
              type="button"
              class="inline-flex items-center gap-2 text-[12.5px] text-[var(--text-secondary)]"
              @click="autopilot = !autopilot"
            >
              <span
                role="switch"
                :aria-checked="autopilot"
                class="relative inline-flex h-5 w-9 items-center rounded-full border transition"
                :class="
                  autopilot
                    ? 'border-[var(--accent)] bg-[var(--accent)]'
                    : 'border-[var(--border-strong)] bg-[var(--bg-base)]'
                "
              >
                <span
                  class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow transition"
                  :class="autopilot ? 'translate-x-4.5' : 'translate-x-0.5'"
                />
              </span>
              <ShieldCheck class="h-3.5 w-3.5 text-[var(--accent)]" :stroke-width="1.6" />
              <span>Executar em Autopilot</span>
            </button>

            <div class="flex items-center gap-2">
              <button
                type="button"
                class="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                @click="showForm = false"
              >
                Cancelar
              </button>
              <button
                type="button"
                :disabled="!title.trim() || !prompt.trim() || creating"
                class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                @click="create"
              >
                <Plus class="h-3.5 w-3.5" />
                Salvar Automação
              </button>
            </div>
          </div>
        </div>

        <!-- List -->
        <div
          v-if="customizationsStore.automations.length === 0"
          class="rounded-xl border border-dashed border-[var(--border-strong)] p-10 text-center"
        >
          <Zap class="mx-auto h-7 w-7 text-[var(--text-tertiary)]" :stroke-width="1.5" />
          <p class="mt-2 text-[13px] font-medium text-[var(--text-primary)]">
            Nenhuma automação salva ainda
          </p>
          <p class="mt-1 text-[12px] text-[var(--text-secondary)]">
            Crie prompts recorrentes para revisar código, rodar testes ou gerar releases em 1 clique.
          </p>
        </div>

        <div v-else class="space-y-2.5">
          <div
            v-for="item in customizationsStore.automations"
            :key="item.id"
            class="flex min-w-0 items-start justify-between gap-4 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 transition hover:border-[var(--border-strong)]"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                  {{ item.title }}
                </span>
                <span
                  v-if="item.autopilot"
                  class="shrink-0 rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--accent)]"
                >
                  Autopilot
                </span>
              </div>
              <p class="mt-1 line-clamp-2 whitespace-pre-wrap break-words text-[12.5px] text-[var(--text-secondary)]">
                {{ item.prompt }}
              </p>
            </div>

            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                :disabled="runningId === item.id"
                class="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-60"
                @click="runNow(item.id)"
              >
                <Loader2 v-if="runningId === item.id" class="h-3.5 w-3.5 animate-spin" :stroke-width="1.8" />
                <Play v-else class="h-3.5 w-3.5" :stroke-width="1.8" />
                {{ runningId === item.id ? 'Iniciando...' : 'Executar' }}
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--border-subtle)] p-1.5 text-[var(--text-tertiary)] transition hover:border-[var(--danger)]/50 hover:bg-[var(--status-red-soft)] hover:text-[var(--danger)]"
                title="Remover automação"
                @click="remove(item.id)"
              >
                <Trash2 class="h-3.5 w-3.5" :stroke-width="1.6" />
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
