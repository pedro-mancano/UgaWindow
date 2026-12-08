use chrono::{DateTime, Utc};
use egui::{pos2, vec2, Color32, CornerRadius, Margin, Rect, ScrollArea, Sense, Stroke, Ui};
use uuid::Uuid;

use super::icons::{draw_icon, icon_button, Icon};
use super::theme::{font_medium, font_semibold, status_color, status_pill, ThemePalette};
use crate::core::models::{Project, Session, SessionStatus};
use crate::customizations::{CustomizationSection, CustomizationsSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxFilter {
    All,
    Active,
    Approval,
}

impl InboxFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Active => "Ativas",
            Self::Approval => "Aprovação",
        }
    }
}

pub enum SidebarAction {
    NewSessionQuick,
    OpenAutomations,
    OpenCustomization(CustomizationSection),
    OpenSettings,
    PickProjectFolder,
    RemoveProject(Uuid),
    CreateSession {
        project_id: Uuid,
        use_worktree: bool,
    },
    SelectSession(Uuid),
    RenameSession {
        session_id: Uuid,
        new_title: String,
    },
    ArchiveSession(Uuid),
    UnarchiveSession(Uuid),
    DeleteSession(Uuid),
}

pub struct SidebarState {
    pub search_query: String,
    pub show_search: bool,
    pub show_filters: bool,
    pub filter: InboxFilter,
    pub done_expanded: bool,
    pub renaming_session: Option<Uuid>,
    pub rename_buffer: String,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            show_search: false,
            show_filters: false,
            filter: InboxFilter::All,
            done_expanded: false,
            renaming_session: None,
            rename_buffer: String::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    projects: &mut [Project],
    sessions: &[Session],
    active_session_id: Option<Uuid>,
    git_available: bool,
    automations_count: usize,
    customizations: &CustomizationsSnapshot,
    active_cust_section: Option<CustomizationSection>,
    in_automations_view: bool,
    in_settings_view: bool,
    p: &ThemePalette,
) -> Vec<SidebarAction> {
    let mut actions = Vec::new();

    ui.vertical(|ui| {
        // 1. Topo fixo: + Nova Sessão + Automações
        let new_sess_resp = egui::Frame::new()
            .fill(p.bg_elevated)
            .stroke(Stroke::new(1.0_f32, p.border_strong))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    draw_icon(ui, Icon::Plus, 13.0, p.accent_bar);
                    ui.label(
                        egui::RichText::new("Nova Sessão")
                            .font(font_medium(12.5))
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::new()
                            .fill(p.bg_base)
                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Ctrl+N")
                                        .monospace()
                                        .size(10.5)
                                        .color(p.text_tertiary),
                                );
                            });
                    });
                });
            })
            .response
            .interact(Sense::click());
        if new_sess_resp.clicked() {
            actions.push(SidebarAction::NewSessionQuick);
        }

        ui.add_space(4.0);
        let auto_bg = if in_automations_view {
            p.bg_elevated
        } else {
            Color32::TRANSPARENT
        };
        let auto_resp = egui::Frame::new()
            .fill(auto_bg)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    draw_icon(ui, Icon::Calendar, 13.0, p.text_secondary);
                    ui.label(
                        egui::RichText::new("Automações")
                            .font(font_medium(12.5))
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(automations_count.to_string())
                                .font(font_medium(11.0))
                                .color(p.text_tertiary),
                        );
                    });
                });
            })
            .response
            .interact(Sense::click());
        if auto_resp.clicked() {
            actions.push(SidebarAction::OpenAutomations);
        }

        ui.add_space(2.0);
        let total_customs = customizations.mcp_servers.len()
            + customizations.skills.len()
            + customizations.instructions.len()
            + customizations.agents.len()
            + customizations.hooks.len()
            + customizations.tools.len();
        let cust_active = active_cust_section.is_some();
        let cust_resp = egui::Frame::new()
            .fill(if cust_active {
                p.bg_elevated
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    draw_icon(
                        ui,
                        Icon::Wrench,
                        13.0,
                        if cust_active {
                            p.accent_bar
                        } else {
                            p.text_secondary
                        },
                    );
                    ui.label(
                        egui::RichText::new("Customizations")
                            .font(font_medium(12.5))
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(total_customs.to_string())
                                .font(font_medium(11.0))
                                .color(p.text_tertiary),
                        );
                    });
                });
            })
            .response
            .interact(Sense::click());
        if cust_resp.clicked() {
            actions.push(SidebarAction::OpenCustomization(
                CustomizationSection::Overview,
            ));
        }

        ui.add_space(6.0);
        ui.separator();

        // 2. Meio scrollável: Sessões + Done (toda a altura disponível menos rodapé Settings)
        let footer_height = 42.0;
        let middle_height = (ui.available_height() - footer_height).max(160.0);

        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), middle_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Sessões")
                            .font(font_semibold(12.5))
                            .color(p.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if icon_button(
                            ui,
                            Icon::Folder,
                            13.0,
                            p.text_secondary,
                            p.text_primary,
                            "Abrir pasta de projeto (Ctrl+O)",
                        )
                        .clicked()
                        {
                            actions.push(SidebarAction::PickProjectFolder);
                        }
                        if icon_button(
                            ui,
                            Icon::Search,
                            13.0,
                            if state.show_search {
                                p.accent_bar
                            } else {
                                p.text_secondary
                            },
                            p.text_primary,
                            "Buscar sessões",
                        )
                        .clicked()
                        {
                            state.show_search = !state.show_search;
                        }
                        if icon_button(
                            ui,
                            Icon::Filter,
                            13.0,
                            if state.show_filters || state.filter != InboxFilter::All {
                                p.accent_bar
                            } else {
                                p.text_secondary
                            },
                            p.text_primary,
                            "Filtrar sessões",
                        )
                        .clicked()
                        {
                            state.show_filters = !state.show_filters;
                        }
                    });
                });

                if state.show_search {
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(p.bg_base)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.search_query)
                                    .frame(false)
                                    .hint_text(
                                        egui::RichText::new("Filtrar sessões...")
                                            .color(p.text_tertiary)
                                            .size(12.0),
                                    )
                                    .desired_width(f32::INFINITY),
                            );
                        });
                }

                if state.show_filters {
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(p.bg_base)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.columns(3, |cols| {
                                for (col, filter) in cols.iter_mut().zip([
                                    InboxFilter::All,
                                    InboxFilter::Active,
                                    InboxFilter::Approval,
                                ]) {
                                    let active = state.filter == filter;
                                    let btn = egui::Button::new(
                                        egui::RichText::new(filter.label())
                                            .font(font_medium(11.0))
                                            .color(if active {
                                                p.text_primary
                                            } else {
                                                p.text_secondary
                                            }),
                                    )
                                    .fill(if active {
                                        p.bg_active_seg
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(col.available_width(), 22.0));
                                    if col.add(btn).clicked() {
                                        state.filter = filter;
                                    }
                                }
                            });
                        });
                }

                ui.add_space(4.0);
                ScrollArea::vertical()
                    .id_salt("sidebar_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if projects.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                draw_icon(ui, Icon::Folder, 24.0, p.text_tertiary);
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new("Nenhuma pasta aberta")
                                        .font(font_medium(12.0))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(4.0);
                                if ui.button("+ Abrir Pasta").clicked() {
                                    actions.push(SidebarAction::PickProjectFolder);
                                }
                            });
                            return;
                        }

                        let query = state.search_query.trim().to_ascii_lowercase();

                        for project in projects.iter_mut() {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let chev = if project.expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                };
                                if icon_button(
                                    ui,
                                    chev,
                                    12.0,
                                    p.text_secondary,
                                    p.text_primary,
                                    "Expandir/recolher projeto",
                                )
                                .clicked()
                                {
                                    project.expanded = !project.expanded;
                                }

                                if ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new(&project.name)
                                                .font(font_semibold(12.5))
                                                .color(p.text_primary),
                                        )
                                        .truncate()
                                        .sense(Sense::click()),
                                    )
                                    .clicked()
                                {
                                    project.expanded = !project.expanded;
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        if icon_button(
                                            ui,
                                            Icon::Close,
                                            11.0,
                                            p.text_tertiary,
                                            p.status_red,
                                            "Remover projeto",
                                        )
                                        .clicked()
                                        {
                                            actions.push(SidebarAction::RemoveProject(project.id));
                                        }
                                        if git_available
                                            && project.root_path.join(".git").exists()
                                            && icon_button(
                                                ui,
                                                Icon::GitBranch,
                                                12.0,
                                                p.text_secondary,
                                                p.accent_bar,
                                                "Nova sessão em Git Worktree",
                                            )
                                            .clicked()
                                        {
                                            actions.push(SidebarAction::CreateSession {
                                                project_id: project.id,
                                                use_worktree: true,
                                            });
                                        }
                                        if icon_button(
                                            ui,
                                            Icon::Plus,
                                            12.0,
                                            p.text_secondary,
                                            p.text_primary,
                                            "Nova sessão neste projeto",
                                        )
                                        .clicked()
                                        {
                                            actions.push(SidebarAction::CreateSession {
                                                project_id: project.id,
                                                use_worktree: false,
                                            });
                                        }
                                    },
                                );
                            });

                            if !project.expanded {
                                continue;
                            }

                            let mut project_sessions: Vec<&Session> = sessions
                                .iter()
                                .filter(|s| s.project_id == project.id && !s.archived)
                                .filter(|s| match state.filter {
                                    InboxFilter::All => true,
                                    InboxFilter::Active => {
                                        s.status.is_working() || s.status.is_awaiting_permission()
                                    }
                                    InboxFilter::Approval => s.status.is_awaiting_permission(),
                                })
                                .filter(|s| {
                                    query.is_empty()
                                        || s.title.to_ascii_lowercase().contains(&query)
                                })
                                .collect();
                            project_sessions.sort_by_key(|a| std::cmp::Reverse(a.updated_at));

                            for sess in project_sessions {
                                render_session_card(
                                    ui,
                                    state,
                                    sess,
                                    active_session_id == Some(sess.id)
                                        && active_cust_section.is_none()
                                        && !in_automations_view,
                                    p,
                                    &mut actions,
                                );
                            }
                        }

                        // Seção expansível Done (sessões arquivadas)
                        let done_sessions: Vec<&Session> =
                            sessions.iter().filter(|s| s.archived).collect();
                        if !done_sessions.is_empty() {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                let chev = if state.done_expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                };
                                if icon_button(
                                    ui,
                                    chev,
                                    11.0,
                                    p.text_tertiary,
                                    p.text_primary,
                                    "Mostrar/ocultar sessões concluídas",
                                )
                                .clicked()
                                {
                                    state.done_expanded = !state.done_expanded;
                                }
                                ui.label(
                                    egui::RichText::new(format!("Done ({})", done_sessions.len()))
                                        .font(font_medium(12.0))
                                        .color(p.text_secondary),
                                );
                            });

                            if state.done_expanded {
                                for sess in done_sessions {
                                    ui.horizontal(|ui| {
                                        ui.add_space(12.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&sess.title)
                                                    .font(font_medium(12.0))
                                                    .color(p.text_tertiary),
                                            )
                                            .truncate(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    Icon::Trash,
                                                    11.0,
                                                    p.text_tertiary,
                                                    p.status_red,
                                                    "Excluir sessão",
                                                )
                                                .clicked()
                                                {
                                                    actions
                                                        .push(SidebarAction::DeleteSession(sess.id));
                                                }
                                                if icon_button(
                                                    ui,
                                                    Icon::Undo,
                                                    11.0,
                                                    p.text_secondary,
                                                    p.accent_bar,
                                                    "Reabrir sessão",
                                                )
                                                .clicked()
                                                {
                                                    actions.push(SidebarAction::UnarchiveSession(
                                                        sess.id,
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                        }
                    });
            },
        );

        ui.separator();

        // 3. Rodapé fixo: Settings
        let settings_resp = egui::Frame::new()
            .fill(if in_settings_view {
                p.bg_elevated
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    draw_icon(
                        ui,
                        Icon::Settings,
                        13.0,
                        if in_settings_view {
                            p.accent_bar
                        } else {
                            p.text_secondary
                        },
                    );
                    ui.label(
                        egui::RichText::new("Settings")
                            .font(font_medium(12.5))
                            .color(p.text_primary),
                    );
                });
            })
            .response
            .interact(Sense::click());
        if settings_resp.clicked() {
            actions.push(SidebarAction::OpenSettings);
        }
    });

    actions
}

