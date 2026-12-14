export type ThemeMode = 'Dark' | 'Light';
export type PermissionMode = 'Manual' | 'Assisted' | 'Autopilot';
export type EffortLevel = 'Standard' | 'High' | 'Max' | 'Low' | 'Medium';
export type ContextTier = 'default' | 'long_context';
export type MessageRole = 'User' | 'Assistant' | 'System';
export type ActivityKind =
  | 'Thinking'
  | 'ReadFile'
  | 'Search'
  | 'EditFile'
  | 'RunCommand'
  | 'McpCall'
  | 'Plan';
export type ActivityStatus = 'Running' | 'Completed' | 'Failed' | 'Denied';
export type ChangeKind = 'Added' | 'Modified' | 'Deleted';
export type DiffLineKind = 'Context' | 'Add' | 'Delete';
export type PlanStepStatus = 'Pending' | 'InProgress' | 'Completed';
export type LogFilter = 'All' | 'State' | 'AcpRpc' | 'Errors';
export type LogCategory = 'State' | 'AcpRpc' | 'Error' | 'Warn' | 'General';
export type CustomizationSection =
  | 'Overview'
  | 'McpServers'
  | 'Skills'
  | 'Instructions'
  | 'Agents'
  | 'Hooks'
  | 'Tools';
export type CustomizationScope = 'Project' | 'Portable' | 'User';

export interface Project {
  id: string;
  name: string;
  root_path: string;
  created_at: string;
  expanded: boolean;
}

export type SessionStatus =
  | 'Idle'
  | 'Done'
  | { Working: { summary: string } }
  | { AwaitingPermission: { summary: string } }
  | { Error: { message: string } };

export interface ModelSpec {
  id: string;
  name: string;
  description: string;
  is_fusion: boolean;
  supported_efforts: EffortLevel[];
  default_effort: EffortLevel | null;
  supported_contexts?: ContextTier[];
  badge: string | null;
}

export interface SlashCommandSpec {
  name: string;
  description: string;
  hint: string | null;
}

export interface CatalogState {
  models: ModelSpec[];
  model_config_id: string | null;
  effort_config_id: string | null;
  fusion_tier_config_id: string | null;
  context_tier_config_id?: string | null;
  agent_config_id?: string | null;
  available_commands: SlashCommandSpec[];
}

export interface FileAttachment {
  display_name: string;
  rel_path: string;
  abs_path: string;
  inline_content: string | null;
}

export type ApprovalStatus =
  | 'pending'
  | 'approved_once'
  | 'approved_session'
  | 'auto_approved'
  | 'rejected';

export interface AgentActivity {
  id: string;
  kind: ActivityKind;
  title: string;
  detail: string;
  status: ActivityStatus;
  approval_status?: ApprovalStatus | null;
  file_path: string | null;
  additions: number;
  deletions: number;
  output_preview: string;
  collapsed: boolean;
  started_at: string;
}

export type AssistantBlock =
  | { Text: string }
  | { Activities: AgentActivity[] };

export interface TurnTelemetry {
  model_used: string | null;
  fusion_submodel: string | null;
  fusion_routing_note: string | null;
  credits: number | null;
  input_tokens: number | null;
  output_tokens: number | null;
  cached_tokens: number | null;
  context_used: number | null;
  context_limit: number | null;
  duration_ms: number;
  completed_at: string | null;
}

export interface SessionUsage {
  total_input_tokens: number;
  total_output_tokens: number;
  total_cached_tokens: number | null;
  has_token_data: boolean;
  total_credits: number | null;
  context_used: number | null;
  context_limit: number | null;
  last_turn: TurnTelemetry | null;
  last_fusion_submodel: string | null;
  turns_completed: number;
}

export interface ChatMessage {
  id: string;
  role: MessageRole;
  content: string;
  attachments: FileAttachment[];
  timestamp: string;
  streaming: boolean;
  model_label: string | null;
  activities: AgentActivity[];
  blocks: AssistantBlock[];
  telemetry: TurnTelemetry | null;
  checkpoint_id?: string | null;
}

export interface RestoreSessionResult {
  session: Session;
  restored_prompt: string | null;
}

export interface PlanStep {
  id: string;
  content: string;
  status: PlanStepStatus;
}

export interface PlanChecklist {
  steps: PlanStep[];
}

