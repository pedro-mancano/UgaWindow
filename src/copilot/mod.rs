pub mod acp_client;
pub mod mock_backend;

use std::path::PathBuf;

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::core::models::{
    ActivityKind, ActivityStatus, ApprovalStatus, AuthState, CatalogState, ContextTier,
    CopilotQuotaInfo, EffortLevel, FileAttachment, PermissionDecision, PermissionMode,
    PermissionRequest, PlanChecklist, TurnTelemetry,
};

/// Erros tipados do backend Copilot.
#[derive(Debug, Error)]
pub enum BackendError {
    #[error("Binário do GitHub Copilot CLI não encontrado")]
    BinaryMissing,
    #[error("Não autenticado no GitHub Copilot: {0}")]
    Unauthenticated(String),
    #[error("Falha de comunicação RPC/ACP: {0}")]
    Protocol(String),
    #[error("Processo do Copilot encerrado inesperadamente: {0}")]
    ProcessExited(String),
    #[error("Operação cancelada pelo usuário")]
    Cancelled,
    #[error("Erro de I/O: {0}")]
    Io(#[from] std::io::Error),
}

/// Modo de login suportado pelo CLI oficial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginMode {
    DeviceCode,
    WebFlow,
}

/// Eventos emitidos durante o fluxo de login.
#[derive(Debug, Clone)]
pub enum LoginEvent {
    Status(String),
    DeviceCode {
        verification_uri: String,
        user_code: String,
    },
    Completed,
    Failed(String),
}

/// Eventos em tempo real emitidos durante uma tarefa do agente.
#[derive(Debug)]
pub enum AgentEvent {
    RemoteSessionBound {
        session_id: Uuid,
        remote_session_id: String,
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
        activity_id: String,
        kind: ActivityKind,
        title: String,
        detail: String,
        file_path: Option<PathBuf>,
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
        responder: oneshot::Sender<PermissionDecision>,
    },
    AutoApproved {
        session_id: Uuid,
        tool_name: String,
        target: String,
    },
    CatalogUpdated(CatalogState),
    PlanUpdated {
        session_id: Uuid,
        plan: PlanChecklist,
    },
    TelemetryUpdated {
        session_id: Uuid,
        telemetry: TurnTelemetry,
    },
    Completed {
        session_id: Uuid,
        stop_reason: Option<String>,
        telemetry: Option<TurnTelemetry>,
    },
    Cancelled {
        session_id: Uuid,
    },
    Error {
        session_id: Uuid,
        message: String,
    },
}

/// Parâmetros para envio de prompt ao backend Copilot.
#[derive(Debug, Clone)]
pub struct PromptRequest {
    pub session_id: Uuid,
    pub remote_session_id: Option<String>,
    pub working_dir: PathBuf,
    pub prompt: String,
    pub attachments: Vec<FileAttachment>,
    pub model_id: String,
    pub effort: EffortLevel,
    pub context_tier: ContextTier,
    pub permission_mode: PermissionMode,
    pub agent_mode: String,
    pub session_allowed_tools: Vec<String>,
    pub blocked_patterns: Vec<String>,
}

/// Trait única atrás da qual toda comunicação com o GitHub Copilot reside.
#[async_trait]
pub trait CopilotBackend: Send + Sync {
    /// Verifica autenticação/disponibilidade do runtime e descobre catálogo dinâmico de modelos.
    async fn check_auth_and_discover(&self) -> (AuthState, CatalogState);

    /// Executa um prompt em streaming enviando eventos para `tx` e respeitando `cancel`.
    async fn send_prompt(
        &self,
        req: PromptRequest,
        tx: mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
    ) -> Result<(), BackendError>;

    /// Inicia o fluxo oficial de login (`copilot login`).
    async fn start_login(
        &self,
        mode: LoginMode,
        tx: mpsc::UnboundedSender<LoginEvent>,
        cancel: CancellationToken,
    ) -> Result<(), BackendError>;

    /// Consulta informações de plano/cota do GitHub Copilot sem travar a UI.
    async fn fetch_quota_info(&self) -> CopilotQuotaInfo;
}

/// Verifica se um comando ou alvo corresponde a padrões destrutivos bloqueados mesmo em Autopilot.
pub fn is_destructive_command(command: &str, extra_patterns: &[String]) -> bool {
    let normalized = command.to_ascii_lowercase();
    let built_in = [
        "rm -rf /",
        "rm -rf /*",
        "rm -rf ~",
        "del /s /q c:\\",
        "rd /s /q c:\\",
        "rmdir /s /q c:\\",
        "format c:",
        "mkfs.",
        "dd if=",
        "git push --force",
        "git push -f",
        "git reset --hard origin",
    ];
    if built_in.iter().any(|p| normalized.contains(p)) {
        return true;
    }
    extra_patterns
        .iter()
        .filter(|p| !p.trim().is_empty())
        .any(|p| normalized.contains(&p.to_ascii_lowercase()))
}

