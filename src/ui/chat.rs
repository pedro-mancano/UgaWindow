use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use egui::{pos2, vec2, Color32, CornerRadius, Margin, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config as MatcherConfig, Matcher, Utf32Str};
use uuid::Uuid;

use super::icons::{draw_icon, icon_button, paint_spinner, Icon};
use super::theme::{
    danger_button, font_medium, font_semibold, primary_button, secondary_button,
    SyntaxHighlighter, ThemePalette,
};
use crate::core::models::{
    ActivityKind, ActivityStatus, AgentActivity, AssistantBlock, AuthState, AutomationItem,
    CatalogState, EffortLevel, FileAttachment, MessageRole, PermissionDecision, PermissionMode,
    PermissionRequest, PlanChecklist, PlanStepStatus, Project, PromptQueueState, Session,
    SessionStatus, SessionUsage, TurnTelemetry,
};
use crate::copilot::LoginMode;
use crate::customizations::{AgentItem, SkillItem};
use crate::workspace::indexer::{IndexedFile, WorkspaceIndex};

pub struct PendingPermissionView {
    pub request: PermissionRequest,
    pub reject_note: String,
}

#[derive(Default)]
pub struct LoginUiState {
    pub in_progress: bool,
    pub verification_uri: Option<String>,
    pub user_code: Option<String>,
    pub status_lines: Vec<String>,
}

pub struct ComposerState {
    pub draft: String,
    pub attachments: Vec<FileAttachment>,
    pub at_popup_open: bool,
    pub at_query: String,
    pub at_selected_idx: usize,
    pub slash_popup_open: bool,
    pub slash_query: String,
    pub slash_selected_idx: usize,
    pub live_step_expanded: bool,
    pub stick_to_bottom: bool,
    pub scroll_to_bottom_requested: bool,
    pub metrics_popover_open: bool,
}

impl Default for ComposerState {
    fn default() -> Self {
        Self {
            draft: String::new(),
            attachments: Vec::new(),
            at_popup_open: false,
            at_query: String::new(),
            at_selected_idx: 0,
            slash_popup_open: false,
            slash_query: String::new(),
            slash_selected_idx: 0,
            live_step_expanded: false,
            stick_to_bottom: true,
            scroll_to_bottom_requested: false,
            metrics_popover_open: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashCategory {
    Command,
    Skill,
    Automation,
}

impl SlashCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Command => "Comando",
            Self::Skill => "Skill",
            Self::Automation => "Automação",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommandExec {
    SetPlanMode(Uuid),
    SetAgentMode(Uuid),
    NewSession,
    ClearSession(Uuid),
    OpenDiff,
    CompactSession(Uuid),
    OpenSettings,
    RunAutomation(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashPayload {
    Exec(SlashCommandExec),
    InsertText(String),
}

#[derive(Debug, Clone)]
pub struct SlashItem {
    pub trigger: String,
    pub title: String,
    pub description: String,
    pub category: SlashCategory,
    pub payload: SlashPayload,
}

pub fn filter_slash_items(
    query: &str,
    session_id: Uuid,
    skills: &[SkillItem],
    automations: &[AutomationItem],
) -> Vec<SlashItem> {
    let mut all = vec![
        SlashItem {
            trigger: String::from("/plan"),
            title: String::from("/plan"),
            description: String::from("Alternar sessão para modo Plan"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::SetPlanMode(session_id)),
        },
        SlashItem {
            trigger: String::from("/agent"),
            title: String::from("/agent"),
            description: String::from("Alternar sessão para modo Agent"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::SetAgentMode(session_id)),
        },
        SlashItem {
            trigger: String::from("/new"),
            title: String::from("/new"),
            description: String::from("Criar nova sessão no projeto atual"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::NewSession),
        },
        SlashItem {
            trigger: String::from("/clear"),
            title: String::from("/clear"),
            description: String::from("Limpar e reiniciar conversa"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::ClearSession(session_id)),
        },
        SlashItem {
            trigger: String::from("/diff"),
            title: String::from("/diff"),
            description: String::from("Abrir aba Changes no painel direito"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::OpenDiff),
        },
        SlashItem {
            trigger: String::from("/compact"),
            title: String::from("/compact"),
            description: String::from("Solicitar compactação/resumo do contexto"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::CompactSession(session_id)),
        },
        SlashItem {
            trigger: String::from("/settings"),
            title: String::from("/settings"),
            description: String::from("Abrir configurações do UgaWindow"),
            category: SlashCategory::Command,
            payload: SlashPayload::Exec(SlashCommandExec::OpenSettings),
        },
    ];

    for sk in skills {
        all.push(SlashItem {
            trigger: format!("/{}", sk.name),
            title: format!("/{}", sk.name),
            description: sk.description.clone(),
            category: SlashCategory::Skill,
            payload: SlashPayload::InsertText(format!(
                "Use a skill `{}`: ",
                sk.name
            )),
        });
    }

    for auto in automations {
        let slug = auto
            .title
            .trim()
            .to_ascii_lowercase()
            .replace(' ', "-");
        all.push(SlashItem {
            trigger: format!("/{slug}"),
            title: auto.title.clone(),
            description: auto.prompt.chars().take(60).collect(),
            category: SlashCategory::Automation,
            payload: SlashPayload::Exec(SlashCommandExec::RunAutomation(auto.id)),
        });
    }

    let q = query.trim();
    if q.is_empty() {
        return all;
    }

    let mut matcher = Matcher::new(MatcherConfig::DEFAULT);
    let pattern = Pattern::parse(q, CaseMatching::Ignore, Normalization::Smart);
    let mut scored: Vec<(u32, SlashItem)> = all
        .into_iter()
        .filter_map(|item| {
            let hay = format!("{} {} {}", item.trigger, item.title, item.description);
            let mut buf = Vec::new();
            let score = pattern.score(Utf32Str::new(&hay, &mut buf), &mut matcher)?;
            Some((score, item))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().map(|(_, item)| item).collect()
}

pub enum ChatAction {
    StartLogin(LoginMode),
    RecheckAuth,
    OpenFolder,
    SwitchProjectSession(Uuid),
    CreateWorktreeSession(Uuid),
    PickAttachmentFile,
    SendPrompt {
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
    },
    EnqueuePrompt {
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
    },
    SteerPrompt {
        session_id: Uuid,
        prompt: String,
        attachments: Vec<FileAttachment>,
    },
    SteerQueuedPrompt {
        session_id: Uuid,
        item_id: Uuid,
    },
    EditQueuedPrompt {
        session_id: Uuid,
        item_id: Uuid,
    },
    RemoveQueuedPrompt {
        session_id: Uuid,
        item_id: Uuid,
    },
    ResumeQueue(Uuid),
    RestartSession(Uuid),
    RunSlashCommand(SlashCommandExec),
    CancelTurn(Uuid),
    RespondPermission {
        session_id: Uuid,
        request_id: String,
        decision: PermissionDecision,
    },
    SelectAgentMode {
        session_id: Uuid,
        agent_mode: String,
    },
    SelectModel {
        session_id: Uuid,
        model_id: String,
    },
    SelectEffort {
        session_id: Uuid,
        effort: EffortLevel,
    },
    ToggleAutopilot(Uuid),
    OpenFile {
        path: PathBuf,
        line: Option<usize>,
    },
}

fn centered_column(ui: &mut Ui, max_width: f32, add_contents: impl FnOnce(&mut Ui)) {
    let avail = ui.available_width();
    let col_w = (avail - 32.0).clamp(240.0, max_width);
    let side_pad = ((avail - col_w) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        if side_pad > 0.0 {
            ui.add_space(side_pad);
        }
        ui.allocate_ui_with_layout(
            vec2(col_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            add_contents,
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render_chat_panel(
    ui: &mut Ui,
    auth: &AuthState,
    login_ui: &mut LoginUiState,
    catalog: &CatalogState,
    projects: &[Project],
    session: Option<&mut Session>,
    queue: Option<&PromptQueueState>,
    current_branch: Option<&str>,
    git_available: bool,
    custom_agents: &[AgentItem],
    custom_skills: &[SkillItem],
    automations: &[AutomationItem],
    timeline_max_width: f32,
    send_on_enter: bool,
    turn_elapsed_secs: Option<u64>,
    pending_perm: Option<&mut PendingPermissionView>,
    composer: &mut ComposerState,
    index: Option<&WorkspaceIndex>,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
) -> Vec<ChatAction> {
    let mut actions = Vec::new();
    let max_col_width = timeline_max_width.clamp(560.0, 1280.0);

    if matches!(
        auth,
        AuthState::Unauthenticated { .. } | AuthState::BinaryMissing { .. }
    ) {
        centered_column(ui, max_col_width, |ui| {
            render_auth_card(ui, auth, login_ui, p, &mut actions);
        });
        ui.add_space(8.0);
    }

    let Some(session) = session else {
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(90.0);
                draw_icon(ui, Icon::Logo, 36.0, p.accent_bar);
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new("O que vamos construir?")
                        .font(font_semibold(22.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Abra uma pasta de projeto para iniciar uma sessão com o GitHub Copilot.",
                    )
                    .color(p.text_secondary),
                );
                ui.add_space(16.0);
                if ui.add(primary_button("+ Abrir Pasta (Ctrl+O)", p)).clicked() {
                    actions.push(ChatAction::OpenFolder);
                }
            });
        });
        return actions;
    };

    let empty_queue = PromptQueueState::default();
    let queue_ref = queue.unwrap_or(&empty_queue);

    // Header discreto da sessão quando há histórico ou atividade
    let show_session_header = !session.messages.is_empty() || session.status != SessionStatus::Idle;
    if show_session_header {
        centered_column(ui, max_col_width, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    egui::RichText::new(&session.title)
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let restart_btn = egui::Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                draw_icon(ui, Icon::Refresh, 11.5, p.text_secondary);
                                ui.label(
                                    egui::RichText::new("Recomeçar")
                                        .font(font_medium(11.5))
                                        .color(p.text_secondary),
                                );
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_text("Iniciar uma nova conversa limpa neste projeto");
                    if restart_btn.clicked() {
                        actions.push(ChatAction::RestartSession(session.id));
                    }
                });
            });
            ui.add_space(2.0);
        });
    }

    let line_count = composer.draft.lines().count().max(1).clamp(2, 6);
    let queue_reserved = if queue_ref.is_empty() {
        0.0
    } else {
        38.0 + (queue_ref.items.len().min(3) as f32 * 30.0)
    };
    let composer_reserved = 112.0
        + (line_count as f32 * 19.0)
        + if composer.attachments.is_empty() {
            0.0
        } else {
            32.0
        }
        + queue_reserved;
    let timeline_height = (ui.available_height() - composer_reserved).max(160.0);

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), timeline_height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            if session.messages.is_empty() && pending_perm.is_none() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space((timeline_height * 0.28).max(24.0));
                        draw_icon(ui, Icon::Logo, 34.0, p.accent_bar);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("O que vamos construir?")
                                .font(font_semibold(24.0))
                                .color(p.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Workspace: {}",
                                session.working_dir.display()
                            ))
                            .font(font_medium(12.5))
                            .color(p.text_secondary),
                        );
                    });
                });
            } else {
                let scroll_out = ScrollArea::vertical()
                    .id_salt(("chat_timeline", session.id))
                    .auto_shrink([false, false])
                    .stick_to_bottom(composer.stick_to_bottom)
                    .show(ui, |ui| {
                        centered_column(ui, max_col_width, |ui| {
                            let working_dir = session.working_dir.clone();
                            for msg in &mut session.messages {
                                ui.add_space(12.0);
                                match msg.role {
                                    MessageRole::User => {
                                        render_user_message(
                                            ui,
                                            &msg.content,
                                            &msg.attachments,
                                            p,
                                            &mut actions,
                                        );
                                    }
                                    MessageRole::Assistant | MessageRole::System => {
                                        render_assistant_message(
                                            ui,
                                            msg,
                                            index,
                                            &working_dir,
                                            highlighter,
                                            p,
                                            &mut actions,
                                        );
                                    }
                                }
                            }

                            if !session.plan.steps.is_empty() {
                                ui.add_space(10.0);
                                render_plan_checklist_card(ui, &session.plan, p);
                            }

                            if let SessionStatus::Working { summary } = &session.status {
                                ui.add_space(6.0);
                                render_live_step_timer(
                                    ui,
                                    summary,
                                    turn_elapsed_secs,
                                    session.messages.last(),
                                    &mut composer.live_step_expanded,
                                    p,
                                );
                            }

                            if let Some(perm) = pending_perm {
                                ui.add_space(12.0);
                                render_permission_card(ui, perm, p, &mut actions);
                            }

                            if composer.scroll_to_bottom_requested {
                                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                                composer.scroll_to_bottom_requested = false;
                            }
                            ui.add_space(12.0);
                        });
                    });

                let at_bottom = scroll_out.state.offset.y + scroll_out.inner_rect.height()
                    >= scroll_out.content_size.y - 24.0;
                composer.stick_to_bottom = at_bottom;

                if !composer.stick_to_bottom {
                    centered_column(ui, max_col_width, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn = egui::Button::new(
                                egui::RichText::new("Voltar ao final")
                                    .font(font_medium(11.5))
                                    .color(p.text_primary),
                            )
                            .fill(p.bg_elevated)
                            .stroke(Stroke::new(1.0_f32, p.border_strong))
                            .corner_radius(CornerRadius::same(99));
                            if ui.add(btn).clicked() {
                                composer.stick_to_bottom = true;
                                composer.scroll_to_bottom_requested = true;
                            }
                        });
                    });
                }
            }
        },
    );

    ui.add_space(4.0);
    centered_column(ui, max_col_width, |ui| {
        if !queue_ref.is_empty() {
            render_queue_bar(ui, session.id, queue_ref, p, &mut actions);
            ui.add_space(6.0);
        }
        render_unified_composer(
            ui,
            projects,
            session,
            current_branch,
            git_available,
            custom_agents,
            custom_skills,
            automations,
            send_on_enter,
            catalog,
            composer,
            index,
            p,
            &mut actions,
        );
        ui.add_space(10.0);
    });

    actions
}

