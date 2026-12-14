use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc, Notify};
use uuid::Uuid;

use crate::state::{AppState, BootstrapPayload, PendingPermissionEntry, PortablePathsInfo};
use uga_window::copilot::{AgentEvent, LoginEvent, LoginMode, PromptRequest};
use uga_window::core::diagnostics::{open_logs_folder, LogEntry, LogFilter};
use uga_window::core::vscode_import::{import_sessions_by_ids, scan_importable_sessions, ImportableSessionPreview};
use uga_window::core::models::{
    ActivityKind, ActivityStatus, AgentActivity, AppSettings, ApprovalStatus, AssistantBlock,
    AuthState, AutomationItem, ChatMessage, ContextTier, DiffSummary, EffortLevel, FileAttachment,
    FileChange, MessageRole, PermissionDecision, PermissionMode, PermissionRequest,
    PlanChecklist, Project, PromptQueueState, Session, SessionStatus, SessionUsage,
};
use uga_window::core::state::{delete_session_file, save_session};
use uga_window::customizations::{
    create_agent_template, create_hook_template, create_instruction_file, create_skill_template,
    discover_customizations, save_automations, toggle_mcp_server, upsert_mcp_server,
    CustomizationsSnapshot,
};
use uga_window::runner::{detect_quick_commands, run_command_stream, QuickCommand, RunnerEvent, RunnerTabState};
use uga_window::workspace::changes::{
    compute_changes, create_optional_worktree, detect_git_branch_sync,
    open_with_configured_editor, restore_snapshot, revert_file, WorkspaceSnapshot,
};
use uga_window::workspace::indexer::{
    read_file_content, write_file_content, IndexedFile, WorkspaceIndex,
};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionStreamEvent {
    TurnStarted {
        session_id: Uuid,
        user_message: Box<ChatMessage>,
        assistant_message: Box<ChatMessage>,
        started_at_ms: i64,
    },
    StatusSummary {
        session_id: Uuid,
        summary: String,
    },
    ThoughtDelta {
        session_id: Uuid,
        text: String,
    },
    MessageDelta {
        session_id: Uuid,
        text: String,
    },
    ActivityStarted {
        session_id: Uuid,
        activity: AgentActivity,
    },
    ActivityUpdated {
        session_id: Uuid,
        activity_id: String,
        status: ActivityStatus,
        title: Option<String>,
        file_path: Option<PathBuf>,
        additions: usize,
        deletions: usize,
        output_preview: String,
    },
    ActivityApprovalUpdated {
        session_id: Uuid,
        activity_id: String,
        approval_status: ApprovalStatus,
    },
    PermissionRequested {
        session_id: Uuid,
        request: PermissionRequest,
    },
    PlanUpdated {
        session_id: Uuid,
        plan: PlanChecklist,
    },
    TelemetryUpdated {
        session_id: Uuid,
        telemetry: uga_window::core::models::TurnTelemetry,
    },
    Completed {
        session_id: Uuid,
        status: SessionStatus,
        usage: SessionUsage,
        telemetry: Option<uga_window::core::models::TurnTelemetry>,
    },
    Cancelled {
        session_id: Uuid,
    },
    Error {
        session_id: Uuid,
        message: String,
    },
    QueueUpdated {
        session_id: Uuid,
        queue: PromptQueueState,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangesUpdatedPayload {
    pub session_id: Uuid,
    pub changes: Vec<FileChange>,
    pub summary: DiffSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginEventPayload {
    pub kind: String,
    pub message: Option<String>,
    pub verification_uri: Option<String>,
    pub user_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastPayload {
    pub message: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoreSessionResult {
    pub session: Session,
    pub restored_prompt: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionConfigPatch {
    pub agent_mode: Option<String>,
    pub selected_model_id: Option<String>,
    pub selected_effort: Option<EffortLevel>,
    pub selected_context: Option<ContextTier>,
    pub permission_mode: Option<PermissionMode>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PermissionDecisionInput {
    AllowOnce,
    AllowSession,
    Reject { instruction: Option<String> },
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceFilesUpdatedPayload {
    pub session_id: Uuid,
    pub files: Vec<IndexedFile>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileReadResult {
    pub abs_path: PathBuf,
    pub rel_display: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunnerOutputPayload {
    pub session_id: Uuid,
    pub tab_id: Uuid,
    pub spans: Vec<uga_window::runner::AnsiSpan>,
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunnerStatusPayload {
    pub session_id: Uuid,
    pub tab_id: Uuid,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
}

pub fn spawn_background_auth_and_quota(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Arc<AppState>>();
        let (auth, catalog) = state.backend.check_auth_and_discover().await;
        let is_connected = matches!(auth, AuthState::Authenticated { .. } | AuthState::MockMode);
        *state.auth.write().await = auth.clone();
        let _ = app.emit("auth:updated", auth);
        if !catalog.models.is_empty() {
            *state.catalog.write().await = catalog.clone();
            let _ = app.emit("catalog:updated", catalog);
        }
        refresh_customizations_internal(&app, &state).await;

        if is_connected {
            let mut q_guard = state.quota.write().await;
            q_guard.loading = true;
            let _ = app.emit("copilot:quota", q_guard.clone());
            drop(q_guard);

            let info = state.backend.fetch_quota_info().await;
            *state.quota.write().await = info.clone();
            let _ = app.emit("copilot:quota", info);
        }
    });
}

async fn ensure_session_workspace_loaded_internal(
    app: &AppHandle,
    state: &Arc<AppState>,
    session_id: Uuid,
) {
    let already = state.indices.read().await.contains_key(&session_id)
        && state.snapshots.read().await.contains_key(&session_id);
    if already {
        return;
    }

    let working_dir = {
        let guard = state.sessions.read().await;
        guard
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| s.working_dir.clone())
    };
    let Some(working_dir) = working_dir else {
        return;
    };

    let snap_path = state.paths.snapshots_dir.join(format!("{session_id}.json"));
    let wd_for_branch = working_dir.clone();
    let branch = tokio::task::spawn_blocking(move || detect_git_branch_sync(&wd_for_branch))
        .await
        .unwrap_or(None);
    let (snapshot, snapshot_is_new) = match WorkspaceSnapshot::load(&snap_path).await {
        Ok(s) => (s, false),
        Err(_) => {
            let s = WorkspaceSnapshot::capture(working_dir.clone())
                .await
                .unwrap_or_default();
            let _ = s.save(snap_path).await;
            (s, true)
        }
    };
    let index = WorkspaceIndex::build(working_dir.clone())
        .await
        .unwrap_or_default();
    let files_snapshot = index.files.clone();

    state
        .snapshots
        .write()
        .await
        .insert(session_id, snapshot.clone());
    state.indices.write().await.insert(session_id, index);
    state.branches.write().await.insert(session_id, branch);

    let _ = app.emit(
        "workspace:files_updated",
        WorkspaceFilesUpdatedPayload {
            session_id,
            files: files_snapshot,
        },
    );

    if snapshot_is_new {
        state
            .changes_by_session
            .write()
            .await
            .insert(session_id, Vec::new());
        let _ = app.emit(
            "changes:updated",
            ChangesUpdatedPayload {
                session_id,
                changes: Vec::new(),
                summary: DiffSummary::default(),
            },
        );
    } else if let Ok((changes, summary)) = compute_changes(working_dir, snapshot).await {
        state
            .changes_by_session
            .write()
            .await
            .insert(session_id, changes.clone());
        if let Some(sess) = state
            .sessions
            .write()
            .await
            .iter_mut()
            .find(|s| s.id == session_id)
        {
            sess.diff_summary = summary;
        }
        let _ = app.emit(
            "changes:updated",
            ChangesUpdatedPayload {
                session_id,
                changes,
                summary,
            },
        );
    }
}

async fn refresh_customizations_internal(app: &AppHandle, state: &Arc<AppState>) -> CustomizationsSnapshot {
    let active_sid = *state.active_session_id.read().await;
    let project_root = {
        let sessions = state.sessions.read().await;
        active_sid
            .and_then(|id| sessions.iter().find(|s| s.id == id))
            .map(|s| s.working_dir.clone())
            .or_else(|| None)
    };
    let project_root = match project_root {
        Some(p) => Some(p),
        None => state
            .projects
            .read()
            .await
            .first()
            .map(|p| p.root_path.clone()),
    };
    let catalog = state.catalog.read().await.clone();
    let observed = state.observed_tools.read().await.clone();
    let snap = discover_customizations(
        project_root,
        state.paths.copilot_home_dir.clone(),
        catalog,
        observed,
    )
    .await;
    *state.customizations.write().await = snap.clone();
    let _ = app.emit("customizations:updated", snap.clone());
    snap
}

async fn refresh_changes_internal(app: &AppHandle, state: &Arc<AppState>, session_id: Uuid) -> Result<ChangesUpdatedPayload, String> {
    let working_dir = state
        .sessions
        .read()
        .await
        .iter()
        .find(|s| s.id == session_id)
        .map(|s| s.working_dir.clone())
        .ok_or_else(|| String::from("Sessão não encontrada"))?;
    let snapshot = state
        .snapshots
        .read()
        .await
        .get(&session_id)
        .cloned()
        .unwrap_or_default();

    let (changes, summary) = compute_changes(working_dir, snapshot)
        .await
        .map_err(|e| e.to_string())?;
    state
        .changes_by_session
        .write()
        .await
        .insert(session_id, changes.clone());
    if let Some(sess) = state
        .sessions
        .write()
        .await
        .iter_mut()
        .find(|s| s.id == session_id)
    {
        sess.diff_summary = summary;
    }
    let payload = ChangesUpdatedPayload {
        session_id,
        changes,
        summary,
    };
    let _ = app.emit("changes:updated", payload.clone());
    Ok(payload)
}

#[tauri::command]
pub async fn bootstrap_state(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<BootstrapPayload, String> {
    if let Some(sid) = *state.active_session_id.read().await {
        let bg_app = app.clone();
        let bg_state = Arc::clone(&state);
        tauri::async_runtime::spawn(async move {
            ensure_session_workspace_loaded_internal(&bg_app, &bg_state, sid).await;
        });
    }
    let customizations = refresh_customizations_internal(&app, &state).await;

    let perms_map: HashMap<Uuid, PermissionRequest> = state
        .pending_permissions
        .lock()
        .await
        .iter()
        .map(|(k, v)| (*k, v.request.clone()))
        .collect();

    Ok(BootstrapPayload {
        auth: state.auth.read().await.clone(),
        catalog: state.catalog.read().await.clone(),
        quota: state.quota.read().await.clone(),
        projects: state.projects.read().await.clone(),
        sessions: state.sessions.read().await.clone(),
        active_session_id: *state.active_session_id.read().await,
        settings: state.settings.read().await.clone(),
        automations: state.automations.read().await.clone(),
        customizations,
        branches: state.branches.read().await.clone(),
        changes_by_session: state.changes_by_session.read().await.clone(),
        queues: state.queues.read().await.clone(),
        runner_tabs: state.runner_tabs.read().await.clone(),
        active_runner_tab: state.active_runner_tab.read().await.clone(),
        pending_permissions: perms_map,
        git_available: state.git_available,
        external_editor_available: state.external_editor.is_some()
            || !state
                .settings
                .read()
                .await
                .external_editor_command
                .trim()
                .is_empty(),
        external_editor_path: state
            .external_editor
            .as_ref()
            .map(|p| p.display().to_string()),
        portable_paths: PortablePathsInfo {
            data_dir: state.paths.data_dir.display().to_string(),
            logs_dir: state.paths.logs_dir.display().to_string(),
            bin_dir: state.paths.bin_dir.display().to_string(),
            webview2_dir: state.paths.webview2_dir.display().to_string(),
        },
    })
}

#[tauri::command]
pub async fn recheck_auth(app: AppHandle) -> Result<(), String> {
    spawn_background_auth_and_quota(app);
    Ok(())
}

#[tauri::command]
pub async fn refresh_quota(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    {
        let mut q = state.quota.write().await;
        q.loading = true;
        let _ = app.emit("copilot:quota", q.clone());
    }
    let state_arc = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        let info = state_arc.backend.fetch_quota_info().await;
        *state_arc.quota.write().await = info.clone();
        let _ = app.emit("copilot:quota", info);
    });
    Ok(())
}

#[tauri::command]
pub async fn start_login(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
) -> Result<(), String> {
    let login_mode = if mode == "web" {
        LoginMode::WebFlow
    } else {
        LoginMode::DeviceCode
    };
    let state_arc = Arc::clone(&state);
    let cancel = state.root_cancel.child_token();

    tauri::async_runtime::spawn(async move {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let app_fwd = app.clone();
        let fwd = tauri::async_runtime::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let payload = match ev {
                    LoginEvent::Status(msg) => LoginEventPayload {
                        kind: String::from("status"),
                        message: Some(msg),
                        verification_uri: None,
                        user_code: None,
                    },
                    LoginEvent::DeviceCode {
                        verification_uri,
                        user_code,
                    } => LoginEventPayload {
                        kind: String::from("device_code"),
                        message: None,
                        verification_uri: Some(verification_uri),
                        user_code: Some(user_code),
                    },
                    LoginEvent::Completed => LoginEventPayload {
                        kind: String::from("completed"),
                        message: Some(String::from("Login concluído!")),
                        verification_uri: None,
                        user_code: None,
                    },
                    LoginEvent::Failed(err) => LoginEventPayload {
                        kind: String::from("failed"),
                        message: Some(err),
                        verification_uri: None,
                        user_code: None,
                    },
                };
                let _ = app_fwd.emit("login:event", payload);
            }
        });

        if let Err(err) = state_arc.backend.start_login(login_mode, tx, cancel).await {
            let _ = app.emit(
                "login:event",
                LoginEventPayload {
                    kind: String::from("failed"),
                    message: Some(err.to_string()),
                    verification_uri: None,
                    user_code: None,
                },
            );
        }
        let _ = fwd.await;
        spawn_background_auth_and_quota(app);
    });
    Ok(())
}

#[tauri::command]
pub async fn open_project_folder(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: PathBuf,
) -> Result<Session, String> {
    if !path.is_dir() {
        return Err(format!("Diretório inválido: {}", path.display()));
    }
    let project_id = {
        let mut projects = state.projects.write().await;
        if let Some(existing) = projects.iter_mut().find(|p| p.root_path == path) {
            existing.expanded = true;
            existing.id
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
            projects.push(project);
            pid
        }
    };
    state.persist_root().await;
    {
        let projects = state.projects.read().await;
        let _ = app.emit("projects:updated", &*projects);
    }
    create_session_internal(&app, &state, project_id, false).await
}

#[tauri::command]
pub async fn remove_project(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    project_id: Uuid,
) -> Result<(), String> {
    state.projects.write().await.retain(|p| p.id != project_id);
    state.persist_root().await;
    {
        let projects = state.projects.read().await;
        let _ = app.emit("projects:updated", &*projects);
    }
    Ok(())
}

async fn create_session_internal(
    app: &AppHandle,
    state: &Arc<AppState>,
    project_id: Uuid,
    use_worktree: bool,
) -> Result<Session, String> {
    let is_free_chat = project_id.is_nil();
    let session_id = Uuid::new_v4();
    let root_path = if is_free_chat {
        let chat_dir = state.paths.data_dir.join("chats").join(session_id.to_string());
        let _ = tokio::fs::create_dir_all(&chat_dir).await;
        chat_dir
    } else {
        state
            .projects
            .read()
            .await
            .iter()
            .find(|p| p.id == project_id)
            .map(|p| p.root_path.clone())
            .ok_or_else(|| String::from("Projeto não encontrado"))?
    };

    let count = state
        .sessions
        .read()
        .await
        .iter()
        .filter(|s| s.project_id == project_id && !s.archived)
        .count()
        + 1;
    let settings = state.settings.read().await.clone();
    let catalog = state.catalog.read().await.clone();
    let model_id = if settings.last_model_id.is_empty() {
        catalog.default_model_id()
    } else {
        settings.last_model_id
    };

    let mut work_dir = root_path.clone();
    let mut worktree_branch = None;
    let mut is_worktree = false;
    if use_worktree && !is_free_chat {
        let wt_base = state.paths.data_dir.join("worktrees");
        match create_optional_worktree(&root_path, session_id, &wt_base).await {
            Ok((wt_dir, branch)) => {
                work_dir = wt_dir;
                worktree_branch = Some(branch.clone());
                is_worktree = true;
                let _ = app.emit(
                    "toast:show",
                    ToastPayload {
                        message: format!("Worktree criado: {branch}"),
                        is_error: false,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "toast:show",
                    ToastPayload {
                        message: err.to_string(),
                        is_error: true,
                    },
                );
            }
        }
    }

    let session = Session {
        id: session_id,
        project_id,
        title: if is_free_chat {
            format!("Chat #{count}")
        } else {
            format!("Sessão #{count}")
        },
        working_dir: work_dir,
        is_worktree,
        worktree_branch,
        status: SessionStatus::Idle,
        permission_mode: settings.default_permission_mode,
        agent_mode: String::from("agent"),
        selected_model_id: model_id,
        selected_effort: settings.last_effort,
        selected_context: settings.last_context,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        messages: Vec::new(),
        diff_summary: DiffSummary::default(),
        archived: false,
        remote_session_id: None,
        session_allowed_tools: Vec::new(),
        usage: SessionUsage::default(),
        plan: PlanChecklist::default(),
        source_external_id: None,
    };

    state.sessions.write().await.push(session.clone());
    *state.active_session_id.write().await = Some(session_id);
    let _ = save_session(&state.paths, &session).await;
    state.persist_root().await;

    let _ = app.emit("session:updated", session.clone());
    let bg_app = app.clone();
    let bg_state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        ensure_session_workspace_loaded_internal(&bg_app, &bg_state, session_id).await;
        refresh_customizations_internal(&bg_app, &bg_state).await;
    });
    Ok(session)
}

#[tauri::command]
pub async fn create_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    project_id: Uuid,
    use_worktree: bool,
) -> Result<Session, String> {
    create_session_internal(&app, &state, project_id, use_worktree).await
}

#[tauri::command]
pub async fn create_chat_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Session, String> {
    create_session_internal(&app, &state, Uuid::nil(), false).await
}

#[tauri::command]
pub async fn fork_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    up_to_message_id: Option<Uuid>,
    use_worktree: bool,
) -> Result<Session, String> {
    let source = {
        let sessions = state.sessions.read().await;
        sessions
            .iter()
            .find(|s| s.id == session_id)
            .cloned()
            .ok_or_else(|| String::from("Sessão de origem não encontrada"))?
    };

    let new_id = Uuid::new_v4();
    let is_free_chat = source.project_id.is_nil();
    let project_root = if is_free_chat {
        source.working_dir.clone()
    } else {
        state
            .projects
            .read()
            .await
            .iter()
            .find(|p| p.id == source.project_id)
            .map(|p| p.root_path.clone())
            .unwrap_or_else(|| source.working_dir.clone())
    };

    let mut work_dir = source.working_dir.clone();
    let mut worktree_branch = source.worktree_branch.clone();
    let mut is_worktree = source.is_worktree;

    if is_free_chat {
        let chat_dir = state.paths.data_dir.join("chats").join(new_id.to_string());
        let src_dir = source.working_dir.clone();
        let dst_dir = chat_dir.clone();
        let _ = tokio::task::spawn_blocking(move || copy_dir_recursive_sync(&src_dir, &dst_dir)).await;
        work_dir = chat_dir;
        worktree_branch = None;
        is_worktree = false;
    } else if use_worktree {
        let wt_base = state.paths.data_dir.join("worktrees");
        if let Ok((wt_dir, branch)) = create_optional_worktree(&project_root, new_id, &wt_base).await {
            work_dir = wt_dir;
            worktree_branch = Some(branch);
            is_worktree = true;
        }
    }

    let mut forked_messages = source.messages.clone();
    if let Some(target_msg_id) = up_to_message_id {
        if let Some(pos) = forked_messages.iter().position(|m| m.id == target_msg_id) {
            let cut = if forked_messages
                .get(pos + 1)
                .is_some_and(|next| next.role == MessageRole::Assistant)
                && forked_messages[pos].role == MessageRole::User
            {
                pos + 2
            } else {
                pos + 1
            };
            forked_messages.truncate(cut);
        }
    }
    for msg in &mut forked_messages {
        msg.streaming = false;
    }

    let clean_base_title = source
        .title
        .trim_end_matches(" (Fork)")
        .trim()
        .to_string();
    let now = Utc::now();
    let forked = Session {
        id: new_id,
        project_id: source.project_id,
        title: format!("{clean_base_title} (Fork)"),
        working_dir: work_dir,
        is_worktree,
        worktree_branch,
        status: SessionStatus::Idle,
        permission_mode: source.permission_mode,
        agent_mode: source.agent_mode.clone(),
        selected_model_id: source.selected_model_id.clone(),
        selected_effort: source.selected_effort,
        selected_context: source.selected_context,
        created_at: now,
        updated_at: now,
        messages: forked_messages,
        diff_summary: source.diff_summary,
        archived: false,
        remote_session_id: None,
        session_allowed_tools: source.session_allowed_tools.clone(),
        usage: source.usage,
        plan: source.plan,
        source_external_id: None,
    };

    let src_snap = state.paths.snapshots_dir.join(format!("{session_id}.json"));
    let dst_snap = state.paths.snapshots_dir.join(format!("{new_id}.json"));
    if src_snap.is_file() {
        let _ = tokio::fs::copy(&src_snap, &dst_snap).await;
    }

    state.sessions.write().await.push(forked.clone());
    *state.active_session_id.write().await = Some(new_id);
    let _ = save_session(&state.paths, &forked).await;
    state.persist_root().await;

    let _ = app.emit("session:updated", forked.clone());
    let bg_app = app.clone();
    let bg_state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        ensure_session_workspace_loaded_internal(&bg_app, &bg_state, new_id).await;
        refresh_customizations_internal(&bg_app, &bg_state).await;
    });
    Ok(forked)
}

