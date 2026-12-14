import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager';
import type {
  AppSettings,
  AuthState,
  AutomationItem,
  BootstrapPayload,
  CatalogState,
  ChangesUpdatedPayload,
  CopilotQuotaInfo,
  CustomizationsSnapshot,
  FileAttachment,
  FileReadResult,
  ImportHistoryResult,
  ImportableSessionPreview,
  IndexedFile,
  LogEntry,
  LogFilter,
  LoginEventPayload,
  PermissionDecisionInput,
  Project,
  PromptQueueState,
  QueuedPrompt,
  QuickCommand,
  RestoreSessionResult,
  RunnerOutputPayload,
  RunnerStatusPayload,
  RunnerTabState,
  Session,
  SessionConfigPatch,
  SessionStreamEvent,
  ToastPayload,
} from '../types/ipc';

export const ipc = {
  bootstrapState: () => invoke<BootstrapPayload>('bootstrap_state'),
  recheckAuth: () => invoke<void>('recheck_auth'),
  refreshQuota: () => invoke<void>('refresh_quota'),
  startLogin: (mode: 'device' | 'web') => invoke<void>('start_login', { mode }),

  openProjectFolder: (path: string) => invoke<Session>('open_project_folder', { path }),
  removeProject: (projectId: string) => invoke<void>('remove_project', { projectId }),
  createSession: (projectId: string, useWorktree: boolean) =>
    invoke<Session>('create_session', { projectId, useWorktree }),
  createChatSession: () => invoke<Session>('create_chat_session'),
  forkSession: (
    sessionId: string,
    upToMessageId: string | null = null,
    useWorktree = false,
  ) => invoke<Session>('fork_session', { sessionId, upToMessageId, useWorktree }),
  restoreToMessage: (sessionId: string, messageId: string) =>
    invoke<RestoreSessionResult>('restore_to_message', { sessionId, messageId }),
  selectSession: (sessionId: string) => invoke<void>('select_session', { sessionId }),
  renameSession: (sessionId: string, newTitle: string) =>
    invoke<void>('rename_session', { sessionId, newTitle }),
  archiveSession: (sessionId: string) => invoke<string | null>('archive_session', { sessionId }),
  unarchiveSession: (sessionId: string) => invoke<void>('unarchive_session', { sessionId }),
  deleteSession: (sessionId: string) => invoke<string | null>('delete_session', { sessionId }),
  restartSession: (sessionId: string) => invoke<Session>('restart_session', { sessionId }),

  sendPrompt: (sessionId: string, prompt: string, attachments: FileAttachment[]) =>
    invoke<void>('send_prompt', { sessionId, prompt, attachments }),
  editAndResendMessage: (sessionId: string, messageId: string, newContent: string) =>
    invoke<void>('edit_and_resend_message', { sessionId, messageId, newContent }),
  enqueuePrompt: (sessionId: string, prompt: string, attachments: FileAttachment[]) =>
    invoke<PromptQueueState>('enqueue_prompt', { sessionId, prompt, attachments }),
  steerPrompt: (sessionId: string, prompt: string, attachments: FileAttachment[]) =>
    invoke<void>('steer_prompt', { sessionId, prompt, attachments }),
  steerQueuedPrompt: (sessionId: string, itemId: string) =>
    invoke<void>('steer_queued_prompt', { sessionId, itemId }),
  removeQueuedPrompt: (sessionId: string, itemId: string) =>
    invoke<PromptQueueState>('remove_queued_prompt', { sessionId, itemId }),
  takeQueuedPrompt: (sessionId: string, itemId: string) =>
    invoke<QueuedPrompt | null>('take_queued_prompt', { sessionId, itemId }),
  resumeQueue: (sessionId: string) => invoke<void>('resume_queue', { sessionId }),
  cancelTurn: (sessionId: string) => invoke<void>('cancel_turn', { sessionId }),
  respondPermission: (
    sessionId: string,
    requestId: string,
    decision: PermissionDecisionInput,
  ) => invoke<void>('respond_permission', { sessionId, requestId, decision }),
  updateSessionConfig: (sessionId: string, patch: SessionConfigPatch) =>
    invoke<Session>('update_session_config', { sessionId, patch }),

  fuzzySearchFiles: (sessionId: string, query: string, limit = 12) =>
    invoke<IndexedFile[]>('fuzzy_search_files', { sessionId, query, limit }),
  listWorkspaceFiles: (sessionId: string) =>
    invoke<IndexedFile[]>('list_workspace_files', { sessionId }),
  readWorkspaceFile: (sessionId: string | null, path: string) =>
    invoke<FileReadResult>('read_workspace_file', { sessionId, path }),
  saveWorkspaceFile: (sessionId: string | null, path: string, content: string) =>
    invoke<void>('save_workspace_file', { sessionId, path, content }),
  refreshChanges: (sessionId: string) =>
    invoke<ChangesUpdatedPayload>('refresh_changes', { sessionId }),
  revertChangedFile: (sessionId: string, relPath: string) =>
    invoke<ChangesUpdatedPayload>('revert_changed_file', { sessionId, relPath }),
  openInIde: (target: string, line?: number) =>
    invoke<void>('open_in_ide', { target, line: line ?? null }),

  runnerDetectQuickCommands: (sessionId: string) =>
    invoke<QuickCommand[]>('runner_detect_quick_commands', { sessionId }),
  runnerAddTab: (sessionId: string) => invoke<RunnerTabState>('runner_add_tab', { sessionId }),
  runnerCloseTab: (sessionId: string, tabId: string) =>
    invoke<void>('runner_close_tab', { sessionId, tabId }),
  runnerRunCommand: (sessionId: string, tabId: string, command: string) =>
    invoke<void>('runner_run_command', { sessionId, tabId, command }),
  runnerStopTab: (tabId: string) => invoke<void>('runner_stop_tab', { tabId }),

  refreshCustomizations: () => invoke<CustomizationsSnapshot>('refresh_customizations'),
  readDocFile: (path: string) => invoke<string>('read_doc_file', { path }),
  saveDocFile: (path: string, content: string) =>
    invoke<CustomizationsSnapshot>('save_doc_file', { path, content }),
  createSkill: (name: string, description: string) =>
    invoke<CustomizationsSnapshot>('create_skill', { name, description }),
  createInstruction: (filename: string) =>
    invoke<CustomizationsSnapshot>('create_instruction', { filename }),
  createAgent: (name: string, description: string) =>
    invoke<CustomizationsSnapshot>('create_agent', { name, description }),
  createHook: (name: string) => invoke<CustomizationsSnapshot>('create_hook', { name }),
  toggleMcp: (configPath: string, name: string, enabled: boolean) =>
    invoke<CustomizationsSnapshot>('toggle_mcp', { configPath, name, enabled }),
  upsertMcp: (name: string, command: string, args: string[]) =>
    invoke<CustomizationsSnapshot>('upsert_mcp', { name, command, args }),

  createAutomation: (title: string, prompt: string, autopilot: boolean) =>
    invoke<AutomationItem[]>('create_automation', { title, prompt, autopilot }),
  deleteAutomation: (automationId: string) =>
    invoke<AutomationItem[]>('delete_automation', { automationId }),
  runAutomation: (automationId: string) => invoke<Session>('run_automation', { automationId }),

  saveAppSettings: (settings: AppSettings) =>
    invoke<AppSettings>('save_app_settings', { settings }),
  getLogs: (filter: LogFilter, sessionId: string | null) =>
    invoke<LogEntry[]>('get_logs', { filter, sessionId }),
  logFrontendError: (source: string, message: string) =>
    invoke<void>('log_frontend_error', { source, message }),
  copyDiagnosticReport: (sessionId: string | null) =>
    invoke<string>('copy_diagnostic_report', { sessionId }),
  openPathInExplorer: (path: string) => invoke<void>('open_path_in_explorer', { path }),
  scanVscodeSessions: () => invoke<ImportableSessionPreview[]>('scan_vscode_sessions'),
  importVscodeSessions: (externalIds: string[]) =>
    invoke<ImportHistoryResult>('import_vscode_sessions', { externalIds }),
};