fn render_plan_checklist_card(ui: &mut Ui, plan: &PlanChecklist, p: &ThemePalette) {
    let completed = plan
        .steps
        .iter()
        .filter(|s| s.status == PlanStepStatus::Completed)
        .count();
    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_icon(ui, Icon::Layers, 12.5, p.accent_bar);
                ui.label(
                    egui::RichText::new(format!("Plano ({completed}/{})", plan.steps.len()))
                        .font(font_semibold(12.5))
                        .color(p.text_primary),
                );
            });
            ui.add_space(5.0);
            for step in &plan.steps {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    match step.status {
                        PlanStepStatus::Completed => {
                            draw_icon(ui, Icon::Check, 12.0, p.status_green);
                            ui.label(
                                egui::RichText::new(&step.content)
                                    .font(font_medium(12.0))
                                    .color(p.text_secondary),
                            );
                        }
                        PlanStepStatus::InProgress => {
                            paint_spinner(ui, 12.0, p.badge_work_dot);
                            ui.label(
                                egui::RichText::new(&step.content)
                                    .font(font_semibold(12.0))
                                    .color(p.text_primary),
                            );
                        }
                        PlanStepStatus::Pending => {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            ui.painter().circle_stroke(
                                rect.center(),
                                4.0,
                                Stroke::new(1.25_f32, p.text_tertiary),
                            );
                            ui.label(
                                egui::RichText::new(&step.content)
                                    .font(font_medium(12.0))
                                    .color(p.text_tertiary),
                            );
                        }
                    }
                });
            }
        });
}

fn format_elapsed_compact(secs: u64) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    if mins > 0 {
        format!("{mins}m {rem}s")
    } else {
        format!("{rem}s")
    }
}

fn render_live_step_timer(
    ui: &mut Ui,
    summary: &str,
    elapsed_secs: Option<u64>,
    last_msg: Option<&crate::core::models::ChatMessage>,
    expanded: &mut bool,
    p: &ThemePalette,
) {
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    let elapsed_str = elapsed_secs
        .map(format_elapsed_compact)
        .unwrap_or_else(|| String::from("0s"));
    let line_text = if summary.trim().is_empty() {
        format!("Executando... · {elapsed_str}")
    } else {
        format!("{summary} · {elapsed_str}")
    };

    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            paint_spinner(ui, 11.5, p.badge_work_dot);
            let lbl = ui.add(
                egui::Label::new(
                    egui::RichText::new(line_text)
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                )
                .truncate()
                .sense(Sense::click()),
            );
            draw_icon(
                ui,
                if *expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                11.0,
                p.text_tertiary,
            );
            lbl
        })
        .inner;

    if resp.clicked() {
        *expanded = !*expanded;
    }

    if *expanded {
        if let Some(msg) = last_msg {
            let active_detail = msg
                .blocks
                .iter()
                .rev()
                .find_map(|b| match b {
                    AssistantBlock::Activities(acts) => acts
                        .iter()
                        .rev()
                        .find(|a| a.status == ActivityStatus::Running),
                    AssistantBlock::Text(_) => None,
                });
            if let Some(act) = active_detail {
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("{}: {}", act.kind.label(), act.title))
                                .font(font_medium(11.5))
                                .color(p.text_primary),
                        );
                        if !act.detail.is_empty() {
                            ui.label(
                                egui::RichText::new(&act.detail)
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_tertiary),
                            );
                        }
                    });
            }
        }
    }
}

