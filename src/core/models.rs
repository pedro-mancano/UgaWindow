use std::collections::VecDeque;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Projeto/pasta aberta no UgaWindow.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub root_path: PathBuf,
    pub created_at: DateTime<Utc>,
    pub expanded: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::from("Projeto"),
            root_path: PathBuf::new(),
            created_at: Utc::now(),
            expanded: true,
        }
    }
}

/// Estado vivo de execução de uma sessão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SessionStatus {
    #[default]
    Idle,
    Working {
        summary: String,
    },
    AwaitingPermission {
        summary: String,
    },
    Done,
    Error {
        message: String,
    },
}

impl SessionStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Idle => "Pronto",
            Self::Working { .. } => "Trabalhando",
            Self::AwaitingPermission { .. } => "Aguardando Permissão",
            Self::Done => "Concluído",
            Self::Error { .. } => "Erro",
        }
    }

    pub fn is_working(&self) -> bool {
        matches!(self, Self::Working { .. })
    }

    pub fn is_awaiting_permission(&self) -> bool {
        matches!(self, Self::AwaitingPermission { .. })
    }
}

/// Modo de aprovação de ferramentas da sessão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PermissionMode {
    #[default]
    Manual,
    Assisted,
    Autopilot,
}

impl PermissionMode {
    pub fn is_autopilot(self) -> bool {
        matches!(self, Self::Autopilot)
    }

    pub fn is_assisted(self) -> bool {
        matches!(self, Self::Assisted)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
            Self::Assisted => "Assistido",
            Self::Autopilot => "Aceitar tudo",
        }
    }
}

/// Nível de esforço / Copilot Fusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EffortLevel {
    #[default]
    Standard,
    High,
    Max,
    Low,
    Medium,
}

impl EffortLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::High => "High",
            Self::Max => "Max",
            Self::Low => "Low",
            Self::Medium => "Medium",
        }
    }

    pub fn as_fusion_tier(self) -> &'static str {
        match self {
            Self::Standard | Self::Low | Self::Medium => "standard",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    pub fn as_cli_value(self) -> &'static str {
        match self {
            Self::Standard => "medium",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" | "balance" | "default" => Some(Self::Standard),
            "high" | "intelligence" | "xhigh" => Some(Self::High),
            "max" => Some(Self::Max),
            "low" | "minimal" | "efficiency" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            _ => None,
        }
    }
}

/// Tamanho da janela de contexto configurável para modelos compatíveis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextTier {
    #[default]
    Default,
    LongContext,
}

impl ContextTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Padrão",
            Self::LongContext => "Longo (1M)",
        }
    }

    pub fn as_cli_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::LongContext => "long_context",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "default" | "standard" => Some(Self::Default),
            "long_context" | "long" | "1m" | "extended" => Some(Self::LongContext),
            _ => None,
        }
    }
}

/// Especificação dinâmica de um modelo obtida do runtime Copilot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_fusion: bool,
    pub supported_efforts: Vec<EffortLevel>,
    pub default_effort: Option<EffortLevel>,
    pub supported_contexts: Vec<ContextTier>,
    pub badge: Option<String>,
}

impl Default for ModelSpec {
    fn default() -> Self {
        Self {
            id: String::from("auto"),
            name: String::from("Copilot Fusion"),
            description: String::new(),
            is_fusion: true,
            supported_efforts: vec![EffortLevel::Standard, EffortLevel::High, EffortLevel::Max],
            default_effort: Some(EffortLevel::Standard),
            supported_contexts: vec![ContextTier::Default, ContextTier::LongContext],
            badge: Some(String::from("Fusion")),
        }
    }
}

/// Comando slash descoberto dinamicamente via `available_commands_update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SlashCommandSpec {
    pub name: String,
    pub description: String,
    pub hint: Option<String>,
}

/// Catálogo dinâmico retornado pelo runtime Copilot (nunca hardcoded na UI).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CatalogState {
    pub models: Vec<ModelSpec>,
    pub model_config_id: Option<String>,
    pub effort_config_id: Option<String>,
    pub fusion_tier_config_id: Option<String>,
    pub context_tier_config_id: Option<String>,
    pub agent_config_id: Option<String>,
    pub available_commands: Vec<SlashCommandSpec>,
}

