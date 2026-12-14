use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::sync::{mpsc, oneshot, Mutex, RwLock};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    evaluate_auto_permission, is_destructive_command, AgentEvent, BackendError, CopilotBackend,
    LoginEvent, LoginMode, PromptRequest,
};
use crate::core::diagnostics::{DiagnosticsHub, RpcDirection};
use crate::core::models::{
    parse_copilot_quota, ActivityKind, ActivityStatus, ApprovalStatus, AuthState, CatalogState,
    ContextTier, CopilotQuotaInfo, EffortLevel, ModelSpec, PermissionDecision, PermissionRequest,
    PlanChecklist, SlashCommandSpec, TurnTelemetry,
};
use crate::core::paths::AppPaths;

type PendingResponses = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>>;

/// Cliente ACP real do GitHub Copilot CLI (`copilot --acp` sobre stdio NDJSON).
pub struct RealCopilotBackend {
    pub paths: AppPaths,
    pub custom_binary: Arc<RwLock<Option<PathBuf>>>,
    pub debug_rpc: bool,
    pub diagnostics: Arc<DiagnosticsHub>,
}

impl RealCopilotBackend {
    pub fn new(
        paths: AppPaths,
        custom_binary: Option<PathBuf>,
        debug_rpc: bool,
        diagnostics: Arc<DiagnosticsHub>,
    ) -> Self {
        Self {
            paths,
            custom_binary: Arc::new(RwLock::new(custom_binary)),
            debug_rpc,
            diagnostics,
        }
    }

    async fn resolve_binary(&self) -> std::result::Result<PathBuf, Vec<PathBuf>> {
        let custom = self.custom_binary.read().await.clone();
        self.paths
            .resolve_copilot_binary(custom.as_deref())
            .map(|r| r.path)
    }

    fn configure_portable_env(&self, cmd: &mut Command) {
        cmd.env("COPILOT_HOME", &self.paths.copilot_home_dir)
            .env("COPILOT_CACHE_HOME", &self.paths.copilot_cache_dir)
            .env("COPILOT_AUTO_UPDATE", "false");
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
    }

    fn spawn_acp_process(
        &self,
        binary: &Path,
        cwd: &Path,
        session_id: Option<Uuid>,
        context_tier: Option<ContextTier>,
        custom_agent: Option<&str>,
    ) -> Result<AcpProcess, BackendError> {
        let mut cmd = Command::new(binary);
        cmd.current_dir(cwd)
            .arg("--acp")
            .arg("--no-auto-update")
            .arg("--log-dir")
            .arg(&self.paths.copilot_logs_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if context_tier == Some(ContextTier::LongContext) {
            cmd.arg("--context").arg("long_context");
        }
        if let Some(agent_name) = custom_agent {
            let trimmed = agent_name.trim();
            if !trimmed.is_empty()
                && !trimmed.eq_ignore_ascii_case("agent")
                && !trimmed.eq_ignore_ascii_case("plan")
                && !trimmed.eq_ignore_ascii_case("autopilot")
            {
                cmd.arg("--agent").arg(trimmed);
            }
        }
        self.configure_portable_env(&mut cmd);

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| BackendError::Protocol(String::from("stdin indisponível")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| BackendError::Protocol(String::from("stdout indisponível")))?;
        let stderr = child.stderr.take();

        Ok(AcpProcess::from_streams(
            Some(child),
            stdin,
            stdout,
            stderr,
            Arc::clone(&self.diagnostics),
            session_id,
            self.debug_rpc,
        ))
    }
}

#[async_trait]
impl CopilotBackend for RealCopilotBackend {
    async fn check_auth_and_discover(&self) -> (AuthState, CatalogState) {
        let binary = match self.resolve_binary().await {
            Ok(b) => b,
            Err(searched) => {
                self.diagnostics
                    .log_error(None, "Binário do GitHub Copilot CLI não encontrado");
                return (AuthState::BinaryMissing { searched }, CatalogState::default());
            }
        };

        let cwd = self.paths.exe_dir.clone();
        let proc = match self.spawn_acp_process(&binary, &cwd, None, None, None) {
            Ok(p) => p,
            Err(err) => {
                self.diagnostics
                    .log_error(None, format!("Falha ao iniciar Copilot CLI: {err}"));
                return (
                    AuthState::Unauthenticated {
                        reason: format!("Falha ao iniciar Copilot CLI: {err}"),
                    },
                    CatalogState::default(),
                );
            }
        };

        if let Err(err) = proc.initialize().await {
            self.diagnostics
                .log_error(None, format!("Falha no handshake ACP: {err}"));
            return (
                AuthState::Unauthenticated {
                    reason: format!("Falha no handshake ACP: {err}"),
                },
                CatalogState::default(),
            );
        }

        match proc.new_session(&cwd).await {
            Ok(res) => {
                let mut catalog = parse_catalog_from_session_result(&res);
                let _ = tokio::time::timeout(
                    Duration::from_millis(350),
                    proc.drain_initial_updates(&mut catalog),
                )
                .await;

                if catalog.models.is_empty() {
                    // Em versões do CLI (ex.: 1.0.105) onde `session/new` omite `model` em `configOptions`,
                    // verificamos autenticação real executando `/usage` na mesma sessão ACP.
                    let auth_ok = match res.get("sessionId").and_then(Value::as_str) {
                        Some(rsid) => {
                            match tokio::time::timeout(
                                Duration::from_secs(5),
                                probe_acp_usage(&proc, rsid),
                            )
                            .await
                            {
                                Ok(Ok((text, _))) => !looks_like_unauthenticated(&text),
                                Ok(Err(err_msg)) => {
                                    self.diagnostics.log_warn(
                                        None,
                                        format!("Probe /usage falhou em auth: {err_msg}"),
                                    );
                                    false
                                }
                                Err(_) => self.has_logged_in_user_in_config().await,
                            }
                        }
                        None => false,
                    };

                    if auth_ok {
                        catalog.models = fallback_models_when_acp_omits_list();
                        if catalog.model_config_id.is_none() {
                            catalog.model_config_id = Some(String::from("model"));
                        }
                        if catalog.fusion_tier_config_id.is_none() {
                            catalog.fusion_tier_config_id = Some(String::from("fusionTier"));
                        }
                        self.diagnostics.log_general(
                            None,
                            "Copilot autenticado (catálogo fallback Copilot Fusion via /usage)",
                        );
                        (
                            AuthState::Authenticated {
                                detail: format!("Copilot Fusion ({})", binary.display()),
                            },
                            catalog,
                        )
                    } else {
                        self.diagnostics.log_warn(
                            None,
                            "Catálogo de modelos vazio e /usage sem sessão autenticada",
                        );
                        (
                            AuthState::Unauthenticated {
                                reason: String::from(
                                    "Nenhum modelo disponível. Faça login na sua conta GitHub Copilot.",
                                ),
                            },
                            catalog,
                        )
                    }
                } else {
                    self.diagnostics.log_general(
                        None,
                        format!("Copilot autenticado: {} modelos carregados", catalog.models.len()),
                    );
                    (
                        AuthState::Authenticated {
                            detail: format!(
                                "{} modelos disponíveis ({})",
                                catalog.models.len(),
                                binary.display()
                            ),
                        },
                        catalog,
                    )
                }
            }
            Err(err) => {
                let stderr = proc.last_stderr().await;
                let detail = if stderr.is_empty() {
                    err.to_string()
                } else {
                    format!("{err} — {stderr}")
                };
                self.diagnostics
                    .log_warn(None, format!("session/new falhou (auth): {detail}"));
                (
                    AuthState::Unauthenticated { reason: detail },
                    CatalogState::default(),
                )
            }
        }
    }

    async fn send_prompt(
        &self,
        req: PromptRequest,
        tx: mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
    ) -> Result<(), BackendError> {
        let binary = self
            .resolve_binary()
            .await
            .map_err(|_| BackendError::BinaryMissing)?;

        let proc = self.spawn_acp_process(
            &binary,
            &req.working_dir,
            Some(req.session_id),
            Some(req.context_tier),
            Some(&req.agent_mode),
        )?;
        let sync_tier_fallback = {
            let paths = self.paths.clone();
            let bin = binary.clone();
            let eff = req.effort;
            move || async move {
                let mut cmd = Command::new(&bin);
                cmd.args(["config", "fusionTier", eff.as_fusion_tier()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .kill_on_drop(true)
                    .env("COPILOT_HOME", &paths.copilot_home_dir)
                    .env("COPILOT_CACHE_HOME", &paths.copilot_cache_dir)
                    .env("COPILOT_AUTO_UPDATE", "false");
                #[cfg(windows)]
                cmd.creation_flags(0x0800_0000);
                let _ = cmd.status().await;
            }
        };

        execute_acp_prompt(&proc, req, tx, cancel, Some(sync_tier_fallback())).await
    }

    async fn start_login(
        &self,
        mode: LoginMode,
        tx: mpsc::UnboundedSender<LoginEvent>,
        cancel: CancellationToken,
    ) -> Result<(), BackendError> {
        let binary = self
            .resolve_binary()
            .await
            .map_err(|_| BackendError::BinaryMissing)?;

        let mut cmd = Command::new(&binary);
        cmd.arg("login")
            .arg(match mode {
                LoginMode::DeviceCode => "--device-code",
                LoginMode::WebFlow => "--web-flow",
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        self.configure_portable_env(&mut cmd);

        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let tx_out = tx.clone();
        let out_task = tokio::spawn(async move {
            if let Some(out) = stdout {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    emit_login_line(&line, &tx_out);
                }
            }
        });

        let tx_err = tx.clone();
        let err_task = tokio::spawn(async move {
            if let Some(err) = stderr {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    emit_login_line(&line, &tx_err);
                }
            }
        });

        let status = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                let _ = tx.send(LoginEvent::Failed(String::from("Login cancelado")));
                return Err(BackendError::Cancelled);
            }
            res = child.wait() => res?,
        };

        let _ = tokio::join!(out_task, err_task);
        if status.success() {
            let _ = tx.send(LoginEvent::Completed);
            Ok(())
        } else {
            let msg = format!("copilot login encerrou com status {status}");
            let _ = tx.send(LoginEvent::Failed(msg.clone()));
            Err(BackendError::Unauthenticated(msg))
        }
    }

