use eframe::egui::{self, Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

/// Vector icon types modeled after Lucide / Apple SF Symbols (24x24 viewBox equivalents).
/// Rendered directly via `egui::Painter` anti-aliased vector primitives so they NEVER
/// show missing font squares (`□`) and remain razor-sharp at any UI zoom factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgIcon {
    Download,
    Search,
    Folder,
    Pause,
    Play,
    Close,
    Plus,
    Minus,
    ChevronDown,
    ChevronRight,
    Check,
    Bolt,
    Clock,
    Copy,
    Trash,
}

/// Paints a crisp 24x24-normalized vector icon inside `rect` using `color`.
pub fn paint_svg_icon(painter: &Painter, rect: Rect, icon: SvgIcon, color: Color32) {
    let side = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let stroke_w = (side * 0.125).clamp(1.4_f32, 2.4_f32);
    let stroke = Stroke::new(stroke_w, color);

    // Maps normalized (0.0..=1.0, 0.0..=1.0) coordinates to screen `Pos2`
    let pt = |nx: f32, ny: f32| -> Pos2 {
        Pos2::new(sq.min.x + nx * sq.width(), sq.min.y + ny * sq.height())
    };

    match icon {
        SvgIcon::Download => {
            // Vertical arrow shaft
            painter.line_segment([pt(0.50, 0.16), pt(0.50, 0.66)], stroke);
            // Arrowhead chevron
            painter.line_segment([pt(0.28, 0.46), pt(0.50, 0.68)], stroke);
            painter.line_segment([pt(0.72, 0.46), pt(0.50, 0.68)], stroke);
            // Bottom tray
            painter.line_segment([pt(0.18, 0.84), pt(0.82, 0.84)], stroke);
        }
        SvgIcon::Search => {
            // Magnifying glass circle
            let center = pt(0.44, 0.44);
            let radius = side * 0.25;
            painter.circle_stroke(center, radius, stroke);
            // Handle
            painter.line_segment([pt(0.63, 0.63), pt(0.84, 0.84)], stroke);
        }
        SvgIcon::Folder => {
            // Top tab
            let tab = Rect::from_min_max(pt(0.12, 0.22), pt(0.46, 0.36));
            painter.rect_filled(tab, Rounding::same(2.0), color);
            // Main folder body
            let body = Rect::from_min_max(pt(0.12, 0.30), pt(0.88, 0.80));
            painter.rect_filled(body, Rounding::same(2.5), color);
        }
        SvgIcon::Pause => {
            let bar_w = (side * 0.16).max(2.0);
            let left_bar = Rect::from_min_max(
                Pos2::new(sq.center().x - bar_w * 1.4, sq.min.y + side * 0.22),
                Pos2::new(sq.center().x - bar_w * 0.4, sq.max.y - side * 0.22),
            );
            let right_bar = Rect::from_min_max(
                Pos2::new(sq.center().x + bar_w * 0.4, sq.min.y + side * 0.22),
                Pos2::new(sq.center().x + bar_w * 1.4, sq.max.y - side * 0.22),
            );
            painter.rect_filled(left_bar, Rounding::same(1.5), color);
            painter.rect_filled(right_bar, Rounding::same(1.5), color);
        }
        SvgIcon::Play => {
            let pts = vec![pt(0.28, 0.20), pt(0.80, 0.50), pt(0.28, 0.80)];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        SvgIcon::Close => {
            painter.line_segment([pt(0.25, 0.25), pt(0.75, 0.75)], stroke);
            painter.line_segment([pt(0.75, 0.25), pt(0.25, 0.75)], stroke);
        }
        SvgIcon::Plus => {
            painter.line_segment([pt(0.22, 0.50), pt(0.78, 0.50)], stroke);
            painter.line_segment([pt(0.50, 0.22), pt(0.50, 0.78)], stroke);
        }
        SvgIcon::Minus => {
            painter.line_segment([pt(0.22, 0.50), pt(0.78, 0.50)], stroke);
        }
        SvgIcon::ChevronDown => {
            painter.line_segment([pt(0.24, 0.36), pt(0.50, 0.64)], stroke);
            painter.line_segment([pt(0.76, 0.36), pt(0.50, 0.64)], stroke);
        }
        SvgIcon::ChevronRight => {
            painter.line_segment([pt(0.36, 0.24), pt(0.64, 0.50)], stroke);
            painter.line_segment([pt(0.36, 0.76), pt(0.64, 0.50)], stroke);
        }
        SvgIcon::Check => {
            painter.line_segment([pt(0.22, 0.52), pt(0.42, 0.74)], stroke);
            painter.line_segment([pt(0.42, 0.74), pt(0.78, 0.28)], stroke);
        }
        SvgIcon::Bolt => {
            let thin = Stroke::new((stroke_w * 0.9).max(1.3_f32), color);
            painter.line_segment([pt(0.56, 0.14), pt(0.26, 0.54)], thin);
            painter.line_segment([pt(0.26, 0.54), pt(0.52, 0.54)], thin);
            painter.line_segment([pt(0.52, 0.54), pt(0.42, 0.86)], thin);
            painter.line_segment([pt(0.42, 0.86), pt(0.74, 0.46)], thin);
            painter.line_segment([pt(0.74, 0.46), pt(0.48, 0.46)], thin);
        }
        SvgIcon::Clock => {
            let thin = Stroke::new((stroke_w * 0.85).max(1.2_f32), color);
            painter.circle_stroke(pt(0.50, 0.50), side * 0.34, thin);
            painter.line_segment([pt(0.50, 0.30), pt(0.50, 0.50)], thin);
            painter.line_segment([pt(0.50, 0.50), pt(0.66, 0.60)], thin);
        }
        SvgIcon::Copy => {
            let thin = Stroke::new((stroke_w * 0.85).max(1.2_f32), color);
            let back = Rect::from_min_max(pt(0.20, 0.18), pt(0.66, 0.66));
            let front = Rect::from_min_max(pt(0.34, 0.34), pt(0.80, 0.82));
            painter.rect_stroke(back, Rounding::same(2.0), thin);
            painter.rect_stroke(front, Rounding::same(2.0), thin);
        }
        SvgIcon::Trash => {
            let thin = Stroke::new((stroke_w * 0.85).max(1.2_f32), color);
            painter.line_segment([pt(0.20, 0.28), pt(0.80, 0.28)], thin);
            let can = Rect::from_min_max(pt(0.28, 0.28), pt(0.72, 0.82));
            painter.rect_stroke(can, Rounding::same(2.0), thin);
        }
    }
}

/// Allocates an inline `size x size` vector icon in the current `Ui` row.
pub fn inline_icon(ui: &mut egui::Ui, icon: SvgIcon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_svg_icon(ui.painter(), rect, icon, color);
    }
    response
}