export const platform = {
  pickFolder: async (): Promise<string | null> => {
    const res = await open({ directory: true, multiple: false });
    return typeof res === 'string' ? res : null;
  },
  pickFile: async (): Promise<string | null> => {
    const res = await open({ directory: false, multiple: false });
    return typeof res === 'string' ? res : null;
  },
  openExternalUrl: (url: string) => openUrl(url),
  copyClipboard: async (text: string): Promise<void> => {
    try {
      await writeText(text);
    } catch {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        throw new Error('Falha ao copiar para a área de transferência');
      }
    }
  },
  readClipboard: async (): Promise<string> => {
    try {
      return await readText();
    } catch {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.readText) {
        return await navigator.clipboard.readText();
      }
      return '';
    }
  },
  windowControls: {
    minimize: () => getCurrentWindow().minimize(),
    toggleMaximize: () => getCurrentWindow().toggleMaximize(),
    close: () => getCurrentWindow().close(),
    isMaximized: () => getCurrentWindow().isMaximized(),
    onResized: (cb: () => void) => getCurrentWindow().onResized(cb),
  },
};

export interface WorkspaceFilesUpdatedPayload {
  session_id: string;
  files: IndexedFile[];
}

export interface EventListeners {
  onAuth: (cb: (val: AuthState) => void) => Promise<UnlistenFn>;
  onCatalog: (cb: (val: CatalogState) => void) => Promise<UnlistenFn>;
  onQuota: (cb: (val: CopilotQuotaInfo) => void) => Promise<UnlistenFn>;
  onLogin: (cb: (val: LoginEventPayload) => void) => Promise<UnlistenFn>;
  onProjects: (cb: (val: Project[]) => void) => Promise<UnlistenFn>;
  onSessionUpdated: (cb: (val: Session) => void) => Promise<UnlistenFn>;
  onSessionEvent: (cb: (val: SessionStreamEvent) => void) => Promise<UnlistenFn>;
  onChangesUpdated: (cb: (val: ChangesUpdatedPayload) => void) => Promise<UnlistenFn>;
  onWorkspaceFilesUpdated: (cb: (val: WorkspaceFilesUpdatedPayload) => void) => Promise<UnlistenFn>;
  onRunnerOutput: (cb: (val: RunnerOutputPayload) => void) => Promise<UnlistenFn>;
  onRunnerStatus: (cb: (val: RunnerStatusPayload) => void) => Promise<UnlistenFn>;
  onCustomizations: (cb: (val: CustomizationsSnapshot) => void) => Promise<UnlistenFn>;
  onToast: (cb: (val: ToastPayload) => void) => Promise<UnlistenFn>;
}