    async fn fetch_quota_info(&self) -> CopilotQuotaInfo {
        let mut info = CopilotQuotaInfo {
            source_note: String::from("Copilot CLI / ACP"),
            ..Default::default()
        };

        // 1. Leitura não-secreta do $COPILOT_HOME (apenas login e fusionTier)
        let cfg_path = self.paths.copilot_home_dir.join("config.json");
        if let Ok(raw) = tokio::fs::read_to_string(&cfg_path).await {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let login = val
                    .get("last_logged_in_user")
                    .and_then(|u| u.get("login"))
                    .and_then(Value::as_str)
                    .or_else(|| {
                        val.get("logged_in_users")
                            .and_then(Value::as_array)
                            .and_then(|arr| arr.first())
                            .and_then(|u| u.get("login"))
                            .and_then(Value::as_str)
                    });
                if let Some(l) = login {
                    if !l.trim().is_empty() {
                        info.account_login = Some(l.trim().to_string());
                    }
                }
            }
        }

        let settings_path = self.paths.copilot_home_dir.join("settings.json");
        if let Ok(raw) = tokio::fs::read_to_string(&settings_path).await {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(tier) = val.get("fusionTier").and_then(Value::as_str) {
                    info.fusion_discount_note = Some(format!("Copilot Fusion tier: {tier}"));
                }
            }
        }

        // 2. Consulta assíncrona via ACP (/usage) com timeout rígido de 8s
        let Ok(binary) = self.resolve_binary().await else {
            info.source_note = String::from("Sidecar não encontrado");
            info.fetched_at = Some(Utc::now());
            return info;
        };

        let cwd = self.paths.exe_dir.clone();
        let Ok(proc) = self.spawn_acp_process(&binary, &cwd, None, None, None) else {
            info.fetched_at = Some(Utc::now());
            return info;
        };

        let probe = tokio::time::timeout(Duration::from_secs(8), async {
            if proc.initialize().await.is_err() {
                return Err(String::from("initialize failed"));
            }
            let Ok(sess) = proc.new_session(&cwd).await else {
                return Err(String::from("new_session failed"));
            };
            let Some(rsid) = sess.get("sessionId").and_then(Value::as_str) else {
                return Err(String::from("missing sessionId"));
            };
            probe_acp_usage(&proc, rsid).await
        })
        .await;

        if let Ok(Ok((text_buf, prompt_val))) = probe {
            let parsed = parse_copilot_quota(&text_buf, prompt_val.as_ref());
            let snippet: String = text_buf.chars().take(400).collect();
            self.diagnostics.log_general(
                None,
                format!("Quota probe (/usage): '{snippet}'"),
            );
            if parsed.account_login.is_some() {
                info.account_login = parsed.account_login;
            }
            if parsed.plan_name.is_some() {
                info.plan_name = parsed.plan_name;
            }
            if parsed.quota_used.is_some() {
                info.quota_used = parsed.quota_used;
            }
            if parsed.quota_limit.is_some() {
                info.quota_limit = parsed.quota_limit;
            }
            if parsed.quota_unit.is_some() {
                info.quota_unit = parsed.quota_unit;
            }
            if parsed.percent_used.is_some() {
                info.percent_used = parsed.percent_used;
            }
            if parsed.reset_date.is_some() {
                info.reset_date = parsed.reset_date;
            }
            if parsed.fusion_discount_note.is_some() {
                info.fusion_discount_note = parsed.fusion_discount_note;
            }
        } else {
            self.diagnostics
                .log_warn(None, "Quota probe (/usage) atingiu timeout de 8s");
        }

        info.fetched_at = Some(Utc::now());
        info
    }
}

fn extract_chunk_text(msg: &ServerIncoming) -> Option<String> {
    if msg.method != "session/update" {
        return None;
    }
    let update = msg.params.get("update")?;
    if update.get("sessionUpdate").and_then(Value::as_str) != Some("agent_message_chunk") {
        return None;
    }
    update
        .get("content")
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .map(ToString::to_string)
}

async fn execute_acp_prompt<F>(
    proc: &AcpProcess,
    req: PromptRequest,
    tx: mpsc::UnboundedSender<AgentEvent>,
    cancel: CancellationToken,
    fusion_cli_fallback: Option<F>,
) -> Result<(), BackendError>
where
    F: std::future::Future<Output = ()>,
{
    let _ = tx.send(AgentEvent::StatusSummary {
        session_id: req.session_id,
        summary: String::from("Iniciando conexão com GitHub Copilot CLI..."),
    });
    proc.initialize().await?;

    let _ = tx.send(AgentEvent::StatusSummary {
        session_id: req.session_id,
        summary: String::from("Abrindo sessão no Copilot (pode levar alguns segundos)..."),
    });

    let (sess_val, remote_session_id) = if let Some(remote_id) = &req.remote_session_id {
        match proc.load_session(remote_id, &req.working_dir).await {
            Ok(v) => {
                let sid = v
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| remote_id.clone());
                (v, sid)
            }
            Err(_) => {
                let v = proc.new_session(&req.working_dir).await?;
                let sid = v
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        BackendError::Protocol(String::from("sessionId ausente na resposta"))
                    })?
                    .to_string();
                (v, sid)
            }
        }
    } else {
        let v = proc.new_session(&req.working_dir).await?;
        let sid = v
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| BackendError::Protocol(String::from("sessionId ausente na resposta")))?
            .to_string();
        (v, sid)
    };

    let _ = tx.send(AgentEvent::RemoteSessionBound {
        session_id: req.session_id,
        remote_session_id: remote_session_id.clone(),
    });

    let mut catalog = parse_catalog_from_session_result(&sess_val);
    if !catalog.models.is_empty() {
        let _ = tx.send(AgentEvent::CatalogUpdated(catalog.clone()));
    }

    let model_cfg_id = catalog
        .model_config_id
        .clone()
        .unwrap_or_else(|| String::from("model"));
    let _ = proc
        .set_config_option(&remote_session_id, &model_cfg_id, &req.model_id)
        .await;

    let is_fusion = req.model_id == "auto"
        || req.model_id.eq_ignore_ascii_case("fusion")
        || catalog
            .find_model(&req.model_id)
            .is_some_and(|m| m.is_fusion);
    if is_fusion {
        if let Some(fusion_cfg) = &catalog.fusion_tier_config_id {
            let _ = proc
                .set_config_option(&remote_session_id, fusion_cfg, req.effort.as_fusion_tier())
                .await;
        } else if let Some(fb) = fusion_cli_fallback {
            fb.await;
        }
    } else if let Some(effort_cfg) = &catalog.effort_config_id {
        let _ = proc
            .set_config_option(&remote_session_id, effort_cfg, req.effort.as_cli_value())
            .await;
    }

    if let Some(ctx_cfg) = &catalog.context_tier_config_id {
        let _ = proc
            .set_config_option(&remote_session_id, ctx_cfg, req.context_tier.as_cli_value())
            .await;
    }

    let mode_trimmed = req.agent_mode.trim();
    let is_custom_agent = !mode_trimmed.is_empty()
        && !mode_trimmed.eq_ignore_ascii_case("agent")
        && !mode_trimmed.eq_ignore_ascii_case("plan")
        && !mode_trimmed.eq_ignore_ascii_case("autopilot");

    let mode_uri = if mode_trimmed.eq_ignore_ascii_case("plan") {
        "https://agentclientprotocol.com/protocol/session-modes#plan"
    } else if mode_trimmed.eq_ignore_ascii_case("autopilot") {
        "https://agentclientprotocol.com/protocol/session-modes#autopilot"
    } else {
        "https://agentclientprotocol.com/protocol/session-modes#agent"
    };
    let _ = proc
        .set_config_option(&remote_session_id, "mode", mode_uri)
        .await;

    if let Some(agent_cfg) = &catalog.agent_config_id {
        let target_agent = if is_custom_agent { mode_trimmed } else { "" };
        let _ = proc
            .set_config_option(&remote_session_id, agent_cfg, target_agent)
            .await;
    }

    let _ = proc
        .set_config_option(&remote_session_id, "allow_all", "off")
        .await;

    let mut prompt_blocks = vec![json!({
        "type": "text",
        "text": req.prompt
    })];
    for att in &req.attachments {
        let content = if let Some(inline) = &att.inline_content {
            inline.clone()
        } else {
            tokio::fs::read_to_string(&att.abs_path)
                .await
                .unwrap_or_default()
        };
        let uri = path_to_file_uri(&att.abs_path);
        prompt_blocks.push(json!({
            "type": "resource",
            "resource": {
                "uri": uri,
                "mimeType": "text/plain",
                "text": content
            }
        }));
    }

    let _ = tx.send(AgentEvent::StatusSummary {
        session_id: req.session_id,
        summary: String::from("Aguardando resposta do GitHub Copilot..."),
    });

    // Descarta notificações de replay histórico emitidas por session/load antes do novo turno
    if let Ok(mut rx_guard) = proc.server_rx.try_lock() {
        while rx_guard.try_recv().is_ok() {}
    }

    let prompt_req_id = proc.next_id.fetch_add(1, Ordering::Relaxed);
    let (prompt_tx, mut prompt_rx) = oneshot::channel::<Result<Value, String>>();
    {
        proc.pending
            .lock()
            .await
            .insert(prompt_req_id.to_string(), prompt_tx);
    }
    proc.send_json(&json!({
        "jsonrpc": "2.0",
        "id": prompt_req_id,
        "method": "session/prompt",
        "params": {
            "sessionId": remote_session_id,
            "prompt": prompt_blocks
        }
    }))?;

    let mut allowed_tools = req.session_allowed_tools.clone();
    let mut server_rx = proc.server_rx.lock().await;
    let mut foreground_idle_at: Option<Instant> = None;
    let turn_started = Instant::now();
    let mut turn_telemetry = TurnTelemetry::default();

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                proc.diagnostics.log_state(Some(req.session_id), "Working -> Cancelled (session/cancel)");
                let _ = proc.send_json(&json!({
                    "jsonrpc": "2.0",
                    "method": "session/cancel",
                    "params": { "sessionId": remote_session_id }
                }));
                let _ = tx.send(AgentEvent::Cancelled { session_id: req.session_id });
                return Err(BackendError::Cancelled);
            }
            res = &mut prompt_rx => {
                // Drena notificações já enfileiradas no mesmo burst antes de encerrar o turno
                tokio::task::yield_now().await;
                while let Ok(msg) = server_rx.try_recv() {
                    let _ = handle_server_incoming(
                        proc,
                        msg,
                        req.session_id,
                        req.permission_mode,
                        &mut allowed_tools,
                        &req.blocked_patterns,
                        &mut catalog,
                        &tx,
                        &cancel,
                        &mut foreground_idle_at,
                        &mut turn_telemetry,
                    ).await;
                }
                match res {
                    Ok(Ok(val)) => {
                        let stop_reason = val
                            .get("stopReason")
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        let sr_label = stop_reason.as_deref().unwrap_or("none");
                        proc.diagnostics.log_state(
                            Some(req.session_id),
                            format!("session/prompt retornou (stopReason={sr_label})"),
                        );
                        if let Some(parsed) = extract_telemetry_from_value(
                            &val,
                            &proc.diagnostics,
                            req.session_id,
                            "session/prompt",
                        ) {
                            turn_telemetry.merge_from(&parsed);
                        } else if val.get("usage").is_some() || val.get("_meta").is_some() {
                            log_raw_telemetry_blob(&proc.diagnostics, req.session_id, "session/prompt", &val);
                        }
                        turn_telemetry.duration_ms = turn_started.elapsed().as_millis() as u64;
                        turn_telemetry.completed_at = Some(Utc::now());

                        if stop_reason.as_deref() == Some("cancelled") {
                            let _ = tx.send(AgentEvent::Cancelled { session_id: req.session_id });
                        } else {
                            let _ = tx.send(AgentEvent::Completed {
                                session_id: req.session_id,
                                stop_reason,
                                telemetry: Some(turn_telemetry),
                            });
                        }
                        return Ok(());
                    }
                    Ok(Err(msg)) => {
                        proc.diagnostics.log_error(
                            Some(req.session_id),
                            format!("Erro em session/prompt: {msg}"),
                        );
                        let _ = tx.send(AgentEvent::Error {
                            session_id: req.session_id,
                            message: msg.clone(),
                        });
                        return Err(BackendError::Protocol(msg));
                    }
                    Err(_) => {
                        let stderr = proc.last_stderr().await;
                        proc.diagnostics.log_error(
                            Some(req.session_id),
                            format!("Processo ACP encerrou durante prompt: {stderr}"),
                        );
                        return Err(BackendError::ProcessExited(stderr));
                    }
                }
            }
            _ = async {
                if let Some(idle_at) = foreground_idle_at {
                    tokio::time::sleep_until(idle_at + Duration::from_millis(400)).await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                proc.diagnostics.log_state(
                    Some(req.session_id),
                    "Foreground assistant.idle concluído (trabalho em background anexado) -> Completed",
                );
                turn_telemetry.duration_ms = turn_started.elapsed().as_millis() as u64;
                turn_telemetry.completed_at = Some(Utc::now());
                let _ = tx.send(AgentEvent::Completed {
                    session_id: req.session_id,
                    stop_reason: Some(String::from("assistant_idle")),
                    telemetry: Some(turn_telemetry),
                });
                return Ok(());
            }
            incoming = server_rx.recv() => {
                let Some(msg) = incoming else {
                    let stderr = proc.last_stderr().await;
                    proc.diagnostics.log_error(
                        Some(req.session_id),
                        format!("Canal server_rx fechado: {stderr}"),
                    );
                    return Err(BackendError::ProcessExited(stderr));
                };
                if let Some(turn_done_reason) = handle_server_incoming(
                    proc,
                    msg,
                    req.session_id,
                    req.permission_mode,
                    &mut allowed_tools,
                    &req.blocked_patterns,
                    &mut catalog,
                    &tx,
                    &cancel,
                    &mut foreground_idle_at,
                    &mut turn_telemetry,
                ).await? {
                    turn_telemetry.duration_ms = turn_started.elapsed().as_millis() as u64;
                    turn_telemetry.completed_at = Some(Utc::now());
                    let _ = tx.send(AgentEvent::Completed {
                        session_id: req.session_id,
                        stop_reason: Some(turn_done_reason),
                        telemetry: Some(turn_telemetry),
                    });
                    return Ok(());
                }
            }
        }
    }
}

