#[cfg(test)]
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    evaluate_auto_permission, is_destructive_command, AgentEvent, BackendError, CopilotBackend,
    LoginEvent, LoginMode, PromptRequest,
};
use crate::core::models::{
    ActivityKind, ActivityStatus, ApprovalStatus, AuthState, CatalogState, ContextTier,
    CopilotQuotaInfo, EffortLevel, ModelSpec, PermissionDecision, PermissionRequest, PlanChecklist,
    PlanStep, PlanStepStatus, SlashCommandSpec, TurnTelemetry,
};

/// Backend determinístico (`--mock`) para testes automatizados e validação da UI sem login.
#[derive(Debug, Default, Clone)]
pub struct MockBackend;

impl MockBackend {
    pub fn sample_catalog() -> CatalogState {
        CatalogState {
            models: vec![
                ModelSpec {
                    id: String::from("auto"),
                    name: String::from("Copilot Fusion"),
                    description: String::from(
                        "Roteamento inteligente da assinatura com controle de esforço.",
                    ),
                    is_fusion: true,
                    supported_efforts: vec![
                        EffortLevel::Standard,
                        EffortLevel::High,
                        EffortLevel::Max,
                    ],
                    default_effort: Some(EffortLevel::Standard),
                    supported_contexts: vec![ContextTier::Default, ContextTier::LongContext],
                    badge: Some(String::from("Fusion")),
                },
                ModelSpec {
                    id: String::from("gpt-6-luna"),
                    name: String::from("GPT-6 Luna"),
                    description: String::from("Modelo rápido e equilibrado para código diário."),
                    is_fusion: false,
                    supported_efforts: vec![EffortLevel::Low, EffortLevel::Medium, EffortLevel::High],
                    default_effort: Some(EffortLevel::Medium),
                    supported_contexts: vec![ContextTier::Default],
                    badge: Some(String::from("Copilot")),
                },
                ModelSpec {
                    id: String::from("gpt-6.1-sol"),
                    name: String::from("GPT-6.1 Sol"),
                    description: String::from("Raciocínio profundo para arquitetura e refatoração."),
                    is_fusion: false,
                    supported_efforts: vec![
                        EffortLevel::Medium,
                        EffortLevel::High,
                        EffortLevel::Max,
                    ],
                    default_effort: Some(EffortLevel::High),
                    supported_contexts: vec![ContextTier::Default, ContextTier::LongContext],
                    badge: Some(String::from("Pro")),
                },
                ModelSpec {
                    id: String::from("gpt-6-astra"),
                    name: String::from("GPT-6 Astra"),
                    description: String::from("Alta velocidade para edições pontuais e testes."),
                    is_fusion: false,
                    supported_efforts: vec![],
                    default_effort: None,
                    supported_contexts: vec![ContextTier::Default],
                    badge: None,
                },
                ModelSpec {
                    id: String::from("claude-sonnet-5.5"),
                    name: String::from("Claude Sonnet 5.5"),
                    description: String::from("Excelente em análise de código e diffs longos."),
                    is_fusion: false,
                    supported_efforts: vec![EffortLevel::Medium, EffortLevel::High],
                    default_effort: Some(EffortLevel::Medium),
                    supported_contexts: vec![ContextTier::Default, ContextTier::LongContext],
                    badge: Some(String::from("Copilot")),
                },
            ],
            model_config_id: Some(String::from("model")),
            effort_config_id: Some(String::from("reasoning_effort")),
            fusion_tier_config_id: Some(String::from("fusionTier")),
            context_tier_config_id: Some(String::from("contextTier")),
            agent_config_id: Some(String::from("agent")),
            available_commands: vec![
                SlashCommandSpec {
                    name: String::from("plan"),
                    description: String::from("Criar plano antes de editar"),
                    hint: Some(String::from("objetivo")),
                },
                SlashCommandSpec {
                    name: String::from("review"),
                    description: String::from("Revisar alterações atuais"),
                    hint: Some(String::from("instruções")),
                },
                SlashCommandSpec {
                    name: String::from("compact"),
                    description: String::from("Compactar histórico da sessão"),
                    hint: None,
                },
            ],
        }
    }

    async fn sleep_or_cancel(ms: u64, cancel: &CancellationToken) -> bool {
        tokio::select! {
            _ = cancel.cancelled() => true,
            _ = tokio::time::sleep(Duration::from_millis(ms)) => false,
        }
    }
}