fn render_session_card(
    ui: &mut Ui,
    state: &mut SidebarState,
    sess: &Session,
    is_selected: bool,
    p: &ThemePalette,
    actions: &mut Vec<SidebarAction>,
) {
    let fill = if is_selected {
        p.bg_elevated
    } else {
        p.bg_surface
    };
    let border = if is_selected {
        Stroke::new(1.0_f32, p.border_subtle)
    } else {
        Stroke::NONE
    };

    let card_resp = egui::Frame::new()
        .fill(fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if state.renaming_session == Some(sess.id) {
                let edit = ui.text_edit_singleline(&mut state.rename_buffer);
                if edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let trimmed = state.rename_buffer.trim().to_string();
                    if !trimmed.is_empty() {
                        actions.push(SidebarAction::RenameSession {
                            session_id: sess.id,
                            new_title: trimmed,
                        });
                    }
                    state.renaming_session = None;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(relative_time(sess.updated_at))
                                .font(font_medium(11.0))
                                .color(p.text_tertiary),
                        );
                        if sess.is_worktree {
                            ui.label(
                                egui::RichText::new("WT")
                                    .font(font_medium(10.5))
                                    .color(p.accent_bar),
                            );
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&sess.title)
                                        .font(font_medium(12.5))
                                        .color(p.text_primary),
                                )
                                .truncate(),
                            );
                        });
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    status_pill(ui, &sess.status, p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            Icon::Archive,
                            11.0,
                            p.text_tertiary,
                            p.text_primary,
                            "Mover para Done",
                        )
                        .clicked()
                        {
                            actions.push(SidebarAction::ArchiveSession(sess.id));
                        }
                        if sess.diff_summary.files_changed > 0 {
                            ui.label(
                                egui::RichText::new(format!("-{}", sess.diff_summary.deletions))
                                    .font(font_medium(11.0))
                                    .color(p.status_red),
                            );
                            ui.label(
                                egui::RichText::new(format!("+{}", sess.diff_summary.additions))
                                    .font(font_medium(11.0))
                                    .color(p.status_green),
                            );
                        }
                    });
                });

                if let SessionStatus::Working { summary }
                | SessionStatus::AwaitingPermission { summary } = &sess.status
                {
                    if !summary.is_empty() {
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(summary)
                                    .font(font_medium(11.0))
                                    .color(status_color(&sess.status, p)),
                            )
                            .truncate(),
                        );
                    }
                }
            }
        });

    let resp = card_resp.response.interact(Sense::click());
    if is_selected || sess.status.is_awaiting_permission() {
        let bar_color = if sess.status.is_awaiting_permission() {
            p.status_amber
        } else {
            p.accent_bar
        };
        let r = card_resp.response.rect;
        let bar_rect = Rect::from_min_max(
            pos2(r.left() + 1.0, r.top() + 6.0),
            pos2(r.left() + 3.0, r.bottom() - 6.0),
        );
        ui.painter().rect_filled(bar_rect, 1.0, bar_color);
    } else if resp.hovered() {
        let r = card_resp.response.rect;
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, p.bg_hover),
            egui::StrokeKind::Inside,
        );
    }

    if resp.clicked() {
        actions.push(SidebarAction::SelectSession(sess.id));
    }
    resp.context_menu(|ui| {
        if ui.button("Renomear").clicked() {
            state.renaming_session = Some(sess.id);
            state.rename_buffer = sess.title.clone();
            ui.close_menu();
        }
        if ui.button("Mover para Done").clicked() {
            actions.push(SidebarAction::ArchiveSession(sess.id));
            ui.close_menu();
        }
        if ui
            .button(egui::RichText::new("Excluir").color(p.status_red))
            .clicked()
        {
            actions.push(SidebarAction::DeleteSession(sess.id));
            ui.close_menu();
        }
    });
    ui.add_space(2.0);
}

fn relative_time(dt: DateTime<Utc>) -> String {
    let secs = (Utc::now() - dt).num_seconds().max(0);
    if secs < 60 {
        String::from("agora")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}