struct ServerIncoming {
    id: Option<Value>,
    method: String,
    params: Value,
}

struct AcpProcess {
    _child: Option<Child>,
    next_id: AtomicU64,
    writer_tx: mpsc::UnboundedSender<String>,
    pending: PendingResponses,
    server_rx: Mutex<mpsc::UnboundedReceiver<ServerIncoming>>,
    stderr_tail: Arc<Mutex<Vec<String>>>,
    diagnostics: Arc<DiagnosticsHub>,
    session_id: Option<Uuid>,
}

impl AcpProcess {
    fn from_streams<W, R>(
        child: Option<Child>,
        mut stdin: W,
        stdout: R,
        stderr: Option<ChildStderr>,
        diagnostics: Arc<DiagnosticsHub>,
        session_id: Option<Uuid>,
        debug_rpc: bool,
    ) -> Self
    where
        W: AsyncWrite + Unpin + Send + 'static,
        R: AsyncRead + Unpin + Send + 'static,
    {
        let (writer_tx, mut writer_rx) = mpsc::unbounded_channel::<String>();
        let pending: PendingResponses = Arc::new(Mutex::new(HashMap::new()));
        let (server_req_tx, server_req_rx) = mpsc::unbounded_channel::<ServerIncoming>();
        let stderr_tail = Arc::new(Mutex::new(Vec::<String>::new()));

        // Task 1: Writer
        let diag_writer = Arc::clone(&diagnostics);
        tokio::spawn(async move {
            while let Some(line) = writer_rx.recv().await {
                diag_writer.log_rpc(RpcDirection::Tx, session_id, &line);
                if debug_rpc {
                    tracing::debug!(target: "acp_rpc", "-> {line}");
                }
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if stdin.write_all(b"\n").await.is_err() {
                    break;
                }
                if stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        // Task 2: Stdout Reader (independente, nunca bloqueia em prompt_rx)
        let pending_reader = Arc::clone(&pending);
        let diag_reader = Arc::clone(&diagnostics);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                diag_reader.log_rpc(RpcDirection::Rx, session_id, trimmed);
                if debug_rpc {
                    tracing::debug!(target: "acp_rpc", "<- {trimmed}");
                }
                let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                    diag_reader.log_warn(
                        session_id,
                        format!("Linha não-JSON recebida do ACP: {trimmed}"),
                    );
                    continue;
                };

                if val.get("method").is_none() {
                    if let Some(id_key) = id_to_key(val.get("id")) {
                        let tx = { pending_reader.lock().await.remove(&id_key) };
                        if let Some(tx) = tx {
                            if let Some(err) = val.get("error") {
                                let msg = err
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Erro JSON-RPC desconhecido")
                                    .to_string();
                                let _ = tx.send(Err(msg));
                            } else {
                                let _ = tx.send(Ok(val.get("result").cloned().unwrap_or(Value::Null)));
                            }
                        } else {
                            diag_reader.log_warn(
                                session_id,
                                format!("Resposta JSON-RPC com id não reconhecido: {id_key}"),
                            );
                        }
                        continue;
                    }
                    diag_reader.log_warn(
                        session_id,
                        format!("Frame JSON-RPC sem method e sem id válido: {trimmed}"),
                    );
                    continue;
                }

                if let Some(method) = val.get("method").and_then(Value::as_str) {
                    let id = val.get("id").cloned();
                    let params = val.get("params").cloned().unwrap_or(Value::Null);
                    let _ = server_req_tx.send(ServerIncoming {
                        id,
                        method: method.to_string(),
                        params,
                    });
                }
            }
        });

        // Task 3: Stderr Drainer
        let stderr_clone = Arc::clone(&stderr_tail);
        let diag_err = Arc::clone(&diagnostics);
        tokio::spawn(async move {
            if let Some(stderr) = stderr {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    diag_err.log_rpc(RpcDirection::Stderr, session_id, &line);
                    tracing::debug!(target: "acp_stderr", "{line}");
                    let mut guard = stderr_clone.lock().await;
                    guard.push(line);
                    if guard.len() > 50 {
                        guard.remove(0);
                    }
                }
            }
        });

        Self {
            _child: child,
            next_id: AtomicU64::new(1),
            writer_tx,
            pending,
            server_rx: Mutex::new(server_req_rx),
            stderr_tail,
            diagnostics,
            session_id,
        }
    }

    fn send_json(&self, val: &Value) -> Result<(), BackendError> {
        let s = serde_json::to_string(val).map_err(|e| BackendError::Protocol(e.to_string()))?;
        self.writer_tx
            .send(s)
            .map_err(|_| BackendError::ProcessExited(String::from("Writer encerrado")))
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value, BackendError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            self.pending.lock().await.insert(id.to_string(), tx);
        }
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))?;
        match tokio::time::timeout(Duration::from_secs(20), rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(msg))) => Err(BackendError::Protocol(msg)),
            Ok(Err(_)) => Err(BackendError::ProcessExited(self.last_stderr().await)),
            Err(_) => {
                self.diagnostics.log_warn(
                    self.session_id,
                    format!("Timeout aguardando resposta RPC de {method} (id={id})"),
                );
                Err(BackendError::Protocol(format!("Timeout em {method}")))
            }
        }
    }

    async fn initialize(&self) -> Result<Value, BackendError> {
        let res = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientInfo": { "name": "UgaWindow", "version": env!("CARGO_PKG_VERSION") },
                    "clientCapabilities": {
                        "_meta": {
                            "github.com/copilot": {
                                "interactive": true,
                                "events": [
                                    "assistant.turn_start",
                                    "assistant.idle",
                                    "session.idle",
                                    "session.usage_checkpoint",
                                    "assistant.turn_end"
                                ]
                            }
                        }
                    }
                }),
            )
            .await?;

        if let Some(ver) = res
            .get("agentInfo")
            .and_then(|a| a.get("version"))
            .and_then(Value::as_str)
        {
            self.diagnostics.set_copilot_version(ver);
        }
        Ok(res)
    }

    async fn new_session(&self, cwd: &Path) -> Result<Value, BackendError> {
        self.request(
            "session/new",
            json!({
                "cwd": cwd.to_string_lossy(),
                "mcpServers": []
            }),
        )
        .await
    }

    async fn load_session(&self, session_id: &str, cwd: &Path) -> Result<Value, BackendError> {
        self.request(
            "session/load",
            json!({
                "sessionId": session_id,
                "cwd": cwd.to_string_lossy(),
                "mcpServers": []
            }),
        )
        .await
    }

    async fn set_config_option(
        &self,
        session_id: &str,
        config_id: &str,
        value: &str,
    ) -> Result<Value, BackendError> {
        self.request(
            "session/set_config_option",
            json!({
                "sessionId": session_id,
                "configId": config_id,
                "value": value
            }),
        )
        .await
    }

    async fn drain_initial_updates(&self, catalog: &mut CatalogState) {
        let mut rx = self.server_rx.lock().await;
        while let Some(msg) = rx.recv().await {
            if msg.method == "session/update" {
                apply_session_update_to_catalog(&msg.params, catalog);
            }
        }
    }

    async fn last_stderr(&self) -> String {
        self.stderr_tail.lock().await.join(" | ")
    }
}