fn render_auth_card(
    ui: &mut Ui,
    auth: &AuthState,
    login_ui: &mut LoginUiState,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.status_amber))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match auth {
                AuthState::BinaryMissing { searched } => {
                    ui.label(
                        egui::RichText::new("Sidecar do GitHub Copilot não encontrado")
                            .font(font_semibold(13.5))
                            .color(p.badge_err_text),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Coloque `copilot.exe` em `./bin/` ao lado do executável. Locais verificados: {}",
                            searched
                                .iter()
                                .map(|s| s.display().to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                    );
                    ui.add_space(6.0);
                    if ui.add(secondary_button("Verificar novamente", p)).clicked() {
                        actions.push(ChatAction::RecheckAuth);
                    }
                }
                AuthState::Unauthenticated { reason } => {
                    ui.label(
                        egui::RichText::new("Conecte sua conta GitHub Copilot")
                            .font(font_semibold(14.0))
                            .color(p.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(reason)
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !login_ui.in_progress,
                                primary_button("Entrar com Código de Dispositivo", p),
                            )
                            .clicked()
                        {
                            actions.push(ChatAction::StartLogin(LoginMode::DeviceCode));
                        }
                        if ui
                            .add_enabled(
                                !login_ui.in_progress,
                                secondary_button("Entrar via Navegador", p),
                            )
                            .clicked()
                        {
                            actions.push(ChatAction::StartLogin(LoginMode::WebFlow));
                        }
                        if ui.add(secondary_button("Verificar Autenticação", p)).clicked() {
                            actions.push(ChatAction::RecheckAuth);
                        }
                    });

                    if let Some(code) = &login_ui.user_code {
                        ui.add_space(6.0);
                        let uri = login_ui
                            .verification_uri
                            .as_deref()
                            .unwrap_or("https://github.com/login/device");
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Código: {code}"))
                                    .monospace()
                                    .strong()
                                    .color(p.badge_warn_text),
                            );
                            if ui.add(secondary_button("Copiar Código", p)).clicked() {
                                ui.ctx().copy_text(code.clone());
                            }
                            ui.hyperlink_to("Abrir GitHub", uri);
                        });
                    }
                    if let Some(last) = login_ui.status_lines.last() {
                        ui.label(
                            egui::RichText::new(last)
                                .font(font_medium(11.5))
                                .color(p.text_tertiary),
                        );
                    }
                }
                _ => {}
            }
        });
}

fn render_user_message(
    ui: &mut Ui,
    content: &str,
    attachments: &[FileAttachment],
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            egui::Frame::new()
                .fill(p.bg_elevated)
                .stroke(Stroke::new(1.0_f32, p.user_msg_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_max_width((ui.available_width() * 0.85).max(260.0));
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        if !attachments.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for att in attachments {
                                    let chip = egui::Frame::new()
                                        .fill(p.bg_surface)
                                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                draw_icon(ui, Icon::File, 11.0, p.accent_bar);
                                                ui.label(
                                                    egui::RichText::new(&att.display_name)
                                                        .font(font_medium(11.5))
                                                        .color(p.accent_bar),
                                                );
                                            });
                                        });
                                    if chip.response.interact(Sense::click()).clicked() {
                                        actions.push(ChatAction::OpenFile {
                                            path: att.abs_path.clone(),
                                            line: None,
                                        });
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }
                        ui.label(
                            egui::RichText::new(content)
                                .size(13.5)
                                .color(p.text_primary),
                        );
                    });
                });
        });
    });
}

fn is_valid_openable_workspace_file(
    act: &AgentActivity,
    index: Option<&WorkspaceIndex>,
    working_dir: &Path,
) -> Option<PathBuf> {
    if matches!(
        act.kind,
        ActivityKind::Search | ActivityKind::RunCommand | ActivityKind::Thinking | ActivityKind::Plan
    ) {
        return None;
    }
    let raw = act.file_path.as_ref()?;
    let raw_str = raw.to_string_lossy();
    if raw_str.trim().is_empty()
        || raw_str.contains(['*', '?', '<', '>', '|', '\n', '\r'])
    {
        return None;
    }

    let idx = index?;
    let candidate_norm = raw_str.replace('\\', "/");
    if let Some(found) = idx.files.iter().find(|f| {
        f.abs_path == *raw
            || f.rel_display == candidate_norm
            || working_dir.join(raw) == f.abs_path
    }) {
        return Some(found.abs_path.clone());
    }
    None
}

fn render_activity_group(
    ui: &mut Ui,
    activities: &mut [AgentActivity],
    index: Option<&WorkspaceIndex>,
    working_dir: &Path,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    let bg_tl = Color32::from_rgba_unmultiplied(
        p.bg_surface.r(),
        p.bg_surface.g(),
        p.bg_surface.b(),
        150,
    );
    let resp = egui::Frame::new()
        .fill(bg_tl)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for act in activities.iter_mut() {
                let openable_path = is_valid_openable_workspace_file(act, index, working_dir);
                let icon = match act.kind {
                    ActivityKind::Thinking => Icon::Sparkle,
                    ActivityKind::ReadFile => Icon::File,
                    ActivityKind::Search => Icon::Search,
                    ActivityKind::EditFile => Icon::Edit,
                    ActivityKind::RunCommand => Icon::Terminal,
                    ActivityKind::McpCall => Icon::Bolt,
                    ActivityKind::Plan => Icon::Layers,
                };

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if act.status == ActivityStatus::Running {
                        paint_spinner(ui, 12.0, p.badge_work_dot);
                    } else {
                        draw_icon(ui, icon, 12.0, p.text_tertiary);
                    }

                    let title_resp = ui.add(
                        egui::Label::new(
                            egui::RichText::new(&act.title)
                                .monospace()
                                .size(12.0)
                                .color(p.text_secondary),
                        )
                        .truncate()
                        .sense(Sense::click()),
                    );
                    if title_resp.clicked() {
                        act.collapsed = !act.collapsed;
                    }

                    if act.additions > 0 || act.deletions > 0 {
                        ui.label(
                            egui::RichText::new(format!("+{} -{}", act.additions, act.deletions))
                                .font(font_medium(11.0))
                                .color(p.status_green),
                        );
                    }

                    if let Some(valid_path) = openable_path {
                        if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("Abrir")
                                        .font(font_medium(11.5))
                                        .color(p.accent_bar),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_text(valid_path.display().to_string())
                            .clicked()
                        {
                            actions.push(ChatAction::OpenFile {
                                path: valid_path,
                                line: None,
                            });
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        match act.status {
                            ActivityStatus::Running => {
                                ui.label(
                                    egui::RichText::new("executando")
                                        .font(font_medium(11.0))
                                        .color(p.badge_work_dot),
                                );
                            }
                            ActivityStatus::Completed => {
                                ui.label(
                                    egui::RichText::new("OK")
                                        .font(font_medium(11.0))
                                        .color(p.status_green),
                                );
                                draw_icon(ui, Icon::Check, 11.0, p.status_green);
                            }
                            ActivityStatus::Failed => {
                                ui.label(
                                    egui::RichText::new("Falha")
                                        .font(font_medium(11.0))
                                        .color(p.status_red),
                                );
                            }
                            ActivityStatus::Denied => {
                                ui.label(
                                    egui::RichText::new("Negado")
                                        .font(font_medium(11.0))
                                        .color(p.status_red),
                                );
                            }
                        }
                    });
                });

                if !act.collapsed {
                    ui.indent(("act_detail", &act.id), |ui| {
                        if !act.detail.is_empty() {
                            ui.label(
                                egui::RichText::new(&act.detail)
                                    .font(font_medium(11.5))
                                    .color(p.text_tertiary),
                            );
                        }
                        if !act.output_preview.is_empty() {
                            egui::Frame::new()
                                .fill(p.bg_base)
                                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        egui::RichText::new(&act.output_preview)
                                            .monospace()
                                            .size(11.5)
                                            .color(p.text_secondary),
                                    );
                                });
                        }
                    });
                }
            }
        });

    let r = resp.response.rect;
    ui.painter().line_segment(
        [pos2(r.left() + 2.0, r.top() + 6.0), pos2(r.left() + 2.0, r.bottom() - 6.0)],
        Stroke::new(1.5_f32, p.border_subtle),
    );
}

