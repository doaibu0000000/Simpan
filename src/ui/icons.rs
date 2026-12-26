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
    Settings,
    FolderOutline,
    FolderSolid,
    Pencil,
    Close,
    Refresh,
    ReloadArrow,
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
    Check,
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
            // Kontur matematis presisi FontAwesome 6 Solid ClockRotateLeft (U+F1DA) via REA:
            // busur proporsional (radius 0,435) dari 10:30 searah jarum jam ke 7:30,
            // kepala panah segitiga solid di kiri-atas, dan jarum jam bulat rapi di tengah.
            let center = rect.center();
            let r = s * 0.435;
            let arc_w = (s * 0.118).clamp(1.5, 2.2);
            let arc_stroke = Stroke::new(arc_w, color);
            let start = -2.356_f32;
            let end = 2.19_f32;
            paint_arc(painter, center, r, start, end, arc_stroke);
            // Ujung bulat halus pada akhir busur (7:30)
            let tail = pos2(center.x + end.cos() * r, center.y + end.sin() * r);
            painter.circle_filled(tail, arc_w * 0.46, color);

            // Kepala panah segitiga solid eksak dari fa-solid-900.ttf U+F1DA
            let arrow = vec![
                p(0.010, 0.115),
                p(0.035, 0.075),
                p(0.085, 0.085),
                p(0.285, 0.285),
                p(0.295, 0.335),
                p(0.255, 0.365),
                p(0.055, 0.365),
                p(0.010, 0.320),
            ];
            painter.add(egui::Shape::convex_polygon(arrow, color, Stroke::NONE));

            // Jarum jam berujung bulat eksak dari Figure 1 U+F1DA
            let hand_w = (s * 0.095).clamp(1.3, 1.9);
            let hand_stroke = Stroke::new(hand_w, color);
            let h_top = p(0.500, 0.285);
            let h_mid = p(0.500, 0.500);
            let h_tip = p(0.645, 0.645);
            painter.line_segment([h_top, h_mid], hand_stroke);
            painter.line_segment([h_mid, h_tip], hand_stroke);
            painter.circle_filled(h_top, hand_w * 0.46, color);
            painter.circle_filled(h_mid, hand_w * 0.46, color);
            painter.circle_filled(h_tip, hand_w * 0.46, color);
        }
        IconKind::Trash => {
            // Mengikuti bentuk presisi FontAwesome 6 Regular TrashCan (U+F2ED):
            // pegangan atas membulat, garis tutup bersih, badan trapesium lembut + 2 garis vertikal.
            let t_stroke = Stroke::new((s * 0.088).clamp(1.25, 1.65), color);
            // Pegangan atas
            let handle = vec![
                p(0.36, 0.22),
                p(0.38, 0.12),
                p(0.43, 0.09),
                p(0.57, 0.09),
                p(0.62, 0.12),
                p(0.64, 0.22),
            ];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                handle, t_stroke,
            )));
            // Garis tutup horizontal
            painter.line_segment([p(0.14, 0.22), p(0.86, 0.22)], t_stroke);
            // Badan tempat sampah dengan sudut bawah membulat
            let bin = vec![
                p(0.22, 0.22),
                p(0.25, 0.83),
                p(0.28, 0.88),
                p(0.34, 0.90),
                p(0.66, 0.90),
                p(0.72, 0.88),
                p(0.75, 0.83),
                p(0.78, 0.22),
            ];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                bin, t_stroke,
            )));
            // 2 rusuk vertikal bagian dalam
            painter.line_segment([p(0.41, 0.37), p(0.42, 0.74)], t_stroke);
            painter.line_segment([p(0.59, 0.37), p(0.58, 0.74)], t_stroke);
        }
        IconKind::BatchList => {
            // Tiga baris daftar + tanda tambah kanan bawah
            painter.line_segment([p(0.15, 0.25), p(0.78, 0.25)], stroke);
            painter.line_segment([p(0.15, 0.50), p(0.58, 0.50)], stroke);
            painter.line_segment([p(0.15, 0.75), p(0.48, 0.75)], stroke);
            painter.line_segment([p(0.74, 0.55), p(0.74, 0.87)], stroke);
            painter.line_segment([p(0.58, 0.71), p(0.90, 0.71)], stroke);
        }
        IconKind::Settings => {
            // Kontur matematis presisi FontAwesome 6 Solid Gear (U+F013) via REA:
            // Catatan penting egui 0.38: `circle_stroke` menggambar stroke ke LUAR (outside) dari `radius`,
            // sehingga radius = r_inner (0,166*s) dan lebar = r_body - r_inner (0,189*s) menghasilkan
            // cincin berlubang transparan sejati tepat dari 0,166*s hingga 0,355*s,
            // lalu 6 gigi trapesium membulat mencuat tajam dari 0,320*s hingga 0,505*s (jam 12, 2, 4, 6, 8, 10)!
            let center = rect.center();
            let r_inner = s * 0.166;
            let r_body = s * 0.355;
            painter.circle_stroke(center, r_inner, Stroke::new(r_body - r_inner, color));

            for i in 0..6 {
                let theta = -std::f32::consts::FRAC_PI_2 + (i as f32) * (TAU / 6.0);
                let ux = theta.cos();
                let uy = theta.sin();
                let vx = -uy;
                let vy = ux;
                let pt = |rad: f32, tang: f32| {
                    pos2(
                        center.x + ux * (rad * s) + vx * (tang * s),
                        center.y + uy * (rad * s) + vy * (tang * s),
                    )
                };
                let tooth = vec![
                    pt(0.320, -0.148),
                    pt(0.460, -0.118),
                    pt(0.502, -0.076),
                    pt(0.502, 0.076),
                    pt(0.460, 0.118),
                    pt(0.320, 0.148),
                ];
                painter.add(egui::Shape::convex_polygon(tooth, color, Stroke::NONE));
            }
        }
        IconKind::FolderOutline => {
            // Mengikuti bentuk presisi FontAwesome 6 Regular Folder (U+F07B):
            // outline folder tertutup dengan sudut membulat & bahu tab miring halus.
            let outline_stroke = Stroke::new((s * 0.092).clamp(1.25, 2.0), color);
            let pts = vec![
                p(0.06, 0.22),
                p(0.09, 0.14),
                p(0.17, 0.11),
                p(0.37, 0.11),
                p(0.42, 0.13),
                p(0.51, 0.22),
                p(0.83, 0.22),
                p(0.91, 0.25),
                p(0.94, 0.33),
                p(0.94, 0.77),
                p(0.91, 0.85),
                p(0.83, 0.88),
                p(0.17, 0.88),
                p(0.09, 0.85),
                p(0.06, 0.77),
            ];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::closed_line(
                pts,
                outline_stroke,
            )));
        }
        IconKind::FolderSolid => {
            // Kontur matematis presisi dari font FontAwesome 6 Regular FolderOpen (U+F07C)
            // yang dibedah via REA (rasio aspek asli 112,51 : 87,50 -> 1,286 : 1).
            let fy = |ny: f32| 0.11 + ny * 0.78;
            let fp = |nx: f32, ny: f32| p(nx, fy(ny));
            let back_stroke = Stroke::new((s * 0.088).clamp(1.25, 1.9), color);

            // Bingkai belakang berongga mengikuti centerline kontur TrueType U+F07C
            let back_pts = vec![
                fp(0.042, 0.857),
                fp(0.042, 0.143),
                fp(0.056, 0.084),
                fp(0.111, 0.054),
                fp(0.316, 0.054),
                fp(0.365, 0.080),
                fp(0.462, 0.196),
                fp(0.722, 0.196),
                fp(0.776, 0.228),
                fp(0.792, 0.286),
                fp(0.792, 0.365),
            ];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                back_pts,
                back_stroke,
            )));

            // Tutup depan miring solid mengikuti titik sudut eksak TrueType U+F07C
            let flap_pts = vec![
                fp(0.207, 0.469),
                fp(0.227, 0.440),
                fp(0.257, 0.429),
                fp(0.944, 0.429),
                fp(0.991, 0.462),
                fp(1.000, 0.495),
                fp(0.995, 0.531),
                fp(0.828, 0.960),
                fp(0.807, 0.989),
                fp(0.776, 1.000),
                fp(0.111, 1.000),
                fp(0.068, 0.988),
                fp(0.033, 0.958),
                fp(0.009, 0.912),
                fp(0.000, 0.857),
            ];
            painter.add(egui::Shape::convex_polygon(flap_pts, color, Stroke::NONE));
        }
        IconKind::Pencil => {
            // Mengikuti bentuk presisi Segoe MDL2 Edit (U+E70F):
            // pensil diagonal 45° berujung runcing, pangkal penghapus membulat, dan garis pita leher.
            let pen_stroke = Stroke::new((s * 0.078).clamp(1.15, 1.75), color);
            let outline = vec![
                p(0.06, 0.94),
                p(0.13, 0.67),
                p(0.71, 0.09),
                p(0.77, 0.05),
                p(0.84, 0.05),
                p(0.90, 0.08),
                p(0.94, 0.14),
                p(0.95, 0.21),
                p(0.91, 0.28),
                p(0.33, 0.86),
            ];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::closed_line(
                outline, pen_stroke,
            )));

            // Garis pita penghapus di bagian atas kanan
            painter.line_segment([p(0.66, 0.14), p(0.85, 0.33)], pen_stroke);

            // Lengkungan batas kayu ujung pensil di kiri bawah
            let nib_seam = vec![p(0.15, 0.68), p(0.25, 0.75), p(0.32, 0.85)];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                nib_seam, pen_stroke,
            )));
        }
        IconKind::Close => {
            painter.line_segment([p(0.24, 0.24), p(0.76, 0.76)], stroke);
            painter.line_segment([p(0.76, 0.24), p(0.24, 0.76)], stroke);
        }
        IconKind::Refresh => {
            paint_refresh_icon(painter, rect, color, 0.0);
        }
        IconKind::ReloadArrow => {
            // Kontur matematis presisi dari font Windows Segoe MDL2 Assets Refresh (U+E72C):
            // busur lingkaran radius 0,46875 mulai jam 12:30 (-1,300 rad) memutar searah jarum jam
            // hingga kiri-atas (+4,265 rad) + kepala panah siku-siku `┐` eksak di (0,125..0,344, 0,031..0,250).
            let r_stroke = Stroke::new((s * 0.072).clamp(1.15, 1.55), color);
            let center = rect.center();
            let r = s * 0.468_75;
            let start = -1.300_f32;
            let end = start + 5.565_f32;
            paint_arc(painter, center, r, start, end, r_stroke);

            // Kepala panah siku-siku `┐` eksak sesuai kontur segmdl2.ttf U+E72C
            let arrow = vec![p(0.125, 0.031), p(0.344, 0.031), p(0.344, 0.250)];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                arrow, r_stroke,
            )));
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
            // Mengikuti bentuk presisi Segoe MDL2 Completed (U+E930):
            // lingkaran tipis bersih dengan tanda centang ramping di tengah.
            let c_stroke = Stroke::new((s * 0.082).clamp(1.2, 1.6), color);
            let center = rect.center();
            painter.circle_stroke(center, s * 0.43, c_stroke);
            let check = vec![p(0.28, 0.51), p(0.43, 0.66), p(0.72, 0.36)];
            painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
                check, c_stroke,
            )));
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
        IconKind::Check => {
            let check_stroke = Stroke::new((stroke_w * 1.15).clamp(1.6, 2.4), color);
            painter.line_segment([p(0.18, 0.54), p(0.41, 0.77)], check_stroke);
            painter.line_segment([p(0.41, 0.77), p(0.84, 0.24)], check_stroke);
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
    let steps = 24;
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

        let icon_scale = match icon {
            IconKind::FolderSolid | IconKind::FolderOutline | IconKind::Pencil => 0.54,
            IconKind::Settings => 0.50,
            _ => 0.48,
        };
        let icon_rect =
            Rect::from_center_size(rect.center(), vec2(size * icon_scale, size * icon_scale));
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

/// Tombol ikon presisi dengan warna kustom & ukuran glyph eksplisit (mis. centang hijau,
/// reload, folder terbuka, dan tong sampah merah pada kartu unduhan).
#[allow(clippy::too_many_arguments)]
pub fn colored_icon_button(
    ui: &mut Ui,
    icon: IconKind,
    btn_size: f32,
    icon_px: f32,
    color: Color32,
    hover_bg: Color32,
    tooltip: &str,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(btn_size, btn_size), sense);

    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() && hover_bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), hover_bg);
        }
        let fg = if enabled {
            color
        } else {
            color.gamma_multiply(0.45)
        };
        let icon_rect = Rect::from_center_size(rect.center(), vec2(icon_px, icon_px));
        paint_icon(ui.painter(), icon_rect, icon, fg);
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

        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);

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
    .stroke(Stroke::new(1.0_f32, palette.border_input))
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
