use std::path::PathBuf;

use egui::{vec2, CornerRadius, Margin, ScrollArea, Sense, Stroke, Ui};
use uuid::Uuid;

use super::icons::{draw_icon, icon_button, Icon};
use super::theme::{
    danger_button, font_medium, font_semibold, primary_button, secondary_button, ThemePalette,
};
use crate::core::models::{AuthState, AutomationItem};
use crate::customizations::{CustomizationSection, CustomizationsSnapshot};

#[derive(Default)]
pub struct CustomizationsUiState {
    pub active_section: Option<CustomizationSection>,
    pub editor_path: Option<PathBuf>,
    pub editor_title: String,
    pub editor_content: String,
    pub editor_dirty: bool,
    pub new_item_name: String,
    pub new_item_desc: String,
    pub new_mcp_name: String,
    pub new_mcp_cmd: String,
    pub new_mcp_args: String,
    pub tools_filter: String,
}

#[derive(Default)]
pub struct AutomationsUiState {
    pub new_title: String,
    pub new_prompt: String,
    pub new_autopilot: bool,
}

pub enum CustomizationsAction {
    BackToSession,
    SelectSection(CustomizationSection),
    Refresh,
    OpenDocFile {
        path: PathBuf,
        title: String,
    },
    SaveDocFile {
        path: PathBuf,
        content: String,
    },
    CreateSkill {
        name: String,
        desc: String,
    },
    CreateInstruction {
        filename: String,
    },
    CreateAgent {
        name: String,
        desc: String,
    },
    CreateHook {
        name: String,
    },
    ToggleMcp {
        config_path: PathBuf,
        name: String,
        enabled: bool,
    },
    AddMcp {
        name: String,
        command: String,
        args: Vec<String>,
    },
}

pub enum AutomationsAction {
    BackToSession,
    RunAutomation(Uuid),
    CreateAutomation {
        title: String,
        prompt: String,
        autopilot: bool,
    },
    DeleteAutomation(Uuid),
}

pub fn render_customizations_view(
    ui: &mut Ui,
    section: CustomizationSection,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    auth: &AuthState,
    p: &ThemePalette,
) -> Vec<CustomizationsAction> {
    let mut actions = Vec::new();

    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            if icon_button(
                ui,
                Icon::ArrowLeft,
                14.0,
                p.text_secondary,
                p.text_primary,
                "Voltar à sessão ativa",
            )
            .clicked()
            {
                actions.push(CustomizationsAction::BackToSession);
            }
            ui.label(
                egui::RichText::new(format!("Customizations  /  {}", section.label()))
                    .font(font_semibold(15.0))
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    Icon::Refresh,
                    13.0,
                    p.text_secondary,
                    p.text_primary,
                    "Reescanear customizações",
                )
                .clicked()
                {
                    actions.push(CustomizationsAction::Refresh);
                }
            });
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt(("cust_view", section as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                match section {
                    CustomizationSection::Overview => {
                        render_overview(ui, snap, auth, p, &mut actions);
                    }
                    CustomizationSection::McpServers => {
                        render_mcp_section(ui, state, snap, p, &mut actions);
                    }
                    CustomizationSection::Skills => {
                        render_skills_section(ui, state, snap, p, &mut actions);
                    }
                    CustomizationSection::Instructions => {
                        render_instructions_section(ui, state, snap, p, &mut actions);
                    }
                    CustomizationSection::Agents => {
                        render_agents_section(ui, state, snap, p, &mut actions);
                    }
                    CustomizationSection::Hooks => {
                        render_hooks_section(ui, state, snap, p, &mut actions);
                    }
                    CustomizationSection::Tools => {
                        render_tools_section(ui, state, snap, p);
                    }
                }

                if let Some(path) = state.editor_path.clone() {
                    ui.add_space(12.0);
                    render_inline_doc_editor(ui, state, path, p, &mut actions);
                }
            });
    });

    actions
}