impl CatalogState {
    pub fn find_model(&self, id: &str) -> Option<&ModelSpec> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn default_model_id(&self) -> String {
        if let Some(fusion) = self.models.iter().find(|m| m.is_fusion) {
            return fusion.id.clone();
        }
        self.models
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_else(|| String::from("auto"))
    }
}

/// Papel da mensagem na timeline da sessão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MessageRole {
    #[default]
    User,
    Assistant,
    System,
}

/// Arquivo anexado via `@arquivo` ou saída enviada pelo Runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FileAttachment {
    pub display_name: String,
    pub rel_path: PathBuf,
    pub abs_path: PathBuf,
    pub inline_content: Option<String>,
}

/// Tipo de passo/atividade do agente na timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ActivityKind {
    #[default]
    Thinking,
    ReadFile,
    Search,
    EditFile,
    RunCommand,
    McpCall,
    Plan,
}

impl ActivityKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Thinking => "Pensamento",
            Self::ReadFile => "Leitura",
            Self::Search => "Busca",
            Self::EditFile => "Edição",
            Self::RunCommand => "Comando",
            Self::McpCall => "MCP",
            Self::Plan => "Plano",
        }
    }
}

/// Status de uma atividade individual do agente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ActivityStatus {
    #[default]
    Running,
    Completed,
    Failed,
    Denied,
}

/// Estado de aprovação de um comando ou edição solicitado pelo Copilot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    ApprovedOnce,
    ApprovedSession,
    AutoApproved,
    Rejected,
}

/// Card colapsável de trabalho do agente em tempo real.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentActivity {
    pub id: String,
    pub kind: ActivityKind,
    pub title: String,
    pub detail: String,
    pub status: ActivityStatus,
    pub approval_status: Option<ApprovalStatus>,
    pub file_path: Option<PathBuf>,
    pub additions: usize,
    pub deletions: usize,
    pub output_preview: String,
    pub collapsed: bool,
    pub started_at: DateTime<Utc>,
}

impl Default for AgentActivity {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            kind: ActivityKind::Thinking,
            title: String::new(),
            detail: String::new(),
            status: ActivityStatus::Running,
            approval_status: None,
            file_path: None,
            additions: 0,
            deletions: 0,
            output_preview: String::new(),
            collapsed: true,
            started_at: Utc::now(),
        }
    }
}

/// Bloco cronológico dentro de uma mensagem do assistente (evita colar texto entre tool calls).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AssistantBlock {
    Text(String),
    Activities(Vec<AgentActivity>),
}

/// Telemetria de execução e uso de um turno do agente.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct TurnTelemetry {
    pub model_used: Option<String>,
    pub fusion_submodel: Option<String>,
    pub fusion_routing_note: Option<String>,
    pub credits: Option<f64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_tokens: Option<u64>,
    pub context_used: Option<u64>,
    pub context_limit: Option<u64>,
    pub duration_ms: u64,
    pub completed_at: Option<DateTime<Utc>>,
}

impl TurnTelemetry {
    /// Mescla campos disponíveis de outro frame sem sobrescrever valores já conhecidos com `None`.
    pub fn merge_from(&mut self, other: &TurnTelemetry) {
        if other.model_used.is_some() {
            self.model_used = other.model_used.clone();
        }
        if other.fusion_submodel.is_some() {
            self.fusion_submodel = other.fusion_submodel.clone();
        }
        if other.fusion_routing_note.is_some() {
            self.fusion_routing_note = other.fusion_routing_note.clone();
        }
        if let Some(c) = other.credits {
            self.credits = Some(c);
        }
        if let Some(i) = other.input_tokens {
            self.input_tokens = Some(i);
        }
        if let Some(o) = other.output_tokens {
            self.output_tokens = Some(o);
        }
        if let Some(ca) = other.cached_tokens {
            self.cached_tokens = Some(ca);
        }
        if let Some(cu) = other.context_used {
            self.context_used = Some(cu);
        }
        if let Some(cl) = other.context_limit {
            self.context_limit = Some(cl);
        }
        if other.duration_ms > 0 {
            self.duration_ms = other.duration_ms;
        }
        if other.completed_at.is_some() {
            self.completed_at = other.completed_at;
        }
    }