fn render_assistant_message(
    ui: &mut Ui,
    msg: &mut crate::core::models::ChatMessage,
    index: Option<&WorkspaceIndex>,
    working_dir: &Path,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    if msg.blocks.is_empty() {
        if !msg.activities.is_empty() {
            render_activity_group(ui, &mut msg.activities, index, working_dir, p, actions);
            ui.add_space(8.0);
        }
        if !msg.content.is_empty() || msg.streaming {
            render_assistant_header(ui, msg.model_label.as_deref(), msg.streaming, &msg.content, p);
            render_fusion_routing_note(ui, msg.telemetry.as_ref(), p);
            ui.add_space(6.0);
            render_markdown_segments(ui, msg.id, 0, &msg.content, highlighter, p, actions);
            render_assistant_footer(ui, msg.timestamp, msg.model_label.as_deref(), msg.streaming, msg.telemetry.as_ref(), p);
        }
        return;
    }

    let has_content = !msg.content.is_empty() || msg.streaming;
    if has_content {
        render_assistant_header(ui, msg.model_label.as_deref(), msg.streaming, &msg.content, p);
        render_fusion_routing_note(ui, msg.telemetry.as_ref(), p);
        ui.add_space(6.0);
    }

    let msg_id = msg.id;
    let block_count = msg.blocks.len();
    for (b_idx, block) in msg.blocks.iter_mut().enumerate() {
        match block {
            AssistantBlock::Activities(acts) => {
                if !acts.is_empty() {
                    render_activity_group(ui, acts, index, working_dir, p, actions);
                    if b_idx + 1 < block_count {
                        ui.add_space(8.0);
                    }
                }
            }
            AssistantBlock::Text(text) => {
                if !text.is_empty() {
                    render_markdown_segments(ui, msg_id, b_idx, text, highlighter, p, actions);
                    if b_idx + 1 < block_count {
                        ui.add_space(6.0);
                    }
                }
            }
        }
    }
    if has_content {
        render_assistant_footer(
            ui,
            msg.timestamp,
            msg.model_label.as_deref(),
            msg.streaming,
            msg.telemetry.as_ref(),
            p,
        );
    }
}

fn render_fusion_routing_note(ui: &mut Ui, telemetry: Option<&TurnTelemetry>, p: &ThemePalette) {
    let Some(note) = telemetry.and_then(|t| t.fusion_routing_note.as_deref()) else {
        return;
    };
    if note.trim().is_empty() {
        return;
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        draw_icon(ui, Icon::Sparkle, 10.0, p.text_tertiary);
        ui.label(
            egui::RichText::new(note)
                .font(font_medium(11.5))
                .italics()
                .color(p.text_tertiary),
        );
    });
}

fn render_assistant_footer(
    ui: &mut Ui,
    timestamp: DateTime<Utc>,
    model_label: Option<&str>,
    streaming: bool,
    telemetry: Option<&TurnTelemetry>,
    p: &ThemePalette,
) {
    if streaming {
        return;
    }
    let Some(t) = telemetry else {
        return;
    };
    let time_str = t
        .completed_at
        .unwrap_or(timestamp)
        .with_timezone(&Local)
        .format("%H:%M")
        .to_string();

    let base_model = t
        .model_used
        .as_deref()
        .or(model_label)
        .unwrap_or("Copilot");
    let model_str = if let Some(sub) = &t.fusion_submodel {
        if base_model.contains(sub) {
            base_model.to_string()
        } else {
            format!("{base_model} ({sub})")
        }
    } else {
        base_model.to_string()
    };

    let credits_str = match t.credits {
        Some(c) => format!("{c:.2} créditos"),
        None => String::from("—"),
    };
    let dur_str = if t.duration_ms >= 1000 {
        format!("{:.1}s", t.duration_ms as f64 / 1000.0)
    } else {
        format!("{}ms", t.duration_ms)
    };

    ui.add_space(4.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(
            egui::RichText::new(format!("{time_str} · {model_str} · {credits_str} · {dur_str}"))
                .font(font_medium(11.0))
                .color(p.text_tertiary),
        );
    });
}

fn render_assistant_header(
    ui: &mut Ui,
    model_label: Option<&str>,
    streaming: bool,
    full_content: &str,
    p: &ThemePalette,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        draw_icon(ui, Icon::Sparkle, 13.0, p.accent_bar);
        ui.label(
            egui::RichText::new(model_label.unwrap_or("Copilot"))
                .font(font_semibold(12.5))
                .color(p.text_secondary),
        );
        if streaming {
            paint_spinner(ui, 11.0, p.badge_work_dot);
            ui.label(
                egui::RichText::new("gerando")
                    .font(font_medium(11.5))
                    .color(p.badge_work_dot),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !full_content.is_empty()
                && icon_button(
                    ui,
                    Icon::Copy,
                    12.0,
                    p.text_tertiary,
                    p.text_primary,
                    "Copiar resposta",
                )
                .clicked()
            {
                ui.ctx().copy_text(full_content.to_string());
            }
        });
    });
}

fn render_markdown_segments(
    ui: &mut Ui,
    msg_id: Uuid,
    block_idx: usize,
    content: &str,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        let segments = split_markdown_blocks(content);
        for (idx, seg) in segments.into_iter().enumerate() {
            match seg {
                MdSegment::Text(block) => {
                    render_markdown_text_block(ui, &block, p, actions);
                }
                MdSegment::Code { lang, code } => {
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    msg_id.hash(&mut hasher);
                    block_idx.hash(&mut hasher);
                    idx.hash(&mut hasher);
                    code.hash(&mut hasher);
                    let key = hasher.finish();
                    let job = highlighter.highlight_cached(key, &lang, &code);

                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(p.bg_code)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(if lang.is_empty() {
                                        "text"
                                    } else {
                                        &lang
                                    })
                                    .font(font_medium(11.5))
                                    .color(p.text_tertiary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            Icon::Copy,
                                            11.5,
                                            p.text_tertiary,
                                            p.text_primary,
                                            "Copiar código",
                                        )
                                        .clicked()
                                        {
                                            ui.ctx().copy_text(code.clone());
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            ScrollArea::horizontal()
                                .id_salt(("code_block", msg_id, block_idx, idx))
                                .show(ui, |ui| {
                                    ui.label(job);
                                });
                        });
                    ui.add_space(4.0);
                }
            }
        }
    });
}

enum MdSegment {
    Text(String),
    Code { lang: String, code: String },
}

fn split_markdown_blocks(input: &str) -> Vec<MdSegment> {
    let mut out = Vec::new();
    let mut current_text = String::new();
    let mut current_code = String::new();
    let mut code_lang = String::new();
    let mut in_code = false;

    for line in input.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                out.push(MdSegment::Code {
                    lang: std::mem::take(&mut code_lang),
                    code: std::mem::take(&mut current_code),
                });
                in_code = false;
            } else {
                if !current_text.is_empty() {
                    out.push(MdSegment::Text(std::mem::take(&mut current_text)));
                }
                code_lang = rest.trim().to_string();
                in_code = true;
            }
        } else if in_code {
            current_code.push_str(line);
            current_code.push('\n');
        } else {
            current_text.push_str(line);
            current_text.push('\n');
        }
    }

    if in_code && !current_code.is_empty() {
        out.push(MdSegment::Code {
            lang: code_lang,
            code: current_code,
        });
    } else if !current_text.is_empty() {
        out.push(MdSegment::Text(current_text));
    }
    out
}

fn render_markdown_text_block(
    ui: &mut Ui,
    block: &str,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    for line in block.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            ui.add_space(6.0);
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(h)
                    .font(font_semibold(14.0))
                    .color(p.text_primary),
            );
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(h)
                    .font(font_semibold(15.0))
                    .color(p.text_primary),
            );
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(h)
                    .font(font_semibold(16.5))
                    .color(p.text_primary),
            );
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0);
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.0, p.accent_bar);
                render_inline_markdown(ui, item, p, actions);
            });
            ui.add_space(2.0);
        } else if let Some((num_prefix, rest)) = split_numbered_list(trimmed) {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(num_prefix)
                        .font(font_medium(13.0))
                        .color(p.accent_bar),
                );
                render_inline_markdown(ui, rest, p, actions);
            });
            ui.add_space(2.0);
        } else {
            ui.horizontal_wrapped(|ui| {
                render_inline_markdown(ui, trimmed, p, actions);
            });
            ui.add_space(2.0);
        }
    }
}

fn split_numbered_list(line: &str) -> Option<(&str, &str)> {
    let dot_idx = line.find(". ")?;
    if dot_idx == 0 || dot_idx > 3 {
        return None;
    }
    let prefix = &line[..dot_idx];
    if prefix.chars().all(|c| c.is_ascii_digit()) {
        Some((&line[..=dot_idx], &line[dot_idx + 2..]))
    } else {
        None
    }
}

