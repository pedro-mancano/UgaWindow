use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    TextFormat, Ui, Vec2,
};
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SyntectStyle, Theme, ThemeSet};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

use super::icons::paint_spinner;
use crate::core::models::{SessionStatus, ThemeMode};

pub const FONT_MEDIUM: &str = "medium";
pub const FONT_SEMIBOLD: &str = "semibold";

/// Tokens semânticos para alternância instantânea entre Dark Modern e Light Clean.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub mode: ThemeMode,
    pub bg_base: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_composer: Color32,
    pub bg_code: Color32,
    pub bg_hover: Color32,
    pub bg_active_seg: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub border_focus: Color32,
    pub border_composer: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub accent_blue: Color32,
    pub accent_send: Color32,
    pub accent_bar: Color32,
    pub status_green: Color32,
    pub status_amber: Color32,
    pub status_red: Color32,
    pub badge_work_bg: Color32,
    pub badge_work_border: Color32,
    pub badge_work_dot: Color32,
    pub badge_work_text: Color32,
    pub badge_ok_bg: Color32,
    pub badge_ok_border: Color32,
    pub badge_ok_text: Color32,
    pub badge_warn_bg: Color32,
    pub badge_warn_text: Color32,
    pub badge_err_bg: Color32,
    pub badge_err_text: Color32,
    pub diff_add_bg: Color32,
    pub diff_add_bar: Color32,
    pub diff_add_sign: Color32,
    pub diff_del_bg: Color32,
    pub diff_del_bar: Color32,
    pub diff_del_sign: Color32,
    pub diff_hunk_bg: Color32,
    pub diff_hunk_text: Color32,
    pub inline_code_bg: Color32,
    pub inline_code_fg: Color32,
    pub user_msg_border: Color32,
    pub effort_active_bg: Color32,
    pub effort_active_fg: Color32,
}