fn id_to_key(id: Option<&Value>) -> Option<String> {
    let v = id?;
    if let Some(n) = v.as_u64() {
        Some(n.to_string())
    } else {
        v.as_str().map(ToString::to_string)
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_server_incoming(
    proc: &AcpProcess,
    msg: ServerIncoming,
    session_id: Uuid,
    permission_mode: crate::core::models::PermissionMode,
    allowed_tools: &mut Vec<String>,
    blocked_patterns: &[String],
    catalog: &mut CatalogState,
    tx: &mpsc::UnboundedSender<AgentEvent>,
    cancel: &CancellationToken,
    foreground_idle_at: &mut Option<Instant>,
    turn_telemetry: &mut TurnTelemetry,
) -> Result<Option<String>, BackendError> {
    match msg.method.as_str() {
        "session/update" => {
            if apply_session_update_to_catalog(&msg.params, catalog) {
                let _ = tx.send(AgentEvent::CatalogUpdated(catalog.clone()));
            }
            if let Some(parsed) = extract_telemetry_from_value(
                &msg.params,
                &proc.diagnostics,
                session_id,
                "session/update",
            ) {
                turn_telemetry.merge_from(&parsed);
                let _ = tx.send(AgentEvent::TelemetryUpdated {
                    session_id,
                    telemetry: turn_telemetry.clone(),
                });
            }
            emit_session_update_events(session_id, &msg.params, tx, &proc.diagnostics);
        }
        "github.com/copilot/sessionEvent" => {
            let is_subagent = msg.params.get("agentId").is_some();
            let kind = msg
                .params
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !is_subagent {
                match kind {
                    "assistant.turn_start" => {
                        *foreground_idle_at = None;
                        proc.diagnostics
                            .log_state(Some(session_id), "assistant.turn_start");
                        let _ = tx.send(AgentEvent::StatusSummary {
                            session_id,
                            summary: String::from("Gerando resposta..."),
                        });
                    }
                    "assistant.idle" => {
                        *foreground_idle_at = Some(Instant::now());
                        proc.diagnostics
                            .log_state(Some(session_id), "Foreground assistant.idle recebido");
                    }
                    "session.usage_checkpoint" | "assistant.turn_end" => {
                        if let Some(parsed) = extract_telemetry_from_value(
                            &msg.params,
                            &proc.diagnostics,
                            session_id,
                            kind,
                        ) {
                            turn_telemetry.merge_from(&parsed);
                            let _ = tx.send(AgentEvent::TelemetryUpdated {
                                session_id,
                                telemetry: turn_telemetry.clone(),
                            });
                        } else {
                            log_raw_telemetry_blob(&proc.diagnostics, session_id, kind, &msg.params);
                        }
                    }
                    "session.idle" => {
                        proc.diagnostics
                            .log_state(Some(session_id), "session.idle recebido -> Completed");
                        return Ok(Some(String::from("session_idle")));
                    }
                    other => {
                        proc.diagnostics.log_warn(
                            Some(session_id),
                            format!("sessionEvent desconhecido: {other}"),
                        );
                    }
                }
            }
        }
        "session/request_permission" => {
            *foreground_idle_at = None;
            if let Some(req_id) = msg.id {
                let tool_call = msg.params.get("toolCall").cloned().unwrap_or(Value::Null);
                let tool_call_id = tool_call
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let tool_name = tool_call
                    .get("kind")
                    .or_else(|| tool_call.get("title"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string();
                let title = tool_call
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Solicitação de permissão")
                    .to_string();
                let raw_val = tool_call.get("rawInput");
                let raw_input = raw_val
                    .map(|v| {
                        if let Some(diff) = v.get("diff").and_then(Value::as_str) {
                            diff.to_string()
                        } else if let Some(cmd) = v.get("command").and_then(Value::as_str) {
                            cmd.to_string()
                        } else {
                            serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
                        }
                    })
                    .unwrap_or_default();
                let target = raw_val
                    .and_then(|v| {
                        v.get("fileName")
                            .or_else(|| v.get("filePath"))
                            .or_else(|| v.get("command"))
                            .or_else(|| v.get("path"))
                            .or_else(|| v.get("file"))
                            .and_then(Value::as_str)
                    })
                    .unwrap_or(&title)
                    .to_string();

                let options = parse_permission_options(&msg.params);
                let destructive = is_destructive_command(&target, blocked_patterns)
                    || is_destructive_command(&raw_input, blocked_patterns);

                let decision = match evaluate_auto_permission(
                    permission_mode,
                    &tool_name,
                    &format!("{target} {raw_input}"),
                    allowed_tools,
                    blocked_patterns,
                ) {
                    Some(true) => {
                        if let Some(act_id) = &tool_call_id {
                            let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                                session_id,
                                activity_id: act_id.clone(),
                                approval_status: ApprovalStatus::AutoApproved,
                            });
                        }
                        let _ = tx.send(AgentEvent::AutoApproved {
                            session_id,
                            tool_name: tool_name.clone(),
                            target: target.clone(),
                        });
                        PermissionDecision::AllowOnce
                    }
                    Some(false) => {
                        if let Some(act_id) = &tool_call_id {
                            let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                                session_id,
                                activity_id: act_id.clone(),
                                approval_status: ApprovalStatus::Rejected,
                            });
                        }
                        PermissionDecision::Reject { instruction: None }
                    }
                    None => {
                        if let Some(act_id) = &tool_call_id {
                            let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                                session_id,
                                activity_id: act_id.clone(),
                                approval_status: ApprovalStatus::Pending,
                            });
                        }
                        proc.diagnostics.log_state(
                            Some(session_id),
                            format!("Working -> WaitingPermission ({title})"),
                        );
                        let _ = tx.send(AgentEvent::StatusSummary {
                            session_id,
                            summary: String::from("Aguardando aprovação"),
                        });
                        let (resp_tx, resp_rx) = oneshot::channel();
                        let perm_req = PermissionRequest {
                            id: Uuid::new_v4().to_string(),
                            session_id,
                            tool_name: tool_name.clone(),
                            title,
                            target,
                            command_or_diff: raw_input,
                            is_destructive: destructive,
                            reason: if destructive {
                                Some(String::from("Bloqueado automaticamente em Autopilot"))
                            } else {
                                None
                            },
                        };
                        let _ = tx.send(AgentEvent::PermissionRequested {
                            session_id,
                            request: perm_req,
                            responder: resp_tx,
                        });
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                PermissionDecision::Reject { instruction: Some(String::from("Cancelado")) }
                            }
                            res = resp_rx => {
                                res.unwrap_or(PermissionDecision::Reject {
                                    instruction: Some(String::from("Fail-closed")),
                                })
                            }
                        }
                    }
                };

                if matches!(decision, PermissionDecision::AllowSession) {
                    allowed_tools.push(tool_name);
                }

                if let Some(act_id) = &tool_call_id {
                    let final_approval = match decision {
                        PermissionDecision::AllowOnce => Some(ApprovalStatus::ApprovedOnce),
                        PermissionDecision::AllowSession => Some(ApprovalStatus::ApprovedSession),
                        PermissionDecision::Reject { .. } => Some(ApprovalStatus::Rejected),
                    };
                    if let Some(approval_status) = final_approval {
                        let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                            session_id,
                            activity_id: act_id.clone(),
                            approval_status,
                        });
                    }
                }

                let outcome = match decision {
                    PermissionDecision::AllowOnce => json!({
                        "outcome": "selected",
                        "optionId": options.allow_once
                    }),
                    PermissionDecision::AllowSession => json!({
                        "outcome": "selected",
                        "optionId": options.allow_always
                    }),
                    PermissionDecision::Reject { .. } => {
                        if let Some(reject_id) = options.reject {
                            json!({
                                "outcome": "selected",
                                "optionId": reject_id
                            })
                        } else {
                            json!({ "outcome": "cancelled" })
                        }
                    }
                };

                let _ = proc.send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": { "outcome": outcome }
                }));
            }
        }
        "elicitation/create" => {
            if let Some(req_id) = msg.id {
                let _ = proc.send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": { "action": "decline" }
                }));
            }
        }
        other => {
            proc.diagnostics.log_warn(
                Some(session_id),
                format!("Método JSON-RPC desconhecido recebido do ACP: {other}"),
            );
            if let Some(req_id) = msg.id {
                let _ = proc.send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {
                        "code": -32601,
                        "message": format!("Method not found: {other}")
                    }
                }));
            }
        }
    }
    Ok(None)
}

struct PermissionOptionIds {
    allow_once: String,
    allow_always: String,
    reject: Option<String>,
}