fn render_inline_markdown(
    ui: &mut Ui,
    line: &str,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let mut i = 0usize;
    let bytes = line.as_bytes();
    let mut plain_start = 0usize;

    let flush_plain = |ui: &mut Ui, s: &str| {
        if !s.is_empty() {
            ui.label(egui::RichText::new(s).size(13.5).color(p.text_primary));
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(rel_end) = line[i + 1..].find('`') {
                flush_plain(ui, &line[plain_start..i]);
                let code = &line[i + 1..i + 1 + rel_end];
                ui.label(
                    egui::RichText::new(code)
                        .monospace()
                        .size(12.5)
                        .color(p.inline_code_fg)
                        .background_color(p.inline_code_bg),
                );
                i = i + 1 + rel_end + 1;
                plain_start = i;
                continue;
            }
        }

        if line[i..].starts_with("**") {
            if let Some(rel_end) = line[i + 2..].find("**") {
                flush_plain(ui, &line[plain_start..i]);
                let bold_text = &line[i + 2..i + 2 + rel_end];
                ui.label(
                    egui::RichText::new(bold_text)
                        .font(font_semibold(13.5))
                        .color(p.text_primary),
                );
                i = i + 2 + rel_end + 2;
                plain_start = i;
                continue;
            }
        }

        if bytes[i] == b'*' && !line[i..].starts_with("**") {
            if let Some(rel_end) = line[i + 1..].find('*') {
                if rel_end > 0 {
                    flush_plain(ui, &line[plain_start..i]);
                    let italic_text = &line[i + 1..i + 1 + rel_end];
                    ui.label(
                        egui::RichText::new(italic_text)
                            .size(13.5)
                            .italics()
                            .color(p.text_primary),
                    );
                    i = i + 1 + rel_end + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        if bytes[i] == b'[' {
            if let Some(close_b) = line[i + 1..].find("](") {
                let label_start = i + 1;
                let label_end = label_start + close_b;
                let target_start = label_end + 2;
                if let Some(close_p) = line[target_start..].find(')') {
                    flush_plain(ui, &line[plain_start..i]);
                    let label = &line[label_start..label_end];
                    let target = &line[target_start..target_start + close_p];
                    if target.starts_with("http://") || target.starts_with("https://") {
                        if ui
                            .link(egui::RichText::new(label).size(13.5).color(p.accent_bar))
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(target));
                        }
                    } else {
                        let (raw_path, line_num) = if let Some((pt, l)) = target.split_once("#L") {
                            (pt, l.parse::<usize>().ok())
                        } else {
                            (target, None)
                        };
                        if ui
                            .link(egui::RichText::new(label).size(13.5).color(p.accent_bar))
                            .clicked()
                        {
                            actions.push(ChatAction::OpenFile {
                                path: PathBuf::from(raw_path),
                                line: line_num,
                            });
                        }
                    }
                    i = target_start + close_p + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        if line[i..].starts_with("http://") || line[i..].starts_with("https://") {
            let end_rel = line[i..]
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | ','))
                .unwrap_or(line.len() - i);
            let url = &line[i..i + end_rel];
            flush_plain(ui, &line[plain_start..i]);
            if ui
                .link(egui::RichText::new(url).size(13.5).color(p.accent_bar))
                .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            i += end_rel;
            plain_start = i;
            continue;
        }

        let ch_len = line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len;
    }

    flush_plain(ui, &line[plain_start..]);
}

fn render_permission_card(
    ui: &mut Ui,
    perm: &mut PendingPermissionView,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    let accent = if perm.request.is_destructive {
        p.status_red
    } else {
        p.status_amber
    };

    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, accent))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 20.0), Sense::hover());
                ui.painter().rect_filled(bar, 2.0, accent);
                ui.label(
                    egui::RichText::new(format!("Permissão: {}", perm.request.title))
                        .font(font_semibold(13.5))
                        .color(accent),
                );
            });
            if let Some(reason) = &perm.request.reason {
                ui.label(
                    egui::RichText::new(reason)
                        .font(font_medium(12.0))
                        .color(p.badge_err_text),
                );
            }
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(p.bg_base)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new(&perm.request.command_or_diff)
                            .monospace()
                            .size(12.5)
                            .color(p.text_primary),
                    );
                });

            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut perm.reject_note)
                    .hint_text("Instrução opcional caso rejeite...")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(primary_button("Permitir", p)).clicked() {
                    actions.push(ChatAction::RespondPermission {
                        session_id: perm.request.session_id,
                        request_id: perm.request.id.clone(),
                        decision: PermissionDecision::AllowOnce,
                    });
                }
                if !perm.request.is_destructive
                    && ui
                        .add(secondary_button("Permitir nesta sessão", p))
                        .clicked()
                {
                    actions.push(ChatAction::RespondPermission {
                        session_id: perm.request.session_id,
                        request_id: perm.request.id.clone(),
                        decision: PermissionDecision::AllowSession,
                    });
                }
                if ui.add(danger_button("Rejeitar", p)).clicked() {
                    let note = perm.reject_note.trim().to_string();
                    actions.push(ChatAction::RespondPermission {
                        session_id: perm.request.session_id,
                        request_id: perm.request.id.clone(),
                        decision: PermissionDecision::Reject {
                            instruction: if note.is_empty() { None } else { Some(note) },
                        },
                    });
                }
            });
        });
}