#[tauri::command]
pub async fn restore_to_message(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    message_id: Uuid,
) -> Result<RestoreSessionResult, String> {
    if let Some(cancel) = state.session_cancels.lock().await.remove(&session_id) {
        cancel.cancel();
    }
    state.pending_permissions.lock().await.remove(&session_id);

    let (working_dir, checkpoint_id, restored_prompt) = {
        let mut sessions = state.sessions.write().await;
        let sess = sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| String::from("Sessão não encontrada"))?;
        let idx = sess
            .messages
            .iter()
            .position(|m| m.id == message_id)
            .ok_or_else(|| String::from("Mensagem não encontrada"))?;

        let target_msg = &sess.messages[idx];
        let chk_id = target_msg.checkpoint_id.clone().or_else(|| {
            sess.messages[..idx]
                .iter()
                .rev()
                .find(|m| m.role == MessageRole::User && m.checkpoint_id.is_some())
                .and_then(|m| m.checkpoint_id.clone())
        });
        let prompt_text = if target_msg.role == MessageRole::User {
            Some(target_msg.content.clone())
        } else {
            None
        };
        let cut = if target_msg.role == MessageRole::User {
            idx
        } else {
            idx + 1
        };
        sess.messages.truncate(cut);
        sess.remote_session_id = None;
        sess.plan = PlanChecklist::default();
        sess.status = SessionStatus::Idle;
        sess.updated_at = Utc::now();
        (sess.working_dir.clone(), chk_id, prompt_text)
    };

    if let Some(chk) = checkpoint_id {
        let snap_path = state.paths.snapshots_dir.join(format!("{chk}.json"));
        if let Ok(snap) = WorkspaceSnapshot::load(&snap_path).await {
            let _ = restore_snapshot(working_dir, snap).await;
        }
    }

    let updated = {
        let sessions = state.sessions.read().await;
        sessions
            .iter()
            .find(|s| s.id == session_id)
            .cloned()
            .ok_or_else(|| String::from("Sessão não encontrada"))?
    };
    state.persist_session(session_id).await;
    let _ = app.emit("session:updated", updated.clone());
    let _ = refresh_changes_internal(&app, &state, session_id).await;

    Ok(RestoreSessionResult {
        session: updated,
        restored_prompt,
    })
}