export const events: EventListeners = {
  onAuth: (cb) => listen<AuthState>('auth:updated', (e) => cb(e.payload)),
  onCatalog: (cb) => listen<CatalogState>('catalog:updated', (e) => cb(e.payload)),
  onQuota: (cb) => listen<CopilotQuotaInfo>('copilot:quota', (e) => cb(e.payload)),
  onLogin: (cb) => listen<LoginEventPayload>('login:event', (e) => cb(e.payload)),
  onProjects: (cb) => listen<Project[]>('projects:updated', (e) => cb(e.payload)),
  onSessionUpdated: (cb) => listen<Session>('session:updated', (e) => cb(e.payload)),
  onSessionEvent: (cb) => listen<SessionStreamEvent>('session:event', (e) => cb(e.payload)),
  onChangesUpdated: (cb) => listen<ChangesUpdatedPayload>('changes:updated', (e) => cb(e.payload)),
  onWorkspaceFilesUpdated: (cb) =>
    listen<WorkspaceFilesUpdatedPayload>('workspace:files_updated', (e) => cb(e.payload)),
  onRunnerOutput: (cb) => listen<RunnerOutputPayload>('runner:output', (e) => cb(e.payload)),
  onRunnerStatus: (cb) => listen<RunnerStatusPayload>('runner:status', (e) => cb(e.payload)),
  onCustomizations: (cb) =>
    listen<CustomizationsSnapshot>('customizations:updated', (e) => cb(e.payload)),
  onToast: (cb) => listen<ToastPayload>('toast:show', (e) => cb(e.payload)),
};