fn render_queue_bar(
    ui: &mut Ui,
    session_id: Uuid,
    queue: &PromptQueueState,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(
            1.0_f32,
            if queue.paused {
                p.status_amber
            } else {
                p.border_subtle
            },
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_icon(ui, Icon::Layers, 12.0, p.accent_bar);
                ui.label(
                    egui::RichText::new(format!("Fila ({})", queue.items.len()))
                        .font(font_semibold(12.0))
                        .color(p.text_primary),
                );
                if queue.paused {
                    egui::Frame::new()
                        .fill(p.badge_warn_bg)
                        .corner_radius(CornerRadius::same(99))
                        .inner_margin(Margin::symmetric(7, 1))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    queue.pause_reason.as_deref().unwrap_or("Pausada"),
                                )
                                .font(font_medium(10.5))
                                .color(p.badge_warn_text),
                            );
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resume_btn = egui::Button::new(
                            egui::RichText::new("Retomar fila")
                                .font(font_medium(11.0))
                                .color(Color32::WHITE),
                        )
                        .fill(p.accent_send)
                        .corner_radius(CornerRadius::same(99));
                        if ui.add(resume_btn).clicked() {
                            actions.push(ChatAction::ResumeQueue(session_id));
                        }
                    });
                }
            });

            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt(("queue_items", session_id))
                .max_height(96.0)
                .show(ui, |ui| {
                    for (idx, item) in queue.items.iter().enumerate() {
                        let preview: String = item
                            .prompt
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let att_badge = if item.attachments.is_empty() {
                            String::new()
                        } else {
                            format!(" (+{})", item.attachments.len())
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                egui::RichText::new(format!("{}.", idx + 1))
                                    .font(font_medium(11.0))
                                    .color(p.text_tertiary),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("{preview}{att_badge}"))
                                        .font(font_medium(11.5))
                                        .color(p.text_secondary),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if icon_button(
                                        ui,
                                        Icon::Close,
                                        11.0,
                                        p.text_tertiary,
                                        p.status_red,
                                        "Remover da fila",
                                    )
                                    .clicked()
                                    {
                                        actions.push(ChatAction::RemoveQueuedPrompt {
                                            session_id,
                                            item_id: item.id,
                                        });
                                    }
                                    if icon_button(
                                        ui,
                                        Icon::Edit,
                                        11.0,
                                        p.text_tertiary,
                                        p.text_primary,
                                        "Editar no composer",
                                    )
                                    .clicked()
                                    {
                                        actions.push(ChatAction::EditQueuedPrompt {
                                            session_id,
                                            item_id: item.id,
                                        });
                                    }
                                    let steer_now = egui::Button::new(
                                        egui::RichText::new("Enviar agora")
                                            .font(font_medium(10.5))
                                            .color(p.text_primary),
                                    )
                                    .fill(p.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                    .corner_radius(CornerRadius::same(99));
                                    if ui
                                        .add(steer_now)
                                        .on_hover_text("Interromper turno atual e executar este item (Steer)")
                                        .clicked()
                                    {
                                        actions.push(ChatAction::SteerQueuedPrompt {
                                            session_id,
                                            item_id: item.id,
                                        });
                                    }
                                },
                            );
                        });
                    }
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_unified_composer(
    ui: &mut Ui,
    projects: &[Project],
    session: &Session,
    current_branch: Option<&str>,
    git_available: bool,
    custom_agents: &[AgentItem],
    custom_skills: &[SkillItem],
    automations: &[AutomationItem],
    send_on_enter: bool,
    catalog: &CatalogState,
    composer: &mut ComposerState,
    index: Option<&WorkspaceIndex>,
    p: &ThemePalette,
    actions: &mut Vec<ChatAction>,
) {
    let mut matches: Vec<IndexedFile> = Vec::new();
    let mut slash_matches: Vec<SlashItem> = Vec::new();

    if composer.at_popup_open {
        if let Some(idx) = index {
            matches = idx.fuzzy_search(&composer.at_query, 8);
        }
        if composer.at_selected_idx >= matches.len() && !matches.is_empty() {
            composer.at_selected_idx = matches.len() - 1;
        }
        let up = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let down = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let esc = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let enter_or_tab = ui.ctx().input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        });

        if up && !matches.is_empty() {
            composer.at_selected_idx = composer.at_selected_idx.saturating_sub(1);
        }
        if down && !matches.is_empty() {
            composer.at_selected_idx = (composer.at_selected_idx + 1).min(matches.len() - 1);
        }
        if esc {
            composer.at_popup_open = false;
        }
        if enter_or_tab {
            if let Some(file) = matches.get(composer.at_selected_idx) {
                accept_at_mention(composer, file);
            } else {
                composer.at_popup_open = false;
            }
        }
    } else if composer.slash_popup_open {
        slash_matches = filter_slash_items(
            &composer.slash_query,
            session.id,
            custom_skills,
            automations,
        );
        if slash_matches.len() > 10 {
            slash_matches.truncate(10);
        }
        if composer.slash_selected_idx >= slash_matches.len() && !slash_matches.is_empty() {
            composer.slash_selected_idx = slash_matches.len() - 1;
        }
        let up = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let down = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let esc = ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let enter_or_tab = ui.ctx().input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        });

        if up && !slash_matches.is_empty() {
            composer.slash_selected_idx = composer.slash_selected_idx.saturating_sub(1);
        }
        if down && !slash_matches.is_empty() {
            composer.slash_selected_idx =
                (composer.slash_selected_idx + 1).min(slash_matches.len() - 1);
        }
        if esc {
            composer.slash_popup_open = false;
        }
        if enter_or_tab {
            if let Some(item) = slash_matches.get(composer.slash_selected_idx) {
                accept_slash_item(composer, item, actions);
            } else {
                composer.slash_popup_open = false;
            }
        }
    }

    let border_id = ui.make_persistent_id(("composer_focus", session.id));
    let was_focused = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(border_id).unwrap_or(false));
    let is_busy = session.status.is_working() || session.status.is_awaiting_permission();

    let send_hotkey = if !composer.at_popup_open
        && !composer.slash_popup_open
        && was_focused
        && !composer.draft.trim().is_empty()
    {
        if is_busy || send_on_enter {
            ui.ctx().input_mut(|i| {
                let ctrl_enter = i.modifiers.ctrl && i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter);
                let plain_enter = !i.modifiers.shift
                    && !i.modifiers.ctrl
                    && !i.modifiers.alt
                    && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                ctrl_enter || plain_enter
            })
        } else {
            ui.ctx()
                .input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))
        }
    } else {
        false
    };

    let composer_border = if was_focused {
        p.accent_blue
    } else {
        p.border_composer
    };

    let mut edit_rect = egui::Rect::NOTHING;
    let mut is_focused_now = false;
    let mut metrics_pill_rect = egui::Rect::NOTHING;

    let current_proj_name = projects
        .iter()
        .find(|pr| pr.id == session.project_id)
        .map(|pr| pr.name.as_str())
        .unwrap_or("Projeto");

    egui::Frame::new()
        .fill(p.bg_composer)
        .stroke(Stroke::new(1.0_f32, composer_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Barra de Contexto acoplada ao topo do Composer
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_icon(ui, Icon::Monitor, 12.0, p.text_tertiary);
                ui.label(
                    egui::RichText::new("Este Computador")
                        .font(font_medium(11.5))
                        .color(p.text_secondary),
                );
                ui.label(egui::RichText::new("·").color(p.text_tertiary));

                draw_icon(ui, Icon::Folder, 12.0, p.text_tertiary);
                egui::ComboBox::from_id_salt(("ctx_project_picker", session.id))
                    .selected_text(
                        egui::RichText::new(current_proj_name)
                            .font(font_medium(11.5))
                            .color(p.text_primary),
                    )
                    .show_ui(ui, |ui| {
                        for proj in projects {
                            let sel = proj.id == session.project_id;
                            if ui.selectable_label(sel, &proj.name).clicked() && !sel {
                                actions.push(ChatAction::SwitchProjectSession(proj.id));
                            }
                        }
                        ui.separator();
                        if ui.button("+ Abrir outra pasta...").clicked() {
                            actions.push(ChatAction::OpenFolder);
                        }
                    });

                ui.label(egui::RichText::new("·").color(p.text_tertiary));
                draw_icon(ui, Icon::GitBranch, 12.0, p.text_tertiary);
                let branch_label = session
                    .worktree_branch
                    .as_deref()
                    .or(current_branch)
                    .unwrap_or("sem git");
                let wt_resp = ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(branch_label)
                                .font(font_medium(11.5))
                                .color(if current_branch.is_some() {
                                    p.text_primary
                                } else {
                                    p.text_tertiary
                                }),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_text(if git_available && current_branch.is_some() {
                        "Clique para criar nova sessão isolada em Git Worktree"
                    } else {
                        "Branch do workspace"
                    });
                if wt_resp.clicked() && git_available && current_branch.is_some() {
                    actions.push(ChatAction::CreateWorktreeSession(session.project_id));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        egui::RichText::new("Copilot")
                            .font(font_medium(11.5))
                            .color(p.text_secondary),
                    );
                    draw_icon(ui, Icon::Sparkle, 11.5, p.accent_bar);
                });
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            if !composer.attachments.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let mut remove_idx = None;
                    for (idx, att) in composer.attachments.iter().enumerate() {
                        egui::Frame::new()
                            .fill(p.bg_elevated)
                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    draw_icon(ui, Icon::File, 11.0, p.accent_bar);
                                    ui.label(
                                        egui::RichText::new(&att.display_name)
                                            .font(font_medium(11.5))
                                            .color(p.text_primary),
                                    );
                                    if icon_button(
                                        ui,
                                        Icon::Close,
                                        10.0,
                                        p.text_tertiary,
                                        p.status_red,
                                        "Remover anexo",
                                    )
                                    .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            });
                    }
                    if let Some(idx) = remove_idx {
                        composer.attachments.remove(idx);
                    }
                });
                ui.add_space(6.0);
            }

            let rows = composer.draft.lines().count().max(1).clamp(2, 6);
            let edit_resp = ui.add(
                egui::TextEdit::multiline(&mut composer.draft)
                    .frame(false)
                    .hint_text(
                        egui::RichText::new("Descreva sua tarefa... (@ arquivos, / comandos)")
                            .color(p.text_tertiary),
                    )
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY),
            );
            edit_rect = edit_resp.rect;
            is_focused_now = edit_resp.has_focus();
            if edit_resp.changed() {
                update_at_popup_state(composer);
                if !composer.at_popup_open {
                    update_slash_popup_state(composer);
                } else {
                    composer.slash_popup_open = false;
                }
            }

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if icon_button(
                    ui,
                    Icon::Plus,
                    13.0,
                    p.text_secondary,
                    p.text_primary,
                    "Anexar arquivo do sistema",
                )
                .clicked()
                {
                    actions.push(ChatAction::PickAttachmentFile);
                }

                // Seletor de Modo (Agent / Plan / Agentes customizados)
                let mode_label = match session.agent_mode.as_str() {
                    "plan" => "Plan",
                    "agent" | "" => "Agent",
                    other => other,
                };
                egui::ComboBox::from_id_salt(("agent_mode_picker", session.id))
                    .selected_text(
                        egui::RichText::new(mode_label)
                            .font(font_medium(11.5))
                            .color(p.text_primary),
                    )
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(session.agent_mode == "agent", "Agent")
                            .clicked()
                        {
                            actions.push(ChatAction::SelectAgentMode {
                                session_id: session.id,
                                agent_mode: String::from("agent"),
                            });
                        }
                        if ui
                            .selectable_label(session.agent_mode == "plan", "Plan")
                            .clicked()
                        {
                            actions.push(ChatAction::SelectAgentMode {
                                session_id: session.id,
                                agent_mode: String::from("plan"),
                            });
                        }
                        if !custom_agents.is_empty() {
                            ui.separator();
                            for ag in custom_agents {
                                if ui
                                    .selectable_label(session.agent_mode == ag.name, &ag.name)
                                    .clicked()
                                {
                                    actions.push(ChatAction::SelectAgentMode {
                                        session_id: session.id,
                                        agent_mode: ag.name.clone(),
                                    });
                                }
                            }
                        }
                    });

                // Toggle Permissão (Interativo vs Autopilot)
                let autopilot_on = session.permission_mode == PermissionMode::Autopilot;
                let (ap_bg, ap_border, ap_fg) = if autopilot_on {
                    (p.badge_warn_bg, p.status_amber, p.badge_warn_text)
                } else {
                    (p.bg_surface, p.border_subtle, p.text_secondary)
                };
                let ap_resp = egui::Frame::new()
                    .fill(ap_bg)
                    .stroke(Stroke::new(1.0_f32, ap_border))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            draw_icon(ui, Icon::Bolt, 11.5, ap_fg);
                            ui.label(
                                egui::RichText::new(if autopilot_on {
                                    "Autopilot"
                                } else {
                                    "Interativo"
                                })
                                .font(font_medium(11.5))
                                .color(ap_fg),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text("Alternar Interativo vs Autopilot (Ctrl+Shift+A)");
                if ap_resp.clicked() {
                    actions.push(ChatAction::ToggleAutopilot(session.id));
                }

                // Pill compacto de Métricas / Contexto da Sessão
                let ratio = session.usage.context_ratio();
                let pct_label = ratio
                    .map(|r| format!("{:.0}%", r * 100.0))
                    .unwrap_or_else(|| String::from("—%"));
                let gauge_color = match ratio {
                    Some(r) if r >= 0.90 => p.status_red,
                    Some(r) if r >= 0.75 => p.status_amber,
                    Some(_) => p.accent_bar,
                    None => p.text_tertiary,
                };
                let metrics_resp = egui::Frame::new()
                    .fill(if composer.metrics_popover_open {
                        p.bg_elevated
                    } else {
                        p.bg_surface
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if composer.metrics_popover_open {
                            p.accent_blue
                        } else {
                            p.border_subtle
                        },
                    ))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            draw_icon(ui, Icon::Gauge, 11.5, gauge_color);
                            ui.label(
                                egui::RichText::new(pct_label)
                                    .font(font_medium(11.5))
                                    .color(p.text_secondary),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text("Métricas de contexto, tokens e créditos da sessão");
                metrics_pill_rect = metrics_resp.rect;
                if metrics_resp.clicked() {
                    composer.metrics_popover_open = !composer.metrics_popover_open;
                }

                // Direita: Modelo + Esforço + Enviar/Queue/Steer/Parar
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let has_draft = !composer.draft.trim().is_empty();

                    if is_busy {
                        let stop_resp = egui::Frame::new()
                            .fill(p.badge_err_bg)
                            .stroke(Stroke::new(1.0_f32, p.status_red))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    draw_icon(ui, Icon::Stop, 11.0, p.badge_err_text);
                                    ui.label(
                                        egui::RichText::new("Parar")
                                            .font(font_medium(12.0))
                                            .color(p.badge_err_text),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        if stop_resp.clicked() {
                            actions.push(ChatAction::CancelTurn(session.id));
                        }

                        if has_draft {
                            let queue_resp = egui::Frame::new()
                                .fill(p.accent_send)
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        draw_icon(ui, Icon::SendUp, 11.5, Color32::WHITE);
                                        ui.label(
                                            egui::RichText::new("Queue")
                                                .font(font_medium(11.5))
                                                .color(Color32::WHITE),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_text("Adicionar à fila (Enter)");

                            let steer_resp = egui::Frame::new()
                                .fill(p.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, p.border_strong))
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        draw_icon(ui, Icon::Bolt, 11.5, p.accent_bar);
                                        ui.label(
                                            egui::RichText::new("Steer")
                                                .font(font_medium(11.5))
                                                .color(p.text_primary),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_text("Interromper turno atual e enviar agora");

                            if queue_resp.clicked() || send_hotkey {
                                let prompt = std::mem::take(&mut composer.draft);
                                let attachments = std::mem::take(&mut composer.attachments);
                                composer.at_popup_open = false;
                                actions.push(ChatAction::EnqueuePrompt {
                                    session_id: session.id,
                                    prompt,
                                    attachments,
                                });
                            } else if steer_resp.clicked() {
                                let prompt = std::mem::take(&mut composer.draft);
                                let attachments = std::mem::take(&mut composer.attachments);
                                composer.at_popup_open = false;
                                composer.stick_to_bottom = true;
                                actions.push(ChatAction::SteerPrompt {
                                    session_id: session.id,
                                    prompt,
                                    attachments,
                                });
                            }
                        }
                    } else {
                        let send_bg = if has_draft { p.accent_send } else { p.bg_hover };
                        let send_fg = if has_draft {
                            Color32::WHITE
                        } else {
                            p.text_tertiary
                        };
                        let send_resp = egui::Frame::new()
                            .fill(send_bg)
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    draw_icon(ui, Icon::SendUp, 12.5, send_fg);
                                    ui.label(
                                        egui::RichText::new("Enviar")
                                            .font(font_medium(12.0))
                                            .color(send_fg),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());

                        if (send_resp.clicked() || send_hotkey) && has_draft {
                            let prompt = std::mem::take(&mut composer.draft);
                            let attachments = std::mem::take(&mut composer.attachments);
                            composer.at_popup_open = false;
                            composer.stick_to_bottom = true;
                            actions.push(ChatAction::SendPrompt {
                                session_id: session.id,
                                prompt,
                                attachments,
                            });
                        }
                    }

                    if let Some(model) = catalog.find_model(&session.selected_model_id) {
                        if !model.supported_efforts.is_empty() {
                            egui::Frame::new()
                                .fill(p.bg_base)
                                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        for &effort in &model.supported_efforts {
                                            let active = session.selected_effort == effort;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(effort.label())
                                                    .font(font_medium(11.0))
                                                    .color(if active {
                                                        p.effort_active_fg
                                                    } else {
                                                        p.text_secondary
                                                    }),
                                            )
                                            .fill(if active {
                                                p.effort_active_bg
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(4));
                                            if ui.add(btn).clicked() {
                                                actions.push(ChatAction::SelectEffort {
                                                    session_id: session.id,
                                                    effort,
                                                });
                                            }
                                        }
                                    });
                                });
                        }
                    }

                    let current_model_name = catalog
                        .find_model(&session.selected_model_id)
                        .map(|m| m.name.as_str())
                        .unwrap_or(&session.selected_model_id);
                    egui::ComboBox::from_id_salt(("model_picker", session.id))
                        .selected_text(
                            egui::RichText::new(current_model_name)
                                .font(font_medium(11.5))
                                .color(p.text_primary),
                        )
                        .show_ui(ui, |ui| {
                            for model in &catalog.models {
                                let selected = session.selected_model_id == model.id;
                                let label = if let Some(badge) = &model.badge {
                                    format!("{} [{badge}]", model.name)
                                } else {
                                    model.name.clone()
                                };
                                if ui.selectable_label(selected, label).clicked() {
                                    actions.push(ChatAction::SelectModel {
                                        session_id: session.id,
                                        model_id: model.id.clone(),
                                    });
                                }
                            }
                        });
                });
            });
        });

    ui.ctx()
        .data_mut(|d| d.insert_temp(border_id, is_focused_now));

    if composer.metrics_popover_open && metrics_pill_rect.is_positive() {
        let model_display = catalog
            .find_model(&session.selected_model_id)
            .map(|m| m.name.as_str())
            .unwrap_or(&session.selected_model_id);
        render_session_metrics_popover(
            ui.ctx(),
            metrics_pill_rect,
            &session.usage,
            model_display,
            session.selected_effort,
            &session.agent_mode,
            &mut composer.metrics_popover_open,
            p,
        );
    }

    if composer.at_popup_open && !matches.is_empty() && edit_rect.is_positive() {
        let popup_pos = egui::pos2(edit_rect.left(), edit_rect.top() - 8.0);
        egui::Area::new(egui::Id::new("at_mention_popup"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(320.0);
                        ui.set_max_width(480.0);
                        for (i, file) in matches.iter().enumerate() {
                            let selected = i == composer.at_selected_idx;
                            if ui.selectable_label(selected, &file.rel_display).clicked() {
                                accept_at_mention(composer, file);
                            }
                        }
                    });
            });
    } else if composer.slash_popup_open && !slash_matches.is_empty() && edit_rect.is_positive() {
        let popup_pos = egui::pos2(edit_rect.left(), edit_rect.top() - 8.0);
        egui::Area::new(egui::Id::new("slash_command_popup"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(360.0);
                        ui.set_max_width(540.0);
                        for (i, item) in slash_matches.iter().enumerate() {
                            let selected = i == composer.slash_selected_idx;
                            let row = egui::Frame::new()
                                .fill(if selected {
                                    p.bg_hover
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        draw_icon(ui, Icon::Slash, 11.0, p.accent_bar);
                                        ui.label(
                                            egui::RichText::new(&item.title)
                                                .font(font_semibold(12.0))
                                                .color(p.text_primary),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&item.description)
                                                    .font(font_medium(11.0))
                                                    .color(p.text_secondary),
                                            )
                                            .truncate(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(item.category.label())
                                                        .font(font_medium(10.5))
                                                        .color(p.text_tertiary),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if row.clicked() {
                                accept_slash_item(composer, item, actions);
                            }
                        }
                    });
            });
    }
}

