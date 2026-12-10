<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  AlertCircle,
  ArrowDown,
  Check,
  Copy,
  FolderOpen,
  GitFork,
  Loader2,
  MessageSquarePlus,
  Paperclip,
  Pencil,
  Plus,
  RotateCcw,
  Sparkles,
  Square,
  Undo2,
} from 'lucide-vue-next';
import { ipc, platform } from '../services/tauri';
import { useAppStore } from '../stores/appStore';
import { useSessionStore } from '../stores/sessionStore';
import AssistantMessage from './AssistantMessage.vue';
import AuthBanner from './AuthBanner.vue';
import Composer from './Composer.vue';
import PermissionCard from './PermissionCard.vue';
import PlanChecklistCard from './PlanChecklistCard.vue';
import QueueBar from './QueueBar.vue';

const appStore = useAppStore();
const sessionStore = useSessionStore();

const scrollContainerRef = ref<HTMLElement | null>(null);
const timelineContentRef = ref<HTMLElement | null>(null);
const isNearBottom = ref(true);
const copiedError = ref(false);
const nowMs = ref(Date.now());
let timerHandle: ReturnType<typeof setInterval> | null = null;
let resizeObserver: ResizeObserver | null = null;
let programmaticScrollUntil = 0;

const session = computed(() => sessionStore.activeSession);
const isBusy = computed(() =>
  session.value ? sessionStore.isSessionBusy(session.value) : false,
);
const lastUserMessage = computed(() => {
  const msgs = session.value?.messages ?? [];
  for (let i = msgs.length - 1; i >= 0; i--) {
    if (msgs[i]?.role === 'User') return msgs[i];
  }
  return null;
});

const statusSummary = computed(() => {
  const st = session.value?.status;
  if (!st || typeof st === 'string') return '';
  if ('Working' in st) return st.Working.summary;
  if ('AwaitingPermission' in st) return st.AwaitingPermission.summary;
  return '';
});

const sessionError = computed(() => {
  const st = session.value?.status;
  if (st && typeof st === 'object' && 'Error' in st) {
    return st.Error.message;
  }
  return null;
});

const elapsedSeconds = computed(() => {
  if (!session.value || !isBusy.value) return null;
  const started = sessionStore.turnStartedMs[session.value.id];
  if (!started) return null;
  return Math.max(0, Math.floor((nowMs.value - started) / 1000));
});

onMounted(() => {
  timerHandle = setInterval(() => {
    if (isBusy.value) {
      nowMs.value = Date.now();
    }
  }, 500);
});

onUnmounted(() => {
  if (timerHandle) clearInterval(timerHandle);
  if (resizeObserver) {
    resizeObserver.disconnect();
    resizeObserver = null;
  }
});

function cancelProgrammaticScroll() {
  programmaticScrollUntil = 0;
}

function handleScroll() {
  const el = scrollContainerRef.value;
  if (!el) return;
  const dist = el.scrollHeight - el.scrollTop - el.clientHeight;
  if (Date.now() < programmaticScrollUntil) {
    if (dist <= 96) {
      isNearBottom.value = true;
      programmaticScrollUntil = 0;
    }
    return;
  }
  isNearBottom.value = dist <= 96;
}

function scrollToBottom(smooth = true) {
  const el = scrollContainerRef.value;
  if (!el) return;
  isNearBottom.value = true;
  if (smooth) {
    programmaticScrollUntil = Date.now() + 600;
    el.scrollTo({
      top: el.scrollHeight,
      behavior: 'smooth',
    });
  } else {
    programmaticScrollUntil = 0;
    el.scrollTop = el.scrollHeight;
  }
}

watch(
  timelineContentRef,
  (el) => {
    if (resizeObserver) {
      resizeObserver.disconnect();
      resizeObserver = null;
    }
    if (!el || typeof ResizeObserver === 'undefined') return;
    resizeObserver = new ResizeObserver(() => {
      if (isNearBottom.value) {
        scrollToBottom(false);
      }
    });
    resizeObserver.observe(el);
  },
  { immediate: true },
);