    pub fn is_empty_metrics(&self) -> bool {
        self.model_used.is_none()
            && self.fusion_submodel.is_none()
            && self.fusion_routing_note.is_none()
            && self.credits.is_none()
            && self.input_tokens.is_none()
            && self.output_tokens.is_none()
            && self.cached_tokens.is_none()
            && self.context_used.is_none()
            && self.context_limit.is_none()
            && self.duration_ms == 0
    }
}

/// Métricas acumuladas de tokens, créditos e janela de contexto da sessão.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct SessionUsage {
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cached_tokens: Option<u64>,
    pub has_token_data: bool,
    pub total_credits: Option<f64>,
    pub context_used: Option<u64>,
    pub context_limit: Option<u64>,
    pub last_turn: Option<TurnTelemetry>,
    pub last_fusion_submodel: Option<String>,
    pub turns_completed: u32,
}

impl SessionUsage {
    /// Registra a telemetria de um turno concluído nos totais da sessão.
    pub fn record_turn(&mut self, turn: &TurnTelemetry) {
        if let Some(inp) = turn.input_tokens {
            self.total_input_tokens = self.total_input_tokens.saturating_add(inp);
            self.has_token_data = true;
        }
        if let Some(out) = turn.output_tokens {
            self.total_output_tokens = self.total_output_tokens.saturating_add(out);
            self.has_token_data = true;
        }
        if let Some(cached) = turn.cached_tokens {
            self.total_cached_tokens = Some(self.total_cached_tokens.unwrap_or(0).saturating_add(cached));
        }
        if let Some(credits) = turn.credits {
            self.total_credits = Some(self.total_credits.unwrap_or(0.0) + credits);
        }
        if let Some(used) = turn.context_used {
            self.context_used = Some(used);
        }
        if let Some(limit) = turn.context_limit {
            self.context_limit = Some(limit);
        }
        if let Some(sub) = &turn.fusion_submodel {
            self.last_fusion_submodel = Some(sub.clone());
        }
        self.last_turn = Some(turn.clone());
        self.turns_completed = self.turns_completed.saturating_add(1);
    }

    pub fn context_ratio(&self) -> Option<f32> {
        let used = self.context_used?;
        let limit = self.context_limit?;
        if limit == 0 {
            return None;
        }
        Some((used as f32 / limit as f32).clamp(0.0, 1.0))
    }
}

/// Prompt enfileirado para execução sequencial ou envio imediato via Steer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct QueuedPrompt {
    pub id: Uuid,
    pub prompt: String,
    pub attachments: Vec<FileAttachment>,
    pub created_at: DateTime<Utc>,
}

impl Default for QueuedPrompt {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            prompt: String::new(),
            attachments: Vec::new(),
            created_at: Utc::now(),
        }
    }
}

/// Informações de conta, plano e cota mensal do GitHub Copilot.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct CopilotQuotaInfo {
    pub account_login: Option<String>,
    pub plan_name: Option<String>,
    pub quota_used: Option<f64>,
    pub quota_limit: Option<f64>,
    pub quota_unit: Option<String>,
    pub percent_used: Option<f32>,
    pub reset_date: Option<String>,
    pub fusion_discount_note: Option<String>,
    pub source_note: String,
    pub fetched_at: Option<DateTime<Utc>>,
    #[serde(skip)]
    pub loading: bool,
}

impl CopilotQuotaInfo {
    pub fn ratio(&self) -> Option<f32> {
        if let Some(pct) = self.percent_used {
            return Some((pct / 100.0).clamp(0.0, 1.0));
        }
        let used = self.quota_used?;
        let limit = self.quota_limit?;
        if limit <= 0.0 {
            return None;
        }
        Some(((used / limit) as f32).clamp(0.0, 1.0))
    }
}