fn update_slash_popup_state(composer: &mut ComposerState) {
    if let Some(pos) = composer.draft.rfind('/') {
        let valid_prefix = pos == 0
            || composer.draft[..pos]
                .chars()
                .last()
                .is_some_and(char::is_whitespace);
        let tail = &composer.draft[pos + 1..];
        if valid_prefix && !tail.contains(char::is_whitespace) {
            composer.slash_popup_open = true;
            composer.slash_query = tail.to_string();
            composer.slash_selected_idx = 0;
            return;
        }
    }
    composer.slash_popup_open = false;
}

fn accept_slash_item(
    composer: &mut ComposerState,
    item: &SlashItem,
    actions: &mut Vec<ChatAction>,
) {
    if let Some(pos) = composer.draft.rfind('/') {
        composer.draft.truncate(pos);
    }
    composer.slash_popup_open = false;
    match &item.payload {
        SlashPayload::Exec(exec) => {
            actions.push(ChatAction::RunSlashCommand(exec.clone()));
        }
        SlashPayload::InsertText(text) => {
            composer.draft.push_str(text);
        }
    }
}

fn format_token_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_session_metrics_popover(
    ctx: &egui::Context,
    anchor: egui::Rect,
    usage: &SessionUsage,
    model_name: &str,
    effort: EffortLevel,
    agent_mode: &str,
    open: &mut bool,
    p: &ThemePalette,
) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *open = false;
        return;
    }

    let pos = egui::pos2(anchor.left(), anchor.top() - 8.0);
    let area_resp = egui::Area::new(egui::Id::new("session_metrics_popover"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.bg_elevated)
                .stroke(Stroke::new(1.0_f32, p.border_strong))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(290.0);
                    ui.horizontal(|ui| {
                        draw_icon(ui, Icon::Gauge, 13.0, p.accent_bar);
                        ui.label(
                            egui::RichText::new("Métricas da Sessão")
                                .font(font_semibold(13.0))
                                .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                                *open = false;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // 1. Contexto
                    let ratio = usage.context_ratio();
                    let ctx_text = match (usage.context_used, usage.context_limit, ratio) {
                        (Some(used), Some(limit), Some(r)) => format!(
                            "{} / {} ({:.0}%)",
                            format_token_count(used),
                            format_token_count(limit),
                            r * 100.0
                        ),
                        _ => String::from("—"),
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Contexto")
                                .font(font_medium(11.5))
                                .color(p.text_secondary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(ctx_text)
                                    .font(font_medium(11.5))
                                    .color(p.text_primary),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    let (bar_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::same(3), p.bg_base);
                    if let Some(r) = ratio {
                        let fill_color = if r >= 0.90 {
                            p.status_red
                        } else if r >= 0.75 {
                            p.status_amber
                        } else {
                            p.accent_blue
                        };
                        let fill_rect = Rect::from_min_size(
                            bar_rect.min,
                            vec2(bar_rect.width() * r, bar_rect.height()),
                        );
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(3), fill_color);
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // 2. Tokens da Sessão
                    let in_str = if usage.has_token_data {
                        format_token_count(usage.total_input_tokens)
                    } else {
                        String::from("—")
                    };
                    let out_str = if usage.has_token_data {
                        format_token_count(usage.total_output_tokens)
                    } else {
                        String::from("—")
                    };
                    let cache_str = usage
                        .total_cached_tokens
                        .map(format_token_count)
                        .unwrap_or_else(|| String::from("—"));

                    render_metric_row(ui, "Input tokens", &in_str, p);
                    render_metric_row(ui, "Output tokens", &out_str, p);
                    render_metric_row(ui, "Cache tokens", &cache_str, p);

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // 3. Créditos
                    let total_cr = usage
                        .total_credits
                        .map(|c| format!("{c:.2} créditos"))
                        .unwrap_or_else(|| String::from("—"));
                    let last_cr = usage
                        .last_turn
                        .as_ref()
                        .and_then(|t| t.credits)
                        .map(|c| format!("{c:.2}"))
                        .unwrap_or_else(|| String::from("—"));
                    render_metric_row(ui, "Créditos na sessão", &total_cr, p);
                    render_metric_row(ui, "Último turno", &last_cr, p);

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // 4. Modelo / Modo ativo
                    let mode_lbl = match agent_mode {
                        "plan" => "Plan",
                        "agent" | "" => "Agent",
                        other => other,
                    };
                    render_metric_row(
                        ui,
                        "Modelo / Modo",
                        &format!("{model_name} · {} · {mode_lbl}", effort.label()),
                        p,
                    );
                    if let Some(sub) = &usage.last_fusion_submodel {
                        render_metric_row(ui, "Último sub-modelo Fusion", sub, p);
                    }
                });
        });

    if area_resp.response.clicked_elsewhere() && !anchor.contains(ctx.pointer_interact_pos().unwrap_or_default()) {
        *open = false;
    }
}

fn render_metric_row(ui: &mut Ui, label: &str, value: &str, p: &ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_medium(11.5))
                .color(p.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .font(font_medium(11.5))
                    .color(p.text_primary),
            );
        });
    });
}