#[tauri::command]
pub async fn select_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<(), String> {
    *state.active_session_id.write().await = Some(session_id);
    state.persist_root().await;
    let bg_app = app.clone();
    let bg_state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        ensure_session_workspace_loaded_internal(&bg_app, &bg_state, session_id).await;
        refresh_customizations_internal(&bg_app, &bg_state).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn rename_session(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    new_title: String,
) -> Result<(), String> {
    let trimmed = new_title.trim().to_string();
    if trimmed.is_empty() {
        return Ok(());
    }
    if let Some(sess) = state
        .sessions
        .write()
        .await
        .iter_mut()
        .find(|s| s.id == session_id)
    {
        sess.title = trimmed;
    }
    state.persist_session(session_id).await;
    Ok(())
}

#[tauri::command]
pub async fn archive_session(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<Option<Uuid>, String> {
    {
        let mut sessions = state.sessions.write().await;
        if let Some(sess) = sessions.iter_mut().find(|s| s.id == session_id) {
            sess.archived = true;
        }
        let mut active = state.active_session_id.write().await;
        if *active == Some(session_id) {
            *active = sessions.iter().find(|s| !s.archived).map(|s| s.id);
        }
    }
    state.persist_session(session_id).await;
    state.persist_root().await;
    Ok(*state.active_session_id.read().await)
}

#[tauri::command]
pub async fn unarchive_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<(), String> {
    if let Some(sess) = state
        .sessions
        .write()
        .await
        .iter_mut()
        .find(|s| s.id == session_id)
    {
        sess.archived = false;
    }
    *state.active_session_id.write().await = Some(session_id);
    state.persist_session(session_id).await;
    state.persist_root().await;
    let bg_app = app.clone();
    let bg_state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        ensure_session_workspace_loaded_internal(&bg_app, &bg_state, session_id).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn delete_session(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<Option<Uuid>, String> {
    if let Some(tok) = state.session_cancels.lock().await.remove(&session_id) {
        tok.cancel();
    }
    state.active_turn_ids.lock().await.remove(&session_id);
    state.pending_permissions.lock().await.remove(&session_id);
    state.queues.write().await.remove(&session_id);

    {
        let mut sessions = state.sessions.write().await;
        sessions.retain(|s| s.id != session_id);
        let mut active = state.active_session_id.write().await;
        if *active == Some(session_id) {
            *active = sessions.iter().find(|s| !s.archived).map(|s| s.id);
        }
    }
    state.persist_root().await;
    let _ = delete_session_file(&state.paths, session_id).await;
    Ok(*state.active_session_id.read().await)
}

#[tauri::command]
pub async fn restart_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<Session, String> {
    if let Some(tok) = state.session_cancels.lock().await.remove(&session_id) {
        tok.cancel();
    }
    state.active_turn_ids.lock().await.remove(&session_id);
    state.pending_permissions.lock().await.remove(&session_id);
    state.queues.write().await.remove(&session_id);

    let pid = {
        let sessions = state.sessions.read().await;
        sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| s.project_id)
    };
    let pid = match pid {
        Some(p) => p,
        None => state
            .projects
            .read()
            .await
            .first()
            .map(|p| p.id)
            .ok_or_else(|| String::from("Nenhum projeto aberto"))?,
    };
    create_session_internal(&app, &state, pid, false).await
}

pub fn dispatch_prompt_internal(
    app: AppHandle,
    state: Arc<AppState>,
    session_id: Uuid,
    prompt: String,
    attachments: Vec<FileAttachment>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>> {
    Box::pin(async move {
    let catalog = state.catalog.read().await.clone();
    let blocked_patterns = state.settings.read().await.blocked_command_patterns.clone();

    let (req, user_msg, assistant_msg, checkpoint_id, prior_working_dir) = {
        let mut sessions = state.sessions.write().await;
        let sess = sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| String::from("Sessão não encontrada"))?;

        if sess.messages.is_empty() && sess.title.starts_with("Sessão #") {
            let short: String = prompt.trim().chars().take(36).collect();
            if !short.is_empty() {
                sess.title = short;
            }
        }

        let working_dir_for_chk = sess.working_dir.clone();
        let checkpoint_id = if !working_dir_for_chk.as_os_str().is_empty() {
            Some(format!("chk_{}_{}", session_id, Uuid::new_v4()))
        } else {
            None
        };
        let seeded_prompt = if sess.remote_session_id.is_none() && !sess.messages.is_empty() {
            build_seeded_prompt_context(&sess.messages, &prompt)
        } else {
            prompt.clone()
        };

        let user_msg = ChatMessage {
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
            checkpoint_id: checkpoint_id.clone(),
        };
        let model_label = catalog
            .find_model(&sess.selected_model_id)
            .map(|m| {
                if m.is_fusion {
                    format!("{} ({})", m.name, sess.selected_effort.label())
                } else {
                    m.name.clone()
                }
            })
            .unwrap_or_else(|| sess.selected_model_id.clone());
        let assistant_msg = ChatMessage {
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
            checkpoint_id: None,
        };

        let prior_working_dir = sess.working_dir.clone();
        sess.messages.push(user_msg.clone());
        sess.messages.push(assistant_msg.clone());
        sess.status = SessionStatus::Working {
            summary: String::from("Conectando ao Copilot (pode levar alguns segundos)..."),
        };
        sess.updated_at = Utc::now();

        let req = PromptRequest {
            session_id,
            remote_session_id: sess.remote_session_id.clone(),
            working_dir: prior_working_dir.clone(),
            prompt: seeded_prompt,
            attachments,
            model_id: sess.selected_model_id.clone(),
            effort: sess.selected_effort,
            context_tier: sess.selected_context,
            permission_mode: sess.permission_mode,
            agent_mode: sess.agent_mode.clone(),
            session_allowed_tools: sess.session_allowed_tools.clone(),
            blocked_patterns,
        };
        (req, user_msg, assistant_msg, checkpoint_id, prior_working_dir)
    };

    state.diagnostics.log_state(
        Some(session_id),
        format!("Idle -> Working (modelo={})", req.model_id),
    );

    let cancel = state.root_cancel.child_token();
    state
        .session_cancels
        .lock()
        .await
        .insert(session_id, cancel.clone());
    state
        .turn_started_instants
        .lock()
        .await
        .insert(session_id, Instant::now());

    let turn_id = {
        let mut next = state.next_turn_id.lock().await;
        let id = *next;
        *next = next.saturating_add(1);
        id
    };
    state.active_turn_ids.lock().await.insert(session_id, turn_id);

    let done_notify = Arc::new(Notify::new());
    state
        .turn_done_notifiers
        .lock()
        .await
        .insert(session_id, Arc::clone(&done_notify));

    let _ = app.emit(
        "session:event",
        SessionStreamEvent::TurnStarted {
            session_id,
            user_message: Box::new(user_msg),
            assistant_message: Box::new(assistant_msg),
            started_at_ms: Utc::now().timestamp_millis(),
        },
    );

    let backend = Arc::clone(&state.backend);
    tauri::async_runtime::spawn(async move {
        state.persist_session(session_id).await;
        if let Some(chk) = checkpoint_id {
            if let Ok(snap) = WorkspaceSnapshot::capture(prior_working_dir).await {
                let chk_path = state.paths.snapshots_dir.join(format!("{chk}.json"));
                tokio::spawn(async move {
                    let _ = snap.save(chk_path).await;
                });
            }
        }

        let (atx, mut arx) = mpsc::unbounded_channel();
        let app_ev = app.clone();
        let state_ev = Arc::clone(&state);
        let fwd = tauri::async_runtime::spawn(async move {
            while let Some(ev) = arx.recv().await {
                if state_ev.active_turn_ids.lock().await.get(&session_id).copied() != Some(turn_id) {
                    continue;
                }
                handle_agent_event_bridge(&app_ev, &state_ev, ev).await;
            }
        });

        if let Err(err) = backend.send_prompt(req, atx, cancel).await {
            if !matches!(err, uga_window::copilot::BackendError::Cancelled)
                && state.active_turn_ids.lock().await.get(&session_id).copied() == Some(turn_id)
            {
                handle_agent_event_bridge(
                    &app,
                    &state,
                    AgentEvent::Error {
                        session_id,
                        message: err.to_string(),
                    },
                )
                .await;
            }
        }
        let _ = fwd.await;
        done_notify.notify_waiters();
    });

    Ok(())
    })
}

fn complete_running_thoughts(msg: &mut ChatMessage) {
    for block in msg.blocks.iter_mut() {
        if let AssistantBlock::Activities(acts) = block {
            for act in acts.iter_mut() {
                if act.kind == ActivityKind::Thinking && act.status == ActivityStatus::Running {
                    act.status = ActivityStatus::Completed;
                    act.collapsed = true;
                }
            }
        }
    }
}

async fn handle_agent_event_bridge(app: &AppHandle, state: &Arc<AppState>, ev: AgentEvent) {
    match ev {
        AgentEvent::RemoteSessionBound {
            session_id,
            remote_session_id,
        } => {
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                sess.remote_session_id = Some(remote_session_id);
            }
        }
        AgentEvent::StatusSummary {
            session_id,
            summary,
        } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                sess.status = SessionStatus::Working {
                    summary: summary.clone(),
                };
                sess.updated_at = Utc::now();
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::StatusSummary {
                    session_id,
                    summary,
                },
            );
        }
        AgentEvent::ThoughtDelta { session_id, text } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                if let Some(msg) = sess.messages.last_mut() {
                    let mut appended = false;
                    if let Some(AssistantBlock::Activities(acts)) = msg.blocks.last_mut() {
                        if let Some(act) = acts
                            .iter_mut()
                            .rev()
                            .find(|a| a.kind == ActivityKind::Thinking && a.status == ActivityStatus::Running)
                        {
                            act.output_preview.push_str(&text);
                            appended = true;
                        }
                    }
                    if !appended {
                        let thought_act = AgentActivity {
                            id: format!("thought-{}", Uuid::new_v4()),
                            kind: ActivityKind::Thinking,
                            title: String::from("Raciocínio"),
                            detail: String::new(),
                            status: ActivityStatus::Running,
                            approval_status: None,
                            file_path: None,
                            additions: 0,
                            deletions: 0,
                            output_preview: text.clone(),
                            collapsed: false,
                            started_at: Utc::now(),
                        };
                        if let Some(AssistantBlock::Activities(acts)) = msg.blocks.last_mut() {
                            acts.push(thought_act);
                        } else {
                            msg.blocks.push(AssistantBlock::Activities(vec![thought_act]));
                        }
                    }
                }
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::ThoughtDelta { session_id, text },
            );
        }
        AgentEvent::MessageDelta { session_id, text } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                if let Some(msg) = sess
                    .messages
                    .last_mut()
                    .filter(|m| m.role == MessageRole::Assistant)
                {
                    complete_running_thoughts(msg);
                    match msg.blocks.last_mut() {
                        Some(AssistantBlock::Text(buf)) => buf.push_str(&text),
                        Some(AssistantBlock::Activities(_)) => {
                            if !msg.content.is_empty() && !msg.content.ends_with('\n') {
                                msg.content.push_str("\n\n");
                            }
                            msg.blocks.push(AssistantBlock::Text(text.clone()));
                        }
                        None => msg.blocks.push(AssistantBlock::Text(text.clone())),
                    }
                    msg.content.push_str(&text);
                    msg.streaming = true;
                }
                sess.updated_at = Utc::now();
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::MessageDelta { session_id, text },
            );
        }
        AgentEvent::ActivityStarted {
            session_id,
            activity_id,
            kind,
            title,
            detail,
            file_path,
        } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            {
                let mut obs = state.observed_tools.write().await;
                if !obs.iter().any(|t| t == &title) {
                    obs.push(title.clone());
                }
            }
            let mut act = AgentActivity {
                id: activity_id,
                kind,
                title: title.clone(),
                detail,
                status: ActivityStatus::Running,
                approval_status: None,
                file_path,
                additions: 0,
                deletions: 0,
                output_preview: String::new(),
                collapsed: true,
                started_at: Utc::now(),
            };
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                if (matches!(kind, ActivityKind::RunCommand | ActivityKind::EditFile)
                    && sess.permission_mode == PermissionMode::Autopilot)
                    || (kind == ActivityKind::EditFile
                        && sess.permission_mode == PermissionMode::Assisted)
                {
                    act.approval_status = Some(ApprovalStatus::AutoApproved);
                }
                if let Some(msg) = sess
                    .messages
                    .last_mut()
                    .filter(|m| m.role == MessageRole::Assistant)
                {
                    complete_running_thoughts(msg);
                    match msg.blocks.last_mut() {
                        Some(AssistantBlock::Activities(acts)) => acts.push(act.clone()),
                        _ => msg.blocks.push(AssistantBlock::Activities(vec![act.clone()])),
                    }
                }
                sess.status = SessionStatus::Working { summary: title };
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::ActivityStarted {
                    session_id,
                    activity: act,
                },
            );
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
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            let mut edited_file = false;
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                if let Some(msg) = sess
                    .messages
                    .last_mut()
                    .filter(|m| m.role == MessageRole::Assistant)
                {
                    'outer: for block in msg.blocks.iter_mut().rev() {
                        if let AssistantBlock::Activities(acts) = block {
                            if let Some(act) = acts.iter_mut().find(|a| a.id == activity_id) {
                                let was_running = act.status == ActivityStatus::Running;
                                act.status = status;
                                if let Some(t) = &title {
                                    act.title = t.clone();
                                }
                                if let Some(fp) = &file_path {
                                    act.file_path = Some(fp.clone());
                                }
                                if additions > 0 || deletions > 0 {
                                    act.additions = additions;
                                    act.deletions = deletions;
                                }
                                if !output_preview.is_empty() {
                                    if status == ActivityStatus::Running
                                        && was_running
                                        && act.kind == ActivityKind::RunCommand
                                    {
                                        if act.output_preview.len() < 16_000 {
                                            act.output_preview.push_str(&output_preview);
                                        }
                                    } else {
                                        act.output_preview = output_preview.clone();
                                    }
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
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::ActivityUpdated {
                    session_id,
                    activity_id,
                    status,
                    title,
                    file_path,
                    additions,
                    deletions,
                    output_preview,
                },
            );
            if edited_file {
                let _ = refresh_changes_internal(app, state, session_id).await;
            }
        }
        AgentEvent::ActivityApprovalUpdated {
            session_id,
            activity_id,
            approval_status,
        } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                'outer: for msg in sess
                    .messages
                    .iter_mut()
                    .rev()
                    .filter(|m| m.role == MessageRole::Assistant)
                {
                    for block in msg.blocks.iter_mut().rev() {
                        if let AssistantBlock::Activities(acts) = block {
                            if let Some(act) = acts.iter_mut().find(|a| a.id == activity_id) {
                                act.approval_status = Some(approval_status);
                                break 'outer;
                            }
                        }
                    }
                }
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::ActivityApprovalUpdated {
                    session_id,
                    activity_id,
                    approval_status,
                },
            );
        }
        AgentEvent::PermissionRequested {
            session_id,
            request,
            responder,
        } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                sess.status = SessionStatus::AwaitingPermission {
                    summary: request.title.clone(),
                };
            }
            state.pending_permissions.lock().await.insert(
                session_id,
                PendingPermissionEntry {
                    request: request.clone(),
                    responder,
                },
            );
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::PermissionRequested {
                    session_id,
                    request,
                },
            );
        }
        AgentEvent::AutoApproved {
            session_id,
            tool_name,
            target,
        } => {
            if !state.session_cancels.lock().await.contains_key(&session_id) {
                return;
            }
            let act = AgentActivity {
                id: Uuid::new_v4().to_string(),
                kind: ActivityKind::Plan,
                title: format!("Autopilot aprovou `{tool_name}`"),
                detail: target,
                status: ActivityStatus::Completed,
                approval_status: Some(ApprovalStatus::AutoApproved),
                file_path: None,
                additions: 0,
                deletions: 0,
                output_preview: String::new(),
                collapsed: true,
                started_at: Utc::now(),
            };
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                if let Some(msg) = sess
                    .messages
                    .last_mut()
                    .filter(|m| m.role == MessageRole::Assistant)
                {
                    complete_running_thoughts(msg);
                    match msg.blocks.last_mut() {
                        Some(AssistantBlock::Activities(acts)) => acts.push(act.clone()),
                        _ => msg.blocks.push(AssistantBlock::Activities(vec![act.clone()])),
                    }
                }
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::ActivityStarted {
                    session_id,
                    activity: act,
                },
            );
        }
        AgentEvent::CatalogUpdated(catalog) => {
            if !catalog.models.is_empty() {
                *state.catalog.write().await = catalog.clone();
                let _ = app.emit("catalog:updated", catalog);
                refresh_customizations_internal(app, state).await;
            }
        }
        AgentEvent::PlanUpdated { session_id, plan } => {
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                sess.plan = plan.clone();
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::PlanUpdated { session_id, plan },
            );
        }
        AgentEvent::TelemetryUpdated {
            session_id,
            telemetry,
        } => {
            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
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
                if let Some(sub) = &telemetry.fusion_submodel {
                    sess.usage.last_fusion_submodel = Some(sub.clone());
                }
            }
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::TelemetryUpdated {
                    session_id,
                    telemetry,
                },
            );
        }
        AgentEvent::Completed {
            session_id,
            stop_reason,
            telemetry,
        } => {
            state.diagnostics.log_state(
                Some(session_id),
                format!(
                    "Working -> Done (stopReason={})",
                    stop_reason.as_deref().unwrap_or("ok")
                ),
            );
            state.session_cancels.lock().await.remove(&session_id);
            state.active_turn_ids.lock().await.remove(&session_id);
            state.turn_started_instants.lock().await.remove(&session_id);

            let (usage_out, final_t) = {
                let mut sessions = state.sessions.write().await;
                if let Some(sess) = sessions.iter_mut().find(|s| s.id == session_id) {
                    let mut final_telemetry = telemetry;
                    if let Some(mut t) = final_telemetry.take() {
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
                        final_telemetry = Some(t);
                    }
                    sess.status = SessionStatus::Done;
                    sess.updated_at = Utc::now();
                    if let Some(msg) = sess.messages.last_mut() {
                        complete_running_thoughts(msg);
                        msg.streaming = false;
                    }
                    (sess.usage.clone(), final_telemetry)
                } else {
                    (SessionUsage::default(), telemetry)
                }
            };

            let _ = app.emit(
                "session:event",
                SessionStreamEvent::Completed {
                    session_id,
                    status: SessionStatus::Done,
                    usage: usage_out,
                    telemetry: final_t,
                },
            );
            state.persist_session(session_id).await;
            let _ = refresh_changes_internal(app, state, session_id).await;
            refresh_customizations_internal(app, state).await;

            // Auto-despacho da fila
            let next_item = {
                let mut queues = state.queues.write().await;
                let item = queues
                    .get_mut(&session_id)
                    .and_then(PromptQueueState::dequeue_on_completed);
                if let Some(q) = queues.get(&session_id) {
                    let _ = app.emit(
                        "session:event",
                        SessionStreamEvent::QueueUpdated {
                            session_id,
                            queue: q.clone(),
                        },
                    );
                }
                item
            };
            if let Some(item) = next_item {
                let app_next = app.clone();
                let state_next = Arc::clone(state);
                tauri::async_runtime::spawn(async move {
                    let _ = dispatch_prompt_internal(
                        app_next,
                        state_next,
                        session_id,
                        item.prompt,
                        item.attachments,
                    )
                    .await;
                });
            }
        }
        AgentEvent::Cancelled { session_id } => {
            if state.session_cancels.lock().await.remove(&session_id).is_some() {
                state.active_turn_ids.lock().await.remove(&session_id);
                state.turn_started_instants.lock().await.remove(&session_id);
                state.pending_permissions.lock().await.remove(&session_id);
                if let Some(sess) = state
                    .sessions
                    .write()
                    .await
                    .iter_mut()
                    .find(|s| s.id == session_id)
                {
                    sess.status = SessionStatus::Idle;
                    sess.updated_at = Utc::now();
                    if let Some(msg) = sess.messages.last_mut() {
                        complete_running_thoughts(msg);
                        msg.streaming = false;
                    }
                }
                state.persist_session(session_id).await;
                let _ = app.emit(
                    "session:event",
                    SessionStreamEvent::Cancelled { session_id },
                );
            }
        }
        AgentEvent::Error {
            session_id,
            message,
        } => {
            state
                .diagnostics
                .log_error(Some(session_id), format!("Working -> Error: {message}"));
            state.session_cancels.lock().await.remove(&session_id);
            state.active_turn_ids.lock().await.remove(&session_id);
            state.turn_started_instants.lock().await.remove(&session_id);
            state.pending_permissions.lock().await.remove(&session_id);

            if let Some(sess) = state
                .sessions
                .write()
                .await
                .iter_mut()
                .find(|s| s.id == session_id)
            {
                sess.status = SessionStatus::Error {
                    message: message.clone(),
                };
                sess.updated_at = Utc::now();
                if let Some(msg) = sess.messages.last_mut() {
                    msg.streaming = false;
                }
            }
            {
                let mut queues = state.queues.write().await;
                if let Some(q) = queues.get_mut(&session_id) {
                    q.pause_on_failure_or_cancel("Pausada após erro");
                    let _ = app.emit(
                        "session:event",
                        SessionStreamEvent::QueueUpdated {
                            session_id,
                            queue: q.clone(),
                        },
                    );
                }
            }
            state.persist_session(session_id).await;
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::Error {
                    session_id,
                    message,
                },
            );
        }
    }
}

