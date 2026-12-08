use std::path::PathBuf;

use egui::{vec2, CornerRadius, Margin, ScrollArea, Sense, Stroke, Ui};

use super::icons::{draw_icon, icon_button, Icon};
use super::theme::{
    card_frame, danger_button, font_medium, font_semibold, primary_button, secondary_button,
    ThemePalette,
};
use crate::core::models::{
    AppSettings, AuthState, CopilotQuotaInfo, PermissionMode, ThemeMode,
};
use crate::core::paths::AppPaths;
use crate::copilot::LoginMode;

#[derive(Default)]
pub struct SettingsUiState {
    pub custom_copilot_buf: String,
    pub editor_cmd_buf: String,
    pub new_pattern_buf: String,
    pub initialized: bool,
}

impl SettingsUiState {
    pub fn sync_from(&mut self, settings: &AppSettings) {
        if !self.initialized {
            self.custom_copilot_buf = settings
                .custom_copilot_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            self.editor_cmd_buf = settings.external_editor_command.clone();
            self.initialized = true;
        }
    }
}

pub enum SettingsAction {
    BackToSession,
    SaveCustomCopilotPath(Option<PathBuf>),
    StartLogin(LoginMode),
    RecheckAuth,
    RefreshQuota,
    SetTheme(ThemeMode),
    SetUiScale(f32),
    SetTimelineMaxWidth(f32),
    SetSendOnEnter(bool),
    SetDefaultPermissionMode(PermissionMode),
    AddBlockedPattern(String),
    RemoveBlockedPattern(usize),
    SetExternalEditorCommand(String),
    OpenDirectory(PathBuf),
}