fn update_at_popup_state(composer: &mut ComposerState) {
    if let Some(pos) = composer.draft.rfind('@') {
        let valid_prefix = pos == 0
            || composer.draft[..pos]
                .chars()
                .last()
                .is_some_and(char::is_whitespace);
        let tail = &composer.draft[pos + 1..];
        if valid_prefix && !tail.contains(char::is_whitespace) {
            composer.at_popup_open = true;
            composer.at_query = tail.to_string();
            composer.at_selected_idx = 0;
            return;
        }
    }
    composer.at_popup_open = false;
}

fn accept_at_mention(composer: &mut ComposerState, file: &IndexedFile) {
    if let Some(pos) = composer.draft.rfind('@') {
        composer.draft.truncate(pos);
    }
    if !composer
        .attachments
        .iter()
        .any(|a| a.abs_path == file.abs_path)
    {
        composer.attachments.push(FileAttachment {
            display_name: file.rel_display.clone(),
            rel_path: file.rel_path.clone(),
            abs_path: file.abs_path.clone(),
            inline_content: None,
        });
    }
    composer.at_popup_open = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::customizations::{CustomizationScope, SkillItem};

    #[test]
    fn slash_commands_fuzzy_filter_combines_builtins_skills_and_automations() {
        let sid = Uuid::new_v4();
        let skills = vec![SkillItem {
            name: String::from("rust-egui-tokio"),
            description: String::from("Padrões Rust desktop"),
            path: PathBuf::from("SKILL.md"),
            scope: CustomizationScope::Project,
        }];
        let automations = vec![AutomationItem {
            id: Uuid::new_v4(),
            title: String::from("Revisar Diff"),
            prompt: String::from("Revise as alterações atuais"),
            project_id: None,
            autopilot: true,
        }];

        let all = filter_slash_items("", sid, &skills, &automations);
        assert!(all.iter().any(|i| i.title == "/plan"));
        assert!(all.iter().any(|i| i.category == SlashCategory::Skill));
        assert!(all.iter().any(|i| i.category == SlashCategory::Automation));

        let skill_hits = filter_slash_items("egui", sid, &skills, &automations);
        assert!(!skill_hits.is_empty());
        assert_eq!(skill_hits[0].title, "/rust-egui-tokio");

        let auto_hits = filter_slash_items("revisar", sid, &skills, &automations);
        assert!(!auto_hits.is_empty());
        assert_eq!(auto_hits[0].category, SlashCategory::Automation);
    }
}