fn render_overview(
    ui: &mut Ui,
    snap: &CustomizationsSnapshot,
    auth: &AuthState,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    ui.label(
        egui::RichText::new("Resumo do ecossistema Copilot no workspace")
            .font(font_medium(12.5))
            .color(p.text_secondary),
    );
    ui.add_space(8.0);

    let cards = [
        (
            CustomizationSection::McpServers,
            Icon::Plug,
            snap.mcp_servers.len(),
            "Servidores MCP configurados",
        ),
        (
            CustomizationSection::Skills,
            Icon::Lightbulb,
            snap.skills.len(),
            "Skills (.agents/skills, .github/skills)",
        ),
        (
            CustomizationSection::Instructions,
            Icon::Book,
            snap.instructions.len(),
            "AGENTS.md e copilot-instructions",
        ),
        (
            CustomizationSection::Agents,
            Icon::Bot,
            snap.agents.len(),
            "Agentes customizados (.github/agents)",
        ),
        (
            CustomizationSection::Hooks,
            Icon::Webhook,
            snap.hooks.len(),
            "Gatilhos configurados (.github/hooks)",
        ),
        (
            CustomizationSection::Tools,
            Icon::Wrench,
            snap.tools.len(),
            "Ferramentas e comandos expostos",
        ),
    ];

    ui.columns(2, |cols| {
        for (idx, (sec, icon, count, desc)) in cards.into_iter().enumerate() {
            let col = &mut cols[idx % 2];
            let resp = egui::Frame::new()
                .fill(p.bg_elevated)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(col, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        draw_icon(ui, icon, 15.0, p.accent_bar);
                        ui.label(
                            egui::RichText::new(sec.label())
                                .font(font_semibold(13.5))
                                .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(count.to_string())
                                    .font(font_semibold(14.0))
                                    .color(p.accent_bar),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(desc)
                            .font(font_medium(11.5))
                            .color(p.text_secondary),
                    );
                })
                .response
                .interact(Sense::click());
            if resp.clicked() {
                actions.push(CustomizationsAction::SelectSection(sec));
            }
            col.add_space(6.0);
        }
    });

    ui.add_space(10.0);
    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let auth_desc = match auth {
                AuthState::MockMode => "Modo --mock ativo",
                AuthState::Authenticated { detail } => detail.as_str(),
                AuthState::Unauthenticated { reason } => reason.as_str(),
                AuthState::BinaryMissing { .. } => "Sidecar ausente",
                AuthState::Checking => "Verificando...",
            };
            ui.label(
                egui::RichText::new(format!("Runtime Copilot: {auth_desc}"))
                    .font(font_medium(12.5))
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Locais escaneados:")
                    .font(font_medium(11.5))
                    .color(p.text_secondary),
            );
            for path in &snap.scanned_paths {
                ui.label(
                    egui::RichText::new(format!("  {}", path.display()))
                        .monospace()
                        .small()
                        .color(p.text_tertiary),
                );
            }
        });
}

fn render_mcp_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Adicionar Servidor MCP (configuração portátil)")
                    .font(font_semibold(13.0))
                    .color(p.text_primary),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_mcp_name)
                        .hint_text("Nome (ex.: github)")
                        .desired_width(130.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_mcp_cmd)
                        .hint_text("Comando ou URL https://...")
                        .desired_width(190.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_mcp_args)
                        .hint_text("Args separados por espaço")
                        .desired_width(170.0),
                );
                let ok = !state.new_mcp_name.trim().is_empty()
                    && !state.new_mcp_cmd.trim().is_empty();
                if ui.add_enabled(ok, primary_button("Adicionar", p)).clicked() {
                    let args = state
                        .new_mcp_args
                        .split_whitespace()
                        .map(ToString::to_string)
                        .collect();
                    actions.push(CustomizationsAction::AddMcp {
                        name: std::mem::take(&mut state.new_mcp_name),
                        command: std::mem::take(&mut state.new_mcp_cmd),
                        args,
                    });
                    state.new_mcp_args.clear();
                }
            });
        });

    ui.add_space(8.0);
    if snap.mcp_servers.is_empty() {
        ui.label(
            egui::RichText::new("Nenhum servidor MCP encontrado.")
                .font(font_medium(12.5))
                .color(p.text_secondary),
        );
        return;
    }

    for srv in &snap.mcp_servers {
        egui::Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(
                        ui,
                        Icon::Plug,
                        14.0,
                        if srv.enabled {
                            p.status_green
                        } else {
                            p.text_tertiary
                        },
                    );
                    ui.label(
                        egui::RichText::new(&srv.name)
                            .font(font_semibold(13.0))
                            .color(p.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(format!("[{}]", srv.scope.label()))
                            .font(font_medium(11.0))
                            .color(p.text_tertiary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle_lbl = if srv.enabled { "Desativar" } else { "Ativar" };
                        if ui.add(secondary_button(toggle_lbl, p)).clicked() {
                            actions.push(CustomizationsAction::ToggleMcp {
                                config_path: srv.config_path.clone(),
                                name: srv.name.clone(),
                                enabled: !srv.enabled,
                            });
                        }
                        if ui.add(secondary_button("Editar JSON", p)).clicked() {
                            actions.push(CustomizationsAction::OpenDocFile {
                                path: srv.config_path.clone(),
                                title: srv.config_path.display().to_string(),
                            });
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(&srv.command_or_url)
                        .monospace()
                        .small()
                        .color(p.text_secondary),
                );
            });
        ui.add_space(4.0);
    }
}

