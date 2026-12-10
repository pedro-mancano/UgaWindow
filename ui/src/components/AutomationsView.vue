<script setup lang="ts">
import { ref } from 'vue';
import { Play, Plus, ShieldCheck, Trash2, Zap } from 'lucide-vue-next';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useCustomizationsStore } from '../stores/customizationsStore';
import { useSessionStore } from '../stores/sessionStore';

const appStore = useAppStore();
const customizationsStore = useCustomizationsStore();
const sessionStore = useSessionStore();

const title = ref('');
const prompt = ref('');
const autopilot = ref(true);
const creating = ref(false);

async function create() {
  const t = title.value.trim();
  const p = prompt.value.trim();
  if (!t || !p || creating.value) return;
  creating.value = true;
  try {
    customizationsStore.automations = await ipc.createAutomation(t, p, autopilot.value);
    title.value = '';
    prompt.value = '';
    appStore.showToast(`Automação "${t}" criada`);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    creating.value = false;
  }
}

async function runNow(id: string) {
  try {
    const sess = await ipc.runAutomation(id);
    sessionStore.upsertSession(sess);
    sessionStore.activeSessionId = sess.id;
    appStore.pushNav({ kind: 'session', sessionId: sess.id });
  } catch (err) {
    appStore.showToast(String(err), true);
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
  <section class="flex-1 overflow-y-auto bg-[var(--bg-base)] p-6">
    <div class="mx-auto max-w-3xl space-y-6">
      <div>
        <h2 class="flex items-center gap-2 text-[17px] font-semibold text-[var(--text-primary)]">
          <Zap class="h-4.5 w-4.5 text-[var(--accent)]" />
          Automações (1-Clique)
        </h2>
        <p class="mt-1 text-[12.5px] text-[var(--text-secondary)]">
          Salve prompts recorrentes para disparar novas sessões do Copilot instantaneamente.
        </p>
      </div>

      <!-- Create form -->
      <div class="rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
        <div class="text-[13px] font-semibold text-[var(--text-primary)]">
          Nova Automação
        </div>
        <input
          v-model="title"
          type="text"
          placeholder="Título (ex.: Auditoria de Segurança e Testes)"
          class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-3 py-1.5 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
        <textarea
          v-model="prompt"
          rows="3"
          placeholder="Prompt completo que será enviado ao Copilot..."
          class="w-full resize-y rounded-md border border-[var(--border)] bg-[var(--bg-base)] px-3 py-2 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
        <div class="flex items-center justify-between">
          <label class="inline-flex items-center gap-2 text-[12.5px] text-[var(--text-secondary)] cursor-pointer">
            <input v-model="autopilot" type="checkbox" class="accent-[var(--accent)]" />
            <ShieldCheck class="h-3.5 w-3.5 text-[var(--accent)]" />
            Executar em Autopilot
          </label>
          <button
            type="button"
            :disabled="!title.trim() || !prompt.trim() || creating"
            class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-[12.5px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
            @click="create"
          >
            <Plus class="h-3.5 w-3.5" />
            Criar Automação
          </button>
        </div>
      </div>

      <!-- List -->
      <div class="space-y-2.5">
        <div
          v-if="customizationsStore.automations.length === 0"
          class="rounded-lg border border-dashed border-[var(--border)] p-8 text-center text-[12.5px] text-[var(--text-muted)]"
        >
          Nenhuma automação salva ainda.
        </div>

        <div
          v-for="item in customizationsStore.automations"
          :key="item.id"
          class="flex items-start justify-between gap-4 rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <span class="font-semibold text-[13.5px] text-[var(--text-primary)]">
                {{ item.title }}
              </span>
              <span
                v-if="item.autopilot"
                class="rounded bg-[var(--accent)]/12 px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--accent)]"
              >
                Autopilot
              </span>
            </div>
            <p class="mt-1 line-clamp-2 whitespace-pre-wrap text-[12.5px] text-[var(--text-secondary)]">
              {{ item.prompt }}
            </p>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[var(--accent-hover)]"
              @click="runNow(item.id)"
            >
              <Play class="h-3.5 w-3.5" />
              Executar
            </button>
            <button
              type="button"
              class="rounded-md border border-[var(--border)] p-1.5 text-[var(--text-muted)] hover:border-[var(--danger)] hover:text-[var(--danger)]"
              title="Remover automação"
              @click="remove(item.id)"
            >
              <Trash2 class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
