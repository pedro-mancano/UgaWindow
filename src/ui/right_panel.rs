use std::collections::{BTreeMap, HashMap};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use egui::{pos2, vec2, Color32, CornerRadius, Margin, ScrollArea, Sense, Stroke, Ui, Vec2};
use uuid::Uuid;

use super::icons::{draw_icon, icon_button, Icon};
use super::theme::{
    danger_button, font_medium, font_semibold, primary_button, secondary_button,
    SyntaxHighlighter, ThemePalette,
};
use crate::core::diagnostics::{DiagnosticsHub, LogCategory, LogFilter};
use crate::core::models::{ChangeKind, DiffLineKind, FileChange};
use crate::runner::{detect_quick_commands, format_output_for_copilot, AnsiColor, RunnerTabState};
use crate::workspace::indexer::{IndexedFile, WorkspaceIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Changes,
    Files,
    Runner,
    Logs,
}

#[derive(Default)]
pub struct FileViewerState {
    pub abs_path: Option<PathBuf>,
    pub rel_display: String,
    pub content: String,
    pub edit_mode: bool,
    pub dirty: bool,
    pub jump_to_line: Option<usize>,
    pub error: Option<String>,
}

pub struct RightPanelState {
    pub active_tab: RightTab,
    pub selected_change_idx: usize,
    pub confirm_revert_rel: Option<PathBuf>,
    pub file_filter: String,
    pub viewer: FileViewerState,
    pub runner_tabs_by_session: HashMap<Uuid, Vec<RunnerTabState>>,
    pub active_runner_tab: HashMap<Uuid, Uuid>,
    pub log_filter: LogFilter,
}

impl Default for RightPanelState {
    fn default() -> Self {
        Self {
            active_tab: RightTab::Changes,
            selected_change_idx: 0,
            confirm_revert_rel: None,
            file_filter: String::new(),
            viewer: FileViewerState::default(),
            runner_tabs_by_session: HashMap::new(),
            active_runner_tab: HashMap::new(),
            log_filter: LogFilter::All,
        }
    }
}

impl RightPanelState {
    pub fn ensure_session_tab(&mut self, session_id: Uuid) -> Uuid {
        let tabs = self.runner_tabs_by_session.entry(session_id).or_default();
        if tabs.is_empty() {
            tabs.push(RunnerTabState::new("Task 1"));
        }
        let active = self.active_runner_tab.entry(session_id).or_insert(tabs[0].id);
        if !tabs.iter().any(|t| t.id == *active) {
            *active = tabs[0].id;
        }
        *active
    }

    pub fn active_tab_mut(&mut self, session_id: Uuid) -> &mut RunnerTabState {
        let active_id = self.ensure_session_tab(session_id);
        let tabs = self.runner_tabs_by_session.entry(session_id).or_default();
        let idx = tabs.iter().position(|t| t.id == active_id).unwrap_or(0);
        &mut tabs[idx]
    }

    pub fn tab_mut_by_id(&mut self, session_id: Uuid, tab_id: Uuid) -> Option<&mut RunnerTabState> {
        self.runner_tabs_by_session
            .get_mut(&session_id)?
            .iter_mut()
            .find(|t| t.id == tab_id)
    }

    pub fn add_runner_tab(&mut self, session_id: Uuid) -> Uuid {
        let tabs = self.runner_tabs_by_session.entry(session_id).or_default();
        let next_num = tabs.len() + 1;
        let tab = RunnerTabState::new(format!("Task {next_num}"));
        let id = tab.id;
        tabs.push(tab);
        self.active_runner_tab.insert(session_id, id);
        id
    }

    pub fn close_runner_tab(&mut self, session_id: Uuid, tab_id: Uuid) {
        if let Some(tabs) = self.runner_tabs_by_session.get_mut(&session_id) {
            tabs.retain(|t| t.id != tab_id);
            if tabs.is_empty() {
                tabs.push(RunnerTabState::new("Task 1"));
            }
            let next_active = tabs[0].id;
            if self.active_runner_tab.get(&session_id).copied() == Some(tab_id) {
                self.active_runner_tab.insert(session_id, next_active);
            }
        }
    }

    pub fn running_tasks_count(&self) -> usize {
        self.runner_tabs_by_session
            .values()
            .flat_map(|v| v.iter())
            .filter(|t| t.running)
            .count()
    }
}