#[allow(clippy::too_many_arguments)]
pub fn render_settings_view(
    ui: &mut Ui,
    ui_state: &mut SettingsUiState,
    settings: &AppSettings,
    auth: &AuthState,
    quota: &CopilotQuotaInfo,
    paths: &AppPaths,
    detected_editor: Option<&PathBuf>,
    p: &ThemePalette,
) -> Vec<SettingsAction> {
    ui_state.sync_from(settings);
    let mut actions = Vec::new();

    ui.horizontal(|ui| {
        if ui.add(secondary_button("Voltar", p)).clicked() {
            actions.push(SettingsAction::BackToSession);
        }
        ui.add_space(6.0);
        draw_icon(ui, Icon::Settings, 16.0, p.accent_bar);
        ui.label(
            egui::RichText::new("Configurações do UgaWindow")
                .font(font_semibold(16.0))
                .color(p.text_primary),
        );
    });
    ui.add_space(6.0);
    ui.separator();

    ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(820.0);
            ui.add_space(8.0);

            // 1. Copilot & Conta
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Copilot & Conta")
                        .font(font_semibold(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                let auth_text = match auth {
                    AuthState::Checking => String::from("Verificando autenticação..."),
                    AuthState::MockMode => String::from("Modo --mock ativo"),
                    AuthState::Authenticated { detail } => format!("Conectado: {detail}"),
                    AuthState::Unauthenticated { reason } => format!("Não autenticado: {reason}"),
                    AuthState::BinaryMissing { .. } => {
                        String::from("Binário do Copilot não encontrado")
                    }
                };
                ui.label(
                    egui::RichText::new(auth_text)
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    if ui.add(primary_button("Atualizar Cota", p)).clicked() {
                        actions.push(SettingsAction::RefreshQuota);
                    }
                    if ui.add(secondary_button("Verificar Auth", p)).clicked() {
                        actions.push(SettingsAction::RecheckAuth);
                    }
                    if ui
                        .add(secondary_button("Login Device Code", p))
                        .clicked()
                    {
                        actions.push(SettingsAction::StartLogin(LoginMode::DeviceCode));
                    }
                    if ui.add(secondary_button("Login Browser", p)).clicked() {
                        actions.push(SettingsAction::StartLogin(LoginMode::WebFlow));
                    }
                });

                ui.add_space(8.0);
                render_quota_summary_lines(ui, quota, p);
                ui.add_space(8.0);

                ui.label(
                    egui::RichText::new("Caminho customizado do Copilot CLI (opcional; vazio usa ./bin/copilot.exe ou PATH):")
                        .font(font_medium(11.5))
                        .color(p.text_secondary),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.custom_copilot_buf)
                            .hint_text("Ex.: C:\\caminho\\copilot.exe")
                            .desired_width((ui.available_width() - 100.0).max(180.0)),
                    );
                    if ui.add(secondary_button("Aplicar", p)).clicked() {
                        let trimmed = ui_state.custom_copilot_buf.trim();
                        let next = if trimmed.is_empty() {
                            None
                        } else {
                            Some(PathBuf::from(trimmed))
                        };
                        actions.push(SettingsAction::SaveCustomCopilotPath(next));
                    }
                });
            });

            ui.add_space(10.0);

            // 2. Aparência
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Aparência")
                        .font(font_semibold(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Tema:")
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    if ui
                        .selectable_label(settings.theme_mode == ThemeMode::Dark, "Dark Modern")
                        .clicked()
                    {
                        actions.push(SettingsAction::SetTheme(ThemeMode::Dark));
                    }
                    if ui
                        .selectable_label(settings.theme_mode == ThemeMode::Light, "Light Clean")
                        .clicked()
                    {
                        actions.push(SettingsAction::SetTheme(ThemeMode::Light));
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Escala da fonte:")
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    for (lbl, scale) in [("90%", 0.9_f32), ("100%", 1.0), ("110%", 1.1), ("120%", 1.2)] {
                        let active = (settings.ui_scale - scale).abs() < 0.02;
                        if ui.selectable_label(active, lbl).clicked() {
                            actions.push(SettingsAction::SetUiScale(scale));
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Largura da timeline:")
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    for (lbl, w) in [
                        ("720px", 720.0_f32),
                        ("820px", 820.0),
                        ("960px", 960.0),
                        ("1080px", 1080.0),
                    ] {
                        let active = (settings.timeline_max_width - w).abs() < 2.0;
                        if ui.selectable_label(active, lbl).clicked() {
                            actions.push(SettingsAction::SetTimelineMaxWidth(w));
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // 3. Composer & Segurança
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Composer & Segurança")
                        .font(font_semibold(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Atalho de envio (sessão livre):")
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    if ui
                        .selectable_label(!settings.send_on_enter, "Ctrl+Enter")
                        .clicked()
                    {
                        actions.push(SettingsAction::SetSendOnEnter(false));
                    }
                    if ui
                        .selectable_label(settings.send_on_enter, "Enter")
                        .clicked()
                    {
                        actions.push(SettingsAction::SetSendOnEnter(true));
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Modo padrão de novas sessões:")
                            .font(font_medium(12.0))
                            .color(p.text_secondary),
                    );
                    if ui
                        .selectable_label(
                            settings.default_permission_mode == PermissionMode::Manual,
                            "Permissões Manuais",
                        )
                        .clicked()
                    {
                        actions.push(SettingsAction::SetDefaultPermissionMode(
                            PermissionMode::Manual,
                        ));
                    }
                    if ui
                        .selectable_label(
                            settings.default_permission_mode == PermissionMode::Autopilot,
                            "Autopilot",
                        )
                        .clicked()
                    {
                        actions.push(SettingsAction::SetDefaultPermissionMode(
                            PermissionMode::Autopilot,
                        ));
                    }
                });

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Padrões bloqueados automaticamente no Autopilot:")
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                );
                ui.add_space(4.0);
                for (idx, pat) in settings.blocked_command_patterns.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(pat)
                                .monospace()
                                .size(11.5)
                                .color(p.text_primary),
                        );
                        if icon_button(
                            ui,
                            Icon::Close,
                            10.5,
                            p.text_tertiary,
                            p.status_red,
                            "Remover padrão",
                        )
                        .clicked()
                        {
                            actions.push(SettingsAction::RemoveBlockedPattern(idx));
                        }
                    });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.new_pattern_buf)
                            .hint_text("Adicionar padrão bloqueado (ex.: drop table)")
                            .desired_width((ui.available_width() - 120.0).max(160.0)),
                    );
                    let can_add = !ui_state.new_pattern_buf.trim().is_empty();
                    if ui
                        .add_enabled(can_add, secondary_button("Adicionar", p))
                        .clicked()
                    {
                        let pat = std::mem::take(&mut ui_state.new_pattern_buf);
                        actions.push(SettingsAction::AddBlockedPattern(pat.trim().to_string()));
                    }
                });
            });

            ui.add_space(10.0);

            // 4. Integração Opcional & Portabilidade
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Integração Opcional & Portabilidade")
                        .font(font_semibold(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                let detected_str = detected_editor
                    .map(|ed| format!("Auto-detectado: {}", ed.display()))
                    .unwrap_or_else(|| String::from("Nenhum editor detectado no PATH"));
                ui.label(
                    egui::RichText::new(format!("Comando do botão Open IDE ({detected_str}):"))
                        .font(font_medium(11.5))
                        .color(p.text_secondary),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.editor_cmd_buf)
                            .hint_text("Ex.: code -g \"{file}:{line}\" (vazio = auto-detecção)")
                            .desired_width((ui.available_width() - 100.0).max(180.0)),
                    );
                    if ui.add(secondary_button("Salvar", p)).clicked() {
                        actions.push(SettingsAction::SetExternalEditorCommand(
                            ui_state.editor_cmd_buf.trim().to_string(),
                        ));
                    }
                });

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Armazenamento 100% Portátil em Uso:")
                        .font(font_medium(12.0))
                        .color(p.text_secondary),
                );
                for (label, dir) in [
                    ("Dados (./data/)", &paths.data_dir),
                    ("Logs (./data/logs/)", &paths.logs_dir),
                    ("Sidecar (./bin/)", &paths.bin_dir),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{label}: {}", dir.display()))
                                .monospace()
                                .size(11.5)
                                .color(p.text_primary),
                        );
                        if ui.add(secondary_button("Abrir Pasta", p)).clicked() {
                            actions.push(SettingsAction::OpenDirectory(dir.clone()));
                        }
                    });
                }
            });

            ui.add_space(16.0);
        });

    let _ = (vec2(0.0, 0.0), CornerRadius::ZERO, Margin::ZERO, Sense::hover(), Stroke::NONE, danger_button);
    actions
}

