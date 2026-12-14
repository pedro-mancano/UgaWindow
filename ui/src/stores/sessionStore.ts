import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import { ipc, type WorkspaceFilesUpdatedPayload } from '../services/tauri';
import type {
  ActivityKind,
  AgentActivity,
  ChangesUpdatedPayload,
  FileAttachment,
  FileChange,
  IndexedFile,
  PermissionDecisionInput,
  PermissionRequest,
  Project,
  PromptQueueState,
  RestoreSessionResult,
  Session,
  SessionConfigPatch,
  SessionStreamEvent,
} from '../types/ipc';

export const NIL_PROJECT_ID = '00000000-0000-0000-0000-000000000000';

export interface ViewerState {
  absPath: string | null;
  relDisplay: string;
  content: string;
  editMode: boolean;
  dirty: boolean;
  jumpToLine: number | null;
  error: string | null;
}

export const useSessionStore = defineStore('session', () => {
  const projects = ref<Project[]>([]);
  const sessions = ref<Session[]>([]);
  const activeSessionId = ref<string | null>(null);
  const branches = ref<Record<string, string | null>>({});
  const changesBySession = ref<Record<string, FileChange[]>>({});
  const queues = ref<Record<string, PromptQueueState>>({});
  const pendingPermissions = ref<Record<string, PermissionRequest>>({});
  const workspaceFilesBySession = ref<Record<string, IndexedFile[]>>({});
  const turnStartedMs = ref<Record<string, number>>({});

  // Composer draft por app
  const draft = ref('');
  const attachments = ref<FileAttachment[]>([]);

  // File viewer state
  const viewer = ref<ViewerState>({
    absPath: null,
    relDisplay: '',
    content: '',
    editMode: false,
    dirty: false,
    jumpToLine: null,
    error: null,
  });

  const activeSession = computed(
    () => sessions.value.find((s) => s.id === activeSessionId.value) ?? null,
  );

  const activeQueue = computed<PromptQueueState>(() => {
    const sid = activeSessionId.value;
    if (!sid) return { items: [], paused: false, pause_reason: null };
    return queues.value[sid] ?? { items: [], paused: false, pause_reason: null };
  });

  const activeChanges = computed<FileChange[]>(() => {
    const sid = activeSessionId.value;
    return sid ? changesBySession.value[sid] ?? [] : [];
  });

  const activeBranch = computed<string | null>(() => {
    const sid = activeSessionId.value;
    return sid ? branches.value[sid] ?? null : null;
  });

  const activePermission = computed<PermissionRequest | null>(() => {
    const sid = activeSessionId.value;
    return sid ? pendingPermissions.value[sid] ?? null : null;
  });

  function isSessionBusy(sess: Session | null): boolean {
    if (!sess) return false;
    return (
      typeof sess.status === 'object' &&
      ('Working' in sess.status || 'AwaitingPermission' in sess.status)
    );
  }

  function upsertSession(sess: Session) {
    const idx = sessions.value.findIndex((s) => s.id === sess.id);
    if (idx >= 0) {
      const existing = sessions.value[idx];
      if (
        existing &&
        isSessionBusy(existing) &&
        sess.messages.length === 0 &&
        existing.messages.length > 0
      ) {
        return;
      }
      sessions.value[idx] = sess;
    } else {
      sessions.value.push(sess);
    }
  }

  function completeRunningThoughts(sess: Session) {
    const msg = sess.messages[sess.messages.length - 1];
    if (!msg || msg.role !== 'Assistant') return;
    for (const block of msg.blocks) {
      if ('Activities' in block) {
        for (const act of block.Activities) {
          if (act.kind === ('Thinking' as ActivityKind) && act.status === 'Running') {
            act.status = 'Completed';
            act.collapsed = true;
          }
        }
      }
    }
  }

  function beginOptimisticTurn(sessionId: string, prompt: string, atts: FileAttachment[]) {
    const sess = sessions.value.find((s) => s.id === sessionId);
    if (!sess) return;
    const nowIso = new Date().toISOString();
    const nowMs = Date.now();
    if (sess.messages.length === 0 && sess.title.startsWith('Sessão #')) {
      const short = prompt.trim().slice(0, 36);
      if (short) sess.title = short;
    }
    sess.messages.push(
      {
        id: `optimistic-user-${nowMs}`,
        role: 'User',
        content: prompt,
        attachments: atts,
        timestamp: nowIso,
        streaming: false,
        model_label: null,
        activities: [],
        blocks: [],
        telemetry: null,
      },
      {
        id: `optimistic-assistant-${nowMs}`,
        role: 'Assistant',
        content: '',
        attachments: [],
        timestamp: nowIso,
        streaming: true,
        model_label: sess.selected_model_id,
        activities: [],
        blocks: [],
        telemetry: null,
      },
    );
    sess.status = { Working: { summary: 'Conectando ao Copilot (pode levar alguns segundos)...' } };
    sess.updated_at = nowIso;
    turnStartedMs.value[sessionId] = nowMs;
  }

  function rollbackOptimisticTurn(sessionId: string) {
    const sess = sessions.value.find((s) => s.id === sessionId);
    if (!sess) return;
    sess.messages = sess.messages.filter(
      (m) => !m.id.startsWith('optimistic-user-') && !m.id.startsWith('optimistic-assistant-'),
    );
    sess.status = 'Idle';
  }

  function handleStreamEvent(ev: SessionStreamEvent) {
    const sess = sessions.value.find((s) => s.id === ev.session_id);
    switch (ev.kind) {
      case 'turn_started': {
        if (!sess) break;
        if (sess.messages.length === 0 && sess.title.startsWith('Sessão #')) {
          const short = ev.user_message.content.trim().slice(0, 36);
          if (short) sess.title = short;
        }
        sess.messages = sess.messages.filter(
          (m) => !m.id.startsWith('optimistic-user-') && !m.id.startsWith('optimistic-assistant-'),
        );
        sess.messages.push(ev.user_message, ev.assistant_message);
        sess.status = { Working: { summary: 'Conectando ao Copilot (pode levar alguns segundos)...' } };
        sess.updated_at = new Date().toISOString();
        turnStartedMs.value[ev.session_id] = ev.started_at_ms;
        break;
      }
      case 'status_summary': {
        if (sess) {
          sess.status = { Working: { summary: ev.summary } };
        }
        break;
      }
      case 'thought_delta': {
        if (!sess) break;
        const msg = sess.messages[sess.messages.length - 1];
        if (!msg || msg.role !== 'Assistant') break;
        const lastBlock = msg.blocks[msg.blocks.length - 1];
        if (lastBlock && 'Activities' in lastBlock) {
          const runningThought = [...lastBlock.Activities]
            .reverse()
            .find((a) => a.kind === ('Thinking' as ActivityKind) && a.status === 'Running');
          if (runningThought) {
            runningThought.output_preview += ev.text;
            break;
          }
          lastBlock.Activities.push({
            id: `thought-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            kind: 'Thinking',
            title: 'Raciocínio',
            detail: '',
            status: 'Running',
            file_path: null,
            additions: 0,
            deletions: 0,
            output_preview: ev.text,
            collapsed: false,
            started_at: new Date().toISOString(),
          });
        } else {
          msg.blocks.push({
            Activities: [
              {
                id: `thought-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
                kind: 'Thinking',
                title: 'Raciocínio',
                detail: '',
                status: 'Running',
                file_path: null,
                additions: 0,
                deletions: 0,
                output_preview: ev.text,
                collapsed: false,
                started_at: new Date().toISOString(),
              },
            ],
          });
        }
        break;
      }
      case 'message_delta': {
        if (!sess) break;
        const msg = sess.messages[sess.messages.length - 1];
        if (!msg || msg.role !== 'Assistant') break;
        completeRunningThoughts(sess);
        const lastBlock = msg.blocks[msg.blocks.length - 1];
        if (lastBlock && 'Text' in lastBlock) {
          lastBlock.Text += ev.text;
        } else {
          if (lastBlock && 'Activities' in lastBlock && msg.content && !msg.content.endsWith('\n')) {
            msg.content += '\n\n';
          }
          msg.blocks.push({ Text: ev.text });
        }
        msg.content += ev.text;
        msg.streaming = true;
        sess.updated_at = new Date().toISOString();
        break;
      }
      case 'activity_started': {
        if (!sess) break;
        completeRunningThoughts(sess);
        const msg = sess.messages[sess.messages.length - 1];
        if (msg && msg.role === 'Assistant') {
          const lastBlock = msg.blocks[msg.blocks.length - 1];
          if (lastBlock && 'Activities' in lastBlock) {
            lastBlock.Activities.push(ev.activity);
          } else {
            msg.blocks.push({ Activities: [ev.activity] });
          }
        }
        sess.status = { Working: { summary: ev.activity.title } };
        break;
      }
      case 'activity_updated': {
        if (!sess) break;
        const msg = sess.messages[sess.messages.length - 1];
        if (!msg || msg.role !== 'Assistant') break;
        for (let i = msg.blocks.length - 1; i >= 0; i--) {
          const b = msg.blocks[i];
          if (b && 'Activities' in b) {
            const act = b.Activities.find((a: AgentActivity) => a.id === ev.activity_id);
            if (act) {
              const wasRunning = act.status === 'Running';
              act.status = ev.status;
              if (ev.title) act.title = ev.title;
              if (ev.file_path) act.file_path = ev.file_path;
              if (ev.additions > 0 || ev.deletions > 0) {
                act.additions = ev.additions;
                act.deletions = ev.deletions;
              }
              if (ev.output_preview) {
                if (
                  ev.status === 'Running' &&
                  wasRunning &&
                  act.kind === 'RunCommand'
                ) {
                  if (act.output_preview.length < 16000) {
                    act.output_preview += ev.output_preview;
                  }
                } else {
                  act.output_preview = ev.output_preview;
                }
              }
              break;
            }
          }
        }
        break;
      }
      case 'activity_approval_updated': {
        if (!sess) break;
        for (let m = sess.messages.length - 1; m >= 0; m--) {
          const msg = sess.messages[m];
          if (!msg || msg.role !== 'Assistant') continue;
          for (let i = msg.blocks.length - 1; i >= 0; i--) {
            const b = msg.blocks[i];
            if (b && 'Activities' in b) {
              const act = b.Activities.find((a: AgentActivity) => a.id === ev.activity_id);
              if (act) {
                act.approval_status = ev.approval_status;
                return;
              }
            }
          }
        }
        break;
      }
      case 'permission_requested': {
        if (sess) {
          sess.status = { AwaitingPermission: { summary: ev.request.title } };
        }
        pendingPermissions.value[ev.session_id] = ev.request;
        break;
      }
      case 'plan_updated': {
        if (sess) {
          sess.plan = ev.plan;
        }
        break;
      }
      case 'telemetry_updated': {
        if (!sess) break;
        const msg = sess.messages[sess.messages.length - 1];
        if (msg && msg.role === 'Assistant') {
          msg.telemetry = ev.telemetry;
        }
        if (ev.telemetry.context_used !== null) {
          sess.usage.context_used = ev.telemetry.context_used;
        }
        if (ev.telemetry.context_limit !== null) {
          sess.usage.context_limit = ev.telemetry.context_limit;
        }
        if (ev.telemetry.fusion_submodel) {
          sess.usage.last_fusion_submodel = ev.telemetry.fusion_submodel;
        }
        break;
      }
      case 'completed': {
        delete turnStartedMs.value[ev.session_id];
        delete pendingPermissions.value[ev.session_id];
        if (!sess) break;
        completeRunningThoughts(sess);
        sess.status = ev.status;
        sess.usage = ev.usage;
        sess.updated_at = new Date().toISOString();
        const msg = sess.messages[sess.messages.length - 1];
        if (msg) {
          msg.streaming = false;
          if (ev.telemetry) msg.telemetry = ev.telemetry;
        }
        break;
      }
      case 'cancelled': {
        delete turnStartedMs.value[ev.session_id];
        delete pendingPermissions.value[ev.session_id];
        if (!sess) break;
        completeRunningThoughts(sess);
        sess.status = 'Idle';
        sess.updated_at = new Date().toISOString();
        const msg = sess.messages[sess.messages.length - 1];
        if (msg) msg.streaming = false;
        break;
      }
      case 'error': {
        delete turnStartedMs.value[ev.session_id];
        delete pendingPermissions.value[ev.session_id];
        if (!sess) break;
        completeRunningThoughts(sess);
        sess.status = { Error: { message: ev.message } };
        sess.updated_at = new Date().toISOString();
        const msg = sess.messages[sess.messages.length - 1];
        if (msg) msg.streaming = false;
        break;
      }
      case 'queue_updated': {
        queues.value[ev.session_id] = ev.queue;
        break;
      }
    }
  }

  function handleChangesUpdated(payload: ChangesUpdatedPayload) {
    changesBySession.value[payload.session_id] = payload.changes;
    const sess = sessions.value.find((s) => s.id === payload.session_id);
    if (sess) {
      sess.diff_summary = payload.summary;
    }
  }

  function handleWorkspaceFilesUpdated(payload: WorkspaceFilesUpdatedPayload) {
    workspaceFilesBySession.value[payload.session_id] = payload.files;
  }

  function refreshWorkspaceFilesAsync(sessionId: string) {
    void ipc
      .listWorkspaceFiles(sessionId)
      .then((files) => {
        if (files.length > 0 || !workspaceFilesBySession.value[sessionId]) {
          workspaceFilesBySession.value[sessionId] = files;
        }
      })
      .catch(() => {});
  }

  async function selectSession(sessionId: string) {
    activeSessionId.value = sessionId;
    await ipc.selectSession(sessionId);
    if (!workspaceFilesBySession.value[sessionId]) {
      refreshWorkspaceFilesAsync(sessionId);
    }
  }

  async function openProjectFolder(path: string): Promise<Session> {
    const sess = await ipc.openProjectFolder(path);
    if (!projects.value.some((p) => p.id === sess.project_id)) {
      const name = path.split(/[/\\]/).filter(Boolean).pop() ?? 'Projeto';
      projects.value.push({
        id: sess.project_id,
        name,
        root_path: path,
        created_at: new Date().toISOString(),
        expanded: true,
      });
    }
    upsertSession(sess);
    activeSessionId.value = sess.id;
    refreshWorkspaceFilesAsync(sess.id);
    return sess;
  }

  async function createSession(projectId: string, useWorktree = false): Promise<Session> {
    const sess = await ipc.createSession(projectId, useWorktree);
    upsertSession(sess);
    activeSessionId.value = sess.id;
    refreshWorkspaceFilesAsync(sess.id);
    return sess;
  }

  async function createChatSession(): Promise<Session> {
    const sess = await ipc.createChatSession();
    upsertSession(sess);
    activeSessionId.value = sess.id;
    workspaceFilesBySession.value[sess.id] = [];
    return sess;
  }

  async function forkSession(
    sessionId: string,
    upToMessageId: string | null = null,
    useWorktree = false,
  ): Promise<Session> {
    const forked = await ipc.forkSession(sessionId, upToMessageId, useWorktree);
    upsertSession(forked);
    activeSessionId.value = forked.id;
    refreshWorkspaceFilesAsync(forked.id);
    return forked;
  }

  async function restoreToMessage(
    sessionId: string,
    messageId: string,
  ): Promise<RestoreSessionResult> {
    const res = await ipc.restoreToMessage(sessionId, messageId);
    upsertSession(res.session);
    if (res.restored_prompt) {
      draft.value = res.restored_prompt;
    }
    return res;
  }

  async function updateConfig(sessionId: string, patch: SessionConfigPatch) {
    const updated = await ipc.updateSessionConfig(sessionId, patch);
    upsertSession(updated);
  }

  async function respondPermission(
    sessionId: string,
    requestId: string,
    decision: PermissionDecisionInput,
  ) {
    delete pendingPermissions.value[sessionId];
    await ipc.respondPermission(sessionId, requestId, decision);
  }

  async function openFileInViewer(path: string, line: number | null = null) {
    try {
      const res = await ipc.readWorkspaceFile(activeSessionId.value, path);
      viewer.value = {
        absPath: res.abs_path,
        relDisplay: res.rel_display,
        content: res.content,
        editMode: false,
        dirty: false,
        jumpToLine: line,
        error: null,
      };
    } catch (err) {
      viewer.value.error = String(err);
    }
  }

  async function saveViewerFile() {
    if (!viewer.value.absPath) return;
    await ipc.saveWorkspaceFile(
      activeSessionId.value,
      viewer.value.absPath,
      viewer.value.content,
    );
    viewer.value.dirty = false;
  }

  return {
    projects,
    sessions,
    activeSessionId,
    branches,
    changesBySession,
    queues,
    pendingPermissions,
    workspaceFilesBySession,
    turnStartedMs,
    draft,
    attachments,
    viewer,
    activeSession,
    activeQueue,
    activeChanges,
    activeBranch,
    activePermission,
    isSessionBusy,
    upsertSession,
    beginOptimisticTurn,
    rollbackOptimisticTurn,
    handleStreamEvent,
    handleChangesUpdated,
    handleWorkspaceFilesUpdated,
    selectSession,
    openProjectFolder,
    createSession,
    createChatSession,
    forkSession,
    restoreToMessage,
    updateConfig,
    respondPermission,
    openFileInViewer,
    saveViewerFile,
  };
});