pub enum RightPanelAction {
    RefreshChanges(Uuid),
    RevertFile {
        session_id: Uuid,
        rel_path: PathBuf,
    },
    OpenFileInViewer {
        path: PathBuf,
        line: Option<usize>,
    },
    SaveViewerFile {
        path: PathBuf,
        content: String,
    },
    OpenExternal {
        path: PathBuf,
        line: Option<usize>,
    },
    MentionFile {
        rel_path: PathBuf,
        abs_path: PathBuf,
        display_name: String,
    },
    RunCommand {
        session_id: Uuid,
        tab_id: Uuid,
        command: String,
    },
    StopRunner {
        session_id: Uuid,
        tab_id: Uuid,
    },
    CloseRunnerTab {
        session_id: Uuid,
        tab_id: Uuid,
    },
    SendRunnerOutputToCopilot {
        title: String,
        body: String,
    },
    CopyDiagnostic,
    OpenLogsFolder,
}

/// Mini rail vertical na borda direita para alternar rapidamente as 4 abas.
pub fn render_right_rail(
    ui: &mut Ui,
    active_tab: RightTab,
    panel_visible: bool,
    changes_count: usize,
    running_tasks_count: usize,
    p: &ThemePalette,
) -> Option<RightTab> {
    let mut clicked_tab = None;
    ui.vertical_centered(|ui| {
        ui.add_space(6.0);
        for (tab, icon, tip) in [
            (RightTab::Changes, Icon::Layers, "Alterações (Changes)"),
            (RightTab::Files, Icon::Folder, "Arquivos do Projeto"),
            (RightTab::Runner, Icon::Terminal, "Rodar Código / Background Tasks"),
            (RightTab::Logs, Icon::Logs, "Logs e Diagnóstico"),
        ] {
            let active = panel_visible && active_tab == tab;
            let resp = icon_button(
                ui,
                icon,
                15.0,
                if active {
                    p.accent_bar
                } else {
                    p.text_secondary
                },
                p.text_primary,
                tip,
            );
            if active {
                let r = resp.rect;
                ui.painter().line_segment(
                    [pos2(r.right() + 2.0, r.top() + 3.0), pos2(r.right() + 2.0, r.bottom() - 3.0)],
                    Stroke::new(2.0_f32, p.accent_blue),
                );
            }
            if tab == RightTab::Changes && changes_count > 0 {
                let badge_pos = pos2(resp.rect.right() - 4.0, resp.rect.top() + 4.0);
                ui.painter().circle_filled(badge_pos, 4.0, p.accent_blue);
            }
            if tab == RightTab::Runner && running_tasks_count > 0 {
                let badge_pos = pos2(resp.rect.right() - 4.0, resp.rect.top() + 4.0);
                ui.painter().circle_filled(badge_pos, 4.0, p.status_green);
            }
            if resp.clicked() {
                clicked_tab = Some(tab);
            }
            ui.add_space(6.0);
        }
    });
    clicked_tab
}

#[allow(clippy::too_many_arguments)]
pub fn render_right_panel(
    ui: &mut Ui,
    state: &mut RightPanelState,
    session_id: Option<Uuid>,
    working_dir: Option<&PathBuf>,
    changes: &[FileChange],
    index: Option<&WorkspaceIndex>,
    external_editor_available: bool,
    diagnostics: &DiagnosticsHub,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
) -> Vec<RightPanelAction> {
    let mut actions = Vec::new();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if render_underline_tab(
            ui,
            "Changes",
            Some(changes.len()),
            state.active_tab == RightTab::Changes,
            p,
        ) {
            state.active_tab = RightTab::Changes;
        }
        if render_underline_tab(ui, "Arquivos", None, state.active_tab == RightTab::Files, p) {
            state.active_tab = RightTab::Files;
        }
        if render_underline_tab(
            ui,
            "Rodar Código",
            None,
            state.active_tab == RightTab::Runner,
            p,
        ) {
            state.active_tab = RightTab::Runner;
        }
        if render_underline_tab(ui, "Logs", None, state.active_tab == RightTab::Logs, p) {
            state.active_tab = RightTab::Logs;
        }
    });
    ui.separator();

    match state.active_tab {
        RightTab::Changes => {
            render_changes_tab(
                ui,
                state,
                session_id,
                changes,
                external_editor_available,
                highlighter,
                p,
                &mut actions,
            );
        }
        RightTab::Files => {
            render_files_tab(
                ui,
                state,
                index,
                changes,
                external_editor_available,
                highlighter,
                p,
                &mut actions,
            );
        }
        RightTab::Runner => {
            render_runner_tab(ui, state, session_id, working_dir, p, &mut actions);
        }
        RightTab::Logs => {
            render_logs_tab(ui, state, session_id, diagnostics, p, &mut actions);
        }
    }

    actions
}