fn render_quota_summary_lines(ui: &mut Ui, quota: &CopilotQuotaInfo, p: &ThemePalette) {
    let account = quota
        .account_login
        .as_deref()
        .unwrap_or("Não reportado pelo runtime");
    let plan = quota
        .plan_name
        .as_deref()
        .unwrap_or("Não reportado pelo runtime");
    let quota_str = match (quota.quota_used, quota.quota_limit, quota.ratio()) {
        (Some(u), Some(l), Some(r)) => {
            let unit = quota.quota_unit.as_deref().unwrap_or("créditos");
            format!("{u:.1} / {l:.1} {unit} ({:.0}%)", r * 100.0)
        }
        (None, None, Some(r)) => format!("{:.0}% usado", r * 100.0),
        _ => String::from("Não reportado pelo runtime"),
    };
    let reset = quota
        .reset_date
        .as_deref()
        .unwrap_or("Não reportado pelo runtime");

    ui.label(
        egui::RichText::new(format!(
            "Conta: {account}  ·  Plano: {plan}\nCota mensal: {quota_str}  ·  Reset: {reset}"
        ))
        .font(font_medium(11.5))
        .color(p.text_primary),
    );
    if let Some(note) = &quota.fusion_discount_note {
        ui.label(
            egui::RichText::new(note)
                .font(font_medium(11.0))
                .color(p.text_tertiary),
        );
    }
}