fn parse_permission_options(params: &Value) -> PermissionOptionIds {
    let mut allow_once = String::from("allow_once");
    let mut allow_always = String::from("allow_always");
    let mut reject = None;

    if let Some(arr) = params.get("options").and_then(Value::as_array) {
        for opt in arr {
            let id = opt
                .get("optionId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let kind = opt.get("kind").and_then(Value::as_str).unwrap_or_default();
            match kind {
                "allow_once" => allow_once = id.to_string(),
                "allow_always" => allow_always = id.to_string(),
                "reject_once" | "reject_always" if reject.is_none() => {
                    reject = Some(id.to_string());
                }
                _ => {}
            }
        }
    }

    PermissionOptionIds {
        allow_once,
        allow_always,
        reject,
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct WireConfigOption {
    id: String,
    name: String,
    category: String,
    options: Vec<WireConfigChoice>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct WireConfigChoice {
    value: String,
    name: String,
    description: String,
}

/// Extrai modelos, Copilot Fusion, níveis de esforço e comandos slash de `session/new` / `session/load`.
pub fn parse_catalog_from_session_result(val: &Value) -> CatalogState {
    let mut catalog = CatalogState::default();
    if let Some(options) = val.get("configOptions").and_then(Value::as_array) {
        apply_config_options(options, &mut catalog);
    }
    catalog
}

fn apply_session_update_to_catalog(params: &Value, catalog: &mut CatalogState) -> bool {
    let Some(update) = params.get("update") else {
        return false;
    };
    let kind = update
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match kind {
        "config_option_update" => {
            if let Some(options) = update.get("configOptions").and_then(Value::as_array) {
                apply_config_options(options, catalog);
                return true;
            }
        }
        "available_commands_update" => {
            if let Some(cmds) = update.get("availableCommands").and_then(Value::as_array) {
                catalog.available_commands = cmds
                    .iter()
                    .filter_map(|c| {
                        let name = c.get("name")?.as_str()?.to_string();
                        let description = c
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        let hint = c
                            .get("input")
                            .and_then(|i| i.get("hint"))
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        Some(SlashCommandSpec {
                            name,
                            description,
                            hint,
                        })
                    })
                    .collect();
                return true;
            }
        }
        _ => {}
    }
    false
}

fn apply_config_options(options: &[Value], catalog: &mut CatalogState) {
    let parsed: Vec<WireConfigOption> = options
        .iter()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect();

    let mut fusion_efforts = Vec::new();
    let mut model_efforts = Vec::new();
    let mut context_tiers = Vec::new();

    for opt in &parsed {
        let id_low = opt.id.to_ascii_lowercase();
        let cat_low = opt.category.to_ascii_lowercase();
        if id_low == "fusiontier" || id_low == "autotier" || cat_low == "fusiontier" {
            catalog.fusion_tier_config_id = Some(opt.id.clone());
            fusion_efforts = opt
                .options
                .iter()
                .filter_map(|c| EffortLevel::from_wire(&c.value))
                .collect();
        } else if id_low == "reasoning_effort"
            || id_low == "effortlevel"
            || cat_low.contains("effort")
        {
            catalog.effort_config_id = Some(opt.id.clone());
            model_efforts = opt
                .options
                .iter()
                .filter_map(|c| EffortLevel::from_wire(&c.value))
                .collect();
        } else if id_low == "contexttier"
            || id_low == "context_tier"
            || id_low == "context"
            || cat_low.contains("context")
        {
            catalog.context_tier_config_id = Some(opt.id.clone());
            context_tiers = opt
                .options
                .iter()
                .filter_map(|c| ContextTier::from_wire(&c.value))
                .collect();
        } else if id_low == "agent" || cat_low == "_agent" || cat_low == "agent" {
            catalog.agent_config_id = Some(opt.id.clone());
        }
    }

    for opt in &parsed {
        let id_low = opt.id.to_ascii_lowercase();
        let cat_low = opt.category.to_ascii_lowercase();
        if id_low == "model" || cat_low == "model" {
            catalog.model_config_id = Some(opt.id.clone());
            let mut deduped: Vec<ModelSpec> = Vec::new();
            for choice in &opt.options {
                let is_fusion = choice.value.eq_ignore_ascii_case("auto")
                    || choice.value.eq_ignore_ascii_case("fusion")
                    || choice.value.eq_ignore_ascii_case("copilot-fusion")
                    || choice.name.to_ascii_lowercase().contains("fusion");
                let supported_efforts = if is_fusion {
                    if fusion_efforts.is_empty() {
                        vec![EffortLevel::Standard, EffortLevel::High, EffortLevel::Max]
                    } else {
                        fusion_efforts.clone()
                    }
                } else {
                    model_efforts.clone()
                };
                let supported_contexts = if !context_tiers.is_empty() {
                    context_tiers.clone()
                } else if is_fusion || model_supports_long_context(&choice.value) {
                    vec![ContextTier::Default, ContextTier::LongContext]
                } else {
                    vec![ContextTier::Default]
                };

                if is_fusion {
                    if let Some(existing) = deduped.iter_mut().find(|m| m.is_fusion) {
                        if choice.value.eq_ignore_ascii_case("auto") {
                            existing.id = choice.value.clone();
                        }
                        for ef in supported_efforts {
                            if !existing.supported_efforts.contains(&ef) {
                                existing.supported_efforts.push(ef);
                            }
                        }
                        for ctx in supported_contexts {
                            if !existing.supported_contexts.contains(&ctx) {
                                existing.supported_contexts.push(ctx);
                            }
                        }
                        if existing.description.is_empty() && !choice.description.is_empty() {
                            existing.description = choice.description.clone();
                        }
                        continue;
                    }
                } else if deduped
                    .iter()
                    .any(|m| m.id.eq_ignore_ascii_case(&choice.value))
                {
                    continue;
                }

                deduped.push(ModelSpec {
                    id: choice.value.clone(),
                    name: if is_fusion
                        && (choice.name.eq_ignore_ascii_case("auto")
                            || choice.name.trim().is_empty())
                    {
                        String::from("Copilot Fusion")
                    } else if choice.name.is_empty() {
                        choice.value.clone()
                    } else {
                        choice.name.clone()
                    },
                    description: choice.description.clone(),
                    is_fusion,
                    supported_efforts,
                    default_effort: if is_fusion {
                        Some(EffortLevel::Standard)
                    } else {
                        model_efforts.first().copied()
                    },
                    supported_contexts,
                    badge: if is_fusion {
                        Some(String::from("Fusion"))
                    } else {
                        None
                    },
                });
            }
            catalog.models = deduped;
        }
    }
}

fn model_supports_long_context(model_id: &str) -> bool {
    let low = model_id.to_ascii_lowercase();
    low.contains("claude")
        || low.contains("gpt-5")
        || low.contains("gpt-6")
        || low.contains("gpt-4.1")
        || low.contains("gemini")
}

fn fallback_models_when_acp_omits_list() -> Vec<ModelSpec> {
    vec![ModelSpec {
        id: String::from("auto"),
        name: String::from("Copilot Fusion"),
        description: String::from(
            "Seleção automática inteligente pelo GitHub Copilot CLI (compatível com Standard / High / Max e Long Context).",
        ),
        is_fusion: true,
        supported_efforts: vec![EffortLevel::Standard, EffortLevel::High, EffortLevel::Max],
        default_effort: Some(EffortLevel::Standard),
        supported_contexts: vec![ContextTier::Default, ContextTier::LongContext],
        badge: Some(String::from("Fusion")),
    }]
}

fn looks_like_unauthenticated(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    low.contains("not authenticated")
        || low.contains("not logged in")
        || low.contains("login required")
        || low.contains("run `copilot login`")
        || low.contains("run copilot login")
        || low.contains("unauthorized")
}

async fn probe_acp_usage(proc: &AcpProcess, rsid: &str) -> Result<(String, Option<Value>), String> {
    let req_id = proc.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx_res, mut rx_res) = oneshot::channel();
    {
        proc.pending.lock().await.insert(req_id.to_string(), tx_res);
    }
    proc.send_json(&json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": "session/prompt",
        "params": {
            "sessionId": rsid,
            "prompt": [{ "type": "text", "text": "/usage" }]
        }
    }))
    .map_err(|e| e.to_string())?;

    let mut text_buf = String::new();
    let mut prompt_val: Option<Value> = None;
    let mut server_rx = proc.server_rx.lock().await;
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => break,
            res = &mut rx_res => {
                match res {
                    Ok(Ok(v)) => prompt_val = Some(v),
                    Ok(Err(err_msg)) => return Err(err_msg),
                    Err(_) => {}
                }
                while let Ok(msg) = server_rx.try_recv() {
                    if let Some(txt) = extract_chunk_text(&msg) {
                        text_buf.push_str(&txt);
                    }
                }
                break;
            }
            inc = server_rx.recv() => {
                let Some(msg) = inc else { break; };
                if let Some(txt) = extract_chunk_text(&msg) {
                    text_buf.push_str(&txt);
                }
                if msg.method == "github.com/copilot/sessionEvent" {
                    let kind = msg.params.get("type").and_then(Value::as_str).unwrap_or("");
                    if matches!(kind, "assistant.idle" | "session.idle") {
                        break;
                    }
                }
            }
        }
    }
    Ok((text_buf, prompt_val))
}

impl RealCopilotBackend {
    async fn has_logged_in_user_in_config(&self) -> bool {
        let cfg_path = self.paths.copilot_home_dir.join("config.json");
        let Ok(raw) = tokio::fs::read_to_string(&cfg_path).await else {
            return false;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            return false;
        };
        val.get("logged_in_users")
            .and_then(Value::as_array)
            .is_some_and(|arr| !arr.is_empty())
    }
}

/// Extrai caminhos de arquivo alterados de `locations` ou `rawInput` (incluindo `apply_patch`).
pub fn extract_patch_paths(update: &Value) -> Vec<PathBuf> {
    let mut paths = Vec::new();

    if let Some(arr) = update.get("locations").and_then(Value::as_array) {
        for loc in arr {
            if let Some(p) = loc.get("path").and_then(Value::as_str) {
                if !p.trim().is_empty() {
                    paths.push(PathBuf::from(p));
                }
            }
        }
    }

    if let Some(arr) = update.get("content").and_then(Value::as_array) {
        for item in arr {
            if let Some(p) = item.get("path").and_then(Value::as_str) {
                let pb = PathBuf::from(p);
                if !p.trim().is_empty() && !paths.contains(&pb) {
                    paths.push(pb);
                }
            }
        }
    }

    if let Some(raw) = update.get("rawInput") {
        for key in ["path", "file", "filePath", "target_file", "fileName"] {
            if let Some(p) = raw.get(key).and_then(Value::as_str) {
                let pb = PathBuf::from(p);
                if !paths.contains(&pb) {
                    paths.push(pb);
                }
            }
        }
        let patch_text = raw
            .as_str()
            .or_else(|| raw.get("patch").and_then(Value::as_str))
            .or_else(|| raw.get("input").and_then(Value::as_str));
        if let Some(text) = patch_text {
            for line in text.lines() {
                for prefix in [
                    "*** Update File: ",
                    "*** Add File: ",
                    "*** Delete File: ",
                ] {
                    if let Some(rest) = line.strip_prefix(prefix) {
                        let pb = PathBuf::from(rest.trim());
                        if !paths.contains(&pb) {
                            paths.push(pb);
                        }
                    }
                }
            }
        }
    }

    paths
}