#[tauri::command]
pub async fn send_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    prompt: String,
    attachments: Vec<FileAttachment>,
) -> Result<(), String> {
    dispatch_prompt_internal(app, Arc::clone(&state), session_id, prompt, attachments).await
}

#[tauri::command]
pub async fn edit_and_resend_message(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    message_id: Uuid,
    new_content: String,
) -> Result<(), String> {
    let trimmed = new_content.trim().to_string();
    if trimmed.is_empty() {
        return Err(String::from("Mensagem não pode ficar vazia"));
    }
    if let Some(cancel) = state.session_cancels.lock().await.remove(&session_id) {
        cancel.cancel();
    }
    let attachments = {
        let mut sessions = state.sessions.write().await;
        let sess = sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| String::from("Sessão não encontrada"))?;
        let idx = sess
            .messages
            .iter()
            .position(|m| m.id == message_id)
            .ok_or_else(|| String::from("Mensagem não encontrada"))?;
        let atts = sess.messages[idx].attachments.clone();
        sess.messages.truncate(idx);
        sess.plan = PlanChecklist::default();
        sess.status = SessionStatus::Idle;
        sess.updated_at = Utc::now();
        let _ = app.emit("session:updated", sess.clone());
        atts
    };
    dispatch_prompt_internal(app, Arc::clone(&state), session_id, trimmed, attachments).await
}