impl ThemePalette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg_base: Color32::from_rgb(13, 16, 23),         // #0D1017
            bg_surface: Color32::from_rgb(17, 21, 29),      // #11151D
            bg_elevated: Color32::from_rgb(23, 28, 38),     // #171C26
            bg_composer: Color32::from_rgb(21, 26, 36),     // #151A24
            bg_code: Color32::from_rgb(20, 25, 35),         // #141923
            bg_hover: Color32::from_rgb(30, 37, 51),        // #1E2533
            bg_active_seg: Color32::from_rgb(34, 41, 56),   // #222938
            border_subtle: Color32::from_rgb(34, 41, 56),   // #222938
            border_strong: Color32::from_rgb(43, 52, 70),   // #2B3446
            border_focus: Color32::from_rgb(47, 58, 79),    // #2F3A4F
            border_composer: Color32::from_rgb(40, 50, 69), // #283245
            text_primary: Color32::from_rgb(230, 237, 243), // #E6EDF3
            text_secondary: Color32::from_rgb(155, 167, 180), // #9BA7B4
            text_tertiary: Color32::from_rgb(101, 112, 128),  // #657080
            accent_blue: Color32::from_rgb(76, 139, 245),   // #4C8BF5
            accent_send: Color32::from_rgb(59, 130, 246),   // #3B82F6
            accent_bar: Color32::from_rgb(88, 166, 255),    // #58A6FF
            status_green: Color32::from_rgb(63, 185, 80),   // #3FB950
            status_amber: Color32::from_rgb(210, 153, 34),  // #D29922
            status_red: Color32::from_rgb(248, 81, 73),     // #F85149
            badge_work_bg: Color32::from_rgb(23, 42, 69),   // #172A45
            badge_work_border: Color32::from_rgb(37, 99, 235),
            badge_work_dot: Color32::from_rgb(96, 165, 250),
            badge_work_text: Color32::from_rgb(147, 197, 253),
            badge_ok_bg: Color32::from_rgb(15, 41, 30),
            badge_ok_border: Color32::from_rgb(30, 77, 55),
            badge_ok_text: Color32::from_rgb(126, 231, 135),
            badge_warn_bg: Color32::from_rgb(45, 34, 14),
            badge_warn_text: Color32::from_rgb(242, 204, 96),
            badge_err_bg: Color32::from_rgb(58, 25, 30),
            badge_err_text: Color32::from_rgb(255, 123, 114),
            diff_add_bg: Color32::from_rgb(18, 43, 30),     // #122B1E
            diff_add_bar: Color32::from_rgb(46, 160, 67),   // #2EA043
            diff_add_sign: Color32::from_rgb(63, 185, 80),  // #3FB950
            diff_del_bg: Color32::from_rgb(45, 22, 26),     // #2D161A
            diff_del_bar: Color32::from_rgb(248, 81, 73),   // #F85149
            diff_del_sign: Color32::from_rgb(255, 123, 114),
            diff_hunk_bg: Color32::from_rgb(21, 34, 56),    // #152238
            diff_hunk_text: Color32::from_rgb(121, 192, 255),
            inline_code_bg: Color32::from_rgb(26, 34, 48),
            inline_code_fg: Color32::from_rgb(121, 192, 255),
            user_msg_border: Color32::from_rgb(37, 46, 63),
            effort_active_bg: Color32::from_rgb(37, 47, 66),
            effort_active_fg: Color32::WHITE,
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg_base: Color32::from_rgb(255, 255, 255),      // #FFFFFF
            bg_surface: Color32::from_rgb(246, 248, 250),   // #F6F8FA
            bg_elevated: Color32::from_rgb(255, 255, 255),  // #FFFFFF
            bg_composer: Color32::from_rgb(255, 255, 255),
            bg_code: Color32::from_rgb(246, 248, 250),
            bg_hover: Color32::from_rgb(234, 238, 242),     // #EAEEF2
            bg_active_seg: Color32::from_rgb(255, 255, 255),
            border_subtle: Color32::from_rgb(208, 215, 222), // #D0D7DE
            border_strong: Color32::from_rgb(175, 184, 193),
            border_focus: Color32::from_rgb(9, 105, 218),
            border_composer: Color32::from_rgb(208, 215, 222),
            text_primary: Color32::from_rgb(31, 35, 40),    // #1F2328
            text_secondary: Color32::from_rgb(87, 96, 106), // #57606A
            text_tertiary: Color32::from_rgb(110, 119, 129),
            accent_blue: Color32::from_rgb(9, 105, 218),    // #0969DA
            accent_send: Color32::from_rgb(9, 105, 218),
            accent_bar: Color32::from_rgb(9, 105, 218),
            status_green: Color32::from_rgb(26, 127, 55),
            status_amber: Color32::from_rgb(154, 103, 0),
            status_red: Color32::from_rgb(207, 34, 46),
            badge_work_bg: Color32::from_rgb(221, 244, 255), // #DDF4FF
            badge_work_border: Color32::from_rgb(84, 174, 255),
            badge_work_dot: Color32::from_rgb(9, 105, 218),
            badge_work_text: Color32::from_rgb(9, 105, 218),
            badge_ok_bg: Color32::from_rgb(218, 251, 225),
            badge_ok_border: Color32::from_rgb(74, 194, 107),
            badge_ok_text: Color32::from_rgb(26, 127, 55),
            badge_warn_bg: Color32::from_rgb(255, 248, 197),
            badge_warn_text: Color32::from_rgb(154, 103, 0),
            badge_err_bg: Color32::from_rgb(255, 235, 233),
            badge_err_text: Color32::from_rgb(207, 34, 46),
            diff_add_bg: Color32::from_rgb(230, 255, 236),  // #E6FFEC
            diff_add_bar: Color32::from_rgb(46, 160, 67),
            diff_add_sign: Color32::from_rgb(26, 127, 55),
            diff_del_bg: Color32::from_rgb(255, 235, 233),  // #FFEBE9
            diff_del_bar: Color32::from_rgb(207, 34, 46),
            diff_del_sign: Color32::from_rgb(207, 34, 46),
            diff_hunk_bg: Color32::from_rgb(221, 244, 255), // #DDF4FF
            diff_hunk_text: Color32::from_rgb(9, 105, 218),
            inline_code_bg: Color32::from_rgb(239, 242, 245),
            inline_code_fg: Color32::from_rgb(9, 105, 218),
            user_msg_border: Color32::from_rgb(208, 215, 222),
            effort_active_bg: Color32::from_rgb(234, 238, 242),
            effort_active_fg: Color32::from_rgb(31, 35, 40),
        }
    }
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_MEDIUM)))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_SEMIBOLD)))
}

