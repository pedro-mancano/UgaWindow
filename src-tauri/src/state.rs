use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;
use tokio::sync::{oneshot, Mutex, Notify, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use uga_window::copilot::CopilotBackend;
use uga_window::core::diagnostics::DiagnosticsHub;
use uga_window::core::models::{
    AppSettings, AuthState, AutomationItem, CatalogState, CopilotQuotaInfo, FileChange,
    PermissionDecision, PermissionRequest, Project, PromptQueueState, Session,
};
use uga_window::core::paths::AppPaths;
use uga_window::core::state::{save_root_state, save_session, save_settings, PersistedAppState};
use uga_window::customizations::CustomizationsSnapshot;
use uga_window::runner::RunnerTabState;
use uga_window::workspace::changes::WorkspaceSnapshot;
use uga_window::workspace::indexer::WorkspaceIndex;

pub struct PendingPermissionEntry {
    pub request: PermissionRequest,
    pub responder: oneshot::Sender<PermissionDecision>,
}

/// Estado compartilhado entre todos os comandos IPC Tauri e tasks `tokio`.
pub struct AppState {
    pub paths: AppPaths,
    pub backend: Arc<dyn CopilotBackend>,
    pub diagnostics: Arc<DiagnosticsHub>,
    pub root_cancel: CancellationToken,

    pub auth: RwLock<AuthState>,
    pub catalog: RwLock<CatalogState>,
    pub quota: RwLock<CopilotQuotaInfo>,

    pub projects: RwLock<Vec<Project>>,
    pub sessions: RwLock<Vec<Session>>,
    pub active_session_id: RwLock<Option<Uuid>>,
    pub settings: RwLock<AppSettings>,
    pub automations: RwLock<Vec<AutomationItem>>,
    pub customizations: RwLock<CustomizationsSnapshot>,

    pub snapshots: RwLock<HashMap<Uuid, WorkspaceSnapshot>>,
    pub indices: RwLock<HashMap<Uuid, WorkspaceIndex>>,
    pub branches: RwLock<HashMap<Uuid, Option<String>>>,
    pub changes_by_session: RwLock<HashMap<Uuid, Vec<FileChange>>>,
    pub queues: RwLock<HashMap<Uuid, PromptQueueState>>,

    pub pending_permissions: Mutex<HashMap<Uuid, PendingPermissionEntry>>,
    pub session_cancels: Mutex<HashMap<Uuid, CancellationToken>>,
    pub active_turn_ids: Mutex<HashMap<Uuid, u64>>,
    pub next_turn_id: Mutex<u64>,
    pub turn_done_notifiers: Mutex<HashMap<Uuid, Arc<Notify>>>,
    pub turn_started_instants: Mutex<HashMap<Uuid, Instant>>,

    pub runner_tabs: RwLock<HashMap<Uuid, Vec<RunnerTabState>>>,
    pub active_runner_tab: RwLock<HashMap<Uuid, Uuid>>,
    pub runner_cancels: Mutex<HashMap<Uuid, CancellationToken>>,
    pub observed_tools: RwLock<Vec<String>>,

    pub git_available: bool,
    pub external_editor: Option<PathBuf>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        paths: AppPaths,
        backend: Arc<dyn CopilotBackend>,
        diagnostics: Arc<DiagnosticsHub>,
        root: PersistedAppState,
        sessions: Vec<Session>,
        automations: Vec<AutomationItem>,
        git_available: bool,
        external_editor: Option<PathBuf>,
    ) -> Self {
        let active_sid = root
            .active_session_id
            .filter(|id| sessions.iter().any(|s| s.id == *id && !s.archived))
            .or_else(|| sessions.iter().find(|s| !s.archived).map(|s| s.id));

        Self {
            paths,
            backend,
            diagnostics,
            root_cancel: CancellationToken::new(),
            auth: RwLock::new(AuthState::Checking),
            catalog: RwLock::new(CatalogState::default()),
            quota: RwLock::new(CopilotQuotaInfo::default()),
            projects: RwLock::new(root.projects),
            sessions: RwLock::new(sessions),
            active_session_id: RwLock::new(active_sid),
            settings: RwLock::new(root.settings),
            automations: RwLock::new(automations),
            customizations: RwLock::new(CustomizationsSnapshot::default()),
            snapshots: RwLock::new(HashMap::new()),
            indices: RwLock::new(HashMap::new()),
            branches: RwLock::new(HashMap::new()),
            changes_by_session: RwLock::new(HashMap::new()),
            queues: RwLock::new(HashMap::new()),
            pending_permissions: Mutex::new(HashMap::new()),
            session_cancels: Mutex::new(HashMap::new()),
            active_turn_ids: Mutex::new(HashMap::new()),
            next_turn_id: Mutex::new(1),
            turn_done_notifiers: Mutex::new(HashMap::new()),
            turn_started_instants: Mutex::new(HashMap::new()),
            runner_tabs: RwLock::new(HashMap::new()),
            active_runner_tab: RwLock::new(HashMap::new()),
            runner_cancels: Mutex::new(HashMap::new()),
            observed_tools: RwLock::new(Vec::new()),
            git_available,
            external_editor,
        }
    }

    pub async fn persist_root(&self) {
        let projects = self.projects.read().await.clone();
        let session_ids: Vec<Uuid> = self.sessions.read().await.iter().map(|s| s.id).collect();
        let active_session_id = *self.active_session_id.read().await;
        let settings = self.settings.read().await.clone();
        let state = PersistedAppState {
            projects,
            session_ids,
            active_session_id,
            settings,
        };
        if let Err(err) = save_root_state(&self.paths, &state).await {
            tracing::warn!("Falha ao salvar state.json: {err}");
        }
    }

    pub async fn persist_settings_only(&self) {
        let settings = self.settings.read().await.clone();
        if let Err(err) = save_settings(&self.paths, &settings).await {
            tracing::warn!("Falha ao salvar settings.json: {err}");
        }
        self.persist_root().await;
    }

    pub async fn persist_session(&self, session_id: Uuid) {
        let sess = self
            .sessions
            .read()
            .await
            .iter()
            .find(|s| s.id == session_id)
            .cloned();
        if let Some(s) = sess {
            if let Err(err) = save_session(&self.paths, &s).await {
                tracing::warn!("Falha ao salvar sessão {}: {err}", s.id);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapPayload {
    pub auth: AuthState,
    pub catalog: CatalogState,
    pub quota: CopilotQuotaInfo,
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
    pub active_session_id: Option<Uuid>,
    pub settings: AppSettings,
    pub automations: Vec<AutomationItem>,
    pub customizations: CustomizationsSnapshot,
    pub branches: HashMap<Uuid, Option<String>>,
    pub changes_by_session: HashMap<Uuid, Vec<FileChange>>,
    pub queues: HashMap<Uuid, PromptQueueState>,
    pub runner_tabs: HashMap<Uuid, Vec<RunnerTabState>>,
    pub active_runner_tab: HashMap<Uuid, Uuid>,
    pub pending_permissions: HashMap<Uuid, PermissionRequest>,
    pub git_available: bool,
    pub external_editor_available: bool,
    pub external_editor_path: Option<String>,
    pub portable_paths: PortablePathsInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortablePathsInfo {
    pub data_dir: String,
    pub logs_dir: String,
    pub bin_dir: String,
    pub webview2_dir: String,
}