export interface DiffSummary {
  files_changed: number;
  additions: number;
  deletions: number;
}

export interface DiffLine {
  kind: DiffLineKind;
  old_line: number | null;
  new_line: number | null;
  content: string;
}

export interface DiffHunk {
  header: string;
  lines: DiffLine[];
}

export interface FileChange {
  rel_path: string;
  abs_path: string;
  kind: ChangeKind;
  additions: number;
  deletions: number;
  hunks: DiffHunk[];
}

export interface Session {
  id: string;
  project_id: string;
  title: string;
  working_dir: string;
  is_worktree: boolean;
  worktree_branch: string | null;
  status: SessionStatus;
  permission_mode: PermissionMode;
  agent_mode: string;
  selected_model_id: string;
  selected_effort: EffortLevel;
  selected_context?: ContextTier;
  created_at: string;
  updated_at: string;
  messages: ChatMessage[];
  diff_summary: DiffSummary;
  archived: boolean;
  remote_session_id: string | null;
  session_allowed_tools: string[];
  usage: SessionUsage;
  plan: PlanChecklist;
  source_external_id?: string | null;
}

export interface QueuedPrompt {
  id: string;
  prompt: string;
  attachments: FileAttachment[];
  created_at: string;
}

export interface PromptQueueState {
  items: QueuedPrompt[];
  paused: boolean;
  pause_reason: string | null;
}

export interface PermissionRequest {
  id: string;
  session_id: string;
  tool_name: string;
  title: string;
  target: string;
  command_or_diff: string;
  is_destructive: boolean;
  reason: string | null;
}

export type PermissionDecisionInput =
  | { kind: 'allow_once' }
  | { kind: 'allow_session' }
  | { kind: 'reject'; instruction: string | null };

export type AuthState =
  | { kind: 'checking' }
  | { kind: 'mock_mode' }
  | { kind: 'authenticated'; detail: string }
  | { kind: 'unauthenticated'; reason: string }
  | { kind: 'binary_missing'; searched: string[] };

export interface CopilotQuotaInfo {
  account_login: string | null;
  plan_name: string | null;
  quota_used: number | null;
  quota_limit: number | null;
  quota_unit: string | null;
  percent_used: number | null;
  reset_date: string | null;
  fusion_discount_note: string | null;
  source_note: string;
  fetched_at: string | null;
  loading?: boolean;
}

export interface AppSettings {
  custom_copilot_path: string | null;
  last_model_id: string;
  last_effort: EffortLevel;
  last_context?: ContextTier;
  theme_mode: ThemeMode;
  ui_scale: number;
  timeline_max_width: number;
  send_on_enter: boolean;
  default_permission_mode: PermissionMode;
  external_editor_command: string;
  customizations_expanded: boolean;
  sidebar_visible: boolean;
  right_panel_visible: boolean;
  sidebar_width: number;
  right_panel_width: number;
  blocked_command_patterns: string[];
}

export interface AutomationItem {
  id: string;
  title: string;
  prompt: string;
  project_id: string | null;
  autopilot: boolean;
}

export interface McpServerItem {
  name: string;
  command_or_url: string;
  enabled: boolean;
  scope: CustomizationScope;
  config_path: string;
}

export interface SkillItem {
  name: string;
  description: string;
  scope: CustomizationScope;
  path: string;
}

export interface InstructionItem {
  name: string;
  scope: CustomizationScope;
  path: string;
}

export interface AgentItem {
  name: string;
  description: string;
  scope: CustomizationScope;
  path: string;
}

export interface HookItem {
  name: string;
  summary: string;
  scope: CustomizationScope;
  path: string;
}

export interface ToolItem {
  name: string;
  source: string;
  description: string;
}

export interface CustomizationsSnapshot {
  project_root: string | null;
  scanned_paths: string[];
  mcp_servers: McpServerItem[];
  skills: SkillItem[];
  instructions: InstructionItem[];
  agents: AgentItem[];
  hooks: HookItem[];
  tools: ToolItem[];
}

export interface IndexedFile {
  rel_path: string;
  rel_display: string;
  abs_path: string;
  size: number;
}

export interface FileReadResult {
  abs_path: string;
  rel_display: string;
  content: string;
}

