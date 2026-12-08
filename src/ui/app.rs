use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use egui::{Color32, CornerRadius, Margin, ResizeDirection, Sense, Stroke, Ui, ViewportCommand};
use tokio::sync::{mpsc, oneshot, Notify};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::chat::{
    render_chat_panel, ChatAction, ComposerState, LoginUiState, PendingPermissionView,
    SlashCommandExec,
};
use super::customizations::{
    render_automations_view, render_customizations_view, AutomationsAction, AutomationsUiState,
    CustomizationsAction, CustomizationsUiState,
};
use super::icons::{draw_icon, icon_button, Icon};
use super::right_panel::{
    render_right_panel, render_right_rail, RightPanelAction, RightPanelState, RightTab,
};
use super::settings::{render_settings_view, SettingsAction, SettingsUiState};
use super::sidebar::{render_sidebar, SidebarAction, SidebarState};
use super::theme::{
    apply_theme, card_frame, configure_fonts, font_medium, font_semibold,
    SyntaxHighlighter, ThemePalette,
};
use crate::core::diagnostics::{open_logs_folder, DiagnosticsHub};
use crate::core::models::{
    ActivityKind, ActivityStatus, AgentActivity, AppSettings, AssistantBlock, AuthState,
    AutomationItem, CatalogState, ChatMessage, CopilotQuotaInfo, DiffSummary, FileAttachment,
    FileChange, MessageRole, NavHistory, PermissionDecision, PermissionMode, PlanChecklist,
    Project, PromptQueueState, Session, SessionStatus, SessionUsage, ThemeMode,
};
use crate::core::paths::AppPaths;
use crate::core::state::{
    delete_session_file, load_all, save_root_state, save_session, save_settings, PersistedAppState,
};
use crate::copilot::{AgentEvent, CopilotBackend, LoginEvent, PromptRequest};
use crate::customizations::{
    create_agent_template, create_hook_template, create_instruction_file, create_skill_template,
    discover_customizations, load_automations, save_automations, toggle_mcp_server,
    upsert_mcp_server, CustomizationSection, CustomizationsSnapshot,
};
use crate::runner::{detect_quick_commands, run_command_stream, RunnerEvent};
use crate::workspace::changes::{
    compute_changes, create_optional_worktree, detect_external_editor, detect_git_binary,
    detect_git_branch_sync, open_with_configured_editor, revert_file, WorkspaceSnapshot,
};
use crate::workspace::indexer::{read_file_content, write_file_content, WorkspaceIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CentralView {
    Session,
    Automations,
    Customization(CustomizationSection),
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NavTargetKey {
    Session(Uuid),
    Automations,
    Customization(CustomizationSection),
    Settings,
}

enum AppEvent {
    LoadedInitial {
        root: PersistedAppState,
        sessions: Vec<Session>,
        automations: Vec<AutomationItem>,
    },
    AuthDiscovered {
        auth: AuthState,
        catalog: CatalogState,
    },
    Login(LoginEvent),
    FolderPicked(PathBuf),
    AttachmentPicked(PathBuf),
    SessionInitialized {
        session_id: Uuid,
        snapshot: WorkspaceSnapshot,
        index: WorkspaceIndex,
        branch: Option<String>,
        worktree_notice: Option<String>,
    },
    ChangesReady {
        session_id: Uuid,
        changes: Vec<FileChange>,
        summary: DiffSummary,
    },
    CustomizationsReady(CustomizationsSnapshot),
    CustomizationDocLoaded {
        path: PathBuf,
        title: String,
        content: Result<String, String>,
    },
    FileLoaded {
        abs_path: PathBuf,
        rel_display: String,
        content: Result<String, String>,
        line: Option<usize>,
    },
    FileSaved {
        abs_path: PathBuf,
        result: Result<(), String>,
    },
    Agent {
        turn_id: u64,
        event: AgentEvent,
    },
    SteerDispatchReady {
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
    },
    QuotaLoaded(CopilotQuotaInfo),
    Runner(RunnerEvent),
    Toast {
        message: String,
        is_error: bool,
    },
}

struct PendingPermissionEntry {
    view: PendingPermissionView,
    responder: oneshot::Sender<PermissionDecision>,
}

pub struct UgaWindowApp {
    paths: AppPaths,
    rt: tokio::runtime::Handle,
    backend: Arc<dyn CopilotBackend>,
    diagnostics: Arc<DiagnosticsHub>,
    root_cancel: CancellationToken,
    tx: mpsc::UnboundedSender<AppEvent>,
    rx: mpsc::UnboundedReceiver<AppEvent>,

    auth: AuthState,
    catalog: CatalogState,
    login_ui: LoginUiState,

    projects: Vec<Project>,
    sessions: Vec<Session>,
    active_session_id: Option<Uuid>,
    settings: AppSettings,
    automations: Vec<AutomationItem>,

    central_view: CentralView,
    nav_history: NavHistory<NavTargetKey>,
    sidebar_state: SidebarState,
    composer_state: ComposerState,
    right_panel_state: RightPanelState,
    customizations_ui: CustomizationsUiState,
    automations_ui: AutomationsUiState,
    settings_ui: SettingsUiState,
    customizations_snap: CustomizationsSnapshot,
    highlighter: SyntaxHighlighter,

    quota_info: CopilotQuotaInfo,
    quota_popover_open: bool,

    snapshots: HashMap<Uuid, WorkspaceSnapshot>,
    indices: HashMap<Uuid, WorkspaceIndex>,
    branches: HashMap<Uuid, Option<String>>,
    changes_by_session: HashMap<Uuid, Vec<FileChange>>,
    pending_permissions: HashMap<Uuid, PendingPermissionEntry>,
    session_cancels: HashMap<Uuid, CancellationToken>,
    active_turn_ids: HashMap<Uuid, u64>,
    next_turn_id: u64,
    turn_done_notifiers: HashMap<Uuid, Arc<Notify>>,
    turn_started_instants: HashMap<Uuid, Instant>,
    queues: HashMap<Uuid, PromptQueueState>,
    runner_cancels: HashMap<Uuid, CancellationToken>,
    observed_tools: Vec<String>,

    git_available: bool,
    external_editor: Option<PathBuf>,
    quick_open_open: bool,
    quick_open_query: String,
    toast: Option<(String, bool, f64)>,
}

impl UgaWindowApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: AppPaths,
        rt: tokio::runtime::Handle,
        backend: Arc<dyn CopilotBackend>,
        diagnostics: Arc<DiagnosticsHub>,
    ) -> Self {
        configure_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, ThemeMode::Dark, 1.0);
        let (tx, rx) = mpsc::unbounded_channel();
        let root_cancel = CancellationToken::new();

        let git_available = detect_git_binary().is_some();
        let external_editor = detect_external_editor();

        let app = Self {
            paths,
            rt,
            backend,
            diagnostics,
            root_cancel,
            tx,
            rx,
            auth: AuthState::Checking,
            catalog: CatalogState::default(),
            login_ui: LoginUiState::default(),
            projects: Vec::new(),
            sessions: Vec::new(),
            active_session_id: None,
            settings: AppSettings::default(),
            automations: Vec::new(),
            central_view: CentralView::Session,
            nav_history: NavHistory::default(),
            sidebar_state: SidebarState::default(),
            composer_state: ComposerState::default(),
            right_panel_state: RightPanelState::default(),
            customizations_ui: CustomizationsUiState::default(),
            automations_ui: AutomationsUiState::default(),
            settings_ui: SettingsUiState::default(),
            customizations_snap: CustomizationsSnapshot::default(),
            highlighter: SyntaxHighlighter::new(),
            quota_info: CopilotQuotaInfo::default(),
            quota_popover_open: false,
            snapshots: HashMap::new(),
            indices: HashMap::new(),
            branches: HashMap::new(),
            changes_by_session: HashMap::new(),
            pending_permissions: HashMap::new(),
            session_cancels: HashMap::new(),
            active_turn_ids: HashMap::new(),
            next_turn_id: 1,
            turn_done_notifiers: HashMap::new(),
            turn_started_instants: HashMap::new(),
            queues: HashMap::new(),
            runner_cancels: HashMap::new(),
            observed_tools: Vec::new(),
            git_available,
            external_editor,
            quick_open_open: false,
            quick_open_query: String::new(),
            toast: None,
        };

        app.spawn_load_initial(&cc.egui_ctx);
        app.spawn_check_auth(&cc.egui_ctx);
        app
    }

    fn spawn_load_initial(&self, ctx: &egui::Context) {
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let automations = load_automations(&paths.automations_file).await;
            match load_all(&paths).await {
                Ok((root, sessions)) => {
                    let _ = tx.send(AppEvent::LoadedInitial {
                        root,
                        sessions,
                        automations,
                    });
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::Toast {
                        message: format!("Erro ao carregar ./data/: {err}"),
                        is_error: true,
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_check_auth(&self, ctx: &egui::Context) {
        let backend = Arc::clone(&self.backend);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let (auth, catalog) = backend.check_auth_and_discover().await;
            let _ = tx.send(AppEvent::AuthDiscovered { auth, catalog });
            ctx.request_repaint();
        });
    }

    fn spawn_fetch_quota(&mut self, ctx: &egui::Context) {
        self.quota_info.loading = true;
        let backend = Arc::clone(&self.backend);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let info = backend.fetch_quota_info().await;
            let _ = tx.send(AppEvent::QuotaLoaded(info));
            ctx.request_repaint();
        });
    }

    fn persist_settings(&self) {
        let paths = self.paths.clone();
        let settings = self.settings.clone();
        self.rt.spawn(async move {
            if let Err(err) = save_settings(&paths, &settings).await {
                tracing::warn!("Falha ao salvar settings.json: {err}");
            }
        });
    }

    fn navigate_to(&mut self, target: NavTargetKey, ctx: &egui::Context) {
        self.nav_history.push(target.clone());
        self.apply_nav_target(target, ctx);
    }

    fn apply_nav_target(&mut self, target: NavTargetKey, ctx: &egui::Context) {
        match target {
            NavTargetKey::Session(sid) => {
                if self.sessions.iter().any(|s| s.id == sid && !s.archived) {
                    self.active_session_id = Some(sid);
                    self.central_view = CentralView::Session;
                    self.composer_state.stick_to_bottom = true;
                    self.ensure_session_workspace_loaded(sid, ctx);
                    self.spawn_refresh_changes(sid, ctx);
                    self.spawn_discover_customizations(ctx);
                }
            }
            NavTargetKey::Automations => {
                self.central_view = CentralView::Automations;
            }
            NavTargetKey::Customization(sec) => {
                self.central_view = CentralView::Customization(sec);
                self.customizations_ui.active_section = Some(sec);
                self.spawn_discover_customizations(ctx);
            }
            NavTargetKey::Settings => {
                self.central_view = CentralView::Settings;
            }
        }
    }

    fn spawn_discover_customizations(&self, ctx: &egui::Context) {
        let project_root = self
            .active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.working_dir.clone())
            .or_else(|| self.projects.first().map(|p| p.root_path.clone()));
        let copilot_home = self.paths.copilot_home_dir.clone();
        let catalog = self.catalog.clone();
        let observed = self.observed_tools.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let snap = discover_customizations(project_root, copilot_home, catalog, observed).await;
            let _ = tx.send(AppEvent::CustomizationsReady(snap));
            ctx.request_repaint();
        });
    }

    fn persist_root(&self) {
        let paths = self.paths.clone();
        let state = PersistedAppState {
            projects: self.projects.clone(),
            session_ids: self.sessions.iter().map(|s| s.id).collect(),
            active_session_id: self.active_session_id,
            settings: self.settings.clone(),
        };
        self.rt.spawn(async move {
            if let Err(err) = save_root_state(&paths, &state).await {
                tracing::warn!("Falha ao salvar state.json: {err}");
            }
        });
    }

    fn persist_session(&self, session_id: Uuid) {
        if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id).cloned() {
            let paths = self.paths.clone();
            self.rt.spawn(async move {
                if let Err(err) = save_session(&paths, &sess).await {
                    tracing::warn!("Falha ao salvar sessão {}: {err}", sess.id);
                }
            });
        }
    }

    fn persist_automations(&self) {
        let path = self.paths.automations_file.clone();
        let items = self.automations.clone();
        self.rt.spawn(async move {
            let _ = save_automations(&path, &items).await;
        });
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        for _ in 0..256 {
            let Ok(ev) = self.rx.try_recv() else {
                break;
            };
            self.handle_event(ev, ctx);
        }
    }

    fn handle_event(&mut self, ev: AppEvent, ctx: &egui::Context) {
        match ev {
            AppEvent::LoadedInitial {
                root,
                sessions,
                automations,
            } => {
                self.projects = root.projects;
                self.settings = root.settings;
                self.sessions = sessions;
                self.automations = automations;
                apply_theme(ctx, self.settings.theme_mode, self.settings.ui_scale);
                self.highlighter.set_theme_mode(self.settings.theme_mode);

                self.active_session_id = root
                    .active_session_id
                    .filter(|id| self.sessions.iter().any(|s| s.id == *id && !s.archived))
                    .or_else(|| self.sessions.iter().find(|s| !s.archived).map(|s| s.id));

                if let Some(sid) = self.active_session_id {
                    self.nav_history.push(NavTargetKey::Session(sid));
                    self.ensure_session_workspace_loaded(sid, ctx);
                }
                self.spawn_discover_customizations(ctx);
            }
            AppEvent::AuthDiscovered { auth, catalog } => {
                let is_connected = matches!(
                    auth,
                    AuthState::Authenticated { .. } | AuthState::MockMode
                );
                self.auth = auth;
                if !catalog.models.is_empty() {
                    self.catalog = catalog;
                    self.spawn_discover_customizations(ctx);
                }
                if is_connected && self.quota_info.fetched_at.is_none() && !self.quota_info.loading
                {
                    self.spawn_fetch_quota(ctx);
                }
            }
            AppEvent::QuotaLoaded(info) => {
                self.quota_info = info;
            }
            AppEvent::Login(lev) => match lev {
                LoginEvent::Status(line) => {
                    self.login_ui.status_lines.push(line);
                }
                LoginEvent::DeviceCode {
                    verification_uri,
                    user_code,
                } => {
                    self.login_ui.verification_uri = Some(verification_uri);
                    self.login_ui.user_code = Some(user_code);
                }
                LoginEvent::Completed => {
                    self.login_ui.in_progress = false;
                    self.login_ui
                        .status_lines
                        .push(String::from("Login concluído! Verificando modelos..."));
                    self.spawn_check_auth(ctx);
                }
                LoginEvent::Failed(err) => {
                    self.login_ui.in_progress = false;
                    self.login_ui.status_lines.push(err);
                }
            },
            AppEvent::FolderPicked(path) => {
                if let Some(existing) = self.projects.iter_mut().find(|p| p.root_path == path) {
                    existing.expanded = true;
                    let pid = existing.id;
                    self.create_session(pid, false, ctx);
                } else {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Projeto")
                        .to_string();
                    let project = Project {
                        id: Uuid::new_v4(),
                        name,
                        root_path: path,
                        created_at: Utc::now(),
                        expanded: true,
                    };
                    let pid = project.id;
                    self.projects.push(project);
                    self.persist_root();
                    self.create_session(pid, false, ctx);
                }
                self.central_view = CentralView::Session;
            }
            AppEvent::AttachmentPicked(path) => {
                let rel_display = self
                    .active_session_id
                    .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                    .and_then(|s| path.strip_prefix(&s.working_dir).ok())
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|| {
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("anexo")
                            .to_string()
                    });
                if !self
                    .composer_state
                    .attachments
                    .iter()
                    .any(|a| a.abs_path == path)
                {
                    self.composer_state.attachments.push(FileAttachment {
                        display_name: rel_display,
                        rel_path: path.clone(),
                        abs_path: path,
                        inline_content: None,
                    });
                }
            }
            AppEvent::SessionInitialized {
                session_id,
                snapshot,
                index,
                branch,
                worktree_notice,
            } => {
                self.snapshots.insert(session_id, snapshot);
                self.indices.insert(session_id, index);
                self.branches.insert(session_id, branch);
                if let Some(note) = worktree_notice {
                    self.set_toast(ctx, note, false);
                }
                self.spawn_refresh_changes(session_id, ctx);
                self.spawn_discover_customizations(ctx);
            }
            AppEvent::ChangesReady {
                session_id,
                changes,
                summary,
            } => {
                self.changes_by_session.insert(session_id, changes);
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.diff_summary = summary;
                }
            }
            AppEvent::CustomizationsReady(snap) => {
                self.customizations_snap = snap;
            }
            AppEvent::CustomizationDocLoaded {
                path,
                title,
                content,
            } => match content {
                Ok(text) => {
                    self.customizations_ui.editor_path = Some(path);
                    self.customizations_ui.editor_title = title;
                    self.customizations_ui.editor_content = text;
                    self.customizations_ui.editor_dirty = false;
                }
                Err(err) => {
                    self.set_toast(ctx, err, true);
                }
            },
            AppEvent::FileLoaded {
                abs_path,
                rel_display,
                content,
                line,
            } => match content {
                Ok(text) => {
                    self.right_panel_state.viewer.abs_path = Some(abs_path);
                    self.right_panel_state.viewer.rel_display = rel_display;
                    self.right_panel_state.viewer.content = text;
                    self.right_panel_state.viewer.dirty = false;
                    self.right_panel_state.viewer.edit_mode = false;
                    self.right_panel_state.viewer.jump_to_line = line;
                    self.right_panel_state.viewer.error = None;
                }
                Err(err) => {
                    self.right_panel_state.viewer.error = Some(err);
                }
            },
            AppEvent::FileSaved { abs_path, result } => match result {
                Ok(()) => {
                    self.set_toast(
                        ctx,
                        format!("Arquivo salvo: {}", abs_path.display()),
                        false,
                    );
                    if let Some(sid) = self.active_session_id {
                        self.spawn_refresh_changes(sid, ctx);
                    }
                    self.spawn_discover_customizations(ctx);
                }
                Err(err) => {
                    self.set_toast(ctx, err, true);
                }
            },
            AppEvent::Agent { turn_id, event } => {
                let sid = agent_event_session_id(&event);
                if let Some(sid) = sid {
                    if self.active_turn_ids.get(&sid).copied() != Some(turn_id) {
                        return;
                    }
                }
                self.handle_agent_event(event, ctx);
            }
            AppEvent::SteerDispatchReady {
                session_id,
                prompt,
                attachments,
            } => {
                self.dispatch_prompt(session_id, prompt, attachments, ctx);
            }
            AppEvent::Runner(rev) => self.handle_runner_event(rev, ctx),
            AppEvent::Toast { message, is_error } => {
                self.set_toast(ctx, message, is_error);
            }
        }
    }

    fn handle_agent_event(&mut self, aev: AgentEvent, ctx: &egui::Context) {
        match aev {
            AgentEvent::RemoteSessionBound {
                session_id,
                remote_session_id,
            } => {
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.remote_session_id = Some(remote_session_id);
                }
            }
            AgentEvent::StatusSummary {
                session_id,
                summary,
            } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.status = SessionStatus::Working { summary };
                    sess.updated_at = Utc::now();
                }
            }
            AgentEvent::ThoughtDelta { session_id, text } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess.messages.last_mut() {
                        for block in msg.blocks.iter_mut().rev() {
                            if let AssistantBlock::Activities(acts) = block {
                                if let Some(act) = acts
                                    .iter_mut()
                                    .rev()
                                    .find(|a| a.kind == ActivityKind::Thinking)
                                {
                                    act.output_preview.push_str(&text);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            AgentEvent::MessageDelta { session_id, text } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess
                        .messages
                        .last_mut()
                        .filter(|m| m.role == MessageRole::Assistant)
                    {
                        match msg.blocks.last_mut() {
                            Some(AssistantBlock::Text(buf)) => {
                                buf.push_str(&text);
                            }
                            Some(AssistantBlock::Activities(_)) => {
                                if !msg.content.is_empty() && !msg.content.ends_with('\n') {
                                    msg.content.push_str("\n\n");
                                }
                                msg.blocks.push(AssistantBlock::Text(text.clone()));
                            }
                            None => {
                                msg.blocks.push(AssistantBlock::Text(text.clone()));
                            }
                        }
                        msg.content.push_str(&text);
                        msg.streaming = true;
                    }
                    sess.updated_at = Utc::now();
                }
            }
            AgentEvent::ActivityStarted {
                session_id,
                activity_id,
                kind,
                title,
                detail,
                file_path,
            } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if !self.observed_tools.iter().any(|t| t == &title) {
                    self.observed_tools.push(title.clone());
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess
                        .messages
                        .last_mut()
                        .filter(|m| m.role == MessageRole::Assistant)
                    {
                        let act = AgentActivity {
                            id: activity_id,
                            kind,
                            title: title.clone(),
                            detail,
                            status: ActivityStatus::Running,
                            file_path,
                            additions: 0,
                            deletions: 0,
                            output_preview: String::new(),
                            collapsed: true,
                            started_at: Utc::now(),
                        };
                        match msg.blocks.last_mut() {
                            Some(AssistantBlock::Activities(acts)) => acts.push(act),
                            _ => msg.blocks.push(AssistantBlock::Activities(vec![act])),
                        }
                    }
                    sess.status = SessionStatus::Working { summary: title };
                }
            }
            AgentEvent::ActivityUpdated {
                session_id,
                activity_id,
                status,
                title,
                file_path,
                additions,
                deletions,
                output_preview,
            } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                let mut edited_file = false;
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess
                        .messages
                        .last_mut()
                        .filter(|m| m.role == MessageRole::Assistant)
                    {
                        'outer: for block in msg.blocks.iter_mut().rev() {
                            if let AssistantBlock::Activities(acts) = block {
                                if let Some(act) = acts.iter_mut().find(|a| a.id == activity_id) {
                                    act.status = status;
                                    if let Some(t) = title {
                                        act.title = t;
                                    }
                                    if let Some(fp) = file_path {
                                        act.file_path = Some(fp);
                                    }
                                    act.additions = additions;
                                    act.deletions = deletions;
                                    if !output_preview.is_empty() {
                                        act.output_preview = output_preview;
                                    }
                                    if act.kind == ActivityKind::EditFile {
                                        edited_file = true;
                                    }
                                    break 'outer;
                                }
                            }
                        }
                    }
                }
                if edited_file {
                    self.spawn_refresh_changes(session_id, ctx);
                }
            }
            AgentEvent::PermissionRequested {
                session_id,
                request,
                responder,
            } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.status = SessionStatus::AwaitingPermission {
                        summary: request.title.clone(),
                    };
                }
                self.pending_permissions.insert(
                    session_id,
                    PendingPermissionEntry {
                        view: PendingPermissionView {
                            request,
                            reject_note: String::new(),
                        },
                        responder,
                    },
                );
            }
            AgentEvent::AutoApproved {
                session_id,
                tool_name,
                target,
            } => {
                if !self.session_cancels.contains_key(&session_id) {
                    return;
                }
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess
                        .messages
                        .last_mut()
                        .filter(|m| m.role == MessageRole::Assistant)
                    {
                        let act = AgentActivity {
                            id: Uuid::new_v4().to_string(),
                            kind: ActivityKind::Plan,
                            title: format!("Autopilot aprovou `{tool_name}`"),
                            detail: target,
                            status: ActivityStatus::Completed,
                            file_path: None,
                            additions: 0,
                            deletions: 0,
                            output_preview: String::new(),
                            collapsed: true,
                            started_at: Utc::now(),
                        };
                        match msg.blocks.last_mut() {
                            Some(AssistantBlock::Activities(acts)) => acts.push(act),
                            _ => msg.blocks.push(AssistantBlock::Activities(vec![act])),
                        }
                    }
                }
            }
            AgentEvent::CatalogUpdated(catalog) => {
                if !catalog.models.is_empty() {
                    self.catalog = catalog;
                    self.spawn_discover_customizations(ctx);
                }
            }
            AgentEvent::PlanUpdated { session_id, plan } => {
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.plan = plan;
                }
            }
            AgentEvent::TelemetryUpdated {
                session_id,
                telemetry,
            } => {
                if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    if let Some(msg) = sess
                        .messages
                        .last_mut()
                        .filter(|m| m.role == MessageRole::Assistant)
                    {
                        match &mut msg.telemetry {
                            Some(existing) => existing.merge_from(&telemetry),
                            None => msg.telemetry = Some(telemetry.clone()),
                        }
                    }
                    if let Some(used) = telemetry.context_used {
                        sess.usage.context_used = Some(used);
                    }
                    if let Some(limit) = telemetry.context_limit {
                        sess.usage.context_limit = Some(limit);
                    }
                    if let Some(sub) = telemetry.fusion_submodel {
                        sess.usage.last_fusion_submodel = Some(sub);
                    }
                }
            }
            AgentEvent::Completed {
                session_id,
                stop_reason,
                telemetry,
            } => {
                self.diagnostics.log_state(
                    Some(session_id),
                    format!(
                        "Working -> Done (stopReason={})",
                        stop_reason.as_deref().unwrap_or("ok")
                    ),
                );
                if let Some(mut t) = telemetry {
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(msg) = sess
                            .messages
                            .last_mut()
                            .filter(|m| m.role == MessageRole::Assistant)
                        {
                            if t.model_used.is_none() {
                                t.model_used = msg.model_label.clone();
                            }
                            match &mut msg.telemetry {
                                Some(existing) => {
                                    existing.merge_from(&t);
                                    t = existing.clone();
                                }
                                None => msg.telemetry = Some(t.clone()),
                            }
                        }
                        sess.usage.record_turn(&t);
                    }
                }
                self.finish_agent_turn(session_id, SessionStatus::Done);
                self.spawn_refresh_changes(session_id, ctx);
                self.spawn_discover_customizations(ctx);
                self.persist_session(session_id);

                if let Some(next_item) = self
                    .queues
                    .get_mut(&session_id)
                    .and_then(PromptQueueState::dequeue_on_completed)
                {
                    self.diagnostics.log_state(
                        Some(session_id),
                        "Fila: auto-despachando próximo prompt após conclusão",
                    );
                    self.dispatch_prompt(session_id, next_item.prompt, next_item.attachments, ctx);
                }
            }
            AgentEvent::Cancelled { session_id } => {
                if self.session_cancels.contains_key(&session_id) {
                    self.diagnostics
                        .log_state(Some(session_id), "Working -> Idle (Cancelled)");
                    self.pending_permissions.remove(&session_id);
                    self.finish_agent_turn(session_id, SessionStatus::Idle);
                    self.persist_session(session_id);
                }
            }
            AgentEvent::Error {
                session_id,
                message,
            } => {
                self.diagnostics
                    .log_error(Some(session_id), format!("Working -> Error: {message}"));
                self.pending_permissions.remove(&session_id);
                self.finish_agent_turn(
                    session_id,
                    SessionStatus::Error {
                        message: message.clone(),
                    },
                );
                if let Some(q) = self.queues.get_mut(&session_id) {
                    q.pause_on_failure_or_cancel("Pausada após erro");
                }
                self.set_toast(ctx, message, true);
                self.persist_session(session_id);
            }
        }
    }

    fn finish_agent_turn(&mut self, session_id: Uuid, final_status: SessionStatus) {
        self.session_cancels.remove(&session_id);
        self.active_turn_ids.remove(&session_id);
        self.turn_started_instants.remove(&session_id);
        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            sess.status = final_status;
            sess.updated_at = Utc::now();
            if let Some(msg) = sess.messages.last_mut() {
                msg.streaming = false;
            }
        }
    }

    fn handle_runner_event(&mut self, rev: RunnerEvent, ctx: &egui::Context) {
        match rev {
            RunnerEvent::OutputLine {
                session_id,
                tab_id,
                spans,
                raw_text,
                ..
            } => {
                if let Some(tab) = self.right_panel_state.tab_mut_by_id(session_id, tab_id) {
                    tab.lines.push((spans, raw_text));
                    if tab.lines.len() > 2000 {
                        tab.lines.remove(0);
                    }
                }
            }
            RunnerEvent::Finished {
                session_id,
                tab_id,
                exit_code,
                cancelled,
            } => {
                self.runner_cancels.remove(&tab_id);
                if let Some(tab) = self.right_panel_state.tab_mut_by_id(session_id, tab_id) {
                    tab.running = false;
                    tab.last_exit_code = exit_code;
                }
                if cancelled && self.active_session_id == Some(session_id) {
                    self.set_toast(ctx, String::from("Execução interrompida"), false);
                }
            }
            RunnerEvent::Error {
                session_id,
                tab_id,
                message,
            } => {
                self.runner_cancels.remove(&tab_id);
                if let Some(tab) = self.right_panel_state.tab_mut_by_id(session_id, tab_id) {
                    tab.running = false;
                }
                if self.active_session_id == Some(session_id) {
                    self.set_toast(ctx, message, true);
                }
            }
        }
    }

    fn create_session(&mut self, project_id: Uuid, use_worktree: bool, ctx: &egui::Context) -> Option<Uuid> {
        let project = self.projects.iter().find(|p| p.id == project_id)?.clone();
        let session_id = Uuid::new_v4();
        let count = self
            .sessions
            .iter()
            .filter(|s| s.project_id == project_id && !s.archived)
            .count()
            + 1;
        let model_id = if self.settings.last_model_id.is_empty() {
            self.catalog.default_model_id()
        } else {
            self.settings.last_model_id.clone()
        };

        let session = Session {
            id: session_id,
            project_id,
            title: format!("Sessão #{count}"),
            working_dir: project.root_path.clone(),
            is_worktree: false,
            worktree_branch: None,
            status: SessionStatus::Idle,
            permission_mode: self.settings.default_permission_mode,
            agent_mode: String::from("agent"),
            selected_model_id: model_id,
            selected_effort: self.settings.last_effort,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            messages: Vec::new(),
            diff_summary: DiffSummary::default(),
            archived: false,
            remote_session_id: None,
            session_allowed_tools: Vec::new(),
            usage: SessionUsage::default(),
            plan: PlanChecklist::default(),
        };

        self.sessions.push(session);
        self.active_session_id = Some(session_id);
        self.central_view = CentralView::Session;
        self.nav_history.push(NavTargetKey::Session(session_id));
        self.persist_root();
        self.persist_session(session_id);

        let paths = self.paths.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let root_path = project.root_path;

        self.rt.spawn(async move {
            let mut work_dir = root_path.clone();
            let mut worktree_notice = None;
            if use_worktree {
                let wt_base = paths.data_dir.join("worktrees");
                match create_optional_worktree(&root_path, session_id, &wt_base).await {
                    Ok((wt_dir, branch)) => {
                        work_dir = wt_dir;
                        worktree_notice = Some(format!("Worktree criado: {branch}"));
                    }
                    Err(err) => {
                        worktree_notice = Some(err.to_string());
                    }
                }
            }

            let branch = detect_git_branch_sync(&work_dir);
            let snapshot = WorkspaceSnapshot::capture(work_dir.clone())
                .await
                .unwrap_or_default();
            let snap_path = paths.snapshots_dir.join(format!("{session_id}.json"));
            let _ = snapshot.save(snap_path).await;
            let index = WorkspaceIndex::build(work_dir).await.unwrap_or_default();

            let _ = tx.send(AppEvent::SessionInitialized {
                session_id,
                snapshot,
                index,
                branch,
                worktree_notice,
            });
            ctx.request_repaint();
        });
        Some(session_id)
    }

    fn ensure_session_workspace_loaded(&self, session_id: Uuid, ctx: &egui::Context) {
        if self.indices.contains_key(&session_id) && self.snapshots.contains_key(&session_id) {
            return;
        }
        let Some(sess) = self.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        let working_dir = sess.working_dir.clone();
        let snap_path = self.paths.snapshots_dir.join(format!("{session_id}.json"));
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let branch = detect_git_branch_sync(&working_dir);
            let snapshot = match WorkspaceSnapshot::load(&snap_path).await {
                Ok(s) => s,
                Err(_) => {
                    let s = WorkspaceSnapshot::capture(working_dir.clone())
                        .await
                        .unwrap_or_default();
                    let _ = s.save(snap_path).await;
                    s
                }
            };
            let index = WorkspaceIndex::build(working_dir).await.unwrap_or_default();
            let _ = tx.send(AppEvent::SessionInitialized {
                session_id,
                snapshot,
                index,
                branch,
                worktree_notice: None,
            });
            ctx.request_repaint();
        });
    }

    fn spawn_refresh_changes(&self, session_id: Uuid, ctx: &egui::Context) {
        let Some(sess) = self.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        let working_dir = sess.working_dir.clone();
        let snapshot = self.snapshots.get(&session_id).cloned().unwrap_or_default();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            if let Ok((changes, summary)) = compute_changes(working_dir, snapshot).await {
                let _ = tx.send(AppEvent::ChangesReady {
                    session_id,
                    changes,
                    summary,
                });
                ctx.request_repaint();
            }
        });
    }

    fn open_folder_dialog(&self, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await {
                let _ = tx.send(AppEvent::FolderPicked(folder.path().to_path_buf()));
                ctx.request_repaint();
            }
        });
    }

    fn pick_attachment_dialog(&self, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Some(file) = rfd::AsyncFileDialog::new().pick_file().await {
                let _ = tx.send(AppEvent::AttachmentPicked(file.path().to_path_buf()));
                ctx.request_repaint();
            }
        });
    }

    fn open_file_in_viewer(&mut self, path: PathBuf, line: Option<usize>, ctx: &egui::Context) {
        let active_dir = self
            .active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.working_dir.clone());
        let abs = if path.is_absolute() {
            path
        } else if let Some(dir) = &active_dir {
            dir.join(&path)
        } else {
            path
        };
        let rel_display = active_dir
            .as_ref()
            .and_then(|d| abs.strip_prefix(d).ok())
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| abs.display().to_string());

        self.settings.right_panel_visible = true;
        self.right_panel_state.active_tab = RightTab::Files;

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let content = read_file_content(abs.clone())
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::FileLoaded {
                abs_path: abs,
                rel_display,
                content,
                line,
            });
            ctx.request_repaint();
        });
    }

    fn run_default_project_command(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id else {
            self.set_toast(ctx, String::from("Abra uma sessão primeiro."), true);
            return;
        };
        let Some(sess) = self.sessions.iter().find(|s| s.id == sid) else {
            return;
        };
        let cmds = detect_quick_commands(&sess.working_dir);
        let cmd = cmds
            .first()
            .map(|q| q.command.clone())
            .unwrap_or_else(|| String::from("git status"));
        self.settings.right_panel_visible = true;
        self.right_panel_state.active_tab = RightTab::Runner;
        let tab = self.right_panel_state.active_tab_mut(sid);
        let tab_id = tab.id;
        tab.command_input = cmd.clone();
        tab.last_command = cmd.clone();
        tab.lines.clear();
        tab.running = true;
        self.start_runner(sid, tab_id, cmd, ctx);
    }

    fn start_runner(&mut self, session_id: Uuid, tab_id: Uuid, command: String, ctx: &egui::Context) {
        if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id) {
            let working_dir = sess.working_dir.clone();
            let cancel = self.root_cancel.child_token();
            self.runner_cancels.insert(tab_id, cancel.clone());
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.rt.spawn(async move {
                let (rtx, mut rrx) = mpsc::unbounded_channel();
                let tx_fwd = tx.clone();
                let ctx_fwd = ctx.clone();
                let fwd = tokio::spawn(async move {
                    while let Some(ev) = rrx.recv().await {
                        let _ = tx_fwd.send(AppEvent::Runner(ev));
                        ctx_fwd.request_repaint();
                    }
                });
                if let Err(err) =
                    run_command_stream(session_id, tab_id, working_dir, command, rtx, cancel).await
                {
                    let _ = tx.send(AppEvent::Runner(RunnerEvent::Error {
                        session_id,
                        tab_id,
                        message: err.to_string(),
                    }));
                    ctx.request_repaint();
                }
                let _ = fwd.await;
            });
        }
    }

    fn set_toast(&mut self, ctx: &egui::Context, message: String, is_error: bool) {
        let until = ctx.input(|i| i.time) + 4.0;
        self.toast = Some((message, is_error, until));
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl_o, ctrl_n, ctrl_p, ctrl_b, ctrl_shift_d, ctrl_shift_a, alt_left, alt_right) =
            ctx.input(|i| {
                (
                    i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::O),
                    i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::N),
                    i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::P),
                    i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::B),
                    i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::D),
                    i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::A),
                    i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft),
                    i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight),
                )
            });

        if alt_left {
            if let Some(target) = self.nav_history.back() {
                self.apply_nav_target(target, ctx);
            }
        }
        if alt_right {
            if let Some(target) = self.nav_history.forward() {
                self.apply_nav_target(target, ctx);
            }
        }

        if ctrl_o {
            self.open_folder_dialog(ctx);
        }
        if ctrl_n {
            let pid = self
                .active_session_id
                .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                .map(|s| s.project_id)
                .or_else(|| self.projects.first().map(|p| p.id));
            if let Some(pid) = pid {
                self.create_session(pid, false, ctx);
            }
        }
        if ctrl_p {
            self.quick_open_open = !self.quick_open_open;
            self.quick_open_query.clear();
        }
        if ctrl_b {
            self.settings.sidebar_visible = !self.settings.sidebar_visible;
            self.persist_root();
        }
        if ctrl_shift_d {
            self.settings.right_panel_visible = !self.settings.right_panel_visible;
            self.persist_root();
        }
        if ctrl_shift_a {
            if let Some(sid) = self.active_session_id {
                self.toggle_autopilot(sid);
            }
        }
    }

    fn toggle_autopilot(&mut self, session_id: Uuid) {
        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            sess.permission_mode = match sess.permission_mode {
                PermissionMode::Manual => PermissionMode::Autopilot,
                PermissionMode::Autopilot => PermissionMode::Manual,
            };
        }
        self.persist_session(session_id);
    }

    fn process_sidebar_actions(&mut self, actions: Vec<SidebarAction>, ctx: &egui::Context) {
        for act in actions {
            match act {
                SidebarAction::NewSessionQuick => {
                    let pid = self
                        .active_session_id
                        .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                        .map(|s| s.project_id)
                        .or_else(|| self.projects.first().map(|p| p.id));
                    if let Some(pid) = pid {
                        self.create_session(pid, false, ctx);
                    } else {
                        self.open_folder_dialog(ctx);
                    }
                }
                SidebarAction::OpenAutomations => {
                    self.navigate_to(NavTargetKey::Automations, ctx);
                }
                SidebarAction::OpenCustomization(sec) => {
                    self.navigate_to(NavTargetKey::Customization(sec), ctx);
                }
                SidebarAction::OpenSettings => {
                    self.navigate_to(NavTargetKey::Settings, ctx);
                }
                SidebarAction::PickProjectFolder => self.open_folder_dialog(ctx),
                SidebarAction::RemoveProject(pid) => {
                    self.projects.retain(|p| p.id != pid);
                    self.persist_root();
                }
                SidebarAction::CreateSession {
                    project_id,
                    use_worktree,
                } => {
                    self.create_session(project_id, use_worktree, ctx);
                }
                SidebarAction::SelectSession(sid) => {
                    self.navigate_to(NavTargetKey::Session(sid), ctx);
                    self.persist_root();
                }
                SidebarAction::RenameSession {
                    session_id,
                    new_title,
                } => {
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                        sess.title = new_title;
                    }
                    self.persist_session(session_id);
                }
                SidebarAction::ArchiveSession(sid) => {
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid) {
                        sess.archived = true;
                    }
                    if self.active_session_id == Some(sid) {
                        self.active_session_id =
                            self.sessions.iter().find(|s| !s.archived).map(|s| s.id);
                    }
                    self.persist_session(sid);
                    self.persist_root();
                }
                SidebarAction::UnarchiveSession(sid) => {
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid) {
                        sess.archived = false;
                    }
                    self.active_session_id = Some(sid);
                    self.central_view = CentralView::Session;
                    self.persist_session(sid);
                    self.persist_root();
                }
                SidebarAction::DeleteSession(sid) => {
                    if let Some(tok) = self.session_cancels.remove(&sid) {
                        tok.cancel();
                    }
                    self.sessions.retain(|s| s.id != sid);
                    if self.active_session_id == Some(sid) {
                        self.active_session_id =
                            self.sessions.iter().find(|s| !s.archived).map(|s| s.id);
                    }
                    self.persist_root();
                    let paths = self.paths.clone();
                    self.rt.spawn(async move {
                        let _ = delete_session_file(&paths, sid).await;
                    });
                }
            }
        }
    }

    fn process_chat_actions(&mut self, actions: Vec<ChatAction>, ctx: &egui::Context) {
        for act in actions {
            match act {
                ChatAction::StartLogin(mode) => {
                    self.login_ui.in_progress = true;
                    self.login_ui.status_lines.clear();
                    self.login_ui.user_code = None;
                    let backend = Arc::clone(&self.backend);
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    let cancel = self.root_cancel.child_token();
                    self.rt.spawn(async move {
                        let (ltx, mut lrx) = mpsc::unbounded_channel();
                        let tx_fwd = tx.clone();
                        let ctx_fwd = ctx.clone();
                        tokio::spawn(async move {
                            while let Some(ev) = lrx.recv().await {
                                let _ = tx_fwd.send(AppEvent::Login(ev));
                                ctx_fwd.request_repaint();
                            }
                        });
                        if let Err(err) = backend.start_login(mode, ltx, cancel).await {
                            let _ = tx.send(AppEvent::Login(LoginEvent::Failed(err.to_string())));
                            ctx.request_repaint();
                        }
                    });
                }
                ChatAction::RecheckAuth => self.spawn_check_auth(ctx),
                ChatAction::OpenFolder => self.open_folder_dialog(ctx),
                ChatAction::SwitchProjectSession(pid) => {
                    if let Some(existing) = self
                        .sessions
                        .iter()
                        .find(|s| s.project_id == pid && !s.archived)
                        .map(|s| s.id)
                    {
                        self.active_session_id = Some(existing);
                        self.ensure_session_workspace_loaded(existing, ctx);
                        self.spawn_discover_customizations(ctx);
                    } else {
                        self.create_session(pid, false, ctx);
                    }
                }
                ChatAction::CreateWorktreeSession(pid) => {
                    self.create_session(pid, true, ctx);
                }
                ChatAction::PickAttachmentFile => self.pick_attachment_dialog(ctx),
                ChatAction::SendPrompt {
                    session_id,
                    prompt,
                    attachments,
                } => self.dispatch_prompt(session_id, prompt, attachments, ctx),
                ChatAction::EnqueuePrompt {
                    session_id,
                    prompt,
                    attachments,
                } => {
                    let is_busy = self
                        .sessions
                        .iter()
                        .find(|s| s.id == session_id)
                        .is_some_and(|s| s.status.is_working() || s.status.is_awaiting_permission());
                    if is_busy {
                        self.queues
                            .entry(session_id)
                            .or_default()
                            .enqueue(prompt, attachments);
                        self.diagnostics
                            .log_state(Some(session_id), "Prompt adicionado à fila");
                    } else {
                        self.dispatch_prompt(session_id, prompt, attachments, ctx);
                    }
                }
                ChatAction::SteerPrompt {
                    session_id,
                    prompt,
                    attachments,
                } => {
                    self.steer_prompt(session_id, prompt, attachments, ctx);
                }
                ChatAction::SteerQueuedPrompt {
                    session_id,
                    item_id,
                } => {
                    if let Some(item) = self
                        .queues
                        .get_mut(&session_id)
                        .and_then(|q| q.take_by_id(item_id))
                    {
                        self.steer_prompt(session_id, item.prompt, item.attachments, ctx);
                    }
                }
                ChatAction::EditQueuedPrompt {
                    session_id,
                    item_id,
                } => {
                    if let Some(item) = self
                        .queues
                        .get_mut(&session_id)
                        .and_then(|q| q.take_by_id(item_id))
                    {
                        if self.composer_state.draft.trim().is_empty() {
                            self.composer_state.draft = item.prompt;
                        } else {
                            self.composer_state.draft.push('\n');
                            self.composer_state.draft.push_str(&item.prompt);
                        }
                        for att in item.attachments {
                            if !self
                                .composer_state
                                .attachments
                                .iter()
                                .any(|a| a.abs_path == att.abs_path)
                            {
                                self.composer_state.attachments.push(att);
                            }
                        }
                    }
                }
                ChatAction::RemoveQueuedPrompt {
                    session_id,
                    item_id,
                } => {
                    if let Some(q) = self.queues.get_mut(&session_id) {
                        q.remove_by_id(item_id);
                    }
                }
                ChatAction::ResumeQueue(sid) => {
                    let is_busy = self
                        .sessions
                        .iter()
                        .find(|s| s.id == sid)
                        .is_some_and(|s| s.status.is_working() || s.status.is_awaiting_permission());
                    if is_busy {
                        if let Some(q) = self.queues.get_mut(&sid) {
                            q.paused = false;
                            q.pause_reason = None;
                        }
                    } else if let Some(next_item) =
                        self.queues.get_mut(&sid).and_then(PromptQueueState::resume)
                    {
                        self.dispatch_prompt(sid, next_item.prompt, next_item.attachments, ctx);
                    }
                }
                ChatAction::RestartSession(sid) => {
                    self.restart_session(sid, ctx);
                }
                ChatAction::RunSlashCommand(exec) => match exec {
                    SlashCommandExec::SetPlanMode(sid) => {
                        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid) {
                            sess.agent_mode = String::from("plan");
                        }
                        self.persist_session(sid);
                        self.set_toast(ctx, String::from("Modo alterado para Plan"), false);
                    }
                    SlashCommandExec::SetAgentMode(sid) => {
                        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid) {
                            sess.agent_mode = String::from("agent");
                        }
                        self.persist_session(sid);
                        self.set_toast(ctx, String::from("Modo alterado para Agent"), false);
                    }
                    SlashCommandExec::NewSession => {
                        let pid = self
                            .active_session_id
                            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                            .map(|s| s.project_id)
                            .or_else(|| self.projects.first().map(|p| p.id));
                        if let Some(pid) = pid {
                            self.create_session(pid, false, ctx);
                        }
                    }
                    SlashCommandExec::ClearSession(sid) => {
                        self.restart_session(sid, ctx);
                    }
                    SlashCommandExec::OpenDiff => {
                        self.settings.right_panel_visible = true;
                        self.right_panel_state.active_tab = RightTab::Changes;
                        self.persist_settings();
                    }
                    SlashCommandExec::CompactSession(sid) => {
                        self.dispatch_prompt(sid, String::from("/compact"), Vec::new(), ctx);
                    }
                    SlashCommandExec::OpenSettings => {
                        self.navigate_to(NavTargetKey::Settings, ctx);
                    }
                    SlashCommandExec::RunAutomation(auto_id) => {
                        if let Some(item) =
                            self.automations.iter().find(|a| a.id == auto_id).cloned()
                        {
                            if let Some(sid) = self.active_session_id {
                                if item.autopilot {
                                    if let Some(s) =
                                        self.sessions.iter_mut().find(|s| s.id == sid)
                                    {
                                        s.permission_mode = PermissionMode::Autopilot;
                                    }
                                }
                                self.dispatch_prompt(sid, item.prompt, Vec::new(), ctx);
                            }
                        }
                    }
                },
                ChatAction::CancelTurn(sid) => {
                    if let Some(tok) = self.session_cancels.remove(&sid) {
                        tok.cancel();
                    }
                    self.active_turn_ids.remove(&sid);
                    self.pending_permissions.remove(&sid);
                    if let Some(q) = self.queues.get_mut(&sid) {
                        q.pause_on_failure_or_cancel("Pausada ao parar");
                    }
                    self.diagnostics
                        .log_state(Some(sid), "Working -> Idle (botão Parar)");
                    self.finish_agent_turn(sid, SessionStatus::Idle);
                    self.persist_session(sid);
                }
                ChatAction::RespondPermission {
                    session_id,
                    request_id,
                    decision,
                } => {
                    if let Some(entry) = self.pending_permissions.remove(&session_id) {
                        if entry.view.request.id == request_id {
                            if matches!(decision, PermissionDecision::AllowSession) {
                                if let Some(sess) =
                                    self.sessions.iter_mut().find(|s| s.id == session_id)
                                {
                                    sess.session_allowed_tools
                                        .push(entry.view.request.tool_name.clone());
                                }
                            }
                            let _ = entry.responder.send(decision);
                        }
                    }
                }
                ChatAction::SelectAgentMode {
                    session_id,
                    agent_mode,
                } => {
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                        sess.agent_mode = agent_mode;
                    }
                    self.persist_session(session_id);
                }
                ChatAction::SelectModel {
                    session_id,
                    model_id,
                } => {
                    self.settings.last_model_id = model_id.clone();
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                        sess.selected_model_id = model_id.clone();
                        if let Some(spec) = self.catalog.find_model(&model_id) {
                            if !spec.supported_efforts.is_empty()
                                && !spec.supported_efforts.contains(&sess.selected_effort)
                            {
                                sess.selected_effort = spec
                                    .default_effort
                                    .unwrap_or(spec.supported_efforts[0]);
                                self.settings.last_effort = sess.selected_effort;
                            }
                        }
                    }
                    self.persist_root();
                    self.persist_session(session_id);
                }
                ChatAction::SelectEffort { session_id, effort } => {
                    self.settings.last_effort = effort;
                    if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                        sess.selected_effort = effort;
                    }
                    self.persist_root();
                    self.persist_session(session_id);
                }
                ChatAction::ToggleAutopilot(sid) => self.toggle_autopilot(sid),
                ChatAction::OpenFile { path, line } => self.open_file_in_viewer(path, line, ctx),
            }
        }
    }

    fn process_customizations_actions(
        &mut self,
        actions: Vec<CustomizationsAction>,
        ctx: &egui::Context,
    ) {
        let project_root = self
            .active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.working_dir.clone())
            .or_else(|| self.projects.first().map(|p| p.root_path.clone()));

        for act in actions {
            match act {
                CustomizationsAction::BackToSession => {
                    self.central_view = CentralView::Session;
                    self.customizations_ui.active_section = None;
                }
                CustomizationsAction::SelectSection(sec) => {
                    self.central_view = CentralView::Customization(sec);
                    self.customizations_ui.active_section = Some(sec);
                }
                CustomizationsAction::Refresh => self.spawn_discover_customizations(ctx),
                CustomizationsAction::OpenDocFile { path, title } => {
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.rt.spawn(async move {
                        let content = read_file_content(path.clone())
                            .await
                            .map_err(|e| e.to_string());
                        let _ = tx.send(AppEvent::CustomizationDocLoaded {
                            path,
                            title,
                            content,
                        });
                        ctx.request_repaint();
                    });
                }
                CustomizationsAction::SaveDocFile { path, content } => {
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.rt.spawn(async move {
                        let res = write_file_content(path.clone(), content)
                            .await
                            .map_err(|e| e.to_string());
                        let _ = tx.send(AppEvent::FileSaved {
                            abs_path: path,
                            result: res,
                        });
                        ctx.request_repaint();
                    });
                }
                CustomizationsAction::CreateSkill { name, desc } => {
                    if let Some(root) = &project_root {
                        match create_skill_template(root, &name, &desc) {
                            Ok(p) => {
                                self.set_toast(ctx, format!("Skill criada: {}", p.display()), false);
                                self.spawn_discover_customizations(ctx);
                            }
                            Err(e) => self.set_toast(ctx, e.to_string(), true),
                        }
                    } else {
                        self.set_toast(ctx, String::from("Abra um projeto primeiro."), true);
                    }
                }
                CustomizationsAction::CreateInstruction { filename } => {
                    if let Some(root) = &project_root {
                        match create_instruction_file(root, &filename) {
                            Ok(p) => {
                                self.set_toast(
                                    ctx,
                                    format!("Instruction criada: {}", p.display()),
                                    false,
                                );
                                self.spawn_discover_customizations(ctx);
                            }
                            Err(e) => self.set_toast(ctx, e.to_string(), true),
                        }
                    } else {
                        self.set_toast(ctx, String::from("Abra um projeto primeiro."), true);
                    }
                }
                CustomizationsAction::CreateAgent { name, desc } => {
                    if let Some(root) = &project_root {
                        match create_agent_template(root, &name, &desc) {
                            Ok(p) => {
                                self.set_toast(
                                    ctx,
                                    format!("Agente criado: {}", p.display()),
                                    false,
                                );
                                self.spawn_discover_customizations(ctx);
                            }
                            Err(e) => self.set_toast(ctx, e.to_string(), true),
                        }
                    } else {
                        self.set_toast(ctx, String::from("Abra um projeto primeiro."), true);
                    }
                }
                CustomizationsAction::CreateHook { name } => {
                    if let Some(root) = &project_root {
                        match create_hook_template(root, &name) {
                            Ok(p) => {
                                self.set_toast(ctx, format!("Hook criado: {}", p.display()), false);
                                self.spawn_discover_customizations(ctx);
                            }
                            Err(e) => self.set_toast(ctx, e.to_string(), true),
                        }
                    } else {
                        self.set_toast(ctx, String::from("Abra um projeto primeiro."), true);
                    }
                }
                CustomizationsAction::ToggleMcp {
                    config_path,
                    name,
                    enabled,
                } => {
                    if let Err(e) = toggle_mcp_server(&config_path, &name, enabled) {
                        self.set_toast(ctx, e.to_string(), true);
                    } else {
                        self.spawn_discover_customizations(ctx);
                    }
                }
                CustomizationsAction::AddMcp {
                    name,
                    command,
                    args,
                } => {
                    let cfg = self.paths.copilot_home_dir.join("mcp-config.json");
                    if let Err(e) = upsert_mcp_server(&cfg, &name, &command, &args) {
                        self.set_toast(ctx, e.to_string(), true);
                    } else {
                        self.set_toast(ctx, format!("MCP `{name}` salvo."), false);
                        self.spawn_discover_customizations(ctx);
                    }
                }
            }
        }
    }

    fn process_automations_actions(
        &mut self,
        actions: Vec<AutomationsAction>,
        ctx: &egui::Context,
    ) {
        for act in actions {
            match act {
                AutomationsAction::BackToSession => {
                    self.central_view = CentralView::Session;
                }
                AutomationsAction::CreateAutomation {
                    title,
                    prompt,
                    autopilot,
                } => {
                    self.automations.push(AutomationItem {
                        id: Uuid::new_v4(),
                        title,
                        prompt,
                        project_id: self.projects.first().map(|p| p.id),
                        autopilot,
                    });
                    self.persist_automations();
                }
                AutomationsAction::DeleteAutomation(id) => {
                    self.automations.retain(|a| a.id != id);
                    self.persist_automations();
                }
                AutomationsAction::RunAutomation(id) => {
                    let Some(item) = self.automations.iter().find(|a| a.id == id).cloned() else {
                        continue;
                    };
                    let pid = item
                        .project_id
                        .filter(|p| self.projects.iter().any(|pr| pr.id == *p))
                        .or_else(|| {
                            self.active_session_id
                                .and_then(|sid| self.sessions.iter().find(|s| s.id == sid))
                                .map(|s| s.project_id)
                        })
                        .or_else(|| self.projects.first().map(|p| p.id));
                    let Some(pid) = pid else {
                        self.set_toast(ctx, String::from("Abra uma pasta de projeto primeiro."), true);
                        continue;
                    };
                    if let Some(sid) = self.create_session(pid, false, ctx) {
                        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid) {
                            sess.title = item.title.clone();
                            if item.autopilot {
                                sess.permission_mode = PermissionMode::Autopilot;
                            }
                        }
                        self.dispatch_prompt(sid, item.prompt, Vec::new(), ctx);
                    }
                }
            }
        }
    }

    fn dispatch_prompt(
        &mut self,
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
        ctx: &egui::Context,
    ) {
        let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) else {
            return;
        };

        if sess.messages.is_empty() && sess.title.starts_with("Sessão #") {
            let short: String = prompt.trim().chars().take(36).collect();
            if !short.is_empty() {
                sess.title = short;
            }
        }

        sess.messages.push(ChatMessage {
            id: Uuid::new_v4(),
            role: MessageRole::User,
            content: prompt.clone(),
            attachments: attachments.clone(),
            timestamp: Utc::now(),
            streaming: false,
            model_label: None,
            activities: Vec::new(),
            blocks: Vec::new(),
            telemetry: None,
        });

        let model_label = self
            .catalog
            .find_model(&sess.selected_model_id)
            .map(|m| {
                if m.is_fusion {
                    format!("{} ({})", m.name, sess.selected_effort.label())
                } else {
                    m.name.clone()
                }
            })
            .unwrap_or_else(|| sess.selected_model_id.clone());

        sess.messages.push(ChatMessage {
            id: Uuid::new_v4(),
            role: MessageRole::Assistant,
            content: String::new(),
            attachments: Vec::new(),
            timestamp: Utc::now(),
            streaming: true,
            model_label: Some(model_label),
            activities: Vec::new(),
            blocks: Vec::new(),
            telemetry: None,
        });
        sess.status = SessionStatus::Working {
            summary: String::from("Iniciando..."),
        };
        sess.updated_at = Utc::now();

        let req = PromptRequest {
            session_id,
            remote_session_id: sess.remote_session_id.clone(),
            working_dir: sess.working_dir.clone(),
            prompt,
            attachments,
            model_id: sess.selected_model_id.clone(),
            effort: sess.selected_effort,
            permission_mode: sess.permission_mode,
            agent_mode: sess.agent_mode.clone(),
            session_allowed_tools: sess.session_allowed_tools.clone(),
            blocked_patterns: self.settings.blocked_command_patterns.clone(),
        };

        self.diagnostics.log_state(
            Some(session_id),
            format!("Idle -> Working (modelo={})", req.model_id),
        );
        self.persist_session(session_id);

        let cancel = self.root_cancel.child_token();
        self.session_cancels.insert(session_id, cancel.clone());
        self.turn_started_instants.insert(session_id, Instant::now());
        let turn_id = self.next_turn_id;
        self.next_turn_id = self.next_turn_id.saturating_add(1);
        self.active_turn_ids.insert(session_id, turn_id);

        let done_notify = Arc::new(Notify::new());
        self.turn_done_notifiers
            .insert(session_id, Arc::clone(&done_notify));

        let backend = Arc::clone(&self.backend);
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let (atx, mut arx) = mpsc::unbounded_channel();
            let tx_fwd = tx.clone();
            let ctx_fwd = ctx.clone();
            let fwd = tokio::spawn(async move {
                while let Some(ev) = arx.recv().await {
                    let _ = tx_fwd.send(AppEvent::Agent { turn_id, event: ev });
                    ctx_fwd.request_repaint();
                }
            });

            if let Err(err) = backend.send_prompt(req, atx, cancel).await {
                if !matches!(err, crate::copilot::BackendError::Cancelled) {
                    let _ = tx.send(AppEvent::Agent {
                        turn_id,
                        event: AgentEvent::Error {
                            session_id,
                            message: err.to_string(),
                        },
                    });
                    ctx.request_repaint();
                }
            }
            let _ = fwd.await;
            done_notify.notify_waiters();
        });
    }

    fn steer_prompt(
        &mut self,
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
        ctx: &egui::Context,
    ) {
        let is_busy = self.session_cancels.contains_key(&session_id)
            || self
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .is_some_and(|s| s.status.is_working() || s.status.is_awaiting_permission());
        if !is_busy {
            self.dispatch_prompt(session_id, prompt, attachments, ctx);
            return;
        }

        if let Some(tok) = self.session_cancels.remove(&session_id) {
            tok.cancel();
        }
        self.active_turn_ids.remove(&session_id);
        self.pending_permissions.remove(&session_id);
        if let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            if let Some(msg) = sess.messages.last_mut() {
                msg.streaming = false;
            }
            sess.status = SessionStatus::Working {
                summary: String::from("Redirecionando (Steer)..."),
            };
            sess.updated_at = Utc::now();
        }
        self.diagnostics.log_state(
            Some(session_id),
            "Steer: cancelando turno atual (timeout 1.5s) e redirecionando",
        );

        let notify = self.turn_done_notifiers.remove(&session_id);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Some(n) = notify {
                let _ = tokio::time::timeout(Duration::from_millis(1500), n.notified()).await;
            } else {
                tokio::task::yield_now().await;
            }
            let _ = tx.send(AppEvent::SteerDispatchReady {
                session_id,
                prompt,
                attachments,
            });
            ctx.request_repaint();
        });
    }

    fn restart_session(&mut self, session_id: Uuid, ctx: &egui::Context) {
        if let Some(tok) = self.session_cancels.remove(&session_id) {
            tok.cancel();
        }
        self.active_turn_ids.remove(&session_id);
        self.pending_permissions.remove(&session_id);
        self.queues.remove(&session_id);
        self.composer_state = ComposerState::default();

        let project_id = self
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| s.project_id)
            .or_else(|| self.projects.first().map(|p| p.id));

        if let Some(pid) = project_id {
            self.create_session(pid, false, ctx);
            self.set_toast(
                ctx,
                String::from("Nova conversa iniciada neste projeto"),
                false,
            );
        }
    }

    fn process_right_actions(&mut self, actions: Vec<RightPanelAction>, ctx: &egui::Context) {
        for act in actions {
            match act {
                RightPanelAction::RefreshChanges(sid) => self.spawn_refresh_changes(sid, ctx),
                RightPanelAction::RevertFile {
                    session_id,
                    rel_path,
                } => {
                    if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id) {
                        let root = sess.working_dir.clone();
                        let snap = self.snapshots.get(&session_id).cloned().unwrap_or_default();
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.rt.spawn(async move {
                            match revert_file(root.clone(), rel_path.clone(), snap.clone()).await {
                                Ok(()) => {
                                    if let Ok((changes, summary)) =
                                        compute_changes(root, snap).await
                                    {
                                        let _ = tx.send(AppEvent::ChangesReady {
                                            session_id,
                                            changes,
                                            summary,
                                        });
                                    }
                                    let _ = tx.send(AppEvent::Toast {
                                        message: format!("Revertido: {}", rel_path.display()),
                                        is_error: false,
                                    });
                                }
                                Err(err) => {
                                    let _ = tx.send(AppEvent::Toast {
                                        message: err.to_string(),
                                        is_error: true,
                                    });
                                }
                            }
                            ctx.request_repaint();
                        });
                    }
                }
                RightPanelAction::OpenFileInViewer { path, line } => {
                    self.open_file_in_viewer(path, line, ctx);
                }
                RightPanelAction::SaveViewerFile { path, content } => {
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.rt.spawn(async move {
                        let res = write_file_content(path.clone(), content)
                            .await
                            .map_err(|e| e.to_string());
                        let _ = tx.send(AppEvent::FileSaved {
                            abs_path: path,
                            result: res,
                        });
                        ctx.request_repaint();
                    });
                }
                RightPanelAction::OpenExternal { path, line } => {
                    if let Err(err) = open_with_configured_editor(
                        &self.settings.external_editor_command,
                        self.external_editor.as_deref(),
                        &path,
                        line,
                    ) {
                        self.set_toast(ctx, err.to_string(), true);
                    }
                }
                RightPanelAction::MentionFile {
                    rel_path,
                    abs_path,
                    display_name,
                } => {
                    if !self
                        .composer_state
                        .attachments
                        .iter()
                        .any(|a| a.abs_path == abs_path)
                    {
                        self.composer_state.attachments.push(FileAttachment {
                            display_name,
                            rel_path,
                            abs_path,
                            inline_content: None,
                        });
                    }
                }
                RightPanelAction::RunCommand {
                    session_id,
                    tab_id,
                    command,
                } => {
                    self.start_runner(session_id, tab_id, command, ctx);
                }
                RightPanelAction::StopRunner {
                    session_id: _,
                    tab_id,
                } => {
                    if let Some(tok) = self.runner_cancels.get(&tab_id) {
                        tok.cancel();
                    }
                }
                RightPanelAction::CloseRunnerTab { session_id, tab_id } => {
                    if let Some(tok) = self.runner_cancels.remove(&tab_id) {
                        tok.cancel();
                    }
                    self.right_panel_state.close_runner_tab(session_id, tab_id);
                }
                RightPanelAction::SendRunnerOutputToCopilot { title, body } => {
                    self.composer_state.attachments.push(FileAttachment {
                        display_name: title,
                        rel_path: PathBuf::from("runner-output.txt"),
                        abs_path: PathBuf::from("runner-output.txt"),
                        inline_content: Some(body),
                    });
                    if self.composer_state.draft.trim().is_empty() {
                        self.composer_state.draft =
                            String::from("Analise a saída do comando anexado e corrija o erro.");
                    }
                }
                RightPanelAction::CopyDiagnostic => {
                    let status_str = self
                        .active_session_id
                        .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                        .map(|s| s.status.label().to_string())
                        .unwrap_or_else(|| String::from("Sem sessão ativa"));
                    let report = self
                        .diagnostics
                        .build_diagnostic_report(self.active_session_id, &status_str);
                    ctx.copy_text(report);
                    self.set_toast(
                        ctx,
                        String::from("Diagnóstico copiado para o clipboard"),
                        false,
                    );
                }
                RightPanelAction::OpenLogsFolder => {
                    if let Err(err) = open_logs_folder(self.diagnostics.logs_dir()) {
                        self.set_toast(ctx, err.to_string(), true);
                    }
                }
            }
        }
    }

    fn process_settings_actions(&mut self, actions: Vec<SettingsAction>, ctx: &egui::Context) {
        let mut settings_changed = false;
        for act in actions {
            match act {
                SettingsAction::BackToSession => {
                    if let Some(sid) = self.active_session_id {
                        self.navigate_to(NavTargetKey::Session(sid), ctx);
                    } else {
                        self.central_view = CentralView::Session;
                    }
                }
                SettingsAction::SaveCustomCopilotPath(path) => {
                    self.settings.custom_copilot_path = path;
                    settings_changed = true;
                    self.set_toast(
                        ctx,
                        String::from("Caminho do Copilot salvo em ./data/settings.json"),
                        false,
                    );
                }
                SettingsAction::StartLogin(mode) => {
                    self.process_chat_actions(vec![ChatAction::StartLogin(mode)], ctx);
                }
                SettingsAction::RecheckAuth => self.spawn_check_auth(ctx),
                SettingsAction::RefreshQuota => self.spawn_fetch_quota(ctx),
                SettingsAction::SetTheme(mode) => {
                    self.settings.theme_mode = mode;
                    apply_theme(ctx, mode, self.settings.ui_scale);
                    self.highlighter.set_theme_mode(mode);
                    settings_changed = true;
                }
                SettingsAction::SetUiScale(scale) => {
                    self.settings.ui_scale = scale;
                    apply_theme(ctx, self.settings.theme_mode, scale);
                    settings_changed = true;
                }
                SettingsAction::SetTimelineMaxWidth(w) => {
                    self.settings.timeline_max_width = w;
                    settings_changed = true;
                }
                SettingsAction::SetSendOnEnter(val) => {
                    self.settings.send_on_enter = val;
                    settings_changed = true;
                }
                SettingsAction::SetDefaultPermissionMode(mode) => {
                    self.settings.default_permission_mode = mode;
                    settings_changed = true;
                }
                SettingsAction::AddBlockedPattern(pat) => {
                    if !pat.is_empty() && !self.settings.blocked_command_patterns.contains(&pat) {
                        self.settings.blocked_command_patterns.push(pat);
                        settings_changed = true;
                    }
                }
                SettingsAction::RemoveBlockedPattern(idx) => {
                    if idx < self.settings.blocked_command_patterns.len() {
                        self.settings.blocked_command_patterns.remove(idx);
                        settings_changed = true;
                    }
                }
                SettingsAction::SetExternalEditorCommand(cmd) => {
                    self.settings.external_editor_command = cmd;
                    settings_changed = true;
                    self.set_toast(ctx, String::from("Editor externo atualizado"), false);
                }
                SettingsAction::OpenDirectory(dir) => {
                    if let Err(err) = open_logs_folder(&dir) {
                        self.set_toast(ctx, err.to_string(), true);
                    }
                }
            }
        }
        if settings_changed {
            self.persist_settings();
            self.persist_root();
        }
    }

    fn detect_resize_direction(ctx: &egui::Context) -> Option<ResizeDirection> {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_maximized {
            return None;
        }
        let pos = ctx.input(|i| i.pointer.hover_pos())?;
        let rect = ctx.screen_rect();
        let edge = 5.0_f32;
        let left = pos.x <= rect.left() + edge;
        let right = pos.x >= rect.right() - edge;
        let top = pos.y <= rect.top() + edge;
        let bottom = pos.y >= rect.bottom() - edge;

        match (left, right, top, bottom) {
            (true, _, true, _) => Some(ResizeDirection::NorthWest),
            (_, true, true, _) => Some(ResizeDirection::NorthEast),
            (true, _, _, true) => Some(ResizeDirection::SouthWest),
            (_, true, _, true) => Some(ResizeDirection::SouthEast),
            (true, _, _, _) => Some(ResizeDirection::West),
            (_, true, _, _) => Some(ResizeDirection::East),
            (_, _, true, _) => Some(ResizeDirection::North),
            (_, _, _, true) => Some(ResizeDirection::South),
            _ => None,
        }
    }

    fn handle_window_resize_edges(ctx: &egui::Context) -> bool {
        let Some(dir) = Self::detect_resize_direction(ctx) else {
            return false;
        };
        let icon = match dir {
            ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
        true
    }

    fn render_top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context, p: &ThemePalette, in_resize_edge: bool) {
        let bar_rect = ui.max_rect();
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        // Background interact para arrastar e duplo-clique (widgets filhos ganham prioridade)
        let drag_resp = ui.interact(
            bar_rect,
            egui::Id::new("custom_titlebar_drag"),
            Sense::click_and_drag(),
        );
        if !in_resize_edge {
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
            }
        }

        let mut quota_pill_rect = egui::Rect::NOTHING;

        ui.columns(3, |cols| {
            // Esquerda: Logo + Toggle Sidebar + Setas ← →
            cols[0].horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_icon(ui, Icon::Logo, 15.0, p.accent_bar);
                ui.label(
                    egui::RichText::new("UgaWindow")
                        .font(font_semibold(13.5))
                        .color(p.text_primary),
                );
                if icon_button(
                    ui,
                    Icon::SidebarLeft,
                    13.5,
                    if self.settings.sidebar_visible {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                    p.text_primary,
                    "Alternar barra lateral (Ctrl+B)",
                )
                .clicked()
                {
                    self.settings.sidebar_visible = !self.settings.sidebar_visible;
                    self.persist_settings();
                    self.persist_root();
                }

                ui.add_space(2.0);
                let can_back = self.nav_history.can_back();
                if icon_button(
                    ui,
                    Icon::ArrowLeft,
                    12.5,
                    if can_back {
                        p.text_primary
                    } else {
                        p.text_tertiary
                    },
                    p.text_primary,
                    "Voltar (Alt+Left)",
                )
                .clicked()
                    && can_back
                {
                    if let Some(target) = self.nav_history.back() {
                        self.apply_nav_target(target, ctx);
                    }
                }
                let can_fwd = self.nav_history.can_forward();
                if icon_button(
                    ui,
                    Icon::ArrowRight,
                    12.5,
                    if can_fwd {
                        p.text_primary
                    } else {
                        p.text_tertiary
                    },
                    p.text_primary,
                    "Avançar (Alt+Right)",
                )
                .clicked()
                    && can_fwd
                {
                    if let Some(target) = self.nav_history.forward() {
                        self.apply_nav_target(target, ctx);
                    }
                }
            });

            // Centro: Pill do projeto/sessão (Ctrl+P) + Open IDE + Play rápido
            cols[1].horizontal(|ui| {
                let avail = ui.available_width();
                ui.add_space((avail * 0.5 - 125.0).max(0.0));
                let proj_name = self
                    .active_session_id
                    .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                    .and_then(|s| self.projects.iter().find(|pr| pr.id == s.project_id))
                    .map(|pr| pr.name.as_str())
                    .unwrap_or("Abrir Projeto");

                let pill = egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            draw_icon(ui, Icon::Folder, 12.0, p.text_secondary);
                            ui.label(
                                egui::RichText::new(proj_name)
                                    .font(font_medium(12.0))
                                    .color(p.text_primary),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text("Trocar projeto / busca rápida (Ctrl+P)");
                if pill.clicked() {
                    self.quick_open_open = true;
                    self.quick_open_query.clear();
                }

                let active_dir = self
                    .active_session_id
                    .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                    .map(|s| s.working_dir.clone());
                let editor_ready = active_dir.is_some()
                    && (self.external_editor.is_some()
                        || !self.settings.external_editor_command.trim().is_empty());
                let ide_resp = egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let fg = if editor_ready {
                                p.text_primary
                            } else {
                                p.text_tertiary
                            };
                            draw_icon(ui, Icon::ExternalLink, 11.0, fg);
                            ui.label(
                                egui::RichText::new("Open IDE")
                                    .font(font_medium(11.0))
                                    .color(fg),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text(if editor_ready {
                        "Abrir pasta/worktree da sessão no editor externo"
                    } else {
                        "Nenhum editor externo detectado ou configurado em Settings"
                    });
                if ide_resp.clicked() && editor_ready {
                    if let Some(dir) = active_dir {
                        if let Err(err) = open_with_configured_editor(
                            &self.settings.external_editor_command,
                            self.external_editor.as_deref(),
                            &dir,
                            None,
                        ) {
                            self.set_toast(ctx, err.to_string(), true);
                        }
                    }
                }

                if icon_button(
                    ui,
                    Icon::Play,
                    11.5,
                    p.status_green,
                    p.text_primary,
                    "Executar comando padrão do projeto no Runner",
                )
                .clicked()
                {
                    self.run_default_project_command(ctx);
                }
            });

            // Direita: Botões da janela (Min/Max/Close) · separador · Toggle painel direito · Dark/Light · Pill Copilot & Cota
            cols[2].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                // Botão Fechar (hover vermelho #C42B1C com ícone branco)
                let (close_rect, close_resp) =
                    ui.allocate_exact_size(egui::vec2(30.0, 26.0), Sense::click());
                if close_resp.hovered() {
                    ui.painter().rect_filled(
                        close_rect,
                        CornerRadius::same(5),
                        Color32::from_rgb(196, 43, 28),
                    );
                }
                super::icons::paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(close_rect.center(), egui::vec2(11.0, 11.0)),
                    Icon::WinClose,
                    if close_resp.hovered() {
                        Color32::WHITE
                    } else {
                        p.text_secondary
                    },
                );
                if close_resp.on_hover_text("Fechar").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                // Botão Maximizar / Restaurar
                let (max_rect, max_resp) =
                    ui.allocate_exact_size(egui::vec2(28.0, 26.0), Sense::click());
                if max_resp.hovered() {
                    ui.painter()
                        .rect_filled(max_rect, CornerRadius::same(5), p.bg_hover);
                }
                super::icons::paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(max_rect.center(), egui::vec2(11.0, 11.0)),
                    if is_maximized {
                        Icon::WinRestore
                    } else {
                        Icon::WinMaximize
                    },
                    if max_resp.hovered() {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
                if max_resp
                    .on_hover_text(if is_maximized { "Restaurar" } else { "Maximizar" })
                    .clicked()
                {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                // Botão Minimizar
                let (min_rect, min_resp) =
                    ui.allocate_exact_size(egui::vec2(28.0, 26.0), Sense::click());
                if min_resp.hovered() {
                    ui.painter()
                        .rect_filled(min_rect, CornerRadius::same(5), p.bg_hover);
                }
                super::icons::paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(min_rect.center(), egui::vec2(11.0, 11.0)),
                    Icon::WinMinimize,
                    if min_resp.hovered() {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
                if min_resp.on_hover_text("Minimizar").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                // Separador fino
                let (sep_rect, _) =
                    ui.allocate_exact_size(egui::vec2(1.0, 16.0), Sense::hover());
                ui.painter().line_segment(
                    [sep_rect.center_top(), sep_rect.center_bottom()],
                    Stroke::new(1.0_f32, p.border_subtle),
                );

                if icon_button(
                    ui,
                    Icon::PanelRight,
                    13.5,
                    if self.settings.right_panel_visible {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                    p.text_primary,
                    "Alternar painel direito (Ctrl+Shift+D)",
                )
                .clicked()
                {
                    self.settings.right_panel_visible = !self.settings.right_panel_visible;
                    self.persist_settings();
                    self.persist_root();
                }

                let theme_icon = match self.settings.theme_mode {
                    ThemeMode::Dark => Icon::Sun,
                    ThemeMode::Light => Icon::Moon,
                };
                if icon_button(
                    ui,
                    theme_icon,
                    13.5,
                    p.text_secondary,
                    p.text_primary,
                    "Alternar tema Dark / Light",
                )
                .clicked()
                {
                    self.settings.theme_mode = match self.settings.theme_mode {
                        ThemeMode::Dark => ThemeMode::Light,
                        ThemeMode::Light => ThemeMode::Dark,
                    };
                    apply_theme(ctx, self.settings.theme_mode, self.settings.ui_scale);
                    self.highlighter.set_theme_mode(self.settings.theme_mode);
                    self.persist_settings();
                    self.persist_root();
                }

                let quota_suffix = self
                    .quota_info
                    .ratio()
                    .map(|r| format!(" · {:.0}%", r * 100.0))
                    .or_else(|| {
                        self.quota_info
                            .plan_name
                            .as_deref()
                            .map(|pl| format!(" · {pl}"))
                    })
                    .unwrap_or_default();

                let (auth_lbl, auth_bg, auth_border, auth_dot, auth_fg) = match &self.auth {
                    AuthState::Checking => (
                        String::from("Verificando..."),
                        p.bg_elevated,
                        p.border_subtle,
                        p.text_tertiary,
                        p.text_secondary,
                    ),
                    AuthState::MockMode => (
                        format!("Mock{quota_suffix}"),
                        p.badge_work_bg,
                        p.badge_work_border,
                        p.accent_bar,
                        p.badge_work_text,
                    ),
                    AuthState::Authenticated { .. } => (
                        format!("Copilot{quota_suffix}"),
                        p.badge_ok_bg,
                        p.badge_ok_border,
                        p.status_green,
                        p.badge_ok_text,
                    ),
                    AuthState::Unauthenticated { .. } => (
                        String::from("Login Necessário"),
                        p.badge_warn_bg,
                        p.status_amber,
                        p.status_amber,
                        p.badge_warn_text,
                    ),
                    AuthState::BinaryMissing { .. } => (
                        String::from("Sidecar Ausente"),
                        p.badge_err_bg,
                        p.status_red,
                        p.status_red,
                        p.badge_err_text,
                    ),
                };
                let pill_resp = egui::Frame::new()
                    .fill(auth_bg)
                    .stroke(Stroke::new(1.0_f32, auth_border))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.0, auth_dot);
                            ui.label(
                                egui::RichText::new(auth_lbl)
                                    .font(font_medium(11.0))
                                    .color(auth_fg),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text("Ver plano, cota mensal e configurações da conta Copilot");
                quota_pill_rect = pill_resp.rect;
                if pill_resp.clicked() {
                    self.quota_popover_open = !self.quota_popover_open;
                    if self.quota_popover_open
                        && self.quota_info.fetched_at.is_none()
                        && !self.quota_info.loading
                    {
                        self.spawn_fetch_quota(ctx);
                    }
                }
            });
        });

        if self.quota_popover_open && quota_pill_rect.is_positive() {
            self.render_quota_popover(ctx, quota_pill_rect, p);
        }
    }

    fn render_quota_popover(&mut self, ctx: &egui::Context, anchor: egui::Rect, p: &ThemePalette) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.quota_popover_open = false;
            return;
        }
        let pos = egui::pos2(anchor.right(), anchor.bottom() + 6.0);
        let session_usage = self
            .active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.usage.clone())
            .unwrap_or_default();

        let area = egui::Area::new(egui::Id::new("copilot_quota_popover"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(305.0);
                        ui.horizontal(|ui| {
                            draw_icon(ui, Icon::Sparkle, 13.0, p.accent_bar);
                            ui.label(
                                egui::RichText::new("Plano & Cota GitHub Copilot")
                                    .font(font_semibold(13.0))
                                    .color(p.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        Icon::Close,
                                        11.0,
                                        p.text_tertiary,
                                        p.text_primary,
                                        "Fechar",
                                    )
                                    .clicked()
                                    {
                                        self.quota_popover_open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);

                        let account = self
                            .quota_info
                            .account_login
                            .as_deref()
                            .unwrap_or("Não reportado pelo runtime");
                        let plan = self
                            .quota_info
                            .plan_name
                            .as_deref()
                            .unwrap_or("Não reportado pelo runtime");
                        ui.label(
                            egui::RichText::new(format!("Conta: {account}  ·  Plano: {plan}"))
                                .font(font_medium(11.5))
                                .color(p.text_primary),
                        );

                        ui.add_space(8.0);
                        let ratio = self.quota_info.ratio();
                        let quota_txt = match (
                            self.quota_info.quota_used,
                            self.quota_info.quota_limit,
                            ratio,
                        ) {
                            (Some(u), Some(l), Some(r)) => {
                                let unit =
                                    self.quota_info.quota_unit.as_deref().unwrap_or("créditos");
                                format!("{u:.1} / {l:.1} {unit} ({:.0}%)", r * 100.0)
                            }
                            (None, None, Some(r)) => format!("{:.0}% usado", r * 100.0),
                            _ => String::from("Não reportado pelo runtime"),
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Cota Mensal")
                                    .font(font_medium(11.5))
                                    .color(p.text_secondary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(quota_txt)
                                            .font(font_medium(11.0))
                                            .color(p.text_primary),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        let (bar_rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 6.0),
                            Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::same(3), p.bg_base);
                        if let Some(r) = ratio {
                            let fill_c = if r >= 0.90 {
                                p.status_red
                            } else if r >= 0.75 {
                                p.status_amber
                            } else {
                                p.accent_blue
                            };
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    bar_rect.min,
                                    egui::vec2(bar_rect.width() * r, bar_rect.height()),
                                ),
                                CornerRadius::same(3),
                                fill_c,
                            );
                        }

                        if let Some(reset) = &self.quota_info.reset_date {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!("Renovação (reset): {reset}"))
                                    .font(font_medium(11.0))
                                    .color(p.text_tertiary),
                            );
                        }
                        if let Some(fusion_note) = &self.quota_info.fusion_discount_note {
                            ui.label(
                                egui::RichText::new(fusion_note)
                                    .font(font_medium(11.0))
                                    .color(p.text_tertiary),
                            );
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let sess_cr = session_usage
                            .total_credits
                            .map(|c| format!("{c:.2} créditos"))
                            .unwrap_or_else(|| String::from("—"));
                        let sess_tok = if session_usage.has_token_data {
                            format!(
                                "{} in / {} out",
                                session_usage.total_input_tokens,
                                session_usage.total_output_tokens
                            )
                        } else {
                            String::from("—")
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Sessão atual: {sess_cr} · {sess_tok}"
                            ))
                            .font(font_medium(11.5))
                            .color(p.text_secondary),
                        );

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !self.quota_info.loading,
                                    super::theme::primary_button(
                                        if self.quota_info.loading {
                                            "Atualizando..."
                                        } else {
                                            "Atualizar Cota"
                                        },
                                        p,
                                    ),
                                )
                                .clicked()
                            {
                                self.spawn_fetch_quota(ctx);
                            }
                            if ui
                                .add(super::theme::secondary_button("Configurações da Conta", p))
                                .clicked()
                            {
                                self.quota_popover_open = false;
                                self.navigate_to(NavTargetKey::Settings, ctx);
                            }
                        });
                    });
            });

        if area.response.clicked_elsewhere()
            && !anchor.contains(ctx.pointer_interact_pos().unwrap_or_default())
        {
            self.quota_popover_open = false;
        }
    }

    fn render_quick_open_modal(&mut self, ctx: &egui::Context, p: &ThemePalette) {
        if !self.quick_open_open {
            return;
        }
        let mut open = self.quick_open_open;
        let mut selected_session = None;
        let mut selected_file = None;

        egui::Window::new("Busca Rápida (Ctrl+P)")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0])
            .fixed_size([460.0, 320.0])
            .show(ctx, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.quick_open_query)
                        .hint_text("Buscar arquivos ou sessões...")
                        .desired_width(f32::INFINITY),
                );
                edit.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.quick_open_open = false;
                }
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let q = self.quick_open_query.trim().to_ascii_lowercase();
                    if let Some(sid) = self.active_session_id {
                        if let Some(idx) = self.indices.get(&sid) {
                            let files = idx.fuzzy_search(&self.quick_open_query, 10);
                            if !files.is_empty() {
                                ui.label(
                                    egui::RichText::new("Arquivos")
                                        .font(font_medium(11.5))
                                        .color(p.text_secondary),
                                );
                                for f in files {
                                    if ui.selectable_label(false, &f.rel_display).clicked() {
                                        selected_file = Some(f.abs_path);
                                    }
                                }
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Sessões")
                            .font(font_medium(11.5))
                            .color(p.text_secondary),
                    );
                    for s in &self.sessions {
                        if !s.archived && (q.is_empty() || s.title.to_ascii_lowercase().contains(&q))
                        {
                            if ui.selectable_label(false, &s.title).clicked() {
                                selected_session = Some(s.id);
                            }
                        }
                    }
                });
            });

        self.quick_open_open = open;
        if let Some(sid) = selected_session {
            self.active_session_id = Some(sid);
            self.central_view = CentralView::Session;
            self.quick_open_open = false;
            self.ensure_session_workspace_loaded(sid, ctx);
        }
        if let Some(path) = selected_file {
            self.quick_open_open = false;
            self.open_file_in_viewer(path, None, ctx);
        }
    }
}

