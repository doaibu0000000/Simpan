//! Ikon vektor tajam yang digambar langsung lewat `egui::Painter`.
//!
//! Tidak bergantung pada font ikon pihak ketiga atau emoji Unicode sehingga tampil
//! tajam, ringan, dan identik di Windows, macOS, serta Linux.

use std::f32::consts::TAU;

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui,
};

use crate::ui::theme::SimpanPalette;

/// Daftar ikon vektor yang digunakan di seluruh antarmuka Simpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    DownloadTray,
    History,
    Trash,
    BatchList,
    Globe,
    Settings,
    FolderOutline,
    FolderSolid,
    Pencil,
    Close,
    Refresh,
    Play,
    Film,
    Music,
    AlertTriangle,
    CheckCircle,
    Copy,
    Search,
    Subtitles,
    Clock,
    WatchScreen,
}

/// Menggambar ikon vektor di dalam kotak `rect` memakai warna `color`.
pub fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let s = rect.width().min(rect.height());
    let stroke_w = (s * 0.11).clamp(1.3, 2.2);
    let stroke = Stroke::new(stroke_w, color);
    let p = |nx: f32, ny: f32| {
        pos2(
            rect.left() + nx * rect.width(),
            rect.top() + ny * rect.height(),
        )
    };

    match kind {
        IconKind::DownloadTray => {
            // Panah turun
            painter.line_segment([p(0.5, 0.14), p(0.5, 0.64)], stroke);
            painter.line_segment([p(0.28, 0.44), p(0.5, 0.66)], stroke);
            painter.line_segment([p(0.72, 0.44), p(0.5, 0.66)], stroke);
            // Baki bawah
            painter.line_segment([p(0.16, 0.64), p(0.16, 0.84)], stroke);
            painter.line_segment([p(0.16, 0.84), p(0.84, 0.84)], stroke);
            painter.line_segment([p(0.84, 0.84), p(0.84, 0.64)], stroke);
        }
        IconKind::History => {
            // Busur melingkar + jarum jam
            let center = rect.center();
            let r = s * 0.36;
            paint_arc(painter, center, r, -2.35, 3.85, stroke);
            // Panah balik kiri-atas
            painter.line_segment([p(0.14, 0.24), p(0.14, 0.44)], stroke);
            painter.line_segment([p(0.14, 0.44), p(0.34, 0.44)], stroke);
            // Jarum jam
            painter.line_segment([center, p(0.5, 0.30)], stroke);
            painter.line_segment([center, p(0.66, 0.56)], stroke);
        }
        IconKind::Trash => {
            painter.line_segment([p(0.18, 0.26), p(0.82, 0.26)], stroke);
            painter.line_segment([p(0.38, 0.15), p(0.62, 0.15)], stroke);
            painter.line_segment([p(0.38, 0.15), p(0.36, 0.26)], stroke);
            painter.line_segment([p(0.62, 0.15), p(0.64, 0.26)], stroke);
            let body = Rect::from_min_max(p(0.26, 0.26), p(0.74, 0.86));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([p(0.42, 0.40), p(0.42, 0.72)], stroke);
            painter.line_segment([p(0.58, 0.40), p(0.58, 0.72)], stroke);
        }
        IconKind::BatchList => {
            // Tiga baris daftar + tanda tambah kanan bawah
            painter.line_segment([p(0.15, 0.25), p(0.78, 0.25)], stroke);
            painter.line_segment([p(0.15, 0.50), p(0.58, 0.50)], stroke);
            painter.line_segment([p(0.15, 0.75), p(0.48, 0.75)], stroke);
            painter.line_segment([p(0.74, 0.55), p(0.74, 0.87)], stroke);
            painter.line_segment([p(0.58, 0.71), p(0.90, 0.71)], stroke);
        }
        IconKind::Globe => {
            let center = rect.center();
            let r = s * 0.39;
            painter.circle_stroke(center, r, stroke);
            painter.line_segment(
                [pos2(center.x - r, center.y), pos2(center.x + r, center.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(center.x, center.y - r), pos2(center.x, center.y + r)],
                stroke,
            );
            // Garis bujur elips sederhana
            let rx = r * 0.48;
            paint_ellipse(painter, center, rx, r, stroke);
        }
        IconKind::Settings => {
            let center = rect.center();
            let r_outer = s * 0.34;
            let r_inner = s * 0.15;
            painter.circle_stroke(center, r_outer * 0.74, stroke);
            painter.circle_stroke(center, r_inner, stroke);
            for i in 0..8 {
                let angle = (i as f32) * TAU / 8.0;
                let a = pos2(
                    center.x + angle.cos() * (r_outer * 0.74),
                    center.y + angle.sin() * (r_outer * 0.74),
                );
                let b = pos2(
                    center.x + angle.cos() * (r_outer * 1.15),
                    center.y + angle.sin() * (r_outer * 1.15),
                );
                painter.line_segment([a, b], Stroke::new(stroke_w * 1.15, color));
            }
        }
        IconKind::FolderOutline => {
            let pts = [
                p(0.12, 0.24),
                p(0.42, 0.24),
                p(0.50, 0.34),
                p(0.88, 0.34),
                p(0.88, 0.80),
                p(0.12, 0.80),
                p(0.12, 0.24),
            ];
            for win in pts.windows(2) {
                painter.line_segment([win[0], win[1]], stroke);
            }
        }
        IconKind::FolderSolid => {
            let tab = Rect::from_min_max(p(0.12, 0.24), p(0.46, 0.38));
            let body = Rect::from_min_max(p(0.12, 0.33), p(0.88, 0.80));
            painter.rect_filled(tab, CornerRadius::same(2), color);
            painter.rect_filled(body, CornerRadius::same(3), color);
        }
        IconKind::Pencil => {
            painter.line_segment([p(0.20, 0.80), p(0.72, 0.28)], stroke);
            painter.line_segment([p(0.62, 0.18), p(0.82, 0.38)], stroke);
            painter.line_segment([p(0.20, 0.80), p(0.15, 0.85)], stroke);
            painter.line_segment([p(0.15, 0.85), p(0.32, 0.83)], stroke);
            painter.line_segment([p(0.32, 0.83), p(0.82, 0.33)], stroke);
        }
        IconKind::Close => {
            painter.line_segment([p(0.24, 0.24), p(0.76, 0.76)], stroke);
            painter.line_segment([p(0.76, 0.24), p(0.24, 0.76)], stroke);
        }
        IconKind::Refresh => {
            paint_refresh_icon(painter, rect, color, 0.0);
        }
        IconKind::Play => {
            let tri = vec![p(0.30, 0.20), p(0.80, 0.50), p(0.30, 0.80)];
            painter.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        IconKind::Film => {
            let body = Rect::from_min_max(p(0.14, 0.20), p(0.86, 0.80));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.line_segment([p(0.30, 0.20), p(0.30, 0.80)], stroke);
            painter.line_segment([p(0.70, 0.20), p(0.70, 0.80)], stroke);
            painter.line_segment([p(0.14, 0.40), p(0.30, 0.40)], stroke);
            painter.line_segment([p(0.14, 0.60), p(0.30, 0.60)], stroke);
            painter.line_segment([p(0.70, 0.40), p(0.86, 0.40)], stroke);
            painter.line_segment([p(0.70, 0.60), p(0.86, 0.60)], stroke);
        }
        IconKind::Music => {
            painter.line_segment([p(0.40, 0.26), p(0.78, 0.18)], stroke);
            painter.line_segment([p(0.40, 0.26), p(0.40, 0.72)], stroke);
            painter.line_segment([p(0.78, 0.18), p(0.78, 0.64)], stroke);
            painter.circle_filled(p(0.31, 0.74), s * 0.11, color);
            painter.circle_filled(p(0.69, 0.66), s * 0.11, color);
        }
        IconKind::AlertTriangle => {
            painter.line_segment([p(0.50, 0.16), p(0.86, 0.82)], stroke);
            painter.line_segment([p(0.86, 0.82), p(0.14, 0.82)], stroke);
            painter.line_segment([p(0.14, 0.82), p(0.50, 0.16)], stroke);
            painter.line_segment([p(0.50, 0.40), p(0.50, 0.60)], stroke);
            painter.circle_filled(p(0.50, 0.71), s * 0.055, color);
        }
        IconKind::CheckCircle => {
            let center = rect.center();
            painter.circle_stroke(center, s * 0.38, stroke);
            painter.line_segment([p(0.32, 0.52), p(0.46, 0.66)], stroke);
            painter.line_segment([p(0.46, 0.66), p(0.70, 0.38)], stroke);
        }
        IconKind::Copy => {
            let back = Rect::from_min_max(p(0.16, 0.16), p(0.62, 0.66));
            let front = Rect::from_min_max(p(0.36, 0.32), p(0.84, 0.84));
            painter.rect_stroke(back, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Inside);
        }
        IconKind::Search => {
            let c = p(0.44, 0.44);
            let r = s * 0.25;
            painter.circle_stroke(c, r, stroke);
            painter.line_segment([p(0.62, 0.62), p(0.84, 0.84)], stroke);
        }
        IconKind::Subtitles => {
            let body = Rect::from_min_max(p(0.12, 0.22), p(0.88, 0.78));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.line_segment([p(0.24, 0.46), p(0.50, 0.46)], stroke);
            painter.line_segment([p(0.60, 0.46), p(0.76, 0.46)], stroke);
            painter.line_segment([p(0.24, 0.62), p(0.38, 0.62)], stroke);
            painter.line_segment([p(0.48, 0.62), p(0.76, 0.62)], stroke);
        }
        IconKind::Clock => {
            let center = rect.center();
            let r = s * 0.38;
            painter.circle_stroke(center, r, stroke);
            painter.line_segment([center, p(0.50, 0.28)], stroke);
            painter.line_segment([center, p(0.68, 0.56)], stroke);
        }
        IconKind::WatchScreen => {
            let screen = Rect::from_min_max(p(0.12, 0.20), p(0.88, 0.74));
            painter.rect_stroke(screen, CornerRadius::same(2), stroke, StrokeKind::Inside);
            let tri = vec![p(0.42, 0.34), p(0.64, 0.47), p(0.42, 0.60)];
            painter.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
            painter.line_segment([p(0.34, 0.84), p(0.66, 0.84)], stroke);
        }
    }
}

/// Menggambar ikon Refresh yang dapat diputar halus (untuk animasi spinner).
pub fn paint_refresh_icon(painter: &Painter, rect: Rect, color: Color32, angle_offset: f32) {
    let s = rect.width().min(rect.height());
    let stroke_w = (s * 0.11).clamp(1.3, 2.2);
    let stroke = Stroke::new(stroke_w, color);
    let center = rect.center();
    let r = s * 0.34;
    paint_arc(painter, center, r, angle_offset, angle_offset + 4.8, stroke);
    let tip_angle = angle_offset + 4.8;
    let tip = pos2(
        center.x + tip_angle.cos() * r,
        center.y + tip_angle.sin() * r,
    );
    let a1 = tip_angle - 2.35;
    let a2 = tip_angle - 0.85;
    let head = s * 0.16;
    painter.line_segment(
        [tip, pos2(tip.x + a1.cos() * head, tip.y + a1.sin() * head)],
        stroke,
    );
    painter.line_segment(
        [tip, pos2(tip.x + a2.cos() * head, tip.y + a2.sin() * head)],
        stroke,
    );
}

fn paint_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    stroke: Stroke,
) {
    let steps = 18;
    let mut prev = pos2(
        center.x + start_rad.cos() * radius,
        center.y + start_rad.sin() * radius,
    );
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        let next = pos2(center.x + a.cos() * radius, center.y + a.sin() * radius);
        painter.line_segment([prev, next], stroke);
        prev = next;
    }
}

