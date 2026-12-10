<script setup lang="ts">
import { computed } from 'vue';
import { CornerDownRight, ListOrdered, Pencil, Play, Trash2 } from 'lucide-vue-next';
import { ipc } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';

const appStore = useAppStore();
const sessionStore = useSessionStore();

const queue = computed(() => sessionStore.activeQueue);
const sessionId = computed(() => sessionStore.activeSessionId);

async function steerItem(itemId: string) {
  if (!sessionId.value) return;
  try {
    await ipc.steerQueuedPrompt(sessionId.value, itemId);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function editItem(itemId: string) {
  if (!sessionId.value) return;
  try {
    const taken = await ipc.takeQueuedPrompt(sessionId.value, itemId);
    if (taken) {
      sessionStore.draft = taken.prompt;
      sessionStore.attachments = [...taken.attachments];
    }
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function removeItem(itemId: string) {
  if (!sessionId.value) return;
  try {
    const next = await ipc.removeQueuedPrompt(sessionId.value, itemId);
    sessionStore.queues[sessionId.value] = next;
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function resume() {
  if (!sessionId.value) return;
  try {
    await ipc.resumeQueue(sessionId.value);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}
</script>

<template>
  <div
    v-if="queue && (queue.items.length > 0 || queue.paused)"
    class="mb-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2"
  >
    <div class="mb-1.5 flex items-center justify-between text-[11.5px]">
      <div class="flex items-center gap-1.5 font-medium text-[var(--text-secondary)]">
        <ListOrdered class="h-3.5 w-3.5 text-[var(--accent)]" />
        <span>Fila de prompts ({{ queue.items.length }})</span>
        <span
          v-if="queue.paused"
          class="rounded bg-[var(--warning)]/15 px-1.5 py-0.5 text-[10.5px] text-[var(--warning)]"
        >
          Pausada{{ queue.pause_reason ? `: ${queue.pause_reason}` : '' }}
        </span>
      </div>
      <button
        v-if="queue.paused"
        type="button"
        class="inline-flex items-center gap-1 rounded bg-[var(--accent)] px-2 py-0.5 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
        @click="resume"
      >
        <Play class="h-3 w-3" />
        Retomar fila
      </button>
    </div>

    <div class="space-y-1">
      <div
        v-for="(item, idx) in queue.items"
        :key="item.id"
        class="flex items-center gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-2.5 py-1 text-[12px]"
      >
        <span class="shrink-0 font-mono text-[10.5px] text-[var(--text-muted)]">
          #{{ idx + 1 }}
        </span>
        <span class="min-w-0 flex-1 truncate text-[var(--text-primary)]">
          {{ item.prompt }}
        </span>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            title="Enviar imediatamente (interromper turno atual)"
            @click="steerItem(item.id)"
          >
            <CornerDownRight class="h-3 w-3" />
            Steer
          </button>
          <button
            type="button"
            class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            title="Editar no composer"
            @click="editItem(item.id)"
          >
            <Pencil class="h-3 w-3" />
          </button>
          <button
            type="button"
            class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
            title="Remover da fila"
            @click="removeItem(item.id)"
          >
            <Trash2 class="h-3 w-3" />
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