/// Renders a custom rounded button containing a vector `SvgIcon` and optional text label.
pub fn icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    icon: Option<SvgIcon>,
    icon_color: Color32,
    text: &str,
    text_color: Color32,
    bg_fill: Color32,
    bg_hover: Color32,
    border: Stroke,
    rounding: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            bg_hover.gamma_multiply(0.85)
        } else if response.hovered() {
            bg_hover
        } else {
            bg_fill
        };

        let active_border = if response.hovered() && border.width > 0.0 {
            Stroke::new(border.width, Color32::from_rgb(10, 132, 255))
        } else {
            border
        };

        ui.painter()
            .rect_filled(rect, Rounding::same(rounding), fill);
        if active_border.width > 0.0 {
            ui.painter()
                .rect_stroke(rect, Rounding::same(rounding), active_border);
        }

        let icon_size = 14.0_f32;
        let gap = if icon.is_some() && !text.is_empty() {
            6.0_f32
        } else {
            0.0_f32
        };

        let galley = if text.is_empty() {
            None
        } else {
            Some(ui.painter().layout_no_wrap(
                text.to_string(),
                egui::FontId::proportional(13.0),
                text_color,
            ))
        };

        let text_w = galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
        let icon_w = if icon.is_some() { icon_size } else { 0.0 };
        let content_w = icon_w + gap + text_w;
        let start_x = rect.center().x - content_w * 0.5;

        if let Some(ic) = icon {
            let ic_rect = Rect::from_min_size(
                Pos2::new(start_x, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            );
            paint_svg_icon(ui.painter(), ic_rect, ic, icon_color);
        }

        if let Some(g) = galley {
            let text_pos = Pos2::new(
                start_x + icon_w + gap,
                rect.center().y - g.size().y * 0.5,
            );
            ui.painter().galley(text_pos, g, text_color);
        }
    }
    response
}