#[tauri::command]
pub async fn enqueue_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    prompt: String,
    attachments: Vec<FileAttachment>,
) -> Result<PromptQueueState, String> {
    let is_busy = state.session_cancels.lock().await.contains_key(&session_id);
    if !is_busy {
        dispatch_prompt_internal(
            app.clone(),
            Arc::clone(&state),
            session_id,
            prompt,
            attachments,
        )
        .await?;
        return Ok(state
            .queues
            .read()
            .await
            .get(&session_id)
            .cloned()
            .unwrap_or_default());
    }

    let q_clone = {
        let mut queues = state.queues.write().await;
        let q = queues.entry(session_id).or_default();
        q.enqueue(prompt, attachments);
        q.clone()
    };
    let _ = app.emit(
        "session:event",
        SessionStreamEvent::QueueUpdated {
            session_id,
            queue: q_clone.clone(),
        },
    );
    Ok(q_clone)
}

async fn steer_prompt_internal(
    app: AppHandle,
    state: Arc<AppState>,
    session_id: Uuid,
    prompt: String,
    attachments: Vec<FileAttachment>,
) -> Result<(), String> {
    let tok = state.session_cancels.lock().await.remove(&session_id);
    if let Some(t) = tok {
        t.cancel();
        state.active_turn_ids.lock().await.remove(&session_id);
        state.pending_permissions.lock().await.remove(&session_id);
        if let Some(sess) = state
            .sessions
            .write()
            .await
            .iter_mut()
            .find(|s| s.id == session_id)
        {
            if let Some(msg) = sess.messages.last_mut() {
                msg.streaming = false;
            }
            sess.status = SessionStatus::Working {
                summary: String::from("Redirecionando (Steer)..."),
            };
        }
        let notify = state.turn_done_notifiers.lock().await.remove(&session_id);
        if let Some(n) = notify {
            let _ = tokio::time::timeout(Duration::from_millis(1500), n.notified()).await;
        }
    }
    dispatch_prompt_internal(app, state, session_id, prompt, attachments).await
}