fn render_underline_tab(
    ui: &mut Ui,
    label: &str,
    count: Option<usize>,
    active: bool,
    p: &ThemePalette,
) -> bool {
    let text_color = if active {
        p.text_primary
    } else {
        p.text_secondary
    };
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let lbl_resp = ui.add(
                egui::Label::new(
                    egui::RichText::new(label)
                        .font(font_medium(12.5))
                        .color(text_color),
                )
                .sense(Sense::click()),
            );
            let mut clicked = lbl_resp.clicked();
            if let Some(n) = count {
                let badge = egui::Frame::new()
                    .fill(p.bg_hover)
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(6, 1))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(n.to_string())
                                .font(font_medium(10.5))
                                .color(p.text_secondary),
                        );
                    });
                if badge.response.interact(Sense::click()).clicked() {
                    clicked = true;
                }
            }
            (lbl_resp, clicked)
        })
        .inner;

    if active {
        let r = resp.0.rect;
        let y = r.bottom() + 4.0;
        ui.painter().line_segment(
            [pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(2.0_f32, p.accent_blue),
        );
    }
    resp.1
}

fn file_icon_for_path(path: &std::path::Path) -> Icon {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "c" | "cpp" | "h" | "hpp"
        | "html" | "css" | "scss" | "json" | "toml" | "yaml" | "yml" | "sh" | "ps1" => {
            Icon::Code
        }
        "md" | "txt" | "rst" => Icon::Book,
        _ => Icon::File,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_changes_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    session_id: Option<Uuid>,
    changes: &[FileChange],
    external_editor_available: bool,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
    actions: &mut Vec<RightPanelAction>,
) {
    let total_add: usize = changes.iter().map(|c| c.additions).sum();
    let total_del: usize = changes.iter().map(|c| c.deletions).sum();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            egui::RichText::new("Alterações")
                .font(font_semibold(13.0))
                .color(p.text_primary),
        );
        if !changes.is_empty() {
            let file_word = if changes.len() == 1 {
                "arquivo"
            } else {
                "arquivos"
            };
            ui.label(
                egui::RichText::new(format!("{} {file_word}", changes.len()))
                    .font(font_medium(11.5))
                    .color(p.text_secondary),
            );
            ui.label(
                egui::RichText::new(format!("+{total_add}"))
                    .font(font_medium(11.5))
                    .color(p.status_green),
            );
            ui.label(
                egui::RichText::new(format!("-{total_del}"))
                    .font(font_medium(11.5))
                    .color(p.status_red),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(sid) = session_id {
                if icon_button(
                    ui,
                    Icon::Refresh,
                    13.0,
                    p.text_secondary,
                    p.text_primary,
                    "Atualizar alterações",
                )
                .clicked()
                {
                    actions.push(RightPanelAction::RefreshChanges(sid));
                }
            }
        });
    });

    if changes.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            draw_icon(ui, Icon::Layers, 28.0, p.text_tertiary);
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Nenhuma alteração nesta sessão ainda")
                    .font(font_medium(12.5))
                    .color(p.text_secondary),
            );
            ui.label(
                egui::RichText::new("Edições feitas pelo Copilot aparecerão aqui para revisão.")
                    .font(font_medium(11.5))
                    .color(p.text_tertiary),
            );
        });
        return;
    }

    if state.selected_change_idx >= changes.len() {
        state.selected_change_idx = 0;
    }

    ScrollArea::vertical()
        .id_salt("changes_file_list")
        .max_height(165.0)
        .show(ui, |ui| {
            for (i, ch) in changes.iter().enumerate() {
                let selected = i == state.selected_change_idx;
                let file_name = ch
                    .rel_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| ch.rel_path.to_string_lossy().to_string());
                let parent_rel = ch
                    .rel_path
                    .parent()
                    .map(|pr| pr.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();

                let (badge_bg, badge_fg) = match ch.kind {
                    ChangeKind::Added => (p.badge_ok_bg, p.status_green),
                    ChangeKind::Modified => (p.badge_warn_bg, p.badge_warn_text),
                    ChangeKind::Deleted => (p.badge_err_bg, p.badge_err_text),
                };

                let row_resp = egui::Frame::new()
                    .fill(if selected {
                        p.bg_hover
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            draw_icon(
                                ui,
                                file_icon_for_path(&ch.rel_path),
                                12.0,
                                if selected {
                                    p.accent_bar
                                } else {
                                    p.text_secondary
                                },
                            );
                            ui.label(
                                egui::RichText::new(&file_name)
                                    .font(font_medium(12.5))
                                    .color(p.text_primary),
                            );
                            if !parent_rel.is_empty() && parent_rel != "." {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&parent_rel)
                                            .font(font_medium(11.0))
                                            .color(p.text_tertiary),
                                    )
                                    .truncate(),
                                );
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    egui::Frame::new()
                                        .fill(badge_bg)
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(ch.kind.label())
                                                    .monospace()
                                                    .font(font_medium(10.5))
                                                    .color(badge_fg),
                                            );
                                        });
                                    ui.label(
                                        egui::RichText::new(format!("-{}", ch.deletions))
                                            .font(font_medium(11.0))
                                            .color(p.status_red),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("+{}", ch.additions))
                                            .font(font_medium(11.0))
                                            .color(p.status_green),
                                    );
                                },
                            );
                        });
                    })
                    .response
                    .interact(Sense::click());

                if row_resp.clicked() {
                    state.selected_change_idx = i;
                }
            }
        });

    ui.separator();
    let change = &changes[state.selected_change_idx];
    ui.horizontal_wrapped(|ui| {
        if ui.add(secondary_button("Abrir no Visualizador", p)).clicked() {
            actions.push(RightPanelAction::OpenFileInViewer {
                path: change.abs_path.clone(),
                line: None,
            });
            state.active_tab = RightTab::Files;
        }
        if external_editor_available
            && ui.add(secondary_button("Abrir Externamente", p)).clicked()
        {
            actions.push(RightPanelAction::OpenExternal {
                path: change.abs_path.clone(),
                line: None,
            });
        }
        if let Some(sid) = session_id {
            if state.confirm_revert_rel.as_ref() == Some(&change.rel_path) {
                if ui.add(danger_button("Confirmar Reverter", p)).clicked() {
                    actions.push(RightPanelAction::RevertFile {
                        session_id: sid,
                        rel_path: change.rel_path.clone(),
                    });
                    state.confirm_revert_rel = None;
                }
                if ui.add(secondary_button("Cancelar", p)).clicked() {
                    state.confirm_revert_rel = None;
                }
            } else if ui.add(danger_button("Reverter Arquivo", p)).clicked() {
                state.confirm_revert_rel = Some(change.rel_path.clone());
            }
        }
    });

    ui.add_space(4.0);
    let ext = SyntaxHighlighter::ext_from_path(&change.rel_path).to_string();
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("diff_view", &change.rel_path))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for hunk in &change.hunks {
                        egui::Frame::new()
                            .fill(p.diff_hunk_bg)
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new(&hunk.header)
                                        .monospace()
                                        .small()
                                        .color(p.diff_hunk_text),
                                );
                            });
                        for (line_idx, line) in hunk.lines.iter().enumerate() {
                            let (bg, bar_color, sign_color, prefix) = match line.kind {
                                DiffLineKind::Add => {
                                    (p.diff_add_bg, p.diff_add_bar, p.diff_add_sign, "+")
                                }
                                DiffLineKind::Delete => {
                                    (p.diff_del_bg, p.diff_del_bar, p.diff_del_sign, "-")
                                }
                                DiffLineKind::Context => (
                                    Color32::TRANSPARENT,
                                    Color32::TRANSPARENT,
                                    p.text_tertiary,
                                    " ",
                                ),
                            };
                            let old_n = line
                                .old_line
                                .map(|n| format!("{n:>4}"))
                                .unwrap_or_else(|| String::from("    "));
                            let new_n = line
                                .new_line
                                .map(|n| format!("{n:>4}"))
                                .unwrap_or_else(|| String::from("    "));

                            let mut h = DefaultHasher::new();
                            change.rel_path.hash(&mut h);
                            line_idx.hash(&mut h);
                            line.content.hash(&mut h);
                            let mut job =
                                highlighter.highlight_line_cached(h.finish(), &ext, &line.content);
                            job.wrap.max_width = f32::INFINITY;

                            egui::Frame::new().fill(bg).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (bar, _) =
                                        ui.allocate_exact_size(vec2(3.0, 16.0), Sense::hover());
                                    if bar_color != Color32::TRANSPARENT {
                                        ui.painter().rect_filled(bar, 0.0, bar_color);
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{old_n} {new_n}"))
                                            .monospace()
                                            .small()
                                            .color(p.text_tertiary),
                                    );
                                    ui.label(
                                        egui::RichText::new(prefix)
                                            .monospace()
                                            .small()
                                            .strong()
                                            .color(sign_color),
                                    );
                                    ui.label(job);
                                });
                            });
                        }
                    }
                });
        });
}