impl eframe::App for UgaWindowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events(ctx);
        self.handle_global_shortcuts(ctx);
        let p = ThemePalette::for_mode(self.settings.theme_mode);
        let in_resize_edge = Self::handle_window_resize_edges(ctx);
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        // 1. Barra Superior Unificada (40px, Custom Window Chrome)
        egui::TopBottomPanel::top("top_bar")
            .exact_height(40.0)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ctx, |ui| {
                self.render_top_bar(ui, ctx, &p, in_resize_edge);
            });

        // 2. Sidebar Esquerda
        if self.settings.sidebar_visible {
            let mut sidebar_actions = Vec::new();
            let active_cust = match self.central_view {
                CentralView::Customization(sec) => Some(sec),
                _ => None,
            };
            let in_auto = self.central_view == CentralView::Automations;
            let in_settings = self.central_view == CentralView::Settings;

            egui::SidePanel::left("left_sidebar")
                .default_width(self.settings.sidebar_width)
                .min_width(225.0)
                .max_width(400.0)
                .frame(
                    egui::Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .inner_margin(Margin::same(10)),
                )
                .show(ctx, |ui| {
                    sidebar_actions = render_sidebar(
                        ui,
                        &mut self.sidebar_state,
                        &mut self.projects,
                        &self.sessions,
                        self.active_session_id,
                        self.git_available,
                        self.automations.len(),
                        &self.customizations_snap,
                        active_cust,
                        in_auto,
                        in_settings,
                        &p,
                    );
                });
            self.process_sidebar_actions(sidebar_actions, ctx);
        }

        // 3. Mini Rail Vertical na Borda Direita
        let active_id = self.active_session_id;
        let changes_count = active_id
            .and_then(|id| self.changes_by_session.get(&id))
            .map(|c| c.len())
            .unwrap_or(0);
        let running_tasks_count = self.right_panel_state.running_tasks_count();
        let mut rail_clicked = None;
        egui::SidePanel::right("right_rail")
            .exact_width(38.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(4, 6)),
            )
            .show(ctx, |ui| {
                rail_clicked = render_right_rail(
                    ui,
                    self.right_panel_state.active_tab,
                    self.settings.right_panel_visible,
                    changes_count,
                    running_tasks_count,
                    &p,
                );
            });
        if let Some(tab) = rail_clicked {
            if self.settings.right_panel_visible && self.right_panel_state.active_tab == tab {
                self.settings.right_panel_visible = false;
            } else {
                self.settings.right_panel_visible = true;
                self.right_panel_state.active_tab = tab;
            }
            self.persist_settings();
            self.persist_root();
        }

        // 4. Painel Direito (Changes / Arquivos / Rodar Código / Logs)
        if self.settings.right_panel_visible {
            let mut right_actions = Vec::new();
            let working_dir = active_id
                .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                .map(|s| s.working_dir.clone());
            let changes = active_id
                .and_then(|id| self.changes_by_session.get(&id))
                .cloned()
                .unwrap_or_default();
            let index = active_id.and_then(|id| self.indices.get(&id));
            let external_editor_available = self.external_editor.is_some()
                || !self.settings.external_editor_command.trim().is_empty();

            egui::SidePanel::right("right_inspector")
                .default_width(self.settings.right_panel_width)
                .min_width(300.0)
                .max_width(700.0)
                .frame(
                    egui::Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .inner_margin(Margin::same(10)),
                )
                .show(ctx, |ui| {
                    right_actions = render_right_panel(
                        ui,
                        &mut self.right_panel_state,
                        active_id,
                        working_dir.as_ref(),
                        &changes,
                        index,
                        external_editor_available,
                        &self.diagnostics,
                        &mut self.highlighter,
                        &p,
                    );
                });
            self.process_right_actions(right_actions, ctx);
        }

        // 5. Painel Central (Sessão / Automações / Customizations / Settings)
        let mut chat_actions = Vec::new();
        let mut cust_actions = Vec::new();
        let mut auto_actions = Vec::new();
        let mut settings_actions = Vec::new();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg_base)
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| match self.central_view {
                CentralView::Session => {
                    let branch = active_id
                        .and_then(|id| self.branches.get(&id))
                        .and_then(|b| b.as_deref());
                    let active_session = active_id
                        .and_then(|id| self.sessions.iter_mut().find(|s| s.id == id));
                    let active_queue = active_id.and_then(|id| self.queues.get(&id));
                    let turn_elapsed_secs = active_id
                        .and_then(|id| self.turn_started_instants.get(&id))
                        .map(|inst| inst.elapsed().as_secs());
                    let pending_perm = active_id
                        .and_then(|id| self.pending_permissions.get_mut(&id))
                        .map(|entry| &mut entry.view);
                    let index = active_id.and_then(|id| self.indices.get(&id));

                    chat_actions = render_chat_panel(
                        ui,
                        &self.auth,
                        &mut self.login_ui,
                        &self.catalog,
                        &self.projects,
                        active_session,
                        active_queue,
                        branch,
                        self.git_available,
                        &self.customizations_snap.agents,
                        &self.customizations_snap.skills,
                        &self.automations,
                        self.settings.timeline_max_width,
                        self.settings.send_on_enter,
                        turn_elapsed_secs,
                        pending_perm,
                        &mut self.composer_state,
                        index,
                        &mut self.highlighter,
                        &p,
                    );
                }
                CentralView::Customization(sec) => {
                    cust_actions = render_customizations_view(
                        ui,
                        sec,
                        &mut self.customizations_ui,
                        &self.customizations_snap,
                        &self.auth,
                        &p,
                    );
                }
                CentralView::Automations => {
                    auto_actions = render_automations_view(
                        ui,
                        &mut self.automations_ui,
                        &self.automations,
                        &p,
                    );
                }
                CentralView::Settings => {
                    settings_actions = render_settings_view(
                        ui,
                        &mut self.settings_ui,
                        &self.settings,
                        &self.auth,
                        &self.quota_info,
                        &self.paths,
                        self.external_editor.as_ref(),
                        &p,
                    );
                }
            });

        self.process_chat_actions(chat_actions, ctx);
        self.process_customizations_actions(cust_actions, ctx);
        self.process_automations_actions(auto_actions, ctx);
        self.process_settings_actions(settings_actions, ctx);

        // Borda externa sutil 1px quando não maximizado (#2A3242 Dark / #D0D7DE Light)
        if !is_maximized {
            let outer_border = match self.settings.theme_mode {
                ThemeMode::Dark => Color32::from_rgb(42, 50, 66),
                ThemeMode::Light => Color32::from_rgb(208, 215, 222),
            };
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("window_outer_border"),
            ))
            .rect_stroke(
                ctx.screen_rect().shrink(0.5),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, outer_border),
                egui::StrokeKind::Inside,
            );
        }

        self.render_quick_open_modal(ctx, &p);

        if let Some((msg, is_err, until)) = &self.toast {
            let now = ctx.input(|i| i.time);
            if now < *until {
                egui::Area::new(egui::Id::new("toast_area"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, [-52.0, -16.0])
                    .show(ctx, |ui| {
                        card_frame(&p)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if *is_err {
                                    p.status_red
                                } else {
                                    p.status_green
                                },
                            ))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(msg)
                                        .small()
                                        .color(if *is_err {
                                            p.badge_err_text
                                        } else {
                                            p.text_primary
                                        }),
                                );
                            });
                    });
            } else {
                self.toast = None;
            }
        }
        let _ = Color32::TRANSPARENT;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.root_cancel.cancel();
    }
}

fn agent_event_session_id(ev: &AgentEvent) -> Option<Uuid> {
    match ev {
        AgentEvent::RemoteSessionBound { session_id, .. }
        | AgentEvent::StatusSummary { session_id, .. }
        | AgentEvent::ThoughtDelta { session_id, .. }
        | AgentEvent::MessageDelta { session_id, .. }
        | AgentEvent::ActivityStarted { session_id, .. }
        | AgentEvent::ActivityUpdated { session_id, .. }
        | AgentEvent::PermissionRequested { session_id, .. }
        | AgentEvent::AutoApproved { session_id, .. }
        | AgentEvent::PlanUpdated { session_id, .. }
        | AgentEvent::TelemetryUpdated { session_id, .. }
        | AgentEvent::Completed { session_id, .. }
        | AgentEvent::Cancelled { session_id }
        | AgentEvent::Error { session_id, .. } => Some(*session_id),
        AgentEvent::CatalogUpdated(_) => None,
    }
}