fn format_edit_title(raw_title: &str, paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return raw_title.to_string();
    }
    let names: Vec<String> = paths
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(ToString::to_string))
        .collect();
    if names.is_empty() {
        return raw_title.to_string();
    }
    if names.len() <= 2 {
        format!("Editando {}", names.join(", "))
    } else {
        format!("Editando {} (+{} arquivos)", names[0], names.len() - 1)
    }
}

fn extract_tool_detail(update: &Value, tool_kind: ActivityKind, paths: &[PathBuf]) -> String {
    if tool_kind == ActivityKind::RunCommand {
        if let Some(raw) = update.get("rawInput") {
            if let Some(cmd) = raw.get("command").and_then(Value::as_str) {
                return cmd.trim().to_string();
            }
            if let Some(cmd) = raw
                .get("commands")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
            {
                return cmd.trim().to_string();
            }
        }
    }
    if tool_kind == ActivityKind::EditFile && paths.len() > 1 {
        return paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
    }
    if let Some(first) = paths.first() {
        return first.display().to_string();
    }
    if let Some(raw) = update.get("rawInput") {
        for key in ["url", "query", "pattern", "description"] {
            if let Some(s) = raw.get(key).and_then(Value::as_str) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
    }
    String::new()
}

fn format_diff_entry(path: &str, old_text: &str, new_text: &str) -> (usize, usize, String) {
    use similar::{ChangeTag, TextDiff};
    let diff = TextDiff::from_lines(old_text, new_text);
    let mut additions = 0usize;
    let mut deletions = 0usize;
    let mut out = format!("=== {path} ===\n");
    let mut line_count = 0usize;
    const MAX_DIFF_LINES: usize = 220;

    for group in diff.grouped_ops(3) {
        if line_count >= MAX_DIFF_LINES {
            out.push_str("... (diff truncado para visualização)\n");
            break;
        }
        let (mut old_start, mut new_start) = (1usize, 1usize);
        if let Some(first_op) = group.first() {
            old_start = first_op.old_range().start + 1;
            new_start = first_op.new_range().start + 1;
        }
        let old_len: usize = group.iter().map(|op| op.old_range().len()).sum();
        let new_len: usize = group.iter().map(|op| op.new_range().len()).sum();
        out.push_str(&format!("@@ -{old_start},{old_len} +{new_start},{new_len} @@\n"));
        for op in group {
            for change in diff.iter_changes(&op) {
                let sign = match change.tag() {
                    ChangeTag::Delete => {
                        deletions += 1;
                        '-'
                    }
                    ChangeTag::Insert => {
                        additions += 1;
                        '+'
                    }
                    ChangeTag::Equal => ' ',
                };
                if line_count < MAX_DIFF_LINES {
                    let val = change.value().trim_end_matches(['\r', '\n']);
                    out.push(sign);
                    out.push_str(val);
                    out.push('\n');
                    line_count += 1;
                }
            }
        }
    }
    (additions, deletions, out)
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars).collect();
    format!("{head}\n... (saída truncada: {total} caracteres)")
}

fn extract_tool_update_payload(update: &Value) -> (usize, usize, String, bool) {
    let mut additions = 0usize;
    let mut deletions = 0usize;
    let mut diff_blocks = Vec::new();
    let mut text_blocks = Vec::new();

    if let Some(arr) = update.get("content").and_then(Value::as_array) {
        for item in arr {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "diff" {
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("arquivo");
                let old_text = item.get("oldText").and_then(Value::as_str).unwrap_or("");
                let new_text = item.get("newText").and_then(Value::as_str).unwrap_or("");
                let (add, del, formatted) = format_diff_entry(path, old_text, new_text);
                additions += add;
                deletions += del;
                diff_blocks.push(formatted);
            } else if let Some(txt) = item
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
            {
                if !txt.is_empty() {
                    text_blocks.push(txt.to_string());
                }
            }
        }
    }

    let raw_out = update.get("rawOutput");
    let is_rejected = raw_out
        .and_then(|r| r.get("code"))
        .and_then(Value::as_str)
        .is_some_and(|c| c.eq_ignore_ascii_case("rejected"));

    if !diff_blocks.is_empty() {
        let combined = diff_blocks.join("\n");
        return (additions, deletions, truncate_preview(&combined, 24_000), is_rejected);
    }

    if let Some(raw) = raw_out {
        if let Some(msg) = raw.get("message").and_then(Value::as_str) {
            if !msg.trim().is_empty() {
                return (0, 0, msg.trim().to_string(), is_rejected);
            }
        }
        let is_shell = raw.get("contents").and_then(Value::as_array).is_some_and(|arr| {
            arr.iter()
                .any(|c| c.get("type").and_then(Value::as_str) == Some("shell_exit"))
        });
        if is_shell {
            let shell_text = raw
                .get("detailedContent")
                .or_else(|| raw.get("content"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !shell_text.trim().is_empty() {
                return (0, 0, truncate_preview(shell_text, 16_000), is_rejected);
            }
        } else if text_blocks.is_empty() {
            if let Some(read_text) = raw.get("content").and_then(Value::as_str) {
                let line_count = read_text.lines().count();
                let preview = read_text
                    .lines()
                    .take(24)
                    .collect::<Vec<_>>()
                    .join("\n");
                let suffix = if line_count > 24 {
                    format!("\n... ({line_count} linhas no total)")
                } else {
                    String::new()
                };
                return (0, 0, format!("{preview}{suffix}"), is_rejected);
            }
        }
    }

    let joined = text_blocks.join("");
    (0, 0, truncate_preview(&joined, 16_000), is_rejected)
}

pub fn emit_session_update_events(
    session_id: Uuid,
    params: &Value,
    tx: &mpsc::UnboundedSender<AgentEvent>,
    diagnostics: &DiagnosticsHub,
) {
    let Some(update) = params.get("update") else {
        diagnostics.log_warn(
            Some(session_id),
            "session/update sem campo 'update'",
        );
        return;
    };
    let kind = update
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or_default();

    match kind {
        "agent_message_chunk" => {
            if let Some(text) = update
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
            {
                let _ = tx.send(AgentEvent::MessageDelta {
                    session_id,
                    text: text.to_string(),
                });
            }
        }
        "agent_thought_chunk" => {
            if let Some(text) = update
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
            {
                let _ = tx.send(AgentEvent::ThoughtDelta {
                    session_id,
                    text: text.to_string(),
                });
            }
        }
        "tool_call" => {
            let activity_id = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let raw_title = update
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Executando ferramenta");
            let raw_kind = update
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let is_patch = raw_title.to_ascii_lowercase().contains("apply_patch")
                || matches!(raw_kind, "edit" | "write");
            let tool_kind = if is_patch {
                ActivityKind::EditFile
            } else {
                map_tool_kind(raw_kind)
            };
            let paths = extract_patch_paths(update);
            let file_path = paths.first().cloned();
            let detail = extract_tool_detail(update, tool_kind, &paths);
            let title = if is_patch {
                format_edit_title(raw_title, &paths)
            } else {
                raw_title.to_string()
            };

            let _ = tx.send(AgentEvent::StatusSummary {
                session_id,
                summary: title.clone(),
            });
            let _ = tx.send(AgentEvent::ActivityStarted {
                session_id,
                activity_id,
                kind: tool_kind,
                title,
                detail,
                file_path,
            });
        }
        "tool_call_update" => {
            let activity_id = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let (additions, deletions, output_preview, is_rejected) =
                extract_tool_update_payload(update);
            let status = if is_rejected {
                ActivityStatus::Denied
            } else {
                match update.get("status").and_then(Value::as_str) {
                    None | Some("in_progress") | Some("pending") => ActivityStatus::Running,
                    Some("failed") | Some("error") => ActivityStatus::Failed,
                    Some("cancelled") => ActivityStatus::Denied,
                    Some(_) => ActivityStatus::Completed,
                }
            };
            let paths = extract_patch_paths(update);
            let file_path = paths.first().cloned();
            let title = if !paths.is_empty() {
                Some(format_edit_title("Editando", &paths))
            } else {
                None
            };
            let _ = tx.send(AgentEvent::ActivityUpdated {
                session_id,
                activity_id,
                status,
                title,
                file_path,
                additions,
                deletions,
                output_preview,
            });
        }
        "plan" => {
            if let Some(plan) = PlanChecklist::from_acp_value(update) {
                let _ = tx.send(AgentEvent::PlanUpdated { session_id, plan });
            }
        }
        "config_option_update"
        | "available_commands_update"
        | "usage_update"
        | "session_info_update" => {}
        other => {
            diagnostics.log_warn(
                Some(session_id),
                format!("sessionUpdate desconhecido ignorado: {other}"),
            );
        }
    }
}

fn log_raw_telemetry_blob(
    diagnostics: &DiagnosticsHub,
    session_id: Uuid,
    source: &str,
    val: &Value,
) {
    let raw = serde_json::to_string(val).unwrap_or_else(|_| String::from("{}"));
    let snippet: String = raw.chars().take(600).collect();
    diagnostics.log_general(
        Some(session_id),
        format!("Telemetria bruta ({source}): {snippet}"),
    );
}

fn first_u64(obj: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64() {
                if f >= 0.0 {
                    return Some(f.round() as u64);
                }
            }
        }
    }
    None
}

fn first_f64(obj: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(f) = v.as_f64() {
                return Some(f);
            }
            if let Some(s) = v.as_str() {
                if let Ok(f) = s.trim().replace(',', ".").parse::<f64>() {
                    return Some(f);
                }
            }
        }
    }
    None
}

fn first_str<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