watch(
  () => session.value?.id,
  () => {
    isNearBottom.value = true;
    void nextTick(() => scrollToBottom(false));
  },
);

watch(
  () => {
    const msgs = session.value?.messages;
    const last = msgs?.[msgs.length - 1];
    const lastBlock = last?.blocks?.[last.blocks.length - 1];
    let blockTailWeight = 0;
    if (lastBlock) {
      if ('Text' in lastBlock) {
        blockTailWeight = lastBlock.Text.length;
      } else if ('Activities' in lastBlock) {
        const lastAct = lastBlock.Activities[lastBlock.Activities.length - 1];
        blockTailWeight =
          lastBlock.Activities.length * 1000 +
          (lastAct ? lastAct.output_preview.length + lastAct.title.length : 0);
      }
    }
    return [
      msgs?.length ?? 0,
      last?.content.length ?? 0,
      last?.blocks.length ?? 0,
      blockTailWeight,
      session.value?.plan.steps.length ?? 0,
      sessionStore.activePermission?.id ?? '',
      isBusy.value,
    ];
  },
  () => {
    if (isNearBottom.value) {
      void nextTick(() => scrollToBottom(false));
    }
  },
);

async function copySessionError(text: string) {
  try {
    await platform.copyClipboard(text);
    copiedError.value = true;
    appStore.showToast('Erro copiado para a área de transferência');
    setTimeout(() => {
      copiedError.value = false;
    }, 1500);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function openFolder() {
  try {
    const picked = await platform.pickFolder();
    if (!picked) return;
    const sess = await sessionStore.openProjectFolder(picked);
    appStore.pushNav({ kind: 'session', sessionId: sess.id });
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function startFreeChat() {
  try {
    const sess = await sessionStore.createChatSession();
    appStore.pushNav({ kind: 'session', sessionId: sess.id });
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function restartCurrent() {
  if (!session.value) return;
  try {
    const restarted = await ipc.restartSession(session.value.id);
    sessionStore.upsertSession(restarted);
    appStore.showToast('Sessão reiniciada');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

const armedRestoreId = ref<string | null>(null);
let armedRestoreTimer: ReturnType<typeof setTimeout> | null = null;

function armOrRestore(targetId: string) {
  if (!session.value || isBusy.value) return;
  if (armedRestoreId.value !== targetId) {
    armedRestoreId.value = targetId;
    if (armedRestoreTimer) clearTimeout(armedRestoreTimer);
    armedRestoreTimer = setTimeout(() => {
      armedRestoreId.value = null;
    }, 3200);
    return;
  }
  armedRestoreId.value = null;
  if (armedRestoreTimer) {
    clearTimeout(armedRestoreTimer);
    armedRestoreTimer = null;
  }
  void executeRestore(targetId);
}

async function executeRestore(messageId: string) {
  if (!session.value) return;
  try {
    await sessionStore.restoreToMessage(session.value.id, messageId);
    appStore.showToast('Conversa e arquivos restaurados para o checkpoint');
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function forkCurrent(upToMessageId: string | null = null) {
  if (!session.value) return;
  try {
    const forked = await sessionStore.forkSession(session.value.id, upToMessageId, false);
    appStore.pushNav({ kind: 'session', sessionId: forked.id });
    appStore.showToast(`Fork criado: ${forked.title}`);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

async function cancelTurn() {
  if (!session.value) return;
  try {
    await ipc.cancelTurn(session.value.id);
  } catch (err) {
    appStore.showToast(String(err), true);
  }
}

function useStarterPrompt(text: string) {
  sessionStore.draft = text;
}

const editingMsgId = ref<string | null>(null);
const editingText = ref('');
const savingEdit = ref(false);

function startEditMessage(msgId: string, content: string) {
  editingMsgId.value = msgId;
  editingText.value = content;
}

function cancelEditMessage() {
  editingMsgId.value = null;
  editingText.value = '';
}

async function submitEditMessage(msgId: string) {
  if (!session.value || savingEdit.value) return;
  const text = editingText.value.trim();
  if (!text) return;
  savingEdit.value = true;
  try {
    editingMsgId.value = null;
    await ipc.editAndResendMessage(session.value.id, msgId, text);
  } catch (err) {
    appStore.showToast(String(err), true);
  } finally {
    savingEdit.value = false;
  }
}
</script>

<template>
  <section class="flex min-w-0 flex-1 flex-col bg-[var(--bg-base)]">
    <AuthBanner />

    <!-- Session sub-header -->
    <div
      v-if="session"
      class="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-4"
    >
      <div class="flex min-w-0 items-center gap-2">
        <h2 class="truncate text-[13px] font-semibold text-[var(--text-primary)]">
          {{ session.title }}
        </h2>
        <span
          v-if="isBusy"
          class="inline-flex items-center gap-1 rounded-full bg-[var(--accent)]/12 px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]"
        >
          <Loader2 class="h-3 w-3 animate-spin" />
          Trabalhando
        </span>
        <span
          v-else-if="session.status === 'Done'"
          class="rounded-full bg-[var(--success)]/12 px-2 py-0.5 text-[11px] font-medium text-[var(--success)]"
        >
          Concluído
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1">
        <button
          v-if="lastUserMessage && !isBusy"
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-[11.5px] transition"
          :class="
            armedRestoreId === lastUserMessage.id
              ? 'bg-[var(--status-amber-soft)] text-[var(--status-amber)] font-medium'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
          "
          title="Restaura conversa e arquivos para antes do último turno (clique novamente para confirmar)"
          @click="armOrRestore(lastUserMessage.id)"
        >
          <Undo2 class="h-3.5 w-3.5" />
          {{ armedRestoreId === lastUserMessage.id ? 'Confirmar restore?' : 'Desfazer turno' }}
        </button>

        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Criar Fork (duplicar sessão a partir deste ponto)"
          @click="forkCurrent(null)"
        >
          <GitFork class="h-3.5 w-3.5" />
          Fork
        </button>

        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          title="Recomeçar sessão mantendo o workspace"
          @click="restartCurrent"
        >
          <RotateCcw class="h-3.5 w-3.5" />
          Recomeçar
        </button>
      </div>
    </div>

    <!-- Empty state (no session or empty messages) -->
    <div
      v-if="!session || session.messages.length === 0"
      class="flex flex-1 flex-col items-center justify-center overflow-y-auto px-6 py-8"
    >
      <div class="w-full" style="max-width: var(--timeline-max-w)">
        <div class="mb-6 text-center">
          <div
            class="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] text-[var(--accent)] shadow-sm"
          >
            <Sparkles class="h-5 w-5" />
          </div>
          <h1 class="text-[20px] font-semibold tracking-tight text-[var(--text-primary)]">
            UgaWindow · GitHub Copilot
          </h1>
          <p class="mt-1 text-[13px] text-[var(--text-secondary)]">
            Mission control portátil para sessões assíncronas, diffs e execução local.
          </p>
        </div>

        <div v-if="!session" class="flex flex-wrap justify-center gap-2.5">
          <button
            type="button"
            class="inline-flex items-center gap-2 rounded-lg bg-[var(--accent)] px-4 py-2 text-[13px] font-medium text-white hover:bg-[var(--accent-hover)]"
            @click="startFreeChat"
          >
            <MessageSquarePlus class="h-4 w-4" />
            Iniciar Chat (sem projeto)
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-2 text-[13px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            @click="openFolder"
          >
            <FolderOpen class="h-4 w-4" />
            Abrir pasta de projeto
          </button>
          <button
            v-if="sessionStore.projects.length > 0"
            type="button"
            class="inline-flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-2 text-[13px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            @click="sessionStore.createSession(sessionStore.projects[0]!.id, false)"
          >
            <Plus class="h-4 w-4" />
            Nova sessão em {{ sessionStore.projects[0]!.name }}
          </button>
        </div>

        <template v-else>
          <div class="mb-4 flex flex-wrap justify-center gap-2">
            <button
              type="button"
              class="rounded-full border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-1 text-[12px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
              @click="useStarterPrompt('Analise a arquitetura deste projeto e resuma os principais módulos.')"
            >
              Analisar arquitetura
            </button>
            <button
              type="button"
              class="rounded-full border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-1 text-[12px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
              @click="useStarterPrompt('Rode os testes do projeto e corrija eventuais falhas encontradas.')"
            >
              Rodar e corrigir testes
            </button>
            <button
              type="button"
              class="rounded-full border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-1 text-[12px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
              @click="useStarterPrompt('Revise os arquivos alterados recentemente em busca de bugs ou melhorias.')"
            >
              Revisar alterações
            </button>
          </div>
          <Composer />
        </template>
      </div>
    </div>

    <!-- Active timeline -->
    <template v-else>
      <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        <div
          ref="scrollContainerRef"
          class="min-w-0 flex-1 overflow-x-hidden overflow-y-auto px-5 py-5"
          @scroll="handleScroll"
          @wheel.passive="cancelProgrammaticScroll"
          @touchstart.passive="cancelProgrammaticScroll"
        >
          <div
            ref="timelineContentRef"
            class="mx-auto min-w-0 w-full space-y-5"
            style="max-width: var(--timeline-max-w)"
          >
          <template v-for="msg in session.messages" :key="msg.id">
            <!-- User message -->
            <div v-if="msg.role === 'User'" class="group flex min-w-0 flex-col items-end gap-1">
              <div
                v-if="editingMsgId === msg.id"
                class="min-w-0 w-full max-w-[85%] rounded-xl border border-[var(--accent)] bg-[var(--bg-surface)] p-3"
              >
                <textarea
                  v-model="editingText"
                  rows="3"
                  class="w-full resize-y bg-transparent text-[13.5px] leading-[1.5] text-[var(--text-primary)] focus:outline-none"
                  @keydown.ctrl.enter.prevent="submitEditMessage(msg.id)"
                  @keydown.esc.prevent="cancelEditMessage"
                />
                <div class="mt-2 flex items-center justify-end gap-2">
                  <button
                    type="button"
                    class="rounded-md border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    @click="cancelEditMessage"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    :disabled="!editingText.trim() || savingEdit"
                    class="rounded-md bg-[var(--accent)] px-3 py-1 text-[11.5px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-40"
                    @click="submitEditMessage(msg.id)"
                  >
                    Salvar e Reenviar
                  </button>
                </div>
              </div>

              <div
                v-else
                class="min-w-0 max-w-[85%] overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[13.5px] leading-[1.5] text-[var(--text-primary)] select-text"
              >
                <div class="whitespace-pre-wrap break-words">{{ msg.content }}</div>
                <div
                  v-if="msg.attachments.length > 0"
                  class="mt-2 flex flex-wrap gap-1.5"
                >
                  <span
                    v-for="att in msg.attachments"
                    :key="att.abs_path"
                    class="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]"
                  >
                    <Paperclip class="h-3 w-3" />
                    {{ att.display_name }}
                  </span>
                </div>
              </div>

              <div
                v-if="editingMsgId !== msg.id && !isBusy"
                class="flex items-center gap-1 opacity-0 transition group-hover:opacity-100"
              >
                <button
                  type="button"
                  class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-[var(--text-muted)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  title="Editar mensagem e reenviar"
                  @click="startEditMessage(msg.id, msg.content)"
                >
                  <Pencil class="h-3 w-3" />
                  Editar
                </button>
                <button
                  type="button"
                  class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-[var(--text-muted)] transition hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  title="Criar Fork da sessão mantendo histórico até este turno"
                  @click="forkCurrent(msg.id)"
                >
                  <GitFork class="h-3 w-3" />
                  Fork daqui
                </button>
                <button
                  type="button"
                  class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] transition"
                  :class="
                    armedRestoreId === msg.id
                      ? 'bg-[var(--status-amber-soft)] text-[var(--status-amber)] font-medium'
                      : 'text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                  "
                  title="Restaurar conversa e arquivos para antes deste turno"
                  @click="armOrRestore(msg.id)"
                >
                  <Undo2 class="h-3 w-3" />
                  {{ armedRestoreId === msg.id ? 'Confirmar?' : 'Restaurar' }}
                </button>
              </div>
            </div>

            <!-- System notice -->
            <div
              v-else-if="msg.role === 'System'"
              class="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-3 py-1.5 text-[12px] text-[var(--text-muted)]"
            >
              {{ msg.content }}
            </div>

            <!-- Assistant message -->
            <AssistantMessage v-else :message="msg" />
          </template>

          <!-- Live execution status bar -->
          <div
            v-if="isBusy"
            class="flex min-w-0 items-center justify-between gap-3 rounded-xl border border-[var(--accent)]/30 bg-[var(--accent-soft)]/50 px-3.5 py-2 text-[12px]"
          >
            <div class="flex min-w-0 items-center gap-2.5">
              <span class="relative flex h-2.5 w-2.5 shrink-0">
                <span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-[var(--accent)] opacity-60" />
                <span class="relative inline-flex h-2.5 w-2.5 rounded-full bg-[var(--accent)]" />
              </span>
              <span class="min-w-0 truncate font-medium text-[var(--text-primary)]">
                {{ statusSummary || 'Processando turno...' }}
              </span>
              <span
                v-if="elapsedSeconds !== null"
                class="shrink-0 rounded bg-[var(--bg-base)]/70 px-1.5 py-0.5 font-mono text-[11px] tabular-nums text-[var(--text-secondary)]"
              >
                {{ elapsedSeconds }}s
              </span>
            </div>

            <button
              type="button"
              class="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-strong)] bg-[var(--bg-base)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:border-[var(--danger)]/50 hover:text-[var(--danger)]"
              @click="cancelTurn"
            >
              <Square class="h-2.5 w-2.5 fill-current" />
              Parar
            </button>
          </div>

          <!-- Plan Checklist -->
          <PlanChecklistCard
            v-if="session.plan.steps.length > 0"
            :plan="session.plan"
          />

          <!-- Pending Permission Card -->
          <PermissionCard
            v-if="sessionStore.activePermission"
            :request="sessionStore.activePermission"
          />

          <!-- Session Error Banner -->
          <div
            v-if="sessionError"
            class="flex items-start justify-between gap-3 rounded-lg border border-[var(--danger)]/50 bg-[var(--danger)]/10 p-3 text-[12.5px] text-[var(--danger)]"
          >
            <div class="flex min-w-0 items-start gap-2">
              <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
              <div class="min-w-0 select-text whitespace-pre-wrap break-words font-mono text-[12px]">
                {{ sessionError }}
              </div>
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded border border-[var(--danger)]/40 bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                @click="copySessionError(sessionError)"
              >
                <Check v-if="copiedError" class="h-3 w-3 text-[var(--success)]" />
                <Copy v-else class="h-3 w-3" />
                {{ copiedError ? 'Copiado' : 'Copiar' }}
              </button>
              <button
                type="button"
                class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                @click="appStore.toggleRightPanel('logs')"
              >
                Ver Logs
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- Scroll to bottom floating button (overlaid cleanly outside scroll flow) -->
      <button
        v-if="!isNearBottom"
        type="button"
        class="absolute bottom-4 left-1/2 z-20 inline-flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3.5 py-1.5 text-[11.5px] font-medium text-[var(--text-primary)] shadow-lg transition hover:border-[var(--accent)] hover:bg-[var(--bg-hover)]"
        @click="scrollToBottom(true)"
      >
        <ArrowDown class="h-3.5 w-3.5 text-[var(--accent)]" />
        Voltar ao final
      </button>
    </div>

      <!-- Docked Queue + Composer -->
      <div class="shrink-0 border-t border-[var(--border-subtle)] px-5 py-3">
        <div class="mx-auto" style="max-width: var(--timeline-max-w)">
          <QueueBar />
          <Composer />
        </div>
      </div>
    </template>
  </section>
</template>