#[derive(Default)]
struct FileTreeNode {
    dirs: BTreeMap<String, FileTreeNode>,
    files: Vec<IndexedFile>,
    change_kind: Option<ChangeKind>,
}

fn build_file_tree(
    files: &[IndexedFile],
    change_map: &HashMap<String, ChangeKind>,
) -> FileTreeNode {
    let mut root = FileTreeNode::default();
    for file in files {
        let parts: Vec<&str> = file.rel_display.split('/').collect();
        let file_kind = change_map.get(&file.rel_display).copied();
        let mut cur = &mut root;
        for dir_part in &parts[..parts.len().saturating_sub(1)] {
            cur = cur.dirs.entry((*dir_part).to_string()).or_default();
            if cur.change_kind.is_none() {
                cur.change_kind = file_kind;
            }
        }
        cur.files.push(file.clone());
    }
    root
}

fn render_tree_node(
    ui: &mut Ui,
    node: &FileTreeNode,
    prefix: &str,
    viewer_open: Option<&PathBuf>,
    change_map: &HashMap<String, ChangeKind>,
    p: &ThemePalette,
    actions: &mut Vec<RightPanelAction>,
) {
    for (dir_name, child) in &node.dirs {
        let dir_id = ui.make_persistent_id(("tree_dir", prefix, dir_name));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), dir_id, true)
            .show_header(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    draw_icon(ui, Icon::Folder, 12.0, p.text_secondary);
                    ui.label(
                        egui::RichText::new(dir_name)
                            .font(font_medium(12.0))
                            .color(p.text_primary),
                    );
                    if let Some(kind) = child.change_kind {
                        let dot_c = change_dot_color(kind, p);
                        let (dot, _) = ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, dot_c);
                    }
                });
            })
            .body(|ui| {
                let next_prefix = format!("{prefix}/{dir_name}");
                render_tree_node(ui, child, &next_prefix, viewer_open, change_map, p, actions);
            });
    }

    for file in &node.files {
        let is_open = viewer_open == Some(&file.abs_path);
        let file_name = file
            .rel_display
            .rsplit('/')
            .next()
            .unwrap_or(&file.rel_display);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            draw_icon(ui, Icon::File, 12.0, p.text_tertiary);
            if ui.selectable_label(is_open, file_name).clicked() {
                actions.push(RightPanelAction::OpenFileInViewer {
                    path: file.abs_path.clone(),
                    line: None,
                });
            }
            if let Some(kind) = change_map.get(&file.rel_display).copied() {
                let dot_c = change_dot_color(kind, p);
                let (dot, _) = ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, dot_c);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    Icon::Plus,
                    11.0,
                    p.text_tertiary,
                    p.accent_bar,
                    "Anexar no composer (@)",
                )
                .clicked()
                {
                    actions.push(RightPanelAction::MentionFile {
                        rel_path: file.rel_path.clone(),
                        abs_path: file.abs_path.clone(),
                        display_name: file.rel_display.clone(),
                    });
                }
            });
        });
    }
}