/// Extrai defensivamente tokens, créditos, janela de contexto e sub-modelo Fusion de payloads ACP.
/// Nunca inventa valores: campos ausentes permanecem `None`.
pub fn extract_telemetry_from_value(
    val: &Value,
    diagnostics: &DiagnosticsHub,
    session_id: Uuid,
    source: &str,
) -> Option<TurnTelemetry> {
    let mut t = TurnTelemetry::default();
    let mut candidates: Vec<&Value> = vec![val];
    if let Some(u) = val.get("update") {
        candidates.push(u);
        if let Some(m) = u.get("_meta") {
            candidates.push(m);
        }
        if let Some(us) = u.get("usage") {
            candidates.push(us);
        }
    }
    if let Some(d) = val.get("data") {
        candidates.push(d);
        if let Some(us) = d.get("usage") {
            candidates.push(us);
        }
        if let Some(m) = d.get("_meta") {
            candidates.push(m);
        }
    }
    if let Some(us) = val.get("usage") {
        candidates.push(us);
    }
    if let Some(meta) = val.get("_meta") {
        candidates.push(meta);
        if let Some(gh) = meta.get("github.com/copilot") {
            candidates.push(gh);
        }
    }
    if let Some(cost) = val.get("cost") {
        candidates.push(cost);
    }

    for c in &candidates {
        if t.input_tokens.is_none() {
            t.input_tokens = first_u64(
                c,
                &["input_tokens", "inputTokens", "prompt_tokens", "promptTokens"],
            );
        }
        if t.output_tokens.is_none() {
            t.output_tokens = first_u64(
                c,
                &[
                    "output_tokens",
                    "outputTokens",
                    "completion_tokens",
                    "completionTokens",
                ],
            );
        }
        if t.cached_tokens.is_none() {
            t.cached_tokens = first_u64(
                c,
                &[
                    "cached_tokens",
                    "cachedTokens",
                    "cacheReadTokens",
                    "cache_read_tokens",
                    "cacheReadInputTokens",
                    "cachedReadTokens",
                ],
            );
        }
        if t.context_used.is_none() {
            t.context_used = first_u64(
                c,
                &[
                    "context_window_used",
                    "contextWindowUsed",
                    "contextUsed",
                    "currentTokens",
                    "used",
                ],
            );
        }
        if t.context_limit.is_none() {
            t.context_limit = first_u64(
                c,
                &[
                    "context_window_limit",
                    "contextWindowLimit",
                    "contextLimit",
                    "tokenLimit",
                    "maxTokens",
                    "size",
                ],
            );
        }
        if t.credits.is_none() {
            t.credits = first_f64(
                c,
                &[
                    "credits",
                    "aiCredits",
                    "ai_credits",
                    "premiumRequests",
                    "premium_requests",
                    "totalPremiumRequests",
                    "total_premium_requests",
                    "amount",
                ],
            );
        }
        if t.fusion_submodel.is_none() {
            if let Some(sub) = first_str(c, &["subModel", "selectedModel", "resolvedModel", "lastActiveModel"]) {
                if !sub.eq_ignore_ascii_case("auto") && !sub.eq_ignore_ascii_case("fusion") {
                    t.fusion_submodel = Some(sub.to_string());
                }
            } else if let Some(m) = first_str(c, &["model"]) {
                if !m.eq_ignore_ascii_case("auto") && !m.eq_ignore_ascii_case("fusion") {
                    t.model_used = Some(m.to_string());
                }
            }
        }
        // Extrai lastActiveModel e cache_read de promptCacheBreakState (copilot --acp >= 1.0)
        if let Some(arr) = c.get("promptCacheBreakState").and_then(Value::as_array) {
            if let Some(first) = arr.first() {
                if t.fusion_submodel.is_none() {
                    if let Some(last_m) = first.get("lastActiveModel").and_then(Value::as_str) {
                        if !last_m.eq_ignore_ascii_case("auto") && !last_m.eq_ignore_ascii_case("fusion") {
                            t.fusion_submodel = Some(last_m.to_string());
                        }
                    }
                }
                if t.cached_tokens.is_none() {
                    if let Some(models_obj) = first.get("models").and_then(Value::as_object) {
                        let key = t.fusion_submodel.as_deref().or_else(|| {
                            first.get("lastActiveModel").and_then(Value::as_str)
                        });
                        if let Some(m_obj) = key.and_then(|k| models_obj.get(k)) {
                            if let Some(cr) = m_obj.get("cache_read").and_then(Value::as_u64) {
                                if cr > 0 {
                                    t.cached_tokens = Some(cr);
                                }
                            }
                        }
                    }
                }
            }
        }
        if t.fusion_routing_note.is_none() {
            if let Some(note) = first_str(c, &["routingReason", "routingNote", "fusionReason"]) {
                t.fusion_routing_note = Some(note.to_string());
            } else if let Some(msg) = first_str(c, &["message", "reason"]) {
                let low = msg.to_ascii_lowercase();
                if low.contains("fusion") || low.contains("selected ") {
                    t.fusion_routing_note = Some(msg.to_string());
                }
            }
        }
    }

    if t.is_empty_metrics() {
        None
    } else {
        if val.get("usage").is_some() || val.get("_meta").is_some() {
            log_raw_telemetry_blob(diagnostics, session_id, source, val);
        }
        Some(t)
    }
}

fn map_tool_kind(kind: &str) -> ActivityKind {
    match kind {
        "read" => ActivityKind::ReadFile,
        "edit" | "write" => ActivityKind::EditFile,
        "search" => ActivityKind::Search,
        "execute" | "shell" => ActivityKind::RunCommand,
        "think" => ActivityKind::Thinking,
        _ => ActivityKind::McpCall,
    }
}