#[tauri::command]
pub async fn steer_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    prompt: String,
    attachments: Vec<FileAttachment>,
) -> Result<(), String> {
    steer_prompt_internal(app, Arc::clone(&state), session_id, prompt, attachments).await
}

#[tauri::command]
pub async fn steer_queued_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    item_id: Uuid,
) -> Result<(), String> {
    let item = {
        let mut queues = state.queues.write().await;
        let item = queues
            .get_mut(&session_id)
            .and_then(|q| q.take_by_id(item_id));
        if let Some(q) = queues.get(&session_id) {
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::QueueUpdated {
                    session_id,
                    queue: q.clone(),
                },
            );
        }
        item
    };
    if let Some(it) = item {
        steer_prompt_internal(app, Arc::clone(&state), session_id, it.prompt, it.attachments)
            .await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn remove_queued_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    item_id: Uuid,
) -> Result<PromptQueueState, String> {
    let q_clone = {
        let mut queues = state.queues.write().await;
        let q = queues.entry(session_id).or_default();
        q.remove_by_id(item_id);
        q.clone()
    };
    let _ = app.emit(
        "session:event",
        SessionStreamEvent::QueueUpdated {
            session_id,
            queue: q_clone.clone(),
        },
    );
    Ok(q_clone)
}

#[tauri::command]
pub async fn take_queued_prompt(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    item_id: Uuid,
) -> Result<Option<uga_window::core::models::QueuedPrompt>, String> {
    let mut queues = state.queues.write().await;
    let q = queues.entry(session_id).or_default();
    let taken = q.take_by_id(item_id);
    let _ = app.emit(
        "session:event",
        SessionStreamEvent::QueueUpdated {
            session_id,
            queue: q.clone(),
        },
    );
    Ok(taken)
}