fn render_skills_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    render_create_template_bar(
        ui,
        "Nova Skill (.agents/skills/<nome>/SKILL.md)",
        "slug-da-skill",
        "Descrição da skill",
        &mut state.new_item_name,
        &mut state.new_item_desc,
        p,
        |name, desc| {
            actions.push(CustomizationsAction::CreateSkill { name, desc });
        },
    );
    ui.add_space(8.0);
    for sk in &snap.skills {
        render_doc_row(
            ui,
            Icon::Lightbulb,
            &sk.name,
            &sk.description,
            sk.scope.label(),
            &sk.path,
            p,
            actions,
        );
    }
}

fn render_instructions_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_item_name)
                        .hint_text("AGENTS.md ou nome.instructions.md")
                        .desired_width(260.0),
                );
                let ok = !state.new_item_name.trim().is_empty();
                if ui.add_enabled(ok, primary_button("+ Criar Instruction", p)).clicked() {
                    actions.push(CustomizationsAction::CreateInstruction {
                        filename: std::mem::take(&mut state.new_item_name),
                    });
                }
            });
        });
    ui.add_space(8.0);
    for inst in &snap.instructions {
        render_doc_row(
            ui,
            Icon::Book,
            &inst.name,
            &inst.path.display().to_string(),
            inst.scope.label(),
            &inst.path,
            p,
            actions,
        );
    }
}

fn render_agents_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    render_create_template_bar(
        ui,
        "Novo Agente (.github/agents/<nome>.agent.md)",
        "nome-do-agente",
        "Especialidade do agente",
        &mut state.new_item_name,
        &mut state.new_item_desc,
        p,
        |name, desc| {
            actions.push(CustomizationsAction::CreateAgent { name, desc });
        },
    );
    ui.add_space(8.0);
    for ag in &snap.agents {
        render_doc_row(
            ui,
            Icon::Bot,
            &ag.name,
            &ag.description,
            ag.scope.label(),
            &ag.path,
            p,
            actions,
        );
    }
}

fn render_hooks_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_item_name)
                        .hint_text("Nome do hook (ex.: pre-check.json)")
                        .desired_width(260.0),
                );
                let ok = !state.new_item_name.trim().is_empty();
                if ui.add_enabled(ok, primary_button("+ Criar Hook", p)).clicked() {
                    actions.push(CustomizationsAction::CreateHook {
                        name: std::mem::take(&mut state.new_item_name),
                    });
                }
            });
        });
    ui.add_space(8.0);
    for hk in &snap.hooks {
        render_doc_row(
            ui,
            Icon::Webhook,
            &hk.name,
            &hk.summary,
            hk.scope.label(),
            &hk.path,
            p,
            actions,
        );
    }
}

fn render_tools_section(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    snap: &CustomizationsSnapshot,
    p: &ThemePalette,
) {
    ui.add(
        egui::TextEdit::singleline(&mut state.tools_filter)
            .hint_text("Buscar ferramentas e comandos expostos...")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(8.0);
    let q = state.tools_filter.trim().to_ascii_lowercase();
    for tool in &snap.tools {
        if !q.is_empty()
            && !tool.name.to_ascii_lowercase().contains(&q)
            && !tool.description.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        egui::Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Wrench, 13.0, p.accent_bar);
                    ui.label(
                        egui::RichText::new(&tool.name)
                            .monospace()
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(&tool.source)
                                .font(font_medium(11.0))
                                .color(p.text_tertiary),
                        );
                    });
                });
                if !tool.description.is_empty() {
                    ui.label(
                        egui::RichText::new(&tool.description)
                            .font(font_medium(11.5))
                            .color(p.text_secondary),
                    );
                }
            });
        ui.add_space(4.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_create_template_bar(
    ui: &mut Ui,
    title: &str,
    name_hint: &str,
    desc_hint: &str,
    name_buf: &mut String,
    desc_buf: &mut String,
    p: &ThemePalette,
    mut on_create: impl FnMut(String, String),
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(title)
                    .font(font_semibold(12.5))
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(name_buf)
                        .hint_text(name_hint)
                        .desired_width(170.0),
                );
                ui.add(
                    egui::TextEdit::singleline(desc_buf)
                        .hint_text(desc_hint)
                        .desired_width(240.0),
                );
                let ok = !name_buf.trim().is_empty();
                if ui.add_enabled(ok, primary_button("+ Criar", p)).clicked() {
                    on_create(std::mem::take(name_buf), std::mem::take(desc_buf));
                }
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_doc_row(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    subtitle: &str,
    scope: &str,
    path: &PathBuf,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_icon(ui, icon, 14.0, p.accent_bar);
                ui.label(
                    egui::RichText::new(name)
                        .font(font_semibold(13.0))
                        .color(p.text_primary),
                );
                ui.label(
                    egui::RichText::new(format!("[{scope}]"))
                        .font(font_medium(11.0))
                        .color(p.text_tertiary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(secondary_button("Abrir / Editar", p)).clicked() {
                        actions.push(CustomizationsAction::OpenDocFile {
                            path: path.clone(),
                            title: name.to_string(),
                        });
                    }
                });
            });
            if !subtitle.is_empty() {
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_medium(11.5))
                        .color(p.text_secondary),
                );
            }
        });
    ui.add_space(4.0);
}