/// Faz o parsing defensivo de informações de plano/cota a partir de JSON ACP e/ou saída textual de `/usage`.
/// Nunca inventa números: campos ausentes permanecem `None`.
pub fn parse_copilot_quota(text: &str, json: Option<&serde_json::Value>) -> CopilotQuotaInfo {
    let mut info = CopilotQuotaInfo::default();

    if let Some(val) = json {
        let candidates: Vec<&serde_json::Value> = [
            Some(val),
            val.get("usage"),
            val.get("quota"),
            val.get("account"),
            val.get("_meta"),
        ]
        .into_iter()
        .flatten()
        .collect();

        for c in candidates {
            if info.account_login.is_none() {
                info.account_login = ["account", "login", "user", "username"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if info.plan_name.is_none() {
                info.plan_name = ["plan", "planName", "tier", "subscription"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if info.quota_used.is_none() {
                info.quota_used = ["used", "quotaUsed", "creditsUsed"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_f64()));
            }
            if info.quota_limit.is_none() {
                info.quota_limit = ["limit", "quotaLimit", "creditsLimit", "monthlyLimit"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_f64()));
            }
            if info.percent_used.is_none() {
                info.percent_used = ["percentUsed", "percent", "usagePercent"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_f64()))
                    .map(|f| f as f32);
            }
            if info.quota_unit.is_none() {
                info.quota_unit = ["unit", "quotaUnit"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if info.reset_date.is_none() {
                info.reset_date = ["resetDate", "resetsAt", "reset", "renewsAt"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if info.fusion_discount_note.is_none() {
                info.fusion_discount_note = ["fusionDiscount", "fusionNote"]
                    .iter()
                    .find_map(|k| c.get(*k).and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
        }
    }

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();

        if info.quota_unit.is_none() {
            if low.contains("aic") || low.contains("ai credit") {
                info.quota_unit = Some(String::from("AI Credits"));
            } else if low.contains("premium request") {
                info.quota_unit = Some(String::from("Premium Requests"));
            }
        }

        if low.starts_with("plan")
            || low.contains("plan:")
            || low.contains("credit")
            || low.contains("premium")
        {
            if info.percent_used.is_none() {
                if let Some(pct_idx) = trimmed.find('%') {
                    let prefix = &trimmed[..pct_idx];
                    let num_str: String = prefix
                        .chars()
                        .rev()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    if let Ok(pct) = num_str.parse::<f32>() {
                        info.percent_used = Some(pct);
                    }
                }
            }
            if info.quota_used.is_none() || info.quota_limit.is_none() {
                if let Some(slash_idx) = trimmed.find('/') {
                    let left = &trimmed[..slash_idx];
                    let right = &trimmed[slash_idx + 1..];
                    let used_s: String = left
                        .trim_end()
                        .chars()
                        .rev()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    let limit_s: String = right
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if let (Ok(u), Ok(l)) = (used_s.parse::<f64>(), limit_s.parse::<f64>()) {
                        info.quota_used = Some(u);
                        info.quota_limit = Some(l);
                    }
                }
            }
            if info.reset_date.is_none() {
                if let Some(idx) = low.find("resets ") {
                    let rest = trimmed[idx + 7..].trim().trim_end_matches([')', '.']);
                    if !rest.is_empty() {
                        info.reset_date = Some(rest.to_string());
                    }
                }
            }
        }
    }

    if info.percent_used.is_none() {
        if let (Some(u), Some(l)) = (info.quota_used, info.quota_limit) {
            if l > 0.0 {
                info.percent_used = Some(((u / l) * 100.0) as f32);
            }
        }
    }

    info
}

/// Estado individual de uma etapa do plano do agente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PlanStepStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
}

/// Etapa individual do checklist de plano ao vivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanStep {
    pub id: String,
    pub content: String,
    pub status: PlanStepStatus,
}

/// Checklist de plano estruturado recebido via ACP (`sessionUpdate: "plan"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanChecklist {
    pub steps: Vec<PlanStep>,
}

impl PlanChecklist {
    pub fn from_acp_value(val: &serde_json::Value) -> Option<Self> {
        let arr = val
            .get("entries")
            .or_else(|| val.get("steps"))
            .or_else(|| val.get("todos"))
            .and_then(|v| v.as_array())?;

        let steps: Vec<PlanStep> = arr
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                let content = item
                    .get("content")
                    .or_else(|| item.get("title"))
                    .or_else(|| item.get("text"))
                    .and_then(|v| v.as_str())?
                    .trim()
                    .to_string();
                if content.is_empty() {
                    return None;
                }
                let raw_status = item
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("pending")
                    .to_ascii_lowercase();
                let status = match raw_status.as_str() {
                    "completed" | "done" => PlanStepStatus::Completed,
                    "in_progress" | "running" | "active" => PlanStepStatus::InProgress,
                    _ => PlanStepStatus::Pending,
                };
                let id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("step-{idx}"));
                Some(PlanStep { id, content, status })
            })
            .collect();

        if steps.is_empty() {
            None
        } else {
            Some(Self { steps })
        }
    }
}

