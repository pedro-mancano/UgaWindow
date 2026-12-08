use std::f32::consts::TAU;

use egui::{pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Logo,
    Folder,
    Search,
    Terminal,
    File,
    Edit,
    Check,
    Copy,
    Close,
    Plus,
    SidebarLeft,
    PanelRight,
    Play,
    Stop,
    SendUp,
    Bolt,
    ChevronRight,
    ChevronDown,
    Refresh,
    ArrowDown,
    ArrowLeft,
    Layers,
    GitBranch,
    Sparkle,
    Calendar,
    Filter,
    Wrench,
    Plug,
    Lightbulb,
    Book,
    Bot,
    Webhook,
    Sun,
    Moon,
    Archive,
    Undo,
    Trash,
    Logs,
    Overview,
    Monitor,
    Gauge,
    Code,
    WinMinimize,
    WinMaximize,
    WinRestore,
    WinClose,
    ArrowRight,
    Settings,
    ExternalLink,
    Slash,
}

pub fn draw_icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_icon(ui.painter(), rect, icon, color);
    }
    resp
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    hover_color: Color32,
    tooltip: &str,
) -> Response {
    let btn_size = (size + 8.0).max(22.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(btn_size, btn_size), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            let hover_bg = ui.visuals().widgets.hovered.bg_fill;
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), hover_bg);
        }
        let icon_rect = Rect::from_center_size(rect.center(), vec2(size, size));
        let fg = if resp.hovered() { hover_color } else { color };
        paint_icon(ui.painter(), icon_rect, icon, fg);
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn paint_spinner(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().input(|i| i.time) as f32;
        ui.ctx().request_repaint();
        let center = rect.center();
        let radius = size * 0.38;
        let start_angle = t * 4.5;
        let sweep = TAU * 0.72;
        let segments = 14usize;
        let stroke = Stroke::new(1.6_f32, color);
        let painter = ui.painter();
        let mut pts = Vec::with_capacity(segments + 1);
        for i in 0..=segments {
            let a = start_angle + sweep * (i as f32 / segments as f32);
            pts.push(pos2(center.x + radius * a.cos(), center.y + radius * a.sin()));
        }
        painter.add(egui::Shape::line(pts, stroke));
    }
}

pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let p = |nx: f32, ny: f32| -> Pos2 {
        pos2(rect.left() + rect.width() * nx, rect.top() + rect.height() * ny)
    };

    match icon {
        Icon::Logo => {
            let inner = rect.shrink(rect.width() * 0.14);
            painter.rect_stroke(
                inner,
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(0.32, 0.38), p(0.48, 0.50)], stroke);
            painter.line_segment([p(0.48, 0.50), p(0.32, 0.62)], stroke);
            painter.line_segment([p(0.52, 0.62), p(0.68, 0.62)], stroke);
        }
        Icon::Folder => {
            let pts = vec![
                p(0.12, 0.24),
                p(0.40, 0.24),
                p(0.48, 0.34),
                p(0.88, 0.34),
                p(0.88, 0.78),
                p(0.12, 0.78),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::Search => {
            painter.circle_stroke(p(0.43, 0.43), rect.width() * 0.26, stroke);
            painter.line_segment([p(0.62, 0.62), p(0.86, 0.86)], stroke);
        }
        Icon::Terminal => {
            let box_rect = Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.82));
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(0.26, 0.40), p(0.42, 0.52)], stroke);
            painter.line_segment([p(0.42, 0.52), p(0.26, 0.64)], stroke);
            painter.line_segment([p(0.48, 0.64), p(0.72, 0.64)], stroke);
        }
        Icon::File => {
            let pts = vec![
                p(0.22, 0.12),
                p(0.60, 0.12),
                p(0.78, 0.30),
                p(0.78, 0.88),
                p(0.22, 0.88),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment([p(0.58, 0.12), p(0.58, 0.32)], stroke);
            painter.line_segment([p(0.58, 0.32), p(0.78, 0.32)], stroke);
        }
        Icon::Edit => {
            painter.line_segment([p(0.20, 0.80), p(0.26, 0.60)], stroke);
            painter.line_segment([p(0.26, 0.60), p(0.68, 0.18)], stroke);
            painter.line_segment([p(0.68, 0.18), p(0.82, 0.32)], stroke);
            painter.line_segment([p(0.82, 0.32), p(0.40, 0.74)], stroke);
            painter.line_segment([p(0.40, 0.74), p(0.20, 0.80)], stroke);
        }
        Icon::Check => {
            painter.line_segment([p(0.20, 0.54), p(0.42, 0.75)], stroke);
            painter.line_segment([p(0.42, 0.75), p(0.82, 0.28)], stroke);
        }
        Icon::Copy => {
            let back = Rect::from_min_max(p(0.18, 0.18), p(0.66, 0.68));
            let front = Rect::from_min_max(p(0.34, 0.34), p(0.82, 0.84));
            painter.rect_stroke(back, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
        }
        Icon::Close => {
            painter.line_segment([p(0.24, 0.24), p(0.76, 0.76)], stroke);
            painter.line_segment([p(0.76, 0.24), p(0.24, 0.76)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(0.50, 0.20), p(0.50, 0.80)], stroke);
            painter.line_segment([p(0.20, 0.50), p(0.80, 0.50)], stroke);
        }
        Icon::SidebarLeft => {
            let outer = Rect::from_min_max(p(0.12, 0.16), p(0.88, 0.84));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.38, 0.16), p(0.38, 0.84)], stroke);
        }
        Icon::PanelRight => {
            let outer = Rect::from_min_max(p(0.12, 0.16), p(0.88, 0.84));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.62, 0.16), p(0.62, 0.84)], stroke);
        }
        Icon::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.28, 0.20), p(0.80, 0.50), p(0.28, 0.80)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            let sq = Rect::from_min_max(p(0.26, 0.26), p(0.74, 0.74));
            painter.rect_filled(sq, CornerRadius::same(2), color);
        }
        Icon::SendUp => {
            let s = Stroke::new(1.75_f32, color);
            painter.line_segment([p(0.50, 0.78), p(0.50, 0.24)], s);
            painter.line_segment([p(0.26, 0.46), p(0.50, 0.22)], s);
            painter.line_segment([p(0.74, 0.46), p(0.50, 0.22)], s);
        }
        Icon::Bolt => {
            let pts = vec![
                p(0.56, 0.12),
                p(0.24, 0.54),
                p(0.48, 0.54),
                p(0.40, 0.88),
                p(0.76, 0.44),
                p(0.52, 0.44),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::ChevronRight => {
            painter.line_segment([p(0.36, 0.24), p(0.66, 0.50)], stroke);
            painter.line_segment([p(0.66, 0.50), p(0.36, 0.76)], stroke);
        }
        Icon::ChevronDown => {
            painter.line_segment([p(0.24, 0.36), p(0.50, 0.66)], stroke);
            painter.line_segment([p(0.50, 0.66), p(0.76, 0.36)], stroke);
        }
        Icon::Refresh => {
            let center = rect.center();
            let radius = rect.width() * 0.32;
            let mut pts = Vec::with_capacity(13);
            for i in 0..=12 {
                let a = -0.5 + (TAU * 0.78) * (i as f32 / 12.0);
                pts.push(pos2(center.x + radius * a.cos(), center.y + radius * a.sin()));
            }
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment([p(0.76, 0.18), p(0.78, 0.38)], stroke);
            painter.line_segment([p(0.78, 0.38), p(0.58, 0.38)], stroke);
        }
        Icon::ArrowDown => {
            painter.line_segment([p(0.50, 0.20), p(0.50, 0.78)], stroke);
            painter.line_segment([p(0.26, 0.56), p(0.50, 0.80)], stroke);
            painter.line_segment([p(0.74, 0.56), p(0.50, 0.80)], stroke);
        }
        Icon::ArrowLeft => {
            painter.line_segment([p(0.80, 0.50), p(0.22, 0.50)], stroke);
            painter.line_segment([p(0.44, 0.26), p(0.20, 0.50)], stroke);
            painter.line_segment([p(0.44, 0.74), p(0.20, 0.50)], stroke);
        }
        Icon::Layers => {
            let top = vec![p(0.50, 0.16), p(0.86, 0.36), p(0.50, 0.56), p(0.14, 0.36)];
            painter.add(egui::Shape::closed_line(top, stroke));
            painter.line_segment([p(0.14, 0.56), p(0.50, 0.76)], stroke);
            painter.line_segment([p(0.50, 0.76), p(0.86, 0.56)], stroke);
            painter.line_segment([p(0.14, 0.72), p(0.50, 0.90)], stroke);
            painter.line_segment([p(0.50, 0.90), p(0.86, 0.72)], stroke);
        }
        Icon::GitBranch => {
            painter.circle_stroke(p(0.30, 0.24), rect.width() * 0.10, stroke);
            painter.circle_stroke(p(0.30, 0.76), rect.width() * 0.10, stroke);
            painter.circle_stroke(p(0.72, 0.36), rect.width() * 0.10, stroke);
            painter.line_segment([p(0.30, 0.34), p(0.30, 0.66)], stroke);
            painter.line_segment([p(0.30, 0.54), p(0.64, 0.40)], stroke);
        }
        Icon::Sparkle => {
            painter.line_segment([p(0.50, 0.14), p(0.50, 0.86)], stroke);
            painter.line_segment([p(0.14, 0.50), p(0.86, 0.50)], stroke);
            painter.line_segment([p(0.28, 0.28), p(0.72, 0.72)], stroke);
            painter.line_segment([p(0.72, 0.28), p(0.28, 0.72)], stroke);
        }
        Icon::Calendar => {
            let box_rect = Rect::from_min_max(p(0.14, 0.22), p(0.86, 0.84));
            painter.rect_stroke(box_rect, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.14, 0.40), p(0.86, 0.40)], stroke);
            painter.line_segment([p(0.34, 0.12), p(0.34, 0.28)], stroke);
            painter.line_segment([p(0.66, 0.12), p(0.66, 0.28)], stroke);
        }
        Icon::Filter => {
            let pts = vec![
                p(0.14, 0.22),
                p(0.86, 0.22),
                p(0.58, 0.54),
                p(0.58, 0.82),
                p(0.42, 0.74),
                p(0.42, 0.54),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::Wrench => {
            painter.line_segment([p(0.22, 0.78), p(0.58, 0.42)], stroke);
            painter.circle_stroke(p(0.68, 0.32), rect.width() * 0.16, stroke);
        }
        Icon::Plug => {
            painter.line_segment([p(0.36, 0.14), p(0.36, 0.36)], stroke);
            painter.line_segment([p(0.64, 0.14), p(0.64, 0.36)], stroke);
            let body = Rect::from_min_max(p(0.26, 0.36), p(0.74, 0.62));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.50, 0.62), p(0.50, 0.88)], stroke);
        }
        Icon::Lightbulb => {
            painter.circle_stroke(p(0.50, 0.38), rect.width() * 0.24, stroke);
            painter.line_segment([p(0.38, 0.66), p(0.62, 0.66)], stroke);
            painter.line_segment([p(0.42, 0.80), p(0.58, 0.80)], stroke);
        }
        Icon::Book => {
            let left = Rect::from_min_max(p(0.14, 0.20), p(0.50, 0.82));
            let right = Rect::from_min_max(p(0.50, 0.20), p(0.86, 0.82));
            painter.rect_stroke(left, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(right, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
        }
        Icon::Bot => {
            let head = Rect::from_min_max(p(0.18, 0.28), p(0.82, 0.80));
            painter.rect_stroke(head, CornerRadius::same(3), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.28)], stroke);
            painter.circle_filled(p(0.38, 0.52), rect.width() * 0.06, color);
            painter.circle_filled(p(0.62, 0.52), rect.width() * 0.06, color);
        }
        Icon::Webhook => {
            painter.circle_stroke(p(0.50, 0.26), rect.width() * 0.12, stroke);
            painter.circle_stroke(p(0.26, 0.72), rect.width() * 0.12, stroke);
            painter.circle_stroke(p(0.74, 0.72), rect.width() * 0.12, stroke);
            painter.line_segment([p(0.44, 0.36), p(0.32, 0.62)], stroke);
            painter.line_segment([p(0.56, 0.36), p(0.68, 0.62)], stroke);
        }
        Icon::Sun => {
            painter.circle_stroke(p(0.50, 0.50), rect.width() * 0.20, stroke);
            for (dx, dy) in [
                (0.0, -0.34),
                (0.0, 0.34),
                (-0.34, 0.0),
                (0.34, 0.0),
                (-0.24, -0.24),
                (0.24, -0.24),
                (-0.24, 0.24),
                (0.24, 0.24),
            ] {
                painter.line_segment(
                    [
                        p(0.50 + dx * 0.72, 0.50 + dy * 0.72),
                        p(0.50 + dx, 0.50 + dy),
                    ],
                    stroke,
                );
            }
        }
        Icon::Moon => {
            painter.circle_stroke(p(0.48, 0.50), rect.width() * 0.30, stroke);
            painter.line_segment([p(0.56, 0.22), p(0.44, 0.50)], stroke);
            painter.line_segment([p(0.44, 0.50), p(0.58, 0.78)], stroke);
        }
        Icon::Archive => {
            let lid = Rect::from_min_max(p(0.12, 0.20), p(0.88, 0.36));
            let body = Rect::from_min_max(p(0.18, 0.36), p(0.82, 0.82));
            painter.rect_stroke(lid, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(body, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.38, 0.54), p(0.62, 0.54)], stroke);
        }
        Icon::Undo => {
            painter.line_segment([p(0.24, 0.42), p(0.64, 0.42)], stroke);
            painter.line_segment([p(0.64, 0.42), p(0.76, 0.58)], stroke);
            painter.line_segment([p(0.76, 0.58), p(0.64, 0.76)], stroke);
            painter.line_segment([p(0.64, 0.76), p(0.30, 0.76)], stroke);
            painter.line_segment([p(0.38, 0.26), p(0.22, 0.42)], stroke);
            painter.line_segment([p(0.38, 0.58), p(0.22, 0.42)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([p(0.20, 0.28), p(0.80, 0.28)], stroke);
            painter.line_segment([p(0.38, 0.16), p(0.62, 0.16)], stroke);
            let body = Rect::from_min_max(p(0.26, 0.28), p(0.74, 0.84));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
        }
        Icon::Logs => {
            painter.line_segment([p(0.18, 0.26), p(0.82, 0.26)], stroke);
            painter.line_segment([p(0.18, 0.50), p(0.68, 0.50)], stroke);
            painter.line_segment([p(0.18, 0.74), p(0.76, 0.74)], stroke);
        }
        Icon::Overview => {
            let r1 = Rect::from_min_max(p(0.16, 0.16), p(0.44, 0.44));
            let r2 = Rect::from_min_max(p(0.56, 0.16), p(0.84, 0.44));
            let r3 = Rect::from_min_max(p(0.16, 0.56), p(0.44, 0.84));
            let r4 = Rect::from_min_max(p(0.56, 0.56), p(0.84, 0.84));
            for r in [r1, r2, r3, r4] {
                painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            }
        }
        Icon::Monitor => {
            let scr = Rect::from_min_max(p(0.14, 0.18), p(0.86, 0.68));
            painter.rect_stroke(scr, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.50, 0.68), p(0.50, 0.82)], stroke);
            painter.line_segment([p(0.32, 0.82), p(0.68, 0.82)], stroke);
        }
        Icon::Gauge => {
            let center = p(0.50, 0.62);
            let radius = rect.width() * 0.36;
            let mut pts = Vec::with_capacity(13);
            for i in 0..=12 {
                let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 12.0);
                pts.push(pos2(center.x + radius * a.cos(), center.y + radius * a.sin()));
            }
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment([center, p(0.70, 0.36)], stroke);
            painter.circle_filled(center, rect.width() * 0.06, color);
        }
        Icon::Code => {
            painter.line_segment([p(0.38, 0.28), p(0.16, 0.50)], stroke);
            painter.line_segment([p(0.16, 0.50), p(0.38, 0.72)], stroke);
            painter.line_segment([p(0.62, 0.28), p(0.84, 0.50)], stroke);
            painter.line_segment([p(0.84, 0.50), p(0.62, 0.72)], stroke);
        }
        Icon::WinMinimize => {
            let s = Stroke::new(1.25_f32, color);
            painter.line_segment([p(0.18, 0.52), p(0.82, 0.52)], s);
        }
        Icon::WinMaximize => {
            let s = Stroke::new(1.25_f32, color);
            let box_rect = Rect::from_min_max(p(0.18, 0.18), p(0.82, 0.82));
            painter.rect_stroke(box_rect, CornerRadius::same(1), s, egui::StrokeKind::Middle);
        }
        Icon::WinRestore => {
            let s = Stroke::new(1.25_f32, color);
            let front = Rect::from_min_max(p(0.16, 0.30), p(0.70, 0.84));
            painter.rect_stroke(front, CornerRadius::same(1), s, egui::StrokeKind::Middle);
            painter.line_segment([p(0.30, 0.30), p(0.30, 0.16)], s);
            painter.line_segment([p(0.30, 0.16), p(0.84, 0.16)], s);
            painter.line_segment([p(0.84, 0.16), p(0.84, 0.70)], s);
            painter.line_segment([p(0.84, 0.70), p(0.70, 0.70)], s);
        }
        Icon::WinClose => {
            let s = Stroke::new(1.25_f32, color);
            painter.line_segment([p(0.22, 0.22), p(0.78, 0.78)], s);
            painter.line_segment([p(0.78, 0.22), p(0.22, 0.78)], s);
        }
        Icon::ArrowRight => {
            painter.line_segment([p(0.20, 0.50), p(0.78, 0.50)], stroke);
            painter.line_segment([p(0.56, 0.26), p(0.80, 0.50)], stroke);
            painter.line_segment([p(0.56, 0.74), p(0.80, 0.50)], stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(p(0.50, 0.50), rect.width() * 0.20, stroke);
            for i in 0..6 {
                let a = (i as f32) * (TAU / 6.0);
                let r1 = rect.width() * 0.26;
                let r2 = rect.width() * 0.40;
                let c = p(0.50, 0.50);
                painter.line_segment(
                    [
                        pos2(c.x + r1 * a.cos(), c.y + r1 * a.sin()),
                        pos2(c.x + r2 * a.cos(), c.y + r2 * a.sin()),
                    ],
                    stroke,
                );
            }
        }
        Icon::ExternalLink => {
            let box_rect = Rect::from_min_max(p(0.16, 0.30), p(0.70, 0.84));
            painter.rect_stroke(box_rect, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.46, 0.54), p(0.84, 0.16)], stroke);
            painter.line_segment([p(0.58, 0.16), p(0.84, 0.16)], stroke);
            painter.line_segment([p(0.84, 0.16), p(0.84, 0.42)], stroke);
        }
        Icon::Slash => {
            painter.line_segment([p(0.66, 0.18), p(0.34, 0.82)], stroke);
        }
    }
}