#[async_trait]
impl CopilotBackend for MockBackend {
    async fn check_auth_and_discover(&self) -> (AuthState, CatalogState) {
        (AuthState::MockMode, Self::sample_catalog())
    }

    async fn send_prompt(
        &self,
        req: PromptRequest,
        tx: mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
    ) -> Result<(), BackendError> {
        let turn_started = tokio::time::Instant::now();
        let session_id = req.session_id;
        let _ = tx.send(AgentEvent::RemoteSessionBound {
            session_id,
            remote_session_id: req
                .remote_session_id
                .unwrap_or_else(|| format!("mock-{}", Uuid::new_v4())),
        });

        let is_fusion = req.model_id == "auto" || req.model_id.eq_ignore_ascii_case("fusion");
        let simulated_credits = match req.effort {
            EffortLevel::Low | EffortLevel::Standard => 0.35,
            EffortLevel::Medium | EffortLevel::High => 0.75,
            EffortLevel::Max => 1.25,
        };
        let input_tokens = 3_400 + (req.prompt.len() as u64 * 2);
        let output_tokens = 480;
        let cached_tokens = 1_850;
        let mut telemetry = TurnTelemetry {
            model_used: Some(if is_fusion {
                format!("Copilot Fusion ({})", req.effort.label())
            } else {
                req.model_id.clone()
            }),
            fusion_submodel: if is_fusion {
                Some(String::from("GPT-6.1 Sol"))
            } else {
                None
            },
            fusion_routing_note: if is_fusion {
                Some(String::from(
                    "Copilot Fusion selected GPT-6.1 Sol for this task",
                ))
            } else {
                None
            },
            credits: Some(simulated_credits),
            input_tokens: Some(input_tokens),
            output_tokens: Some(output_tokens),
            cached_tokens: Some(cached_tokens),
            context_used: Some(18_420 + (req.prompt.len() as u64 * 3)),
            context_limit: Some(128_000),
            duration_ms: 0,
            completed_at: None,
        };
        let _ = tx.send(AgentEvent::TelemetryUpdated {
            session_id,
            telemetry: telemetry.clone(),
        });

        let _ = tx.send(AgentEvent::StatusSummary {
            session_id,
            summary: String::from("Analisando contexto..."),
        });

        let _ = tx.send(AgentEvent::PlanUpdated {
            session_id,
            plan: PlanChecklist {
                steps: vec![
                    PlanStep {
                        id: String::from("p1"),
                        content: String::from("Inspecionar workspace e anexos"),
                        status: PlanStepStatus::InProgress,
                    },
                    PlanStep {
                        id: String::from("p2"),
                        content: String::from("Validar comandos e permissões"),
                        status: PlanStepStatus::Pending,
                    },
                    PlanStep {
                        id: String::from("p3"),
                        content: String::from("Gerar resposta estruturada"),
                        status: PlanStepStatus::Pending,
                    },
                ],
            },
        });

        let thought_id = format!("thought-{}", Uuid::new_v4());
        let _ = tx.send(AgentEvent::ActivityStarted {
            session_id,
            activity_id: thought_id.clone(),
            kind: ActivityKind::Thinking,
            title: format!("Planejando com {} ({})", req.model_id, req.effort.label()),
            detail: format!("Diretório: {}", req.working_dir.display()),
            file_path: None,
        });

        let thought_chunks = [
            "**Analisando workspace**\n\nInspecionando arquivos do projeto e dependências configuradas no manifesto.\n\n",
            "**Planejando alterações**\n\nVerificando plano de execução, diffs e necessidades de permissão antes de rodar comandos.\n",
        ];
        for chunk in thought_chunks {
            if Self::sleep_or_cancel(90, &cancel).await {
                let _ = tx.send(AgentEvent::Cancelled { session_id });
                return Err(BackendError::Cancelled);
            }
            let _ = tx.send(AgentEvent::ThoughtDelta {
                session_id,
                text: chunk.to_string(),
            });
        }
        let _ = tx.send(AgentEvent::ActivityUpdated {
            session_id,
            activity_id: thought_id,
            status: ActivityStatus::Completed,
            title: None,
            file_path: None,
            additions: 0,
            deletions: 0,
            output_preview: String::new(),
        });

        for att in &req.attachments {
            let read_id = format!("read-{}", Uuid::new_v4());
            let _ = tx.send(AgentEvent::ActivityStarted {
                session_id,
                activity_id: read_id.clone(),
                kind: ActivityKind::ReadFile,
                title: format!("Lendo {}", att.display_name),
                detail: att.abs_path.display().to_string(),
                file_path: Some(att.abs_path.clone()),
            });
            if Self::sleep_or_cancel(60, &cancel).await {
                let _ = tx.send(AgentEvent::Cancelled { session_id });
                return Err(BackendError::Cancelled);
            }
            let _ = tx.send(AgentEvent::ActivityUpdated {
                session_id,
                activity_id: read_id,
                status: ActivityStatus::Completed,
                title: None,
                file_path: None,
                additions: 0,
                deletions: 0,
                output_preview: format!("Anexo carregado ({})", att.display_name),
            });
        }

        // Simula pedido de permissão para comando ou edição
        let simulated_cmd = if req.prompt.to_ascii_lowercase().contains("rm -rf /") {
            "rm -rf /tmp/unsafe-test && rm -rf /".to_string()
        } else {
            "cargo check --message-format=short".to_string()
        };
        let tool_name = "shell";
        let destructive = is_destructive_command(&simulated_cmd, &req.blocked_patterns);
        let auto = evaluate_auto_permission(
            req.permission_mode,
            tool_name,
            &simulated_cmd,
            &req.session_allowed_tools,
            &req.blocked_patterns,
        );

        let cmd_activity_id = format!("cmd-{}", Uuid::new_v4());
        let _ = tx.send(AgentEvent::ActivityStarted {
            session_id,
            activity_id: cmd_activity_id.clone(),
            kind: ActivityKind::RunCommand,
            title: String::from("Validar compilação do workspace"),
            detail: simulated_cmd.clone(),
            file_path: None,
        });

        let approved = match auto {
            Some(true) => {
                let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                    session_id,
                    activity_id: cmd_activity_id.clone(),
                    approval_status: ApprovalStatus::AutoApproved,
                });
                let _ = tx.send(AgentEvent::AutoApproved {
                    session_id,
                    tool_name: tool_name.to_string(),
                    target: simulated_cmd.clone(),
                });
                true
            }
            Some(false) => {
                let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                    session_id,
                    activity_id: cmd_activity_id.clone(),
                    approval_status: ApprovalStatus::Rejected,
                });
                false
            }
            None => {
                let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                    session_id,
                    activity_id: cmd_activity_id.clone(),
                    approval_status: ApprovalStatus::Pending,
                });
                let _ = tx.send(AgentEvent::StatusSummary {
                    session_id,
                    summary: String::from("Aguardando aprovação"),
                });
                let (resp_tx, resp_rx) = oneshot::channel::<PermissionDecision>();
                let perm_req = PermissionRequest {
                    id: Uuid::new_v4().to_string(),
                    session_id,
                    tool_name: tool_name.to_string(),
                    title: if destructive {
                        String::from("Comando potencialmente destrutivo detectado")
                    } else {
                        String::from("Executar comando no workspace")
                    },
                    target: simulated_cmd.clone(),
                    command_or_diff: simulated_cmd.clone(),
                    is_destructive: destructive,
                    reason: if destructive {
                        Some(String::from(
                            "Bloqueado automaticamente mesmo no modo Autopilot.",
                        ))
                    } else {
                        None
                    },
                };

                let _ = tx.send(AgentEvent::PermissionRequested {
                    session_id,
                    request: perm_req,
                    responder: resp_tx,
                });

                let decision = tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = tx.send(AgentEvent::Cancelled { session_id });
                        return Err(BackendError::Cancelled);
                    }
                    res = resp_rx => {
                        res.unwrap_or(PermissionDecision::Reject {
                            instruction: Some(String::from("Canal de permissão encerrado (fail-closed)")),
                        })
                    }
                };

                match decision {
                    PermissionDecision::AllowOnce => {
                        let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                            session_id,
                            activity_id: cmd_activity_id.clone(),
                            approval_status: ApprovalStatus::ApprovedOnce,
                        });
                        true
                    }
                    PermissionDecision::AllowSession => {
                        let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                            session_id,
                            activity_id: cmd_activity_id.clone(),
                            approval_status: ApprovalStatus::ApprovedSession,
                        });
                        true
                    }
                    PermissionDecision::Reject { instruction } => {
                        let _ = tx.send(AgentEvent::ActivityApprovalUpdated {
                            session_id,
                            activity_id: cmd_activity_id.clone(),
                            approval_status: ApprovalStatus::Rejected,
                        });
                        let note = instruction.unwrap_or_else(|| String::from("Negado pelo usuário"));
                        let _ = tx.send(AgentEvent::ActivityUpdated {
                            session_id,
                            activity_id: cmd_activity_id,
                            status: ActivityStatus::Denied,
                            title: None,
                            file_path: None,
                            additions: 0,
                            deletions: 0,
                            output_preview: note.clone(),
                        });
                        let _ = tx.send(AgentEvent::MessageDelta {
                            session_id,
                            text: format!(
                                "Execução de `{simulated_cmd}` foi **rejeitada**: {note}.\n\nPosso seguir por outra abordagem se preferir."
                            ),
                        });
                        telemetry.duration_ms = turn_started.elapsed().as_millis().max(80) as u64;
                        telemetry.completed_at = Some(Utc::now());
                        let _ = tx.send(AgentEvent::Completed {
                            session_id,
                            stop_reason: Some(String::from("rejected")),
                            telemetry: Some(telemetry),
                        });
                        return Ok(());
                    }
                }
            }
        };

        if !approved {
            let _ = tx.send(AgentEvent::ActivityUpdated {
                session_id,
                activity_id: cmd_activity_id,
                status: ActivityStatus::Denied,
                title: None,
                file_path: None,
                additions: 0,
                deletions: 0,
                output_preview: String::from("Negado pela política de sessão"),
            });
            telemetry.duration_ms = turn_started.elapsed().as_millis().max(80) as u64;
            telemetry.completed_at = Some(Utc::now());
            let _ = tx.send(AgentEvent::Completed {
                session_id,
                stop_reason: Some(String::from("denied")),
                telemetry: Some(telemetry),
            });
            return Ok(());
        }

        let _ = tx.send(AgentEvent::StatusSummary {
            session_id,
            summary: String::from("Executando validação..."),
        });
        let _ = tx.send(AgentEvent::PlanUpdated {
            session_id,
            plan: PlanChecklist {
                steps: vec![
                    PlanStep {
                        id: String::from("p1"),
                        content: String::from("Inspecionar workspace e anexos"),
                        status: PlanStepStatus::Completed,
                    },
                    PlanStep {
                        id: String::from("p2"),
                        content: String::from("Validar comandos e permissões"),
                        status: PlanStepStatus::InProgress,
                    },
                    PlanStep {
                        id: String::from("p3"),
                        content: String::from("Gerar resposta estruturada"),
                        status: PlanStepStatus::Pending,
                    },
                ],
            },
        });

        if Self::sleep_or_cancel(120, &cancel).await {
            let _ = tx.send(AgentEvent::Cancelled { session_id });
            return Err(BackendError::Cancelled);
        }

        let _ = tx.send(AgentEvent::ActivityUpdated {
            session_id,
            activity_id: cmd_activity_id.clone(),
            status: ActivityStatus::Running,
            title: None,
            file_path: None,
            additions: 0,
            deletions: 0,
            output_preview: format!(
                "$ {simulated_cmd}\n   Compiling uga_window v0.1.0 ({})\n",
                req.working_dir.display()
            ),
        });
        if Self::sleep_or_cancel(90, &cancel).await {
            let _ = tx.send(AgentEvent::Cancelled { session_id });
            return Err(BackendError::Cancelled);
        }
        let _ = tx.send(AgentEvent::ActivityUpdated {
            session_id,
            activity_id: cmd_activity_id,
            status: ActivityStatus::Completed,
            title: None,
            file_path: None,
            additions: 0,
            deletions: 0,
            output_preview: format!(
                "$ {simulated_cmd}\n   Compiling uga_window v0.1.0 ({})\n    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.42s — long_diagnostic_line_example=abcdefghijklmnopqrstuvwxyz0123456789_verification_overflow_guard\n<shellId: 0 completed with exit code 0>",
                req.working_dir.display()
            ),
        });

        let edit_activity_id = format!("edit-{}", Uuid::new_v4());
        let _ = tx.send(AgentEvent::ActivityStarted {
            session_id,
            activity_id: edit_activity_id.clone(),
            kind: ActivityKind::EditFile,
            title: String::from("Editando NoteCard.vue"),
            detail: String::from("src/components/NoteCard.vue"),
            file_path: Some(req.working_dir.join("src/components/NoteCard.vue")),
        });
        if Self::sleep_or_cancel(70, &cancel).await {
            let _ = tx.send(AgentEvent::Cancelled { session_id });
            return Err(BackendError::Cancelled);
        }
        let _ = tx.send(AgentEvent::ActivityUpdated {
            session_id,
            activity_id: edit_activity_id,
            status: ActivityStatus::Completed,
            title: Some(String::from("Editando NoteCard.vue")),
            file_path: Some(req.working_dir.join("src/components/NoteCard.vue")),
            additions: 4,
            deletions: 1,
            output_preview: String::from(
                "=== src/components/NoteCard.vue ===\n@@ -12,4 +12,7 @@\n   <article class=\"note-card\">\n-    <h3>{{ note.title }}</h3>\n+    <div class=\"note-card__header\">\n+      <h3>{{ note.title }}</h3>\n+      <span class=\"badge\">Markdown</span>\n+    </div>\n   </article>",
            ),
        });

        let attachment_summary = if req.attachments.is_empty() {
            String::from("nenhum arquivo anexado")
        } else {
            req.attachments
                .iter()
                .map(|a| format!("`{}`", a.display_name))
                .collect::<Vec<_>>()
                .join(", ")
        };

        let response = format!(
            "### Resumo do Copilot (`{}` · `{}`)\n\n\
            Recebi sua solicitação: *{}*\n\n\
            - **Modo:** {}\n\
            - **Anexos:** {}\n\n\
            ```rust\n\
            pub fn status_portatil() -> &'static str {{\n\
                \"UgaWindow pronto em ./data/\"\n\
            }}\n\
            ```\n\n\
            Você pode inspecionar [src/main.rs](src/main.rs#L1) ou testar o painel **Changes** e **Runner** à direita.",
            req.model_id,
            req.effort.label(),
            req.prompt.trim(),
            req.permission_mode.label(),
            attachment_summary
        );

        for chunk in response.as_bytes().chunks(28) {
            if Self::sleep_or_cancel(20, &cancel).await {
                let _ = tx.send(AgentEvent::Cancelled { session_id });
                return Err(BackendError::Cancelled);
            }
            let text = String::from_utf8_lossy(chunk).to_string();
            let _ = tx.send(AgentEvent::MessageDelta { session_id, text });
        }

        let _ = tx.send(AgentEvent::PlanUpdated {
            session_id,
            plan: PlanChecklist {
                steps: vec![
                    PlanStep {
                        id: String::from("p1"),
                        content: String::from("Inspecionar workspace e anexos"),
                        status: PlanStepStatus::Completed,
                    },
                    PlanStep {
                        id: String::from("p2"),
                        content: String::from("Validar comandos e permissões"),
                        status: PlanStepStatus::Completed,
                    },
                    PlanStep {
                        id: String::from("p3"),
                        content: String::from("Gerar resposta estruturada"),
                        status: PlanStepStatus::Completed,
                    },
                ],
            },
        });
        telemetry.duration_ms = turn_started.elapsed().as_millis().max(120) as u64;
        telemetry.completed_at = Some(Utc::now());
        let _ = tx.send(AgentEvent::Completed {
            session_id,
            stop_reason: Some(String::from("end_turn")),
            telemetry: Some(telemetry),
        });
        Ok(())
    }

    async fn start_login(
        &self,
        _mode: LoginMode,
        tx: mpsc::UnboundedSender<LoginEvent>,
        _cancel: CancellationToken,
    ) -> Result<(), BackendError> {
        let _ = tx.send(LoginEvent::Status(String::from(
            "Modo --mock ativo: login simulado concluído.",
        )));
        let _ = tx.send(LoginEvent::Completed);
        Ok(())
    }

    async fn fetch_quota_info(&self) -> CopilotQuotaInfo {
        CopilotQuotaInfo {
            account_login: Some(String::from("@dev-mock")),
            plan_name: Some(String::from("Copilot Pro+")),
            quota_used: Some(142.5),
            quota_limit: Some(500.0),
            quota_unit: Some(String::from("AI Credits")),
            percent_used: Some(28.5),
            reset_date: Some(String::from("01/01/2027")),
            fusion_discount_note: Some(String::from(
                "Copilot Fusion ativo (Standard · otimização de créditos)",
            )),
            source_note: String::from("Simulado (--mock)"),
            fetched_at: Some(Utc::now()),
            loading: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::PermissionMode;

    #[tokio::test]
    async fn mock_backend_permission_allow_and_reject() {
        let backend = MockBackend;
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::unbounded_channel();

        let req = PromptRequest {
            session_id: Uuid::new_v4(),
            remote_session_id: None,
            working_dir: PathBuf::from("."),
            prompt: String::from("Validar projeto"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::High,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Manual,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };

        let handle = tokio::spawn(async move { backend.send_prompt(req, tx, cancel).await });

        let mut saw_completed = false;
        let mut saw_message = false;
        while let Some(ev) = rx.recv().await {
            match ev {
                AgentEvent::PermissionRequested { responder, .. } => {
                    let _ = responder.send(PermissionDecision::AllowOnce);
                }
                AgentEvent::MessageDelta { text, .. } if !text.is_empty() => {
                    saw_message = true;
                }
                AgentEvent::Completed { .. } => {
                    saw_completed = true;
                    break;
                }
                _ => {}
            }
        }

        handle.await.expect("join").expect("mock ok");
        assert!(saw_completed);
        assert!(saw_message);
    }

    #[tokio::test]
    async fn mock_backend_autopilot_blocks_destructive_command() {
        let backend = MockBackend;
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::unbounded_channel();

        let req = PromptRequest {
            session_id: Uuid::new_v4(),
            remote_session_id: None,
            working_dir: PathBuf::from("."),
            prompt: String::from("teste rm -rf /"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::Standard,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Autopilot,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };

        let handle = tokio::spawn(async move { backend.send_prompt(req, tx, cancel).await });

        let mut asked_permission = false;
        while let Some(ev) = rx.recv().await {
            if let AgentEvent::PermissionRequested {
                request, responder, ..
            } = ev
            {
                asked_permission = request.is_destructive;
                let _ = responder.send(PermissionDecision::Reject {
                    instruction: Some(String::from("Bloqueado no teste")),
                });
            } else if matches!(ev, AgentEvent::Completed { .. }) {
                break;
            }
        }

        handle.await.expect("join").expect("mock ok");
        assert!(asked_permission);
    }

    #[tokio::test]
    async fn mock_backend_emits_simulated_telemetry_and_supports_steer_cancel() {
        let backend = MockBackend;
        let sid = Uuid::new_v4();

        // Turno 1: cancelado via Steer após streaming inicial
        let cancel1 = CancellationToken::new();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let req1 = PromptRequest {
            session_id: sid,
            remote_session_id: None,
            working_dir: PathBuf::from("."),
            prompt: String::from("Tarefa longa inicial"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::High,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Autopilot,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };

        let cancel_trigger = cancel1.clone();
        let handle1 = tokio::spawn(async move { backend.send_prompt(req1, tx1, cancel1).await });

        let mut saw_fusion_note = false;
        while let Some(ev) = rx1.recv().await {
            match ev {
                AgentEvent::TelemetryUpdated { telemetry, .. } => {
                    if telemetry.fusion_submodel.as_deref() == Some("GPT-6.1 Sol") {
                        saw_fusion_note = true;
                    }
                }
                AgentEvent::ThoughtDelta { .. } => {
                    cancel_trigger.cancel();
                }
                AgentEvent::Cancelled { .. } => break,
                _ => {}
            }
        }
        let res1 = tokio::time::timeout(Duration::from_millis(1500), handle1)
            .await
            .expect("steer cancel must settle quickly")
            .expect("join");
        assert!(matches!(res1, Err(BackendError::Cancelled)));
        assert!(saw_fusion_note);

        // Turno 2: Steer redireciona imediatamente na mesma sessão e conclui com telemetria completa
        let cancel2 = CancellationToken::new();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        let req2 = PromptRequest {
            session_id: sid,
            remote_session_id: Some(String::from("mock-session-1")),
            working_dir: PathBuf::from("."),
            prompt: String::from("Novo prompt via Steer"),
            attachments: vec![],
            model_id: String::from("auto"),
            effort: EffortLevel::Standard,
            context_tier: ContextTier::Default,
            permission_mode: PermissionMode::Autopilot,
            agent_mode: String::from("agent"),
            session_allowed_tools: vec![],
            blocked_patterns: vec![],
        };
        let handle2 = tokio::spawn(async move { MockBackend.send_prompt(req2, tx2, cancel2).await });

        let mut completed_telemetry = None;
        while let Some(ev) = rx2.recv().await {
            if let AgentEvent::Completed { telemetry, .. } = ev {
                completed_telemetry = telemetry;
                break;
            }
        }
        handle2.await.expect("join2").expect("turn 2 ok");
        let t = completed_telemetry.expect("telemetry present");
        assert_eq!(t.fusion_submodel.as_deref(), Some("GPT-6.1 Sol"));
        assert!(t.credits.is_some());
        assert!(t.input_tokens.is_some());
        assert!(t.output_tokens.is_some());
        assert!(t.context_used.is_some());
        assert!(t.context_limit.is_some());
        assert!(t.duration_ms > 0);
    }
}