/// Pilha genérica de histórico de navegação (`←` / `→`).
#[derive(Debug, Clone)]
pub struct NavHistory<T: Clone + PartialEq> {
    entries: Vec<T>,
    cursor: Option<usize>,
}

impl<T: Clone + PartialEq> Default for NavHistory<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            cursor: None,
        }
    }
}

impl<T: Clone + PartialEq> NavHistory<T> {
    pub fn push(&mut self, target: T) {
        if self.current() == Some(&target) {
            return;
        }
        if let Some(cur) = self.cursor {
            self.entries.truncate(cur + 1);
        } else {
            self.entries.clear();
        }
        self.entries.push(target);
        self.cursor = Some(self.entries.len() - 1);
    }

    pub fn can_back(&self) -> bool {
        self.cursor.is_some_and(|c| c > 0)
    }

    pub fn can_forward(&self) -> bool {
        self.cursor
            .is_some_and(|c| c + 1 < self.entries.len())
    }

    pub fn back(&mut self) -> Option<T> {
        let c = self.cursor?;
        if c == 0 {
            return None;
        }
        self.cursor = Some(c - 1);
        self.entries.get(c - 1).cloned()
    }

    pub fn forward(&mut self) -> Option<T> {
        let c = self.cursor?;
        if c + 1 >= self.entries.len() {
            return None;
        }
        self.cursor = Some(c + 1);
        self.entries.get(c + 1).cloned()
    }

    pub fn current(&self) -> Option<&T> {
        let c = self.cursor?;
        self.entries.get(c)
    }
}

/// Estado da fila de prompts por sessão.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptQueueState {
    pub items: VecDeque<QueuedPrompt>,
    pub paused: bool,
    pub pause_reason: Option<String>,
}

impl PromptQueueState {
    pub fn enqueue(&mut self, prompt: String, attachments: Vec<FileAttachment>) -> Uuid {
        let id = Uuid::new_v4();
        self.items.push_back(QueuedPrompt {
            id,
            prompt,
            attachments,
            created_at: Utc::now(),
        });
        id
    }

    /// Despacha automaticamente o próximo item apenas se a fila não estiver pausada.
    pub fn dequeue_on_completed(&mut self) -> Option<QueuedPrompt> {
        if self.paused {
            return None;
        }
        self.items.pop_front()
    }

    /// Pausa a fila após erro ou cancelamento manual para evitar consumo indevido de créditos.
    pub fn pause_on_failure_or_cancel(&mut self, reason: impl Into<String>) {
        if !self.items.is_empty() {
            self.paused = true;
            self.pause_reason = Some(reason.into());
        }
    }

    /// Retoma a fila pausada e retorna o próximo item para execução imediata.
    pub fn resume(&mut self) -> Option<QueuedPrompt> {
        self.paused = false;
        self.pause_reason = None;
        self.items.pop_front()
    }

    pub fn take_by_id(&mut self, id: Uuid) -> Option<QueuedPrompt> {
        let pos = self.items.iter().position(|item| item.id == id)?;
        self.items.remove(pos)
    }