fn paint_ellipse(painter: &Painter, center: Pos2, rx: f32, ry: f32, stroke: Stroke) {
    let steps = 20;
    let mut prev = pos2(center.x + rx, center.y);
    for i in 1..=steps {
        let a = (i as f32 / steps as f32) * TAU;
        let next = pos2(center.x + a.cos() * rx, center.y + a.sin() * ry);
        painter.line_segment([prev, next], stroke);
        prev = next;
    }
}

/// Tombol ikon persegi bersih (34×34 atau 36×36) dengan hover lembut & badge opsional.
#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    ui: &mut Ui,
    palette: &SimpanPalette,
    icon: IconKind,
    size: f32,
    tooltip: &str,
    active: bool,
    danger: bool,
    enabled: bool,
    show_badge_dot: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), sense);

    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if active {
            palette.accent_soft
        } else if response.hovered() {
            if danger {
                palette.danger_soft
            } else {
                palette.surface_hover
            }
        } else {
            Color32::TRANSPARENT
        };

        let fg = if !enabled {
            palette.text_muted.gamma_multiply(0.55)
        } else if active {
            palette.accent
        } else if response.hovered() && danger {
            palette.danger
        } else {
            palette.text_primary
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        }

        let icon_rect = Rect::from_center_size(rect.center(), vec2(size * 0.48, size * 0.48));
        paint_icon(ui.painter(), icon_rect, icon, fg);

        if show_badge_dot {
            let dot_pos = pos2(rect.right() - 7.5, rect.top() + 7.5);
            ui.painter().circle_filled(dot_pos, 4.5, palette.surface);
            ui.painter().circle_filled(dot_pos, 3.2, palette.accent);
        }
    }

    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    response.on_hover_text(tooltip)
}