export interface AnsiSpan {
  text: string;
  color: 'default' | 'red' | 'green' | 'yellow' | 'blue' | 'magenta' | 'cyan' | 'muted';
  bold: boolean;
}

export interface RunnerTabState {
  id: string;
  title: string;
  command_input: string;
  history: string[];
  history_idx: number | null;
  running: boolean;
  last_command: string;
  last_exit_code: number | null;
  lines: [AnsiSpan[], string][];
}

export interface QuickCommand {
  label: string;
  command: string;
}

export interface LogEntry {
  time_label: string;
  level: string;
  category: LogCategory;
  session_id: string | null;
  message: string;
}

export interface PortablePathsInfo {
  data_dir: string;
  logs_dir: string;
  bin_dir: string;
  webview2_dir: string;
}

export interface BootstrapPayload {
  auth: AuthState;
  catalog: CatalogState;
  quota: CopilotQuotaInfo;
  projects: Project[];
  sessions: Session[];
  active_session_id: string | null;
  settings: AppSettings;
  automations: AutomationItem[];
  customizations: CustomizationsSnapshot;
  branches: Record<string, string | null>;
  changes_by_session: Record<string, FileChange[]>;
  queues: Record<string, PromptQueueState>;
  runner_tabs: Record<string, RunnerTabState[]>;
  active_runner_tab: Record<string, string>;
  pending_permissions: Record<string, PermissionRequest>;
  git_available: boolean;
  external_editor_available: boolean;
  external_editor_path: string | null;
  portable_paths: PortablePathsInfo;
}

export type SessionStreamEvent =
  | {
      kind: 'turn_started';
      session_id: string;
      user_message: ChatMessage;
      assistant_message: ChatMessage;
      started_at_ms: number;
    }
  | { kind: 'status_summary'; session_id: string; summary: string }
  | { kind: 'thought_delta'; session_id: string; text: string }
  | { kind: 'message_delta'; session_id: string; text: string }
  | { kind: 'activity_started'; session_id: string; activity: AgentActivity }
  | {
      kind: 'activity_updated';
      session_id: string;
      activity_id: string;
      status: ActivityStatus;
      title: string | null;
      file_path: string | null;
      additions: number;
      deletions: number;
      output_preview: string;
    }
  | {
      kind: 'activity_approval_updated';
      session_id: string;
      activity_id: string;
      approval_status: ApprovalStatus;
    }
  | { kind: 'permission_requested'; session_id: string; request: PermissionRequest }
  | { kind: 'plan_updated'; session_id: string; plan: PlanChecklist }
  | { kind: 'telemetry_updated'; session_id: string; telemetry: TurnTelemetry }
  | {
      kind: 'completed';
      session_id: string;
      status: SessionStatus;
      usage: SessionUsage;
      telemetry: TurnTelemetry | null;
    }
  | { kind: 'cancelled'; session_id: string }
  | { kind: 'error'; session_id: string; message: string }
  | { kind: 'queue_updated'; session_id: string; queue: PromptQueueState };

export interface ChangesUpdatedPayload {
  session_id: string;
  changes: FileChange[];
  summary: DiffSummary;
}

export interface LoginEventPayload {
  kind: string;
  message: string | null;
  verification_uri: string | null;
  user_code: string | null;
}

export interface ToastPayload {
  message: string;
  is_error: boolean;
}

export interface RunnerOutputPayload {
  session_id: string;
  tab_id: string;
  spans: AnsiSpan[];
  raw_text: string;
}

export interface RunnerStatusPayload {
  session_id: string;
  tab_id: string;
  running: boolean;
  exit_code: number | null;
  cancelled: boolean;
}

export interface SessionConfigPatch {
  agent_mode?: string;
  selected_model_id?: string;
  selected_effort?: EffortLevel;
  selected_context?: ContextTier;
  permission_mode?: PermissionMode;
}

export type ImportSource = 'vs_code' | 'vs_code_insiders' | 'copilot_cli';

export interface ImportableSessionPreview {
  external_id: string;
  source: ImportSource;
  title: string;
  workspace_path: string | null;
  workspace_label: string;
  message_count: number;
  updated_at: string;
  already_imported: boolean;
}

export interface ImportHistoryResult {
  created_projects: Project[];
  imported_sessions: Session[];
  skipped_count: number;
}