    pub fn remove_by_id(&mut self, id: Uuid) -> bool {
        if let Some(pos) = self.items.iter().position(|item| item.id == id) {
            self.items.remove(pos);
            if self.items.is_empty() {
                self.paused = false;
                self.pause_reason = None;
            }
            true
        } else {
            false
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Mensagem na timeline de chat.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatMessage {
    pub id: Uuid,
    pub role: MessageRole,
    pub content: String,
    pub attachments: Vec<FileAttachment>,
    pub timestamp: DateTime<Utc>,
    pub streaming: bool,
    pub model_label: Option<String>,
    pub activities: Vec<AgentActivity>,
    pub blocks: Vec<AssistantBlock>,
    pub telemetry: Option<TurnTelemetry>,
    #[serde(default)]
    pub checkpoint_id: Option<String>,
}

impl Default for ChatMessage {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            role: MessageRole::User,
            content: String::new(),
            attachments: Vec::new(),
            timestamp: Utc::now(),
            streaming: false,
            model_label: None,
            activities: Vec::new(),
            blocks: Vec::new(),
            telemetry: None,
            checkpoint_id: None,
        }
    }
}

/// Pedido de permissão que pausa a execução até resposta via `oneshot`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionRequest {
    pub id: String,
    pub session_id: Uuid,
    pub tool_name: String,
    pub title: String,
    pub target: String,
    pub command_or_diff: String,
    pub is_destructive: bool,
    pub reason: Option<String>,
}

impl Default for PermissionRequest {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            session_id: Uuid::nil(),
            tool_name: String::new(),
            title: String::new(),
            target: String::new(),
            command_or_diff: String::new(),
            is_destructive: false,
            reason: None,
        }
    }
}

/// Resposta do usuário a um `PermissionRequest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    AllowOnce,
    AllowSession,
    Reject { instruction: Option<String> },
}

/// Tipo de alteração detectada no workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChangeKind {
    Added,
    #[default]
    Modified,
    Deleted,
}

impl ChangeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
        }
    }
}

/// Origem de uma linha em um hunk de diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffLineKind {
    Context,
    Add,
    Delete,
}

/// Linha individual de um diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub content: String,
}

/// Bloco (hunk) de diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffHunk {
    pub header: String,
    pub lines: Vec<DiffLine>,
}

/// Alteração de arquivo calculada em Rust puro.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChange {
    pub rel_path: PathBuf,
    pub abs_path: PathBuf,
    pub kind: ChangeKind,
    pub additions: usize,
    pub deletions: usize,
    pub hunks: Vec<DiffHunk>,
}

/// Resumo agregado de diff para exibição na sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiffSummary {
    pub files_changed: usize,
    pub additions: usize,
    pub deletions: usize,
}

/// Tema visual da aplicação (alternável em 1 clique).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Rotina/prompt reutilizável salva em `./data/automations.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutomationItem {
    pub id: Uuid,
    pub title: String,
    pub prompt: String,
    pub project_id: Option<Uuid>,
    pub autopilot: bool,
}

impl Default for AutomationItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            title: String::from("Nova Automação"),
            prompt: String::new(),
            project_id: None,
            autopilot: false,
        }
    }
}

/// Sessão de trabalho do Copilot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub working_dir: PathBuf,
    pub is_worktree: bool,
    pub worktree_branch: Option<String>,
    pub status: SessionStatus,
    pub permission_mode: PermissionMode,
    pub agent_mode: String,
    pub selected_model_id: String,
    pub selected_effort: EffortLevel,
    pub selected_context: ContextTier,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub messages: Vec<ChatMessage>,
    pub diff_summary: DiffSummary,
    pub archived: bool,
    pub remote_session_id: Option<String>,
    pub session_allowed_tools: Vec<String>,
    pub usage: SessionUsage,
    pub plan: PlanChecklist,
    pub source_external_id: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            project_id: Uuid::nil(),
            title: String::from("Nova sessão"),
            working_dir: PathBuf::new(),
            is_worktree: false,
            worktree_branch: None,
            status: SessionStatus::Idle,
            permission_mode: PermissionMode::Manual,
            agent_mode: String::from("agent"),
            selected_model_id: String::from("auto"),
            selected_effort: EffortLevel::Standard,
            selected_context: ContextTier::Default,
            created_at: now,
            updated_at: now,
            messages: Vec::new(),
            diff_summary: DiffSummary::default(),
            archived: false,
            remote_session_id: None,
            session_allowed_tools: Vec::new(),
            usage: SessionUsage::default(),
            plan: PlanChecklist::default(),
            source_external_id: None,
        }
    }
}