fn change_dot_color(kind: ChangeKind, p: &ThemePalette) -> Color32 {
    match kind {
        ChangeKind::Added => p.status_green,
        ChangeKind::Modified => p.status_amber,
        ChangeKind::Deleted => p.status_red,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_files_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    index: Option<&WorkspaceIndex>,
    changes: &[FileChange],
    external_editor_available: bool,
    highlighter: &mut SyntaxHighlighter,
    p: &ThemePalette,
    actions: &mut Vec<RightPanelAction>,
) {
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_icon(ui, Icon::Search, 13.0, p.text_tertiary);
                ui.add(
                    egui::TextEdit::singleline(&mut state.file_filter)
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("Filtrar arquivos do projeto...")
                                .color(p.text_tertiary)
                                .size(12.5),
                        )
                        .desired_width(f32::INFINITY),
                );
            });
        });

    if let Some(idx) = index {
        let mut change_map = HashMap::new();
        for ch in changes {
            change_map.insert(
                ch.rel_path.to_string_lossy().replace('\\', "/"),
                ch.kind,
            );
        }

        ScrollArea::vertical()
            .id_salt("files_tree_scroll")
            .max_height(200.0)
            .show(ui, |ui| {
                if state.file_filter.trim().is_empty() {
                    let tree = build_file_tree(&idx.files, &change_map);
                    render_tree_node(
                        ui,
                        &tree,
                        "root",
                        state.viewer.abs_path.as_ref(),
                        &change_map,
                        p,
                        actions,
                    );
                } else {
                    let items = idx.fuzzy_search(&state.file_filter, 40);
                    for file in items {
                        let is_open = state.viewer.abs_path.as_ref() == Some(&file.abs_path);
                        ui.horizontal(|ui| {
                            draw_icon(ui, Icon::File, 12.0, p.text_tertiary);
                            if ui.selectable_label(is_open, &file.rel_display).clicked() {
                                actions.push(RightPanelAction::OpenFileInViewer {
                                    path: file.abs_path.clone(),
                                    line: None,
                                });
                            }
                            if let Some(kind) = change_map.get(&file.rel_display).copied() {
                                let dot_c = change_dot_color(kind, p);
                                let (dot, _) =
                                    ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.0, dot_c);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        Icon::Plus,
                                        11.0,
                                        p.text_tertiary,
                                        p.accent_bar,
                                        "Anexar no composer (@)",
                                    )
                                    .clicked()
                                    {
                                        actions.push(RightPanelAction::MentionFile {
                                            rel_path: file.rel_path.clone(),
                                            abs_path: file.abs_path.clone(),
                                            display_name: file.rel_display.clone(),
                                        });
                                    }
                                },
                            );
                        });
                    }
                }
            });
    } else {
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Indexando arquivos do projeto...")
                .font(font_medium(12.0))
                .color(p.text_tertiary),
        );
    }

    ui.separator();
    if let Some(err) = &state.viewer.error {
        ui.label(
            egui::RichText::new(err)
                .font(font_medium(11.5))
                .color(p.badge_err_text),
        );
    }

    let Some(open_path) = state.viewer.abs_path.clone() else {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            draw_icon(ui, Icon::File, 24.0, p.text_tertiary);
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Clique em qualquer arquivo para abrir no Visualizador Interno.")
                    .font(font_medium(12.0))
                    .color(p.text_tertiary),
            );
        });
        return;
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(&state.viewer.rel_display)
                .font(font_semibold(12.5))
                .color(p.text_primary),
        );
        if state.viewer.dirty {
            let (dot, _) = ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.0, p.status_amber);
            ui.label(
                egui::RichText::new("modificado")
                    .font(font_medium(11.5))
                    .color(p.badge_warn_text),
            );
        }
        if icon_button(
            ui,
            Icon::Copy,
            12.0,
            p.text_secondary,
            p.text_primary,
            "Copiar conteúdo",
        )
        .clicked()
        {
            ui.ctx().copy_text(state.viewer.content.clone());
        }
        if icon_button(
            ui,
            Icon::Edit,
            12.0,
            if state.viewer.edit_mode {
                p.accent_bar
            } else {
                p.text_secondary
            },
            p.text_primary,
            if state.viewer.edit_mode {
                "Alternar para Modo Leitura"
            } else {
                "Editar arquivo"
            },
        )
        .clicked()
        {
            state.viewer.edit_mode = !state.viewer.edit_mode;
        }
        let save_hotkey = state.viewer.edit_mode
            && state.viewer.dirty
            && ui.ctx().input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S));
        if (state.viewer.dirty && ui.add(primary_button("Salvar (Ctrl+S)", p)).clicked())
            || save_hotkey
        {
            actions.push(RightPanelAction::SaveViewerFile {
                path: open_path.clone(),
                content: state.viewer.content.clone(),
            });
            state.viewer.dirty = false;
        }
        if external_editor_available
            && ui.add(secondary_button("Abrir Externamente", p)).clicked()
        {
            actions.push(RightPanelAction::OpenExternal {
                path: open_path.clone(),
                line: state.viewer.jump_to_line,
            });
        }
    });

    ui.add_space(4.0);
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("internal_viewer", &open_path))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.viewer.edit_mode {
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut state.viewer.content)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(22),
                        );
                        if resp.changed() {
                            state.viewer.dirty = true;
                        }
                    } else {
                        let ext = SyntaxHighlighter::ext_from_path(&open_path).to_string();
                        let jump = state.viewer.jump_to_line;
                        for (idx, line) in state.viewer.content.lines().enumerate() {
                            let line_no = idx + 1;
                            let is_target = jump == Some(line_no);
                            let mut h = DefaultHasher::new();
                            open_path.hash(&mut h);
                            line_no.hash(&mut h);
                            line.hash(&mut h);
                            let job = highlighter.highlight_line_cached(h.finish(), &ext, line);

                            let row_resp = egui::Frame::new()
                                .fill(if is_target {
                                    Color32::from_rgba_unmultiplied(76, 139, 245, 36)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{line_no:>4}"))
                                                .monospace()
                                                .small()
                                                .color(p.text_tertiary),
                                        );
                                        ui.label(job);
                                    });
                                })
                                .response;

                            if is_target {
                                row_resp.scroll_to_me(Some(egui::Align::Center));
                                state.viewer.jump_to_line = None;
                            }
                        }
                    }
                });
        });
}