fn render_inline_doc_editor(
    ui: &mut Ui,
    state: &mut CustomizationsUiState,
    path: PathBuf,
    p: &ThemePalette,
    actions: &mut Vec<CustomizationsAction>,
) {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_strong))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&state.editor_title)
                        .font(font_semibold(13.0))
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        Icon::Close,
                        12.0,
                        p.text_secondary,
                        p.text_primary,
                        "Fechar editor",
                    )
                    .clicked()
                    {
                        state.editor_path = None;
                    }
                    let save_hotkey = state.editor_dirty
                        && ui.ctx().input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S));
                    if (state.editor_dirty && ui.add(primary_button("Salvar (Ctrl+S)", p)).clicked())
                        || save_hotkey
                    {
                        actions.push(CustomizationsAction::SaveDocFile {
                            path,
                            content: state.editor_content.clone(),
                        });
                        state.editor_dirty = false;
                    }
                });
            });
            ui.add_space(6.0);
            let resp = ui.add(
                egui::TextEdit::multiline(&mut state.editor_content)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(14),
            );
            if resp.changed() {
                state.editor_dirty = true;
            }
        });
}

pub fn render_automations_view(
    ui: &mut Ui,
    state: &mut AutomationsUiState,
    items: &[AutomationItem],
    p: &ThemePalette,
) -> Vec<AutomationsAction> {
    let mut actions = Vec::new();

    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            if icon_button(
                ui,
                Icon::ArrowLeft,
                14.0,
                p.text_secondary,
                p.text_primary,
                "Voltar à sessão ativa",
            )
            .clicked()
            {
                actions.push(AutomationsAction::BackToSession);
            }
            draw_icon(ui, Icon::Calendar, 15.0, p.accent_bar);
            ui.label(
                egui::RichText::new("Automações (Rotinas Reutilizáveis)")
                    .font(font_semibold(15.0))
                    .color(p.text_primary),
            );
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt("automations_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new("Nova Rotina")
                                .font(font_semibold(13.0))
                                .color(p.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_title)
                                .hint_text("Título da rotina...")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut state.new_prompt)
                                .hint_text("Prompt a disparar ao executar...")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut state.new_autopilot, "Executar com Autopilot");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let ok = !state.new_title.trim().is_empty()
                                        && !state.new_prompt.trim().is_empty();
                                    if ui.add_enabled(ok, primary_button("Salvar Rotina", p)).clicked()
                                    {
                                        actions.push(AutomationsAction::CreateAutomation {
                                            title: std::mem::take(&mut state.new_title),
                                            prompt: std::mem::take(&mut state.new_prompt),
                                            autopilot: state.new_autopilot,
                                        });
                                        state.new_autopilot = false;
                                    }
                                },
                            );
                        });
                    });

                ui.add_space(10.0);
                for item in items {
                    egui::Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&item.title)
                                        .font(font_semibold(13.5))
                                        .color(p.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.add(danger_button("Excluir", p)).clicked() {
                                            actions
                                                .push(AutomationsAction::DeleteAutomation(item.id));
                                        }
                                        let run_btn = egui::Button::new(
                                            egui::RichText::new("Executar agora")
                                                .font(font_medium(12.0))
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(p.accent_send)
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(vec2(110.0, 26.0));
                                        if ui.add(run_btn).clicked() {
                                            actions.push(AutomationsAction::RunAutomation(item.id));
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(&item.prompt)
                                    .font(font_medium(12.0))
                                    .color(p.text_secondary),
                            );
                        });
                    ui.add_space(6.0);
                }
            });
    });

    actions
}