/// Estado de autenticação e disponibilidade do runtime Copilot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuthState {
    Checking,
    MockMode,
    Authenticated { detail: String },
    Unauthenticated { reason: String },
    BinaryMissing { searched: Vec<PathBuf> },
}

/// Configurações gerais persistidas em `./data/settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub custom_copilot_path: Option<PathBuf>,
    pub last_model_id: String,
    pub last_effort: EffortLevel,
    pub last_context: ContextTier,
    pub theme_mode: ThemeMode,
    pub ui_scale: f32,
    pub timeline_max_width: f32,
    pub send_on_enter: bool,
    pub default_permission_mode: PermissionMode,
    pub external_editor_command: String,
    pub customizations_expanded: bool,
    pub sidebar_visible: bool,
    pub right_panel_visible: bool,
    pub sidebar_width: f32,
    pub right_panel_width: f32,
    pub blocked_command_patterns: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            custom_copilot_path: None,
            last_model_id: String::from("auto"),
            last_effort: EffortLevel::Standard,
            last_context: ContextTier::Default,
            theme_mode: ThemeMode::Dark,
            ui_scale: 1.0,
            timeline_max_width: 820.0,
            send_on_enter: false,
            default_permission_mode: PermissionMode::Manual,
            external_editor_command: String::new(),
            customizations_expanded: true,
            sidebar_visible: true,
            right_panel_visible: true,
            sidebar_width: 280.0,
            right_panel_width: 440.0,
            blocked_command_patterns: vec![
                String::from("rm -rf /"),
                String::from("rm -rf ~"),
                String::from("del /s /q c:\\"),
                String::from("format "),
                String::from("git push --force"),
                String::from("git push -f"),
                String::from("shutdown "),
                String::from("reboot"),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_usage_accumulates_tokens_credits_and_context() {
        let mut usage = SessionUsage::default();
        assert_eq!(usage.context_ratio(), None);

        let t1 = TurnTelemetry {
            model_used: Some(String::from("Copilot Fusion")),
            fusion_submodel: Some(String::from("GPT-6.1 Sol")),
            fusion_routing_note: Some(String::from("Copilot Fusion selected GPT-6.1 Sol")),
            credits: Some(0.35),
            input_tokens: Some(1200),
            output_tokens: Some(300),
            cached_tokens: Some(400),
            context_used: Some(32_000),
            context_limit: Some(128_000),
            duration_ms: 850,
            completed_at: Some(Utc::now()),
        };
        usage.record_turn(&t1);

        assert!(usage.has_token_data);
        assert_eq!(usage.total_input_tokens, 1200);
        assert_eq!(usage.total_output_tokens, 300);
        assert_eq!(usage.total_cached_tokens, Some(400));
        assert!((usage.total_credits.unwrap_or_default() - 0.35).abs() < 1e-6);
        assert_eq!(usage.last_fusion_submodel.as_deref(), Some("GPT-6.1 Sol"));
        assert!((usage.context_ratio().unwrap_or_default() - 0.25).abs() < 1e-6);

        // Segundo turno sem créditos (não deve zerar créditos nem apagar último sub-modelo)
        let t2 = TurnTelemetry {
            model_used: Some(String::from("GPT-6 Luna")),
            fusion_submodel: None,
            fusion_routing_note: None,
            credits: None,
            input_tokens: Some(800),
            output_tokens: Some(150),
            cached_tokens: None,
            context_used: Some(64_000),
            context_limit: Some(128_000),
            duration_ms: 420,
            completed_at: Some(Utc::now()),
        };
        usage.record_turn(&t2);

        assert_eq!(usage.turns_completed, 2);
        assert_eq!(usage.total_input_tokens, 2000);
        assert_eq!(usage.total_output_tokens, 450);
        assert!((usage.total_credits.unwrap_or_default() - 0.35).abs() < 1e-6);
        assert_eq!(usage.last_fusion_submodel.as_deref(), Some("GPT-6.1 Sol"));
        assert!((usage.context_ratio().unwrap_or_default() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn prompt_queue_auto_dispatches_on_completed_and_pauses_on_error_or_cancel() {
        let mut queue = PromptQueueState::default();
        let id1 = queue.enqueue(String::from("Primeiro"), vec![]);
        let id2 = queue.enqueue(String::from("Segundo"), vec![]);
        let id3 = queue.enqueue(String::from("Terceiro"), vec![]);
        assert_eq!(queue.items.len(), 3);

        // Auto-despacho normal após Completed
        let next = queue.dequeue_on_completed().expect("first item");
        assert_eq!(next.id, id1);
        assert_eq!(queue.items.len(), 2);

        // Pausa após erro ou cancelamento manual
        queue.pause_on_failure_or_cancel("Pausada após erro");
        assert!(queue.paused);
        assert!(queue.dequeue_on_completed().is_none());
        assert_eq!(queue.items.len(), 2);

        // Retomar fila libera o próximo item
        let resumed = queue.resume().expect("resumed");
        assert_eq!(resumed.id, id2);
        assert!(!queue.paused);
        assert!(queue.pause_reason.is_none());

        // take_by_id / remove_by_id
        assert!(queue.take_by_id(id3).is_some());
        assert!(queue.is_empty());
        assert!(!queue.remove_by_id(id3));
    }

    #[test]
    fn nav_history_push_back_forward_and_truncates_future() {
        let mut nav = NavHistory::default();
        assert!(!nav.can_back());
        assert!(!nav.can_forward());

        nav.push("A");
        nav.push("A"); // duplicata consecutiva ignorada
        nav.push("B");
        nav.push("C");
        assert_eq!(nav.current(), Some(&"C"));
        assert!(nav.can_back());
        assert!(!nav.can_forward());

        assert_eq!(nav.back(), Some("B"));
        assert_eq!(nav.back(), Some("A"));
        assert_eq!(nav.back(), None);
        assert!(nav.can_forward());

        assert_eq!(nav.forward(), Some("B"));
        // Navegar para D após voltar deve truncar C
        nav.push("D");
        assert_eq!(nav.current(), Some(&"D"));
        assert!(!nav.can_forward());
        assert_eq!(nav.back(), Some("B"));
    }

    #[test]
    fn plan_checklist_parses_acp_entries_and_statuses() {
        let val = serde_json::json!({
            "sessionUpdate": "plan",
            "entries": [
                { "id": "1", "content": "Analisar código", "status": "completed" },
                { "id": "2", "content": "Editar módulo", "status": "in_progress" },
                { "id": "3", "content": "Rodar cargo test", "status": "pending" }
            ]
        });
        let plan = PlanChecklist::from_acp_value(&val).expect("plan");
        assert_eq!(plan.steps.len(), 3);
        assert_eq!(plan.steps[0].status, PlanStepStatus::Completed);
        assert_eq!(plan.steps[1].status, PlanStepStatus::InProgress);
        assert_eq!(plan.steps[2].status, PlanStepStatus::Pending);
    }

    #[test]
    fn copilot_quota_parser_extracts_fields_and_falls_back_cleanly() {
        let text = "Current session: 1.2 AIC\nPlan: 28% used (140 / 500 AIC), resets Jan 1 2027";
        let q = parse_copilot_quota(text, None);
        assert_eq!(q.quota_unit.as_deref(), Some("AI Credits"));
        assert!((q.percent_used.unwrap_or_default() - 28.0).abs() < 1e-4);
        assert!((q.quota_used.unwrap_or_default() - 140.0).abs() < 1e-4);
        assert!((q.quota_limit.unwrap_or_default() - 500.0).abs() < 1e-4);
        assert_eq!(q.reset_date.as_deref(), Some("Jan 1 2027"));
        assert!(q.plan_name.is_none());

        let empty = parse_copilot_quota("sem dados de cota", None);
        assert!(empty.quota_used.is_none());
        assert!(empty.quota_limit.is_none());
        assert!(empty.percent_used.is_none());

        let fractional = parse_copilot_quota("Premium requests: 0.33 / 300.00", None);
        assert!((fractional.quota_used.unwrap_or_default() - 0.33).abs() < 1e-6);
        assert!((fractional.quota_limit.unwrap_or_default() - 300.0).abs() < 1e-6);
        assert!((fractional.percent_used.unwrap_or_default() - 0.11).abs() < 1e-4);
    }
}