/// Embute Inter (Regular/Medium/SemiBold) e JetBrains Mono no binário via `include_bytes!`.
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        String::from("inter_regular"),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        String::from("inter_medium"),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        String::from("inter_semibold"),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        String::from("jetbrains_mono"),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );

    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, String::from("inter_regular"));
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, String::from("jetbrains_mono"));
    }

    fonts.families.insert(
        FontFamily::Name(Arc::from(FONT_MEDIUM)),
        vec![String::from("inter_medium"), String::from("inter_regular")],
    );
    fonts.families.insert(
        FontFamily::Name(Arc::from(FONT_SEMIBOLD)),
        vec![
            String::from("inter_semibold"),
            String::from("inter_medium"),
            String::from("inter_regular"),
        ],
    );

    ctx.set_fonts(fonts);
}

/// Aplica tipografia embutida, escala de UI e paleta Dark/Light escolhida.
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode, ui_scale: f32) {
    let scale = ui_scale.clamp(0.85, 1.3);
    let p = ThemePalette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.dark_mode = mode == ThemeMode::Dark;
    visuals.panel_fill = p.bg_base;
    visuals.window_fill = p.bg_surface;
    visuals.faint_bg_color = p.bg_surface;
    visuals.extreme_bg_color = p.bg_base;
    visuals.code_bg_color = p.bg_code;
    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.accent_bar;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if mode == ThemeMode::Dark { 128 } else { 32 }),
    };

    visuals.selection.bg_fill = p.bg_hover;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.border_focus);

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = p.bg_hover;
    visuals.widgets.active.weak_bg_fill = p.bg_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.border_focus);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.window_margin = Margin::same(12);
    style
        .text_styles
        .insert(egui::TextStyle::Heading, font_semibold(14.0 * scale));
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.5 * scale, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(12.5 * scale, FontFamily::Monospace),
    );
    style
        .text_styles
        .insert(egui::TextStyle::Small, font_medium(11.5 * scale));
    style
        .text_styles
        .insert(egui::TextStyle::Button, font_medium(13.0 * scale));
    ctx.set_style(style);
}

pub fn card_frame(p: &ThemePalette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_elevated)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

pub fn status_color(status: &SessionStatus, p: &ThemePalette) -> Color32 {
    match status {
        SessionStatus::Idle => p.text_secondary,
        SessionStatus::Working { .. } => p.badge_work_text,
        SessionStatus::AwaitingPermission { .. } => p.badge_warn_text,
        SessionStatus::Done => p.badge_ok_text,
        SessionStatus::Error { .. } => p.badge_err_text,
    }
}

pub fn status_pill(ui: &mut Ui, status: &SessionStatus, p: &ThemePalette) {
    let (bg, border, dot, text) = match status {
        SessionStatus::Idle => (p.bg_elevated, p.border_subtle, p.text_tertiary, p.text_secondary),
        SessionStatus::Working { .. } => (
            p.badge_work_bg,
            p.badge_work_border,
            p.badge_work_dot,
            p.badge_work_text,
        ),
        SessionStatus::AwaitingPermission { .. } => (
            p.badge_warn_bg,
            p.status_amber,
            p.status_amber,
            p.badge_warn_text,
        ),
        SessionStatus::Done => (p.badge_ok_bg, p.badge_ok_border, p.status_green, p.badge_ok_text),
        SessionStatus::Error { .. } => (p.badge_err_bg, p.status_red, p.status_red, p.badge_err_text),
    };

    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if status.is_working() {
                    paint_spinner(ui, 11.0, dot);
                } else {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.0, dot);
                }
                ui.label(
                    egui::RichText::new(status.label())
                        .font(font_medium(11.5))
                        .color(text),
                );
            });
        });
}

pub fn primary_button<'a>(text: &'a str, p: &ThemePalette) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(font_medium(12.5))
            .color(Color32::WHITE),
    )
    .fill(p.accent_send)
    .stroke(Stroke::new(1.0_f32, p.accent_send))
    .corner_radius(CornerRadius::same(6))
}