/// Tombol primer Cyan khas Simpan (`#00C1CD`) dengan ikon vektor + teks tebal.
#[allow(clippy::too_many_arguments)]
pub fn primary_action_button(
    ui: &mut Ui,
    palette: &SimpanPalette,
    icon: IconKind,
    label: &str,
    min_width: f32,
    height: f32,
    enabled: bool,
    spinning_angle: Option<f32>,
) -> Response {
    let font = FontId::proportional(13.5);
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, palette.accent_fg);
    let content_w = 16.0 + 7.0 + text_galley.size().x;
    let total_w = (content_w + 28.0).max(min_width);

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(total_w, height), sense);

    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            palette.accent.gamma_multiply(0.55)
        } else if response.is_pointer_button_down_on() {
            palette.accent_active
        } else if response.hovered() {
            palette.accent_hover
        } else {
            palette.accent
        };

        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);

        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect =
            Rect::from_center_size(pos2(start_x + 8.0, rect.center().y), vec2(15.0, 15.0));

        if let Some(angle) = spinning_angle {
            paint_refresh_icon(ui.painter(), icon_rect, palette.accent_fg, angle);
        } else {
            paint_icon(ui.painter(), icon_rect, icon, palette.accent_fg);
        }

        let text_pos = pos2(start_x + 23.0, rect.center().y);
        ui.painter().text(
            text_pos,
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            palette.accent_fg,
        );
    }

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Tombol sekunder ringkas dengan border halus.
pub fn secondary_button(
    ui: &mut Ui,
    palette: &SimpanPalette,
    label: &str,
    enabled: bool,
) -> Response {
    let btn = egui::Button::new(egui::RichText::new(label).size(13.0).color(if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    }))
    .fill(palette.surface_subtle)
    .stroke(Stroke::new(1.0, palette.border_input))
    .corner_radius(CornerRadius::same(8))
    .min_size(vec2(0.0, 32.0));

    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Tombol tautan teks berwarna aksen Cyan (untuk pil status & aksi cepat).