fn path_to_file_uri(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// Analisa linhas da saída de `copilot login --device-code` para extrair URL e código.
pub fn parse_device_login_line(line: &str) -> Option<(String, String)> {
    let url = line
        .split_whitespace()
        .find(|w| w.starts_with("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ')']).to_string())
        .unwrap_or_else(|| String::from("https://github.com/login/device"));

    for word in line.split_whitespace() {
        let clean = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if clean.is_ascii() && clean.len() == 9 && clean.as_bytes()[4] == b'-' {
            let (a, b) = (&clean[..4], &clean[5..]);
            if a.chars().all(|c| c.is_ascii_alphanumeric())
                && b.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Some((url, clean.to_string()));
            }
        }
    }
    None
}

fn emit_login_line(line: &str, tx: &mpsc::UnboundedSender<LoginEvent>) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some((verification_uri, user_code)) = parse_device_login_line(trimmed) {
        let _ = tx.send(LoginEvent::DeviceCode {
            verification_uri,
            user_code,
        });
    } else {
        let _ = tx.send(LoginEvent::Status(trimmed.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::PermissionMode;
    use tempfile::TempDir;

    #[test]
    fn parses_dynamic_catalog_with_fusion_and_models() {
        let payload = json!({
            "sessionId": "abc",
            "configOptions": [
                {
                    "id": "model",
                    "category": "model",
                    "options": [
                        { "value": "auto", "name": "Auto", "description": "Copilot Fusion" },
                        { "value": "gpt-6-luna", "name": "GPT-6 Luna", "description": "Fast" }
                    ]
                },
                {
                    "id": "fusionTier",
                    "category": "fusionTier",
                    "options": [
                        { "value": "standard", "name": "Standard" },
                        { "value": "high", "name": "High" },
                        { "value": "max", "name": "Max" }
                    ]
                }
            ]
        });

        let catalog = parse_catalog_from_session_result(&payload);
        assert_eq!(catalog.models.len(), 2);
        assert!(catalog.models[0].is_fusion);
        assert_eq!(catalog.models[0].name, "Copilot Fusion");
        assert_eq!(
            catalog.models[0].supported_efforts,
            vec![EffortLevel::Standard, EffortLevel::High, EffortLevel::Max]
        );
        assert_eq!(catalog.models[1].id, "gpt-6-luna");
    }

    #[test]
    fn parses_device_code_login_output() {
        let line = "Please visit https://github.com/login/device and enter code ABCD-1234";
        let parsed = parse_device_login_line(line).expect("should parse device code");
        assert_eq!(parsed.0, "https://github.com/login/device");
        assert_eq!(parsed.1, "ABCD-1234");
    }

    #[test]
    fn parses_streaming_session_updates_and_clean_patch_title() {
        let diag = DiagnosticsHub::in_memory();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sid = Uuid::new_v4();
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "Olá" }
                }
            }),
            &tx,
            &diag,
        );
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": "tc-1",
                    "title": "apply_patch",
                    "kind": "edit",
                    "rawInput": { "patch": "*** Update File: src/index.html\n@@\n" }
                }
            }),
            &tx,
            &diag,
        );

        let ev1 = rx.try_recv().expect("ev1");
        let _status = rx.try_recv().expect("status");
        let ev2 = rx.try_recv().expect("ev2");
        assert!(matches!(ev1, AgentEvent::MessageDelta { text, .. } if text == "Olá"));
        assert!(matches!(
            ev2,
            AgentEvent::ActivityStarted {
                kind: ActivityKind::EditFile,
                title,
                ..
            } if title == "Editando index.html"
        ));
    }

    #[test]
    fn parses_real_phase1_tool_streaming_diffs_and_rejection() {
        let diag = DiagnosticsHub::in_memory();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sid = Uuid::new_v4();

        // 1. tool_call execute with rawInput.command
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": "cmd-1",
                    "title": "Install project dependencies",
                    "kind": "execute",
                    "status": "pending",
                    "rawInput": { "command": "bun install", "description": "Install project dependencies" }
                }
            }),
            &tx,
            &diag,
        );

        // 2. intermediate tool_call_update WITHOUT status must remain Running
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": "cmd-1",
                    "content": [{ "type": "content", "content": { "type": "text", "text": "bun install v1.3.3\n" } }]
                }
            }),
            &tx,
            &diag,
        );

        // 3. structured diff update
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": "patch-1",
                    "status": "completed",
                    "content": [{
                        "type": "diff",
                        "path": "src/App.vue",
                        "oldText": "<template>old</template>\n",
                        "newText": "<template>\n  <div>new</div>\n</template>\n"
                    }]
                }
            }),
            &tx,
            &diag,
        );

        // 4. rejected tool update
        emit_session_update_events(
            sid,
            &json!({
                "update": {
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": "cmd-2",
                    "status": "failed",
                    "rawOutput": { "message": "The user rejected this tool call.", "code": "rejected" }
                }
            }),
            &tx,
            &diag,
        );

        let _status = rx.try_recv().expect("status");
        let ev_start = rx.try_recv().expect("start");
        let ev_stream = rx.try_recv().expect("stream");
        let ev_diff = rx.try_recv().expect("diff");
        let ev_rej = rx.try_recv().expect("rej");

        assert!(matches!(ev_start, AgentEvent::ActivityStarted { detail, .. } if detail == "bun install"));
        assert!(matches!(
            ev_stream,
            AgentEvent::ActivityUpdated {
                status: ActivityStatus::Running,
                output_preview,
                ..
            } if output_preview.contains("bun install v1.3.3")
        ));
        assert!(matches!(
            ev_diff,
            AgentEvent::ActivityUpdated {
                status: ActivityStatus::Completed,
                additions: 3,
                deletions: 1,
                output_preview,
                ..
            } if output_preview.contains("=== src/App.vue ===") && output_preview.contains("+  <div>new</div>")
        ));
        assert!(matches!(
            ev_rej,
            AgentEvent::ActivityUpdated {
                status: ActivityStatus::Denied,
                output_preview,
                ..
            } if output_preview.contains("rejected")
        ));
    }

    #[tokio::test]
    async fn acp_prompt_end_turn_completes_and_logs_jsonl() {
        let tmp = TempDir::new().expect("temp");
        let diag = DiagnosticsHub::init(tmp.path()).expect("diag");
        let sid = Uuid::new_v4();

        let (client_in, server_out) = tokio::io::duplex(8192);
        let (server_in, client_out) = tokio::io::duplex(8192);

        let proc = AcpProcess::from_streams(
            None,
            client_in,
            client_out,
            None,
            Arc::clone(&diag),
            Some(sid),
            false,
        );

        // Mock ACP server over duplex stdio
        tokio::spawn(async move {
            let mut reader = BufReader::new(server_out).lines();
            let mut writer = server_in;
            while let Ok(Some(line)) = reader.next_line().await {
                let val: Value = serde_json::from_str(&line).expect("json");
                let method = val.get("method").and_then(Value::as_str).unwrap_or("");
                let id = val.get("id").cloned();
                match method {
                    "initialize" => {
                        let resp = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "protocolVersion": 1,
                                "agentInfo": { "name": "Copilot", "version": "1.0.122" }
                            }
                        });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/new" => {
                        let resp = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "sessionId": "remote-1",
                                "configOptions": [
                                    { "id": "model", "category": "model", "options": [{ "value": "auto", "name": "Auto" }] }
                                ]
                            }
                        });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/set_config_option" => {
                        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/prompt" => {
                        let notif1 = json!({
                            "jsonrpc": "2.0",
                            "method": "session/update",
                            "params": {
                                "sessionId": "remote-1",
                                "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Criando arquivo." } }
                            }
                        });
                        let tc = json!({
                            "jsonrpc": "2.0",
                            "method": "session/update",
                            "params": {
                                "sessionId": "remote-1",
                                "update": {
                                    "sessionUpdate": "tool_call",
                                    "toolCallId": "patch-1",
                                    "title": "apply_patch",
                                    "kind": "edit",
                                    "locations": [{ "path": "index.html" }]
                                }
                            }
                        });
                        let tc_done = json!({
                            "jsonrpc": "2.0",
                            "method": "session/update",
                            "params": {
                                "sessionId": "remote-1",
                                "update": { "sessionUpdate": "tool_call_update", "toolCallId": "patch-1", "status": "completed" }
                            }
                        });
                        let notif2 = json!({
                            "jsonrpc": "2.0",
                            "method": "session/update",
                            "params": {
                                "sessionId": "remote-1",
                                "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Pronto!" } }
                            }
                        });
                        let resp = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": { "stopReason": "end_turn" }
                        });
                        for msg in [notif1, tc, tc_done, notif2, resp] {
                            writer.write_all(format!("{msg}\n").as_bytes()).await.expect("w");
                        }
                    }
                    _ => {}
                }
                let _ = writer.flush().await;
            }
        });

        let (tx, mut rx) = mpsc::unbounded_channel();
        let req = PromptRequest {
            session_id: sid,
            remote_session_id: None,
            working_dir: tmp.path().to_path_buf(),
            prompt: String::from("Crie index.html"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::Standard,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Autopilot,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };

        let no_fb: Option<std::future::Ready<()>> = None;
        execute_acp_prompt(&proc, req, tx, CancellationToken::new(), no_fb)
            .await
            .expect("prompt should succeed");

        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::Completed { stop_reason: Some(sr), .. } if sr == "end_turn"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::ActivityStarted { title, .. } if title == "Editando index.html"
        )));

        let jsonl = std::fs::read_to_string(diag.acp_jsonl_path()).expect("jsonl");
        assert!(jsonl.contains("\"dir\":\"TX\""));
        assert!(jsonl.contains("\"dir\":\"RX\""));
        assert!(jsonl.contains("\"stopReason\":\"end_turn\""));
    }

    #[tokio::test]
    async fn acp_assistant_idle_releases_turn_with_background_work() {
        let tmp = TempDir::new().expect("temp");
        let diag = DiagnosticsHub::init(tmp.path()).expect("diag");
        let sid = Uuid::new_v4();

        let (client_in, server_out) = tokio::io::duplex(8192);
        let (server_in, client_out) = tokio::io::duplex(8192);

        let proc = AcpProcess::from_streams(
            None,
            client_in,
            client_out,
            None,
            Arc::clone(&diag),
            Some(sid),
            false,
        );

        tokio::spawn(async move {
            let mut reader = BufReader::new(server_out).lines();
            let mut writer = server_in;
            while let Ok(Some(line)) = reader.next_line().await {
                let val: Value = serde_json::from_str(&line).expect("json");
                let method = val.get("method").and_then(Value::as_str).unwrap_or("");
                let id = val.get("id").cloned();
                match method {
                    "initialize" => {
                        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": { "protocolVersion": 1 } });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/new" => {
                        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": { "sessionId": "r2", "configOptions": [] } });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/set_config_option" => {
                        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
                        writer.write_all(format!("{resp}\n").as_bytes()).await.expect("w");
                    }
                    "session/prompt" => {
                        // Simula servidor HTTP em background mantendo session/prompt pendente,
                        // mas enviando assistant.idle quando o foreground termina.
                        let msg = json!({
                            "jsonrpc": "2.0",
                            "method": "session/update",
                            "params": {
                                "sessionId": "r2",
                                "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Servidor rodando em http://localhost:4173" } }
                            }
                        });
                        let idle = json!({
                            "jsonrpc": "2.0",
                            "method": "github.com/copilot/sessionEvent",
                            "params": { "sessionId": "r2", "type": "assistant.idle", "data": {} }
                        });
                        writer.write_all(format!("{msg}\n{idle}\n").as_bytes()).await.expect("w");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                    _ => {}
                }
                let _ = writer.flush().await;
            }
        });

        let (tx, mut rx) = mpsc::unbounded_channel();
        let req = PromptRequest {
            session_id: sid,
            remote_session_id: None,
            working_dir: tmp.path().to_path_buf(),
            prompt: String::from("Suba servidor"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::Standard,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Autopilot,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };

        let no_fb: Option<std::future::Ready<()>> = None;
        tokio::time::timeout(
            Duration::from_secs(2),
            execute_acp_prompt(&proc, req, tx, CancellationToken::new(), no_fb),
        )
        .await
        .expect("must not hang on background work")
        .expect("ok");

        let mut completed = false;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev, AgentEvent::Completed { .. }) {
                completed = true;
            }
        }
        assert!(completed);
    }

    #[test]
    fn extracts_telemetry_from_usage_checkpoint_and_prompt_result() {
        let diag = DiagnosticsHub::in_memory();
        let sid = Uuid::new_v4();

        let checkpoint = json!({
            "sessionId": "r1",
            "type": "session.usage_checkpoint",
            "data": {
                "inputTokens": 4200,
                "outputTokens": 510,
                "cacheReadTokens": 1800,
                "contextWindowUsed": 22000,
                "contextWindowLimit": 128000,
                "aiCredits": 0.45,
                "selectedModel": "GPT-6.1 Sol",
                "routingReason": "Copilot Fusion selected GPT-6.1 Sol"
            }
        });
        let parsed = extract_telemetry_from_value(&checkpoint, &diag, sid, "session.usage_checkpoint")
            .expect("should extract telemetry");
        assert_eq!(parsed.input_tokens, Some(4200));
        assert_eq!(parsed.output_tokens, Some(510));
        assert_eq!(parsed.cached_tokens, Some(1800));
        assert_eq!(parsed.context_used, Some(22000));
        assert_eq!(parsed.context_limit, Some(128000));
        assert!((parsed.credits.unwrap_or_default() - 0.45).abs() < 1e-6);
        assert_eq!(parsed.fusion_submodel.as_deref(), Some("GPT-6.1 Sol"));
        assert_eq!(
            parsed.fusion_routing_note.as_deref(),
            Some("Copilot Fusion selected GPT-6.1 Sol")
        );

        let empty_prompt_res = json!({ "stopReason": "end_turn" });
        assert!(
            extract_telemetry_from_value(&empty_prompt_res, &diag, sid, "session/prompt").is_none()
        );
    }

    #[test]
    fn parses_context_tier_from_acp_config_options() {
        let session_result = json!({
            "sessionId": "s-ctx",
            "configOptions": [
                {
                    "id": "model",
                    "category": "model",
                    "options": [
                        { "value": "auto", "name": "auto" },
                        { "value": "gpt-6.1-sol", "name": "GPT-6.1 Sol" }
                    ]
                },
                {
                    "id": "contextTier",
                    "category": "contextTier",
                    "options": [
                        { "value": "default", "name": "Padrão" },
                        { "value": "long_context", "name": "Longo (1M)" }
                    ]
                }
            ]
        });
        let cat = parse_catalog_from_session_result(&session_result);
        assert_eq!(cat.context_tier_config_id.as_deref(), Some("contextTier"));
        assert_eq!(cat.models.len(), 2);
        assert_eq!(
            cat.models[0].supported_contexts,
            vec![ContextTier::Default, ContextTier::LongContext]
        );
    }

    #[test]
    fn deduplicates_fusion_models_and_parses_agent_config_option() {
        let session_result = json!({
            "sessionId": "s-dedup",
            "configOptions": [
                {
                    "id": "model",
                    "category": "model",
                    "options": [
                        { "value": "auto", "name": "Copilot Fusion" },
                        { "value": "fusion", "name": "Copilot Fusion" },
                        { "value": "gpt-5.4", "name": "GPT-5.4" },
                        { "value": "gpt-5.4", "name": "GPT-5.4" }
                    ]
                },
                {
                    "id": "agent",
                    "category": "_agent",
                    "options": [
                        { "value": "", "name": "Copilot" },
                        { "value": "qa-bot", "name": "qa-bot" }
                    ]
                }
            ]
        });
        let cat = parse_catalog_from_session_result(&session_result);
        assert_eq!(cat.agent_config_id.as_deref(), Some("agent"));
        assert_eq!(cat.models.len(), 2);
        assert_eq!(cat.models.iter().filter(|m| m.is_fusion).count(), 1);
        assert_eq!(cat.models[0].id, "auto");
        assert_eq!(cat.models[1].id, "gpt-5.4");
    }
}