pub fn secondary_button<'a>(text: &'a str, p: &ThemePalette) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(font_medium(12.5))
            .color(p.text_primary),
    )
    .fill(p.bg_elevated)
    .stroke(Stroke::new(1.0_f32, p.border_strong))
    .corner_radius(CornerRadius::same(6))
}

pub fn danger_button<'a>(text: &'a str, p: &ThemePalette) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(font_medium(12.5))
            .color(p.badge_err_text),
    )
    .fill(p.badge_err_bg)
    .stroke(Stroke::new(1.0_f32, p.status_red))
    .corner_radius(CornerRadius::same(6))
}

/// Realce sintático nativo em Rust puro via `syntect` com cache por chave.
pub struct SyntaxHighlighter {
    syntax_set: SyntaxSet,
    theme: Theme,
    mode: ThemeMode,
    cache: HashMap<u64, LayoutJob>,
}

impl Default for SyntaxHighlighter {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxHighlighter {
    pub fn new() -> Self {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let mut theme_set = ThemeSet::load_defaults();
        let theme = theme_set
            .themes
            .remove("base16-ocean.dark")
            .unwrap_or_default();
        Self {
            syntax_set,
            theme,
            mode: ThemeMode::Dark,
            cache: HashMap::new(),
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        let mut theme_set = ThemeSet::load_defaults();
        let key = match mode {
            ThemeMode::Dark => "base16-ocean.dark",
            ThemeMode::Light => "InspiredGitHub",
        };
        if let Some(t) = theme_set.themes.remove(key) {
            self.theme = t;
        }
        self.cache.clear();
    }

    pub fn highlight_cached(&mut self, cache_key: u64, ext_or_lang: &str, code: &str) -> LayoutJob {
        if let Some(cached) = self.cache.get(&cache_key) {
            return cached.clone();
        }
        let job = self.highlight_uncached(ext_or_lang, code);
        if self.cache.len() > 256 {
            self.cache.clear();
        }
        self.cache.insert(cache_key, job.clone());
        job
    }

    pub fn highlight_line_cached(&mut self, cache_key: u64, ext: &str, line: &str) -> LayoutJob {
        if let Some(cached) = self.cache.get(&cache_key) {
            return cached.clone();
        }
        let job = self.highlight_uncached(ext, line);
        if self.cache.len() > 1024 {
            self.cache.clear();
        }
        self.cache.insert(cache_key, job.clone());
        job
    }

    pub fn highlight_uncached(&self, ext_or_lang: &str, code: &str) -> LayoutJob {
        let syntax = self
            .syntax_set
            .find_syntax_by_extension(ext_or_lang)
            .or_else(|| self.syntax_set.find_syntax_by_token(ext_or_lang))
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text());

        let mut highlighter = HighlightLines::new(syntax, &self.theme);
        let mut job = LayoutJob::default();
        let font_id = FontId::new(12.5, FontFamily::Monospace);
        let fallback_color = match self.mode {
            ThemeMode::Dark => Color32::from_rgb(230, 237, 243),
            ThemeMode::Light => Color32::from_rgb(31, 35, 40),
        };

        for line in LinesWithEndings::from(code) {
            match highlighter.highlight_line(line, &self.syntax_set) {
                Ok(ranges) => {
                    for (style, text) in ranges {
                        job.append(
                            text,
                            0.0,
                            TextFormat {
                                font_id: font_id.clone(),
                                color: syntect_to_color(style),
                                ..Default::default()
                            },
                        );
                    }
                }
                Err(_) => {
                    job.append(
                        line,
                        0.0,
                        TextFormat {
                            font_id: font_id.clone(),
                            color: fallback_color,
                            ..Default::default()
                        },
                    );
                }
            }
        }
        job
    }

    pub fn ext_from_path(path: &Path) -> &str {
        path.extension().and_then(|e| e.to_str()).unwrap_or("txt")
    }
}

fn syntect_to_color(style: SyntectStyle) -> Color32 {
    Color32::from_rgb(style.foreground.r, style.foreground.g, style.foreground.b)
}