pub fn accent_link_button(ui: &mut Ui, palette: &SimpanPalette, label: &str) -> Response {
    let resp = ui.add(
        egui::Label::new(
            egui::RichText::new(label)
                .size(12.0)
                .strong()
                .color(palette.accent),
        )
        .sense(Sense::click()),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol tutup bundar melayang (seperti tombol `×` sudut kanan atas pada dialog pilihan kualitas).
pub fn close_circle_button(
    ui: &mut Ui,
    palette: &SimpanPalette,
    size: f32,
    tooltip: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let base = Color32::from_rgb(0xC8, 0x1E, 0x26);
        let fill = if response.is_pointer_button_down_on() {
            Color32::from_rgb(0x9E, 0x14, 0x1B)
        } else if response.hovered() {
            Color32::from_rgb(0xDC, 0x26, 0x26)
        } else {
            base
        };
        let r = size * 0.5;
        ui.painter().circle_filled(rect.center(), r, fill);
        let icon_rect = Rect::from_center_size(rect.center(), vec2(size * 0.46, size * 0.46));
        paint_icon(ui.painter(), icon_rect, IconKind::Close, Color32::WHITE);
        let _ = palette;
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Tombol aksi solid padat untuk kolom kanan tabel kualitas (`SIMPAN`).
pub fn compact_save_button(
    ui: &mut Ui,
    palette: &SimpanPalette,
    label: &str,
    width: f32,
    height: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            palette.accent_active
        } else if response.hovered() {
            palette.accent_hover
        } else {
            palette.accent
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            palette.accent_fg,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