/// Verifica se um comando único é estritamente de inspeção/leitura segura (sem encadeamento).
pub fn is_safe_readonly_command(command: &str) -> bool {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains("&&")
        || trimmed.contains("||")
        || trimmed.contains(';')
        || trimmed.contains('|')
        || trimmed.contains('>')
        || trimmed.contains('<')
        || trimmed.contains("$(")
        || trimmed.contains('`')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    let safe_exact_or_prefix = [
        "git status",
        "git diff",
        "git log",
        "git branch",
        "git show",
        "ls",
        "dir",
        "pwd",
        "which ",
        "where ",
        "cat ",
        "head ",
        "tail ",
        "rg ",
        "echo ",
        "rustc --version",
        "cargo --version",
        "node -v",
        "node --version",
        "bun --version",
        "python --version",
    ];
    safe_exact_or_prefix.iter().any(|p| {
        if p.ends_with(' ') {
            low.starts_with(p)
        } else {
            low == *p || low.starts_with(&format!("{p} "))
        }
    })
}

fn is_assisted_auto_tool(tool_name: &str) -> bool {
    let low = tool_name.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "read"
            | "view"
            | "search"
            | "find"
            | "grep"
            | "glob"
            | "list"
            | "think"
            | "fetch"
            | "edit"
            | "write"
            | "patch"
            | "create"
            | "str_replace"
    ) || low.contains("read")
        || low.contains("search")
        || low.contains("edit")
}

/// Aplica a política de permissão (`Manual` vs `Assisted` vs `Autopilot` vs Comandos Destrutivos).
/// Retorna `Some(true)` se aprovado automaticamente, `Some(false)` se negado,
/// ou `None` se precisar perguntar ao usuário via `oneshot`.
pub fn evaluate_auto_permission(
    mode: PermissionMode,
    tool_name: &str,
    command_or_target: &str,
    session_allowed_tools: &[String],
    blocked_patterns: &[String],
) -> Option<bool> {
    if is_destructive_command(command_or_target, blocked_patterns) {
        return None;
    }
    if mode.is_autopilot() {
        return Some(true);
    }
    if session_allowed_tools.iter().any(|t| t == tool_name) {
        return Some(true);
    }
    if mode.is_assisted() {
        let low = tool_name.trim().to_ascii_lowercase();
        let is_shell = matches!(
            low.as_str(),
            "execute" | "shell" | "bash" | "powershell" | "terminal" | "run"
        ) || low.contains("command");
        if is_shell {
            if is_safe_readonly_command(command_or_target) {
                return Some(true);
            }
            return None;
        }
        if is_assisted_auto_tool(tool_name) {
            return Some(true);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destructive_commands_always_require_explicit_approval() {
        let patterns = vec![String::from("drop database")];
        assert!(is_destructive_command("rm -rf /", &patterns));
        assert!(is_destructive_command("git push --force origin main", &patterns));
        assert!(is_destructive_command("psql -c 'DROP DATABASE prod'", &patterns));
        assert!(!is_destructive_command("cargo test --all", &patterns));

        assert_eq!(
            evaluate_auto_permission(
                PermissionMode::Autopilot,
                "shell",
                "rm -rf /",
                &[],
                &patterns
            ),
            None
        );
        assert_eq!(
            evaluate_auto_permission(
                PermissionMode::Autopilot,
                "shell",
                "cargo test",
                &[],
                &patterns
            ),
            Some(true)
        );
        assert_eq!(
            evaluate_auto_permission(
                PermissionMode::Manual,
                "write",
                "src/main.rs",
                &[String::from("write")],
                &patterns
            ),
            Some(true)
        );
    }

    #[test]
    fn assisted_mode_auto_approves_reads_edits_and_safe_shell_only() {
        let patterns = vec![];
        assert_eq!(
            evaluate_auto_permission(PermissionMode::Assisted, "read", "src/lib.rs", &[], &patterns),
            Some(true)
        );
        assert_eq!(
            evaluate_auto_permission(PermissionMode::Assisted, "edit", "src/lib.rs", &[], &patterns),
            Some(true)
        );
        assert_eq!(
            evaluate_auto_permission(PermissionMode::Assisted, "shell", "git status -s", &[], &patterns),
            Some(true)
        );
        assert_eq!(
            evaluate_auto_permission(
                PermissionMode::Assisted,
                "shell",
                "git status && cargo build",
                &[],
                &patterns
            ),
            None
        );
        assert_eq!(
            evaluate_auto_permission(PermissionMode::Assisted, "shell", "cargo test", &[], &patterns),
            None
        );
    }
}