fn render_runner_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    session_id: Option<Uuid>,
    working_dir: Option<&PathBuf>,
    p: &ThemePalette,
    actions: &mut Vec<RightPanelAction>,
) {
    let Some(sid) = session_id else {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            draw_icon(ui, Icon::Terminal, 24.0, p.text_tertiary);
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Selecione uma sessão para executar comandos.")
                    .font(font_medium(12.0))
                    .color(p.text_tertiary),
            );
        });
        return;
    };

    let active_tab_id = state.ensure_session_tab(sid);

    // Barra de abas de Background Tasks
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let tabs_snapshot: Vec<(Uuid, String, bool, Option<i32>)> = state
            .runner_tabs_by_session
            .get(&sid)
            .map(|v| {
                v.iter()
                    .map(|t| {
                        let label = if t.last_command.trim().is_empty() {
                            t.title.clone()
                        } else {
                            t.last_command.chars().take(16).collect()
                        };
                        (t.id, label, t.running, t.last_exit_code)
                    })
                    .collect()
            })
            .unwrap_or_default();

        ScrollArea::horizontal()
            .id_salt(("runner_tab_bar", sid))
            .max_width((ui.available_width() - 30.0).max(120.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (tid, title, running, exit_code) in &tabs_snapshot {
                        let is_active = *tid == active_tab_id;
                        let dot_color = if *running {
                            p.badge_work_dot
                        } else if *exit_code == Some(0) {
                            p.status_green
                        } else if exit_code.is_some() {
                            p.status_red
                        } else {
                            p.text_tertiary
                        };
                        let tab_frame = egui::Frame::new()
                            .fill(if is_active { p.bg_elevated } else { p.bg_base })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_active {
                                    p.border_strong
                                } else {
                                    p.border_subtle
                                },
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (dot, _) =
                                        ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.0, dot_color);
                                    let lbl = ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new(title)
                                                    .font(font_medium(11.0))
                                                    .color(if is_active {
                                                        p.text_primary
                                                    } else {
                                                        p.text_secondary
                                                    }),
                                            )
                                            .sense(Sense::click()),
                                        );
                                    if lbl.clicked() {
                                        state.active_runner_tab.insert(sid, *tid);
                                    }
                                    if tabs_snapshot.len() > 1
                                        && icon_button(
                                            ui,
                                            Icon::Close,
                                            9.5,
                                            p.text_tertiary,
                                            p.status_red,
                                            "Encerrar e fechar aba",
                                        )
                                        .clicked()
                                    {
                                        actions.push(RightPanelAction::CloseRunnerTab {
                                            session_id: sid,
                                            tab_id: *tid,
                                        });
                                    }
                                });
                            });
                        if tab_frame.response.interact(Sense::click()).clicked() {
                            state.active_runner_tab.insert(sid, *tid);
                        }
                    }
                });
            });

        if icon_button(
            ui,
            Icon::Plus,
            12.0,
            p.text_secondary,
            p.text_primary,
            "Nova aba de comando em paralelo",
        )
        .clicked()
        {
            state.add_runner_tab(sid);
        }
    });
    ui.add_space(4.0);

    let tab = state.active_tab_mut(sid);
    let tab_id = tab.id;
    let tab_running = tab.running;

    if let Some(dir) = working_dir {
        let quick = detect_quick_commands(dir);
        if !quick.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for q in quick {
                    if ui
                        .add_enabled(!tab_running, secondary_button(&q.label, p))
                        .clicked()
                    {
                        let tab = state.active_tab_mut(sid);
                        tab.command_input = q.command.clone();
                        trigger_runner_command(tab, sid, q.command, actions);
                    }
                }
            });
            ui.add_space(4.0);
        }
    }

    let tab = state.active_tab_mut(sid);
    if !tab.history.is_empty() {
        if ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            let next = match tab.history_idx {
                None => tab.history.len().saturating_sub(1),
                Some(idx) => idx.saturating_sub(1),
            };
            tab.history_idx = Some(next);
            if let Some(cmd) = tab.history.get(next) {
                tab.command_input = cmd.clone();
            }
        } else if ui.ctx().input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            if let Some(idx) = tab.history_idx {
                if idx + 1 < tab.history.len() {
                    tab.history_idx = Some(idx + 1);
                    tab.command_input = tab.history[idx + 1].clone();
                } else {
                    tab.history_idx = None;
                    tab.command_input.clear();
                }
            }
        }
    }

    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(&mut tab.command_input)
                .hint_text("Digite um comando (ex.: cargo test)...")
                .desired_width((ui.available_width() - 88.0).max(120.0)),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        if tab.running {
            if ui.add(danger_button("Parar", p)).clicked() {
                actions.push(RightPanelAction::StopRunner {
                    session_id: sid,
                    tab_id,
                });
            }
        } else {
            let can_run = !tab.command_input.trim().is_empty();
            if (ui.add_enabled(can_run, primary_button("Rodar", p)).clicked() || enter)
                && can_run
            {
                let cmd = tab.command_input.trim().to_string();
                trigger_runner_command(tab, sid, cmd, actions);
            }
        }
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if let Some(code) = tab.last_exit_code {
            let color = if code == 0 {
                p.badge_ok_text
            } else {
                p.badge_err_text
            };
            ui.label(
                egui::RichText::new(format!("Exit code: {code}"))
                    .font(font_medium(11.5))
                    .color(color),
            );
        } else if tab.running {
            ui.label(
                egui::RichText::new("Executando...")
                    .font(font_medium(11.5))
                    .color(p.accent_bar),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !tab.lines.is_empty()
                && ui
                    .add(secondary_button("Enviar saída para o Copilot", p))
                    .clicked()
            {
                let raw_lines: Vec<String> =
                    tab.lines.iter().map(|(_, raw)| raw.clone()).collect();
                let body = format_output_for_copilot(
                    &tab.last_command,
                    tab.last_exit_code,
                    &raw_lines,
                );
                actions.push(RightPanelAction::SendRunnerOutputToCopilot {
                    title: format!("runner: {}", tab.last_command),
                    body,
                });
            }
        });
    });

    ui.add_space(4.0);
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("runner_output", sid, tab_id))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(ui.available_width(), 220.0));
                    for (spans, _) in &tab.lines {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            for span in spans {
                                let color = ansi_to_color(span.color, p);
                                let mut rt = egui::RichText::new(&span.text)
                                    .monospace()
                                    .small()
                                    .color(color);
                                if span.bold {
                                    rt = rt.strong();
                                }
                                ui.label(rt);
                            }
                        });
                    }
                });
        });
}