#[tauri::command]
pub async fn resume_queue(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<(), String> {
    let is_busy = state.session_cancels.lock().await.contains_key(&session_id);
    if is_busy {
        let mut queues = state.queues.write().await;
        if let Some(q) = queues.get_mut(&session_id) {
            q.paused = false;
            q.pause_reason = None;
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::QueueUpdated {
                    session_id,
                    queue: q.clone(),
                },
            );
        }
        return Ok(());
    }

    let next_item = {
        let mut queues = state.queues.write().await;
        let item = queues
            .get_mut(&session_id)
            .and_then(PromptQueueState::resume);
        if let Some(q) = queues.get(&session_id) {
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::QueueUpdated {
                    session_id,
                    queue: q.clone(),
                },
            );
        }
        item
    };
    if let Some(it) = next_item {
        dispatch_prompt_internal(app, Arc::clone(&state), session_id, it.prompt, it.attachments)
            .await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn cancel_turn(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<(), String> {
    if let Some(tok) = state.session_cancels.lock().await.remove(&session_id) {
        tok.cancel();
    }
    state.active_turn_ids.lock().await.remove(&session_id);
    state.turn_started_instants.lock().await.remove(&session_id);
    state.pending_permissions.lock().await.remove(&session_id);

    if let Some(sess) = state
        .sessions
        .write()
        .await
        .iter_mut()
        .find(|s| s.id == session_id)
    {
        sess.status = SessionStatus::Idle;
        sess.updated_at = Utc::now();
        if let Some(msg) = sess.messages.last_mut() {
            msg.streaming = false;
        }
    }
    {
        let mut queues = state.queues.write().await;
        if let Some(q) = queues.get_mut(&session_id) {
            q.pause_on_failure_or_cancel("Pausada ao parar");
            let _ = app.emit(
                "session:event",
                SessionStreamEvent::QueueUpdated {
                    session_id,
                    queue: q.clone(),
                },
            );
        }
    }
    state.persist_session(session_id).await;
    let _ = app.emit(
        "session:event",
        SessionStreamEvent::Cancelled { session_id },
    );
    Ok(())
}

#[tauri::command]
pub async fn respond_permission(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    request_id: String,
    decision: PermissionDecisionInput,
) -> Result<(), String> {
    let entry = state.pending_permissions.lock().await.remove(&session_id);
    if let Some(entry) = entry {
        if entry.request.id == request_id {
            let mapped = match decision {
                PermissionDecisionInput::AllowOnce => PermissionDecision::AllowOnce,
                PermissionDecisionInput::AllowSession => {
                    if let Some(sess) = state
                        .sessions
                        .write()
                        .await
                        .iter_mut()
                        .find(|s| s.id == session_id)
                    {
                        sess.session_allowed_tools
                            .push(entry.request.tool_name.clone());
                    }
                    PermissionDecision::AllowSession
                }
                PermissionDecisionInput::Reject { instruction } => {
                    PermissionDecision::Reject { instruction }
                }
            };
            let _ = entry.responder.send(mapped);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn update_session_config(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    patch: SessionConfigPatch,
) -> Result<Session, String> {
    let catalog = state.catalog.read().await.clone();
    let updated = {
        let mut sessions = state.sessions.write().await;
        let sess = sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| String::from("Sessão não encontrada"))?;

        if let Some(mode) = patch.agent_mode {
            sess.agent_mode = mode;
        }
        if let Some(model_id) = patch.selected_model_id {
            sess.selected_model_id = model_id.clone();
            state.settings.write().await.last_model_id = model_id.clone();
            if let Some(spec) = catalog.find_model(&model_id) {
                if !spec.supported_efforts.is_empty()
                    && !spec.supported_efforts.contains(&sess.selected_effort)
                {
                    sess.selected_effort = spec
                        .default_effort
                        .unwrap_or(spec.supported_efforts[0]);
                }
                if !spec.supported_contexts.is_empty()
                    && !spec.supported_contexts.contains(&sess.selected_context)
                {
                    let fallback_ctx = spec.supported_contexts[0];
                    sess.selected_context = fallback_ctx;
                    state.settings.write().await.last_context = fallback_ctx;
                }
            }
        }
        if let Some(eff) = patch.selected_effort {
            sess.selected_effort = eff;
            state.settings.write().await.last_effort = eff;
        }
        if let Some(ctx) = patch.selected_context {
            sess.selected_context = ctx;
            state.settings.write().await.last_context = ctx;
        }
        if let Some(pm) = patch.permission_mode {
            sess.permission_mode = pm;
        }
        sess.clone()
    };
    state.persist_session(session_id).await;
    state.persist_settings_only().await;
    Ok(updated)
}

#[tauri::command]
pub async fn fuzzy_search_files(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<IndexedFile>, String> {
    let indices = state.indices.read().await;
    let Some(idx) = indices.get(&session_id) else {
        return Ok(Vec::new());
    };
    Ok(idx.fuzzy_search(&query, limit.unwrap_or(12)))
}

#[tauri::command]
pub async fn list_workspace_files(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<Vec<IndexedFile>, String> {
    let indices = state.indices.read().await;
    Ok(indices
        .get(&session_id)
        .map(|i| i.files.clone())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn read_workspace_file(
    state: State<'_, Arc<AppState>>,
    session_id: Option<Uuid>,
    path: PathBuf,
) -> Result<FileReadResult, String> {
    let working_dir = if let Some(sid) = session_id {
        state
            .sessions
            .read()
            .await
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.working_dir.clone())
    } else {
        None
    };

    let abs = if path.is_absolute() {
        path
    } else if let Some(dir) = &working_dir {
        dir.join(&path)
    } else {
        path
    };
    let rel_display = working_dir
        .as_ref()
        .and_then(|d| abs.strip_prefix(d).ok())
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| abs.display().to_string());

    let content = read_file_content(abs.clone())
        .await
        .map_err(|e| e.to_string())?;
    Ok(FileReadResult {
        abs_path: abs,
        rel_display,
        content,
    })
}

#[tauri::command]
pub async fn save_workspace_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Option<Uuid>,
    path: PathBuf,
    content: String,
) -> Result<(), String> {
    write_file_content(path, content)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(sid) = session_id {
        let _ = refresh_changes_internal(&app, &state, sid).await;
    }
    refresh_customizations_internal(&app, &state).await;
    Ok(())
}

#[tauri::command]
pub async fn refresh_changes(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<ChangesUpdatedPayload, String> {
    refresh_changes_internal(&app, &state, session_id).await
}

#[tauri::command]
pub async fn revert_changed_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    rel_path: PathBuf,
) -> Result<ChangesUpdatedPayload, String> {
    let root = state
        .sessions
        .read()
        .await
        .iter()
        .find(|s| s.id == session_id)
        .map(|s| s.working_dir.clone())
        .ok_or_else(|| String::from("Sessão não encontrada"))?;
    let snap = state
        .snapshots
        .read()
        .await
        .get(&session_id)
        .cloned()
        .unwrap_or_default();

    revert_file(root, rel_path, snap)
        .await
        .map_err(|e| e.to_string())?;
    refresh_changes_internal(&app, &state, session_id).await
}

#[tauri::command]
pub async fn open_in_ide(
    state: State<'_, Arc<AppState>>,
    target: PathBuf,
    line: Option<usize>,
) -> Result<(), String> {
    let cmd = state.settings.read().await.external_editor_command.clone();
    open_with_configured_editor(&cmd, state.external_editor.as_deref(), &target, line)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn runner_detect_quick_commands(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<Vec<QuickCommand>, String> {
    let dir = state
        .sessions
        .read()
        .await
        .iter()
        .find(|s| s.id == session_id)
        .map(|s| s.working_dir.clone())
        .ok_or_else(|| String::from("Sessão não encontrada"))?;
    Ok(detect_quick_commands(&dir))
}

#[tauri::command]
pub async fn runner_add_tab(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
) -> Result<RunnerTabState, String> {
    let mut tabs_map = state.runner_tabs.write().await;
    let tabs = tabs_map.entry(session_id).or_default();
    let num = tabs.len() + 1;
    let tab = RunnerTabState::new(format!("Task {num}"));
    tabs.push(tab.clone());
    state
        .active_runner_tab
        .write()
        .await
        .insert(session_id, tab.id);
    Ok(tab)
}

#[tauri::command]
pub async fn runner_close_tab(
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    tab_id: Uuid,
) -> Result<(), String> {
    if let Some(tok) = state.runner_cancels.lock().await.remove(&tab_id) {
        tok.cancel();
    }
    let mut tabs_map = state.runner_tabs.write().await;
    if let Some(tabs) = tabs_map.get_mut(&session_id) {
        tabs.retain(|t| t.id != tab_id);
        if tabs.is_empty() {
            tabs.push(RunnerTabState::new("Task 1"));
        }
        let next_active = tabs[0].id;
        let mut active_map = state.active_runner_tab.write().await;
        if active_map.get(&session_id).copied() == Some(tab_id) {
            active_map.insert(session_id, next_active);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn runner_run_command(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Uuid,
    tab_id: Uuid,
    command: String,
) -> Result<(), String> {
    let working_dir = state
        .sessions
        .read()
        .await
        .iter()
        .find(|s| s.id == session_id)
        .map(|s| s.working_dir.clone())
        .ok_or_else(|| String::from("Sessão não encontrada"))?;

    {
        let mut tabs_map = state.runner_tabs.write().await;
        let tabs = tabs_map.entry(session_id).or_default();
        if !tabs.iter().any(|t| t.id == tab_id) {
            let mut t = RunnerTabState::new("Task 1");
            t.id = tab_id;
            tabs.push(t);
        }
        if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.last_command = command.clone();
            tab.last_exit_code = None;
            tab.lines.clear();
            tab.running = true;
            if tab.history.last() != Some(&command) {
                tab.history.push(command.clone());
            }
        }
    }

    let cancel = state.root_cancel.child_token();
    state.runner_cancels.lock().await.insert(tab_id, cancel.clone());
    let state_arc = Arc::clone(&state);

    tauri::async_runtime::spawn(async move {
        let (rtx, mut rrx) = mpsc::unbounded_channel();
        let app_fwd = app.clone();
        let state_fwd = Arc::clone(&state_arc);
        let fwd = tauri::async_runtime::spawn(async move {
            while let Some(ev) = rrx.recv().await {
                match ev {
                    RunnerEvent::OutputLine {
                        session_id,
                        tab_id,
                        spans,
                        raw_text,
                        ..
                    } => {
                        if let Some(tabs) = state_fwd.runner_tabs.write().await.get_mut(&session_id) {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.lines.push((spans.clone(), raw_text.clone()));
                                if tab.lines.len() > 2000 {
                                    tab.lines.remove(0);
                                }
                            }
                        }
                        let _ = app_fwd.emit(
                            "runner:output",
                            RunnerOutputPayload {
                                session_id,
                                tab_id,
                                spans,
                                raw_text,
                            },
                        );
                    }
                    RunnerEvent::Finished {
                        session_id,
                        tab_id,
                        exit_code,
                        cancelled,
                    } => {
                        state_fwd.runner_cancels.lock().await.remove(&tab_id);
                        if let Some(tabs) = state_fwd.runner_tabs.write().await.get_mut(&session_id) {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.running = false;
                                tab.last_exit_code = exit_code;
                            }
                        }
                        let _ = app_fwd.emit(
                            "runner:status",
                            RunnerStatusPayload {
                                session_id,
                                tab_id,
                                running: false,
                                exit_code,
                                cancelled,
                            },
                        );
                    }
                    RunnerEvent::Error {
                        session_id,
                        tab_id,
                        message,
                    } => {
                        state_fwd.runner_cancels.lock().await.remove(&tab_id);
                        if let Some(tabs) = state_fwd.runner_tabs.write().await.get_mut(&session_id) {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.running = false;
                            }
                        }
                        let _ = app_fwd.emit(
                            "toast:show",
                            ToastPayload {
                                message,
                                is_error: true,
                            },
                        );
                    }
                }
            }
        });

        if let Err(err) =
            run_command_stream(session_id, tab_id, working_dir, command, rtx, cancel).await
        {
            let _ = app.emit(
                "toast:show",
                ToastPayload {
                    message: err.to_string(),
                    is_error: true,
                },
            );
        }
        let _ = fwd.await;
    });

    Ok(())
}

#[tauri::command]
pub async fn runner_stop_tab(
    state: State<'_, Arc<AppState>>,
    tab_id: Uuid,
) -> Result<(), String> {
    if let Some(tok) = state.runner_cancels.lock().await.get(&tab_id) {
        tok.cancel();
    }
    Ok(())
}

#[tauri::command]
pub async fn refresh_customizations(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<CustomizationsSnapshot, String> {
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn read_doc_file(path: PathBuf) -> Result<String, String> {
    read_file_content(path).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_doc_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: PathBuf,
    content: String,
) -> Result<CustomizationsSnapshot, String> {
    write_file_content(path, content)
        .await
        .map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

async fn active_project_root(state: &Arc<AppState>) -> Result<PathBuf, String> {
    let active_sid = *state.active_session_id.read().await;
    if let Some(sid) = active_sid {
        if let Some(dir) = state
            .sessions
            .read()
            .await
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.working_dir.clone())
        {
            return Ok(dir);
        }
    }
    state
        .projects
        .read()
        .await
        .first()
        .map(|p| p.root_path.clone())
        .ok_or_else(|| String::from("Abra um projeto primeiro."))
}

#[tauri::command]
pub async fn create_skill(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
    description: String,
) -> Result<CustomizationsSnapshot, String> {
    let root = active_project_root(&state).await?;
    create_skill_template(&root, &name, &description).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn create_instruction(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    filename: String,
) -> Result<CustomizationsSnapshot, String> {
    let root = active_project_root(&state).await?;
    create_instruction_file(&root, &filename).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn create_agent(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
    description: String,
) -> Result<CustomizationsSnapshot, String> {
    let root = active_project_root(&state).await?;
    create_agent_template(&root, &name, &description).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn create_hook(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
) -> Result<CustomizationsSnapshot, String> {
    let root = active_project_root(&state).await?;
    create_hook_template(&root, &name).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn toggle_mcp(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    config_path: PathBuf,
    name: String,
    enabled: bool,
) -> Result<CustomizationsSnapshot, String> {
    toggle_mcp_server(&config_path, &name, enabled).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn upsert_mcp(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
    command: String,
    args: Vec<String>,
) -> Result<CustomizationsSnapshot, String> {
    let cfg = state.paths.copilot_home_dir.join("mcp-config.json");
    upsert_mcp_server(&cfg, &name, &command, &args).map_err(|e| e.to_string())?;
    Ok(refresh_customizations_internal(&app, &state).await)
}

#[tauri::command]
pub async fn create_automation(
    state: State<'_, Arc<AppState>>,
    title: String,
    prompt: String,
    autopilot: bool,
) -> Result<Vec<AutomationItem>, String> {
    let pid = state.projects.read().await.first().map(|p| p.id);
    let items = {
        let mut guard = state.automations.write().await;
        guard.push(AutomationItem {
            id: Uuid::new_v4(),
            title,
            prompt,
            project_id: pid,
            autopilot,
        });
        guard.clone()
    };
    save_automations(&state.paths.automations_file, &items)
        .await
        .map_err(|e| e.to_string())?;
    Ok(items)
}

#[tauri::command]
pub async fn delete_automation(
    state: State<'_, Arc<AppState>>,
    automation_id: Uuid,
) -> Result<Vec<AutomationItem>, String> {
    let items = {
        let mut guard = state.automations.write().await;
        guard.retain(|a| a.id != automation_id);
        guard.clone()
    };
    save_automations(&state.paths.automations_file, &items)
        .await
        .map_err(|e| e.to_string())?;
    Ok(items)
}

#[tauri::command]
pub async fn run_automation(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    automation_id: Uuid,
) -> Result<Session, String> {
    let item = state
        .automations
        .read()
        .await
        .iter()
        .find(|a| a.id == automation_id)
        .cloned()
        .ok_or_else(|| String::from("Automação não encontrada"))?;

    let project_id = {
        let projects = state.projects.read().await;
        if let Some(pid) = item.project_id.filter(|id| projects.iter().any(|p| p.id == *id)) {
            pid
        } else {
            let active_sid = *state.active_session_id.read().await;
            let from_active = if let Some(sid) = active_sid {
                state
                    .sessions
                    .read()
                    .await
                    .iter()
                    .find(|s| s.id == sid && !s.project_id.is_nil())
                    .map(|s| s.project_id)
            } else {
                None
            };
            from_active
                .filter(|id| projects.iter().any(|p| p.id == *id))
                .or_else(|| projects.first().map(|p| p.id))
                .unwrap_or_else(Uuid::nil)
        }
    };

    let created = create_session_internal(&app, &state, project_id, false).await?;
    let sess_id = created.id;
    {
        let mut sessions = state.sessions.write().await;
        if let Some(s) = sessions.iter_mut().find(|x| x.id == sess_id) {
            s.title = item.title.clone();
            if item.autopilot {
                s.permission_mode = PermissionMode::Autopilot;
            }
            let _ = app.emit("session:updated", s.clone());
        }
    }
    state.persist_session(sess_id).await;

    dispatch_prompt_internal(app.clone(), Arc::clone(&state), sess_id, item.prompt, Vec::new())
        .await?;

    let updated = {
        state
            .sessions
            .read()
            .await
            .iter()
            .find(|x| x.id == sess_id)
            .cloned()
            .unwrap_or(created)
    };
    let _ = app.emit("session:updated", updated.clone());
    Ok(updated)
}

#[tauri::command]
pub async fn save_app_settings(
    state: State<'_, Arc<AppState>>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    *state.settings.write().await = settings.clone();
    state.persist_settings_only().await;
    Ok(settings)
}

#[tauri::command]
pub async fn get_logs(
    state: State<'_, Arc<AppState>>,
    filter: LogFilter,
    session_id: Option<Uuid>,
) -> Result<Vec<LogEntry>, String> {
    Ok(state.diagnostics.snapshot_entries(filter, session_id))
}

#[tauri::command]
pub async fn log_frontend_error(
    state: State<'_, Arc<AppState>>,
    source: String,
    message: String,
) -> Result<(), String> {
    let sid = *state.active_session_id.read().await;
    state
        .diagnostics
        .log_error(sid, format!("[Frontend:{source}] {message}"));
    Ok(())
}

#[tauri::command]
pub async fn copy_diagnostic_report(
    state: State<'_, Arc<AppState>>,
    session_id: Option<Uuid>,
) -> Result<String, String> {
    let status_str = if let Some(sid) = session_id {
        state
            .sessions
            .read()
            .await
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.status.label().to_string())
            .unwrap_or_else(|| String::from("Sessão desconhecida"))
    } else {
        String::from("Sem sessão ativa")
    };
    Ok(state
        .diagnostics
        .build_diagnostic_report(session_id, &status_str))
}

#[tauri::command]
pub async fn open_path_in_explorer(path: PathBuf) -> Result<(), String> {
    open_logs_folder(&path).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportHistoryResult {
    pub created_projects: Vec<Project>,
    pub imported_sessions: Vec<Session>,
    pub skipped_count: usize,
}

#[tauri::command]
pub async fn scan_vscode_sessions(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ImportableSessionPreview>, String> {
    let existing = state.sessions.read().await.clone();
    tokio::task::spawn_blocking(move || scan_importable_sessions(&existing))
        .await
        .map_err(|err| format!("Falha ao escanear chats do VS Code/CLI: {err}"))
}

#[tauri::command]
pub async fn import_vscode_sessions(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    external_ids: Vec<String>,
) -> Result<ImportHistoryResult, String> {
    let existing_sessions = state.sessions.read().await.clone();
    let existing_projects = state.projects.read().await.clone();

    let (created_projects, imported_sessions, skipped_count) =
        tokio::task::spawn_blocking(move || {
            import_sessions_by_ids(&external_ids, &existing_sessions, &existing_projects)
        })
        .await
        .map_err(|err| format!("Falha ao importar sessões: {err}"))?;

    if !created_projects.is_empty() {
        let mut projects = state.projects.write().await;
        for proj in &created_projects {
            if !projects.iter().any(|p| p.id == proj.id) {
                projects.push(proj.clone());
            }
        }
    }

    if !imported_sessions.is_empty() {
        {
            let mut sessions = state.sessions.write().await;
            for s in imported_sessions.iter().rev() {
                sessions.insert(0, s.clone());
            }
        }
        if let Some(first) = imported_sessions.first() {
            *state.active_session_id.write().await = Some(first.id);
        }
    }

    for s in &imported_sessions {
        state.persist_session(s.id).await;
    }
    state.persist_root().await;

    let all_projects = state.projects.read().await.clone();
    let _ = app.emit("projects:updated", all_projects);
    for s in &imported_sessions {
        let _ = app.emit("session:updated", s.clone());
    }

    Ok(ImportHistoryResult {
        created_projects,
        imported_sessions,
        skipped_count,
    })
}

fn copy_dir_recursive_sync(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    if !src.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".git" | "target" | "node_modules" | "dist"
        ) {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copy_dir_recursive_sync(&src_path, &dst_path)?;
        } else if ft.is_file() {
            let _ = std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn build_seeded_prompt_context(messages: &[ChatMessage], new_prompt: &str) -> String {
    let mut history_lines = Vec::new();
    let mut total_chars = 0usize;
    for msg in messages.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
        let text = msg.content.trim();
        if text.is_empty() {
            continue;
        }
        let role_label = match msg.role {
            MessageRole::User => "User",
            MessageRole::Assistant => "Assistant",
            MessageRole::System => "System",
        };
        let snippet: String = text.chars().take(800).collect();
        if total_chars + snippet.len() > 6000 {
            break;
        }
        total_chars += snippet.len();
        history_lines.push(format!("[{role_label}]: {snippet}"));
    }
    if history_lines.is_empty() {
        return new_prompt.to_string();
    }
    format!(
        "<prior_conversation_context>\n{}\n</prior_conversation_context>\n\n{}",
        history_lines.join("\n\n"),
        new_prompt
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use uga_window::copilot::mock_backend::MockBackend;
    use uga_window::core::diagnostics::DiagnosticsHub;
    use uga_window::core::paths::AppPaths;
    use uga_window::core::state::PersistedAppState;

    #[tokio::test]
    async fn app_state_initializes_portable_and_persists_settings() {
        let tmp = TempDir::new().expect("temp");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().expect("dirs");
        assert!(paths.webview2_dir.is_dir());

        let diag = DiagnosticsHub::init(&paths.logs_dir).expect("diag");
        let state = AppState::new(
            paths.clone(),
            Arc::new(MockBackend),
            diag,
            PersistedAppState::default(),
            Vec::new(),
            Vec::new(),
            false,
            None,
        );
        state.settings.write().await.ui_scale = 1.1;
        state.persist_settings_only().await;
        assert!(paths.settings_file.exists());
    }
}