fn render_logs_tab(
    ui: &mut Ui,
    state: &mut RightPanelState,
    session_id: Option<Uuid>,
    diagnostics: &DiagnosticsHub,
    p: &ThemePalette,
    actions: &mut Vec<RightPanelAction>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui.add(primary_button("Copiar Diagnóstico", p)).clicked() {
            actions.push(RightPanelAction::CopyDiagnostic);
        }
        if ui.add(secondary_button("Abrir Pasta de Logs", p)).clicked() {
            actions.push(RightPanelAction::OpenLogsFolder);
        }
    });

    ui.add_space(6.0);
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(4, |cols| {
                for (col, filter) in cols.iter_mut().zip([
                    LogFilter::All,
                    LogFilter::State,
                    LogFilter::AcpRpc,
                    LogFilter::Errors,
                ]) {
                    let active = state.log_filter == filter;
                    let btn = egui::Button::new(
                        egui::RichText::new(filter.label())
                            .font(font_medium(11.5))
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
                        state.log_filter = filter;
                    }
                }
            });
        });

    ui.add_space(6.0);
    let entries = diagnostics.snapshot_entries(state.log_filter, session_id);
    egui::Frame::new()
        .fill(p.bg_base)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("logs_feed", state.log_filter as u8))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    if entries.is_empty() {
                        ui.label(
                            egui::RichText::new("Nenhum evento registrado para este filtro ainda.")
                                .font(font_medium(12.0))
                                .color(p.text_tertiary),
                        );
                    }
                    for entry in entries {
                        let color = match entry.category {
                            LogCategory::Error => p.badge_err_text,
                            LogCategory::Warn => p.badge_warn_text,
                            LogCategory::State => p.badge_work_text,
                            LogCategory::AcpRpc => p.diff_hunk_text,
                            LogCategory::General => p.text_secondary,
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                egui::RichText::new(&entry.time_label)
                                    .monospace()
                                    .small()
                                    .color(p.text_tertiary),
                            );
                            ui.label(
                                egui::RichText::new(format!("[{}]", entry.level))
                                    .monospace()
                                    .small()
                                    .color(color),
                            );
                            ui.label(
                                egui::RichText::new(&entry.message)
                                    .monospace()
                                    .small()
                                    .color(p.text_primary),
                            );
                        });
                    }
                });
        });
}

fn trigger_runner_command(
    tab: &mut RunnerTabState,
    session_id: Uuid,
    cmd: String,
    actions: &mut Vec<RightPanelAction>,
) {
    tab.last_command = cmd.clone();
    tab.last_exit_code = None;
    tab.lines.clear();
    tab.running = true;
    tab.history_idx = None;
    if tab.history.last() != Some(&cmd) {
        tab.history.push(cmd.clone());
    }
    actions.push(RightPanelAction::RunCommand {
        session_id,
        tab_id: tab.id,
        command: cmd,
    });
}

fn ansi_to_color(c: AnsiColor, p: &ThemePalette) -> Color32 {
    match c {
        AnsiColor::Default => p.text_primary,
        AnsiColor::Red => p.status_red,
        AnsiColor::Green => p.status_green,
        AnsiColor::Yellow => p.status_amber,
        AnsiColor::Blue => p.accent_blue,
        AnsiColor::Magenta => Color32::from_rgb(188, 140, 255),
        AnsiColor::Cyan => Color32::from_rgb(57, 197, 207),
        AnsiColor::Muted => p.text_tertiary,
    }
}
