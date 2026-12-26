//! Area tengah utama: Empty State elegan saat belum ada unduhan,
//! atau daftar kartu progres unduhan real-time bergaya bersih presisi
//! (thumbnail 16:9 160×90 + pil durasi, judul 2 baris, URL, pil ekstensi & resolusi,
//! status bersih, dan 4 ikon aksi kanan: centang hijau, muat ulang, folder, hapus merah).

use std::collections::HashMap;
use std::path::Path;

use egui::epaint::RectShape;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Ui,
};

use crate::core::engine::audio::is_audio_preset;
use crate::core::formatters::{
    format_bytes, format_duration, format_eta, format_percent, format_speed,
};
use crate::core::models::{DownloadQualityPreset, DownloadStatus, DownloadTask};
use crate::ui::icons::{colored_icon_button, paint_icon, paint_refresh_icon, IconKind};
use crate::ui::theme::{card_frame, SimpanPalette, ThemeMode};
use crate::ui::thumbnails::{cover_uv_rect, ThumbnailCache};

/// Aksi pada satu kartu tugas unduhan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadRowAction {
    None,
    Cancel(String),
    Retry(String),
    ExtractAgain(String),
    Remove(String),
    OpenFile(String),
    RevealInFolder {
        output_path: Option<String>,
        fallback_dir: String,
    },
}

/// Merender stage utama (Empty State atau daftar tugas unduhan).
pub fn show_download_stage(
    ui: &mut Ui,
    palette: &SimpanPalette,
    tasks: &[DownloadTask],
    postprocessors: &HashMap<String, String>,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
) -> DownloadRowAction {
    if tasks.is_empty() {
        show_empty_state(ui, palette);
        return DownloadRowAction::None;
    }

    let mut action = DownloadRowAction::None;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            // Tampilkan tugas terbaru di atas agar progres terbaru langsung terlihat
            for task in tasks.iter().rev() {
                let row_action = show_download_row_card(
                    ui,
                    palette,
                    task,
                    postprocessors.get(&task.id).map(String::as_str),
                    thumbnails,
                    proxy_url,
                    runtime,
                );
                if row_action != DownloadRowAction::None {
                    action = row_action;
                }
            }
            ui.add_space(6.0);
        });

    action
}

fn show_empty_state(ui: &mut Ui, palette: &SimpanPalette) {
    let avail = ui.available_size();
    let top_pad = (avail.y * 0.24).clamp(32.0, 96.0);

    ui.vertical_centered(|ui| {
        ui.add_space(top_pad);

        // Lingkaran soft cyan 64×64 dengan ikon tray unduh
        let (circle_rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(circle_rect.center(), 32.0, palette.accent_soft);
        let icon_rect = Rect::from_center_size(circle_rect.center(), vec2(26.0, 26.0));
        paint_icon(
            ui.painter(),
            icon_rect,
            IconKind::DownloadTray,
            palette.accent,
        );

        ui.add_space(12.0);
        ui.label(
            RichText::new("Belum ada unduhan")
                .size(19.0)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Tempel tautan video di atas lalu tekan Unduh untuk memilih kualitas.")
                .size(13.5)
                .color(palette.text_muted),
        );
    });
}

/// Menurunkan pil ekstensi bersih (`mp4`, `m4a`, `mp3`, `srt`) & pil resolusi/format bersih
/// (`1080x1920`, `1280x720`, `1080p`, `128 kbps`, dll.) tanpa pernah menampilkan ID mentah `#dash-...`.
fn derive_ext_and_format_badges(task: &DownloadTask) -> (String, Option<String>) {
    let ext_from_field = task
        .file_ext
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let ext_from_output = task
        .output_path
        .as_deref()
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let ext_from_preset = match &task.request.preset {
        DownloadQualityPreset::AudioMp3 => "mp3",
        DownloadQualityPreset::AudioM4a => "m4a",
        DownloadQualityPreset::SubtitleOnly => "srt",
        _ => "mp4",
    }
    .to_string();

    let ext = ext_from_field
        .or(ext_from_output)
        .unwrap_or(ext_from_preset);

    let format_display = task
        .format_display
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| match &task.request.preset {
            DownloadQualityPreset::Best => Some("HD".to_string()),
            DownloadQualityPreset::P1080 => Some("1920x1080".to_string()),
            DownloadQualityPreset::P720 => Some("1280x720".to_string()),
            DownloadQualityPreset::P480 => Some("854x480".to_string()),
            DownloadQualityPreset::AudioMp3 => Some("VBR".to_string()),
            DownloadQualityPreset::AudioM4a => Some("AAC".to_string()),
            DownloadQualityPreset::SubtitleOnly => task
                .request
                .subtitle_lang
                .as_deref()
                .map(|l| l.trim().to_ascii_uppercase())
                .filter(|l| !l.is_empty())
                .or_else(|| Some("SRT".to_string())),
            DownloadQualityPreset::Custom(_) => {
                if ext == "m4a" || ext == "mp3" {
                    Some("Audio".to_string())
                } else {
                    Some("HD".to_string())
                }
            }
        });

    (ext, format_display)
}

fn show_download_row_card(
    ui: &mut Ui,
    palette: &SimpanPalette,
    task: &DownloadTask,
    postprocessor: Option<&str>,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
) -> DownloadRowAction {
    let mut action = DownloadRowAction::None;

    let is_completed = task.status == DownloadStatus::Completed;
    let is_failed = task.status == DownloadStatus::Failed;
    let is_cancelled = task.status == DownloadStatus::Cancelled;
    let is_terminal = is_completed || is_failed || is_cancelled;
    let is_connecting = task.status == DownloadStatus::Downloading
        && task
            .progress
            .as_ref()
            .is_none_or(|p| p.downloaded_bytes == 0 && p.percent <= 0.0);
    let is_indeterminate = is_connecting
        || matches!(
            task.status,
            DownloadStatus::Queued | DownloadStatus::Inspecting | DownloadStatus::Muxing
        );
    let show_progress_bar = !is_terminal;

    let percent = if is_completed {
        100.0
    } else {
        task.progress
            .as_ref()
            .map(|p| p.percent.clamp(0.0, 100.0))
            .unwrap_or(0.0)
    };

    // Palet warna presisi mengacu hasil ekstraksi REA & tangkapan layar Video+Downloader
    let pill_bg = match palette.mode {
        ThemeMode::Light => Color32::from_rgb(0xEE, 0xF0, 0xF3),
        ThemeMode::Dark => palette.surface_subtle,
    };
    let pill_fg = match palette.mode {
        ThemeMode::Light => Color32::from_rgb(0x3F, 0x44, 0x4D),
        ThemeMode::Dark => palette.text_secondary,
    };
    let complete_green = match palette.mode {
        ThemeMode::Light => Color32::from_rgb(0x1A, 0x7F, 0x37),
        ThemeMode::Dark => palette.success,
    };
    let trash_red = match palette.mode {
        ThemeMode::Light => Color32::from_rgb(0xC7, 0x0E, 0x1F),
        ThemeMode::Dark => Color32::from_rgb(0xF4, 0x3F, 0x5E),
    };
    let icon_neutral = match palette.mode {
        ThemeMode::Light => Color32::from_rgb(0x36, 0x3A, 0x42),
        ThemeMode::Dark => palette.text_secondary,
    };

    const DESKTOP_THUMB_W: f32 = 160.0;
    const DESKTOP_THUMB_H: f32 = 90.0;
    const ACTIONS_W: f32 = 148.0;

    card_frame(palette)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin {
            left: 10,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let compact_mobile = ui.available_width() < 520.0;
            let (thumb_w, thumb_h) = if compact_mobile {
                (108.0_f32, 64.0_f32)
            } else {
                (DESKTOP_THUMB_W, DESKTOP_THUMB_H)
            };

            let render_action_icons = |ui: &mut Ui, action: &mut DownloadRowAction| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if is_completed {
                    let can_open = task.output_path.is_some();
                    let tip = if can_open {
                        "Selesai diunduh · Klik untuk memutar"
                    } else {
                        "Selesai diunduh"
                    };
                    let resp = colored_icon_button(
                        ui,
                        IconKind::CheckCircle,
                        34.0,
                        19.0,
                        complete_green,
                        palette.success_soft,
                        tip,
                        can_open,
                    );
                    if resp.clicked() {
                        if let Some(out_path) = task.output_path.as_ref() {
                            *action = DownloadRowAction::OpenFile(out_path.clone());
                        }
                    }
                } else if is_failed || is_cancelled {
                    if colored_icon_button(
                        ui,
                        IconKind::Play,
                        34.0,
                        15.0,
                        icon_neutral,
                        palette.surface_hover,
                        "Lanjutkan / coba unduh ulang",
                        true,
                    )
                    .clicked()
                    {
                        *action = DownloadRowAction::Retry(task.id.clone());
                    }
                } else {
                    let (spin_rect, spin_resp) =
                        ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
                    let angle = (ui.ctx().input(|i| i.time) * 4.5) as f32;
                    paint_refresh_icon(
                        ui.painter(),
                        Rect::from_center_size(spin_rect.center(), vec2(17.0, 17.0)),
                        palette.accent,
                        angle,
                    );
                    ui.ctx().request_repaint();
                    spin_resp.on_hover_text("Sedang memproses unduhan...");
                }

                let reload_tip = if is_completed {
                    "Ekstrak / pilih kualitas lagi"
                } else {
                    "Coba unduh ulang"
                };
                if colored_icon_button(
                    ui,
                    IconKind::ReloadArrow,
                    34.0,
                    16.5,
                    icon_neutral,
                    palette.surface_hover,
                    reload_tip,
                    true,
                )
                .clicked()
                {
                    if is_failed || is_cancelled {
                        *action = DownloadRowAction::Retry(task.id.clone());
                    } else {
                        *action = DownloadRowAction::ExtractAgain(task.request.url.clone());
                    }
                }

                if colored_icon_button(
                    ui,
                    IconKind::FolderSolid,
                    34.0,
                    18.0,
                    icon_neutral,
                    palette.surface_hover,
                    "Tampilkan di folder",
                    true,
                )
                .clicked()
                {
                    *action = DownloadRowAction::RevealInFolder {
                        output_path: task.output_path.clone(),
                        fallback_dir: task.request.output_dir.clone(),
                    };
                }

                let trash_tip = if is_terminal {
                    "Hapus dari daftar"
                } else {
                    "Batalkan unduhan"
                };
                if colored_icon_button(
                    ui,
                    IconKind::Trash,
                    34.0,
                    16.5,
                    trash_red,
                    palette.danger_soft,
                    trash_tip,
                    true,
                )
                .clicked()
                {
                    if is_terminal {
                        *action = DownloadRowAction::Remove(task.id.clone());
                    } else {
                        *action = DownloadRowAction::Cancel(task.id.clone());
                    }
                }
            };

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // 1. Kotak Thumbnail (160×90 desktop / 108×64 ponsel)
                    let (thumb_rect, thumb_resp) =
                        ui.allocate_exact_size(vec2(thumb_w, thumb_h), egui::Sense::click());
                    ui.painter().rect_filled(
                        thumb_rect,
                        CornerRadius::same(8),
                        palette.surface_subtle,
                    );

                    let tex = task.thumbnail_url.as_deref().and_then(|url| {
                        thumbnails.get_or_request(url, proxy_url, runtime, ui.ctx())
                    });
                    if let Some(handle) = tex {
                        let uv = cover_uv_rect(handle.size(), thumb_w, thumb_h);
                        ui.painter().add(egui::Shape::Rect(
                            RectShape::filled(thumb_rect, CornerRadius::same(8), Color32::WHITE)
                                .with_texture(handle.id(), uv),
                        ));
                    } else {
                        let fallback_icon =
                            if task.request.preset == DownloadQualityPreset::SubtitleOnly {
                                IconKind::Subtitles
                            } else if is_audio_preset(&task.request.preset) {
                                IconKind::Music
                            } else {
                                IconKind::Film
                            };
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(thumb_rect.center(), vec2(24.0, 24.0)),
                            fallback_icon,
                            palette.text_muted,
                        );
                    }

                    // Pil durasi gelap di pojok kanan-bawah thumbnail
                    if task.request.preset != DownloadQualityPreset::SubtitleOnly {
                        let dur_text = format_duration(task.duration_seconds)
                            .unwrap_or_else(|| "00:00".to_string());
                        let dur_galley = ui.painter().layout_no_wrap(
                            dur_text,
                            FontId::proportional(11.0),
                            Color32::WHITE,
                        );
                        let badge_w = (dur_galley.size().x + 10.0).max(40.0);
                        let badge_h = 19.0;
                        let badge_rect = Rect::from_min_size(
                            pos2(
                                thumb_rect.right() - badge_w - 5.0,
                                thumb_rect.bottom() - badge_h - 5.0,
                            ),
                            vec2(badge_w, badge_h),
                        );
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(5),
                            Color32::from_rgba_unmultiplied(12, 12, 14, 218),
                        );
                        ui.painter().galley(
                            pos2(
                                badge_rect.center().x - dur_galley.size().x * 0.5,
                                badge_rect.center().y - dur_galley.size().y * 0.5,
                            ),
                            dur_galley,
                            Color32::WHITE,
                        );
                    }

                    if is_completed {
                        if let Some(out_path) = task.output_path.as_ref() {
                            if thumb_resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Klik untuk memutar berkas")
                                .clicked()
                            {
                                action = DownloadRowAction::OpenFile(out_path.clone());
                            }
                        }
                    }

                    ui.add_space(if compact_mobile { 10.0 } else { 15.0 });

                    // 2. Kolom Tengah
                    let body_w = if compact_mobile {
                        ui.available_width().max(120.0)
                    } else {
                        (ui.available_width() - ACTIONS_W - 12.0).max(140.0)
                    };
                    let title = task
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&task.request.url);

                    let mut title_job = LayoutJob::default();
                    title_job.wrap.max_width = body_w;
                    title_job.wrap.max_rows = 2;
                    title_job.wrap.break_anywhere = false;
                    title_job.wrap.overflow_character = Some('…');
                    title_job.append(
                        title,
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(if compact_mobile { 13.5 } else { 14.5 }),
                            color: palette.text_primary,
                            ..Default::default()
                        },
                    );
                    let title_galley = ui.painter().layout_job(title_job);
                    let title_h = title_galley.size().y;

                    let url_h = 18.0;
                    let pills_h = 22.0;
                    let prog_h = if show_progress_bar { 10.0 } else { 0.0 };
                    let gaps_h = if show_progress_bar { 14.0 } else { 12.0 };
                    let content_h = title_h + url_h + pills_h + prog_h + gaps_h;
                    let top_pad = ((thumb_h - content_h) * 0.5).max(0.0);

                    ui.allocate_ui_with_layout(
                        vec2(body_w, thumb_h.max(content_h)),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            if top_pad > 0.5 {
                                ui.add_space(top_pad);
                            }

                            // Baris 1: Judul tebal (1–2 baris dengan elipsis)
                            let (title_rect, title_resp) =
                                ui.allocate_exact_size(vec2(body_w, title_h), egui::Sense::hover());
                            // Simulasikan SemiBold crisp di egui dengan offset sub-piksel ringan
                            ui.painter().galley(
                                title_rect.min,
                                title_galley.clone(),
                                palette.text_primary,
                            );
                            ui.painter().galley(
                                pos2(title_rect.min.x + 0.35, title_rect.min.y),
                                title_galley,
                                palette.text_primary,
                            );
                            title_resp.on_hover_text(title);

                            // Baris 2: URL sumber (abu-abu lembut, 1 baris terpotong elipsis)
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&task.request.url)
                                        .size(12.5)
                                        .color(palette.text_muted),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&task.request.url);

                            // Baris 3: Pil ekstensi (`mp4`) + Pil resolusi (`1080x1920`) + Status
                            let (ext_label, format_badge) = derive_ext_and_format_badges(task);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;

                                // Pil 1: Ekstensi (mp4 / m4a / mp3 / srt)
                                Frame::NONE
                                    .fill(pill_bg)
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&ext_label)
                                                .size(11.5)
                                                .strong()
                                                .color(pill_fg),
                                        );
                                    });

                                // Pil 2: Resolusi / Dimensi / Bitrate (1080x1920 / 1280x720 / 128 kbps)
                                if let Some(ref fmt_text) = format_badge {
                                    Frame::NONE
                                        .fill(pill_bg)
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(fmt_text)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(pill_fg),
                                            );
                                        });
                                }

                                ui.add_space(2.0);

                                // Status teks tepat di samping pil
                                let downloaded_text = format_bytes(
                                    task.progress.as_ref().map(|p| p.downloaded_bytes),
                                );
                                let total_text = format_bytes(
                                    task.progress.as_ref().and_then(|p| p.total_bytes),
                                );
                                let speed_text = format_speed(
                                    task.progress.as_ref().and_then(|p| p.speed_bytes_per_sec),
                                );
                                let eta_text =
                                    format_eta(task.progress.as_ref().and_then(|p| p.eta_seconds));

                                match task.status {
                                    DownloadStatus::Completed => {
                                        ui.label(
                                            RichText::new("Selesai")
                                                .size(12.5)
                                                .strong()
                                                .color(complete_green),
                                        );
                                    }
                                    DownloadStatus::Failed => {
                                        let err = task
                                            .error_message
                                            .as_deref()
                                            .unwrap_or("Unduhan gagal");
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(err)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(trash_red),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(err);
                                    }
                                    DownloadStatus::Cancelled => {
                                        ui.label(
                                            RichText::new("Dibatalkan")
                                                .size(12.5)
                                                .color(palette.text_muted),
                                        );
                                    }
                                    DownloadStatus::Queued => {
                                        ui.label(
                                            RichText::new("Menunggu...")
                                                .size(12.0)
                                                .color(palette.text_muted),
                                        );
                                    }
                                    DownloadStatus::Inspecting => {
                                        ui.label(
                                            RichText::new("Menyiapkan...")
                                                .size(12.0)
                                                .color(palette.text_muted),
                                        );
                                    }
                                    DownloadStatus::Muxing => {
                                        let label = match postprocessor {
                                            Some(pp) => format!("Menggabungkan ({pp})..."),
                                            None => "Menggabungkan FFmpeg...".to_string(),
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(label)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.accent),
                                            )
                                            .truncate(),
                                        );
                                    }
                                    DownloadStatus::Downloading => {
                                        if is_connecting {
                                            ui.label(
                                                RichText::new("Menghubungkan...")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.accent),
                                            );
                                        } else {
                                            let mut parts = vec![format_percent(Some(percent))];
                                            if let Some(spd) = speed_text {
                                                parts.push(spd);
                                            }
                                            if let Some(eta) = eta_text {
                                                parts.push(format!("ETA {eta}"));
                                            }
                                            if let Some(tot) = total_text {
                                                let dl =
                                                    downloaded_text.as_deref().unwrap_or("0 B");
                                                parts.push(format!("{dl} / {tot}"));
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(parts.join(" · "))
                                                        .size(12.0)
                                                        .color(palette.text_muted),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    }
                                }
                            });

                            // Progress bar ramping 4px HANYA tampil saat sedang mengunduh/menunggu/muxing
                            if show_progress_bar {
                                let (track_rect, _) =
                                    ui.allocate_exact_size(vec2(body_w, 4.0), egui::Sense::hover());
                                ui.painter().rect_filled(
                                    track_rect,
                                    CornerRadius::same(2),
                                    palette.surface_hover,
                                );

                                if is_indeterminate {
                                    let t = (ui.ctx().input(|i| i.time) % 1.35) as f32 / 1.35;
                                    let seg_w = track_rect.width() * 0.34;
                                    let x0 = (track_rect.left() - seg_w)
                                        + t * (track_rect.width() + seg_w);
                                    let fill_rect = Rect::from_min_max(
                                        pos2(x0.max(track_rect.left()), track_rect.top()),
                                        pos2(
                                            (x0 + seg_w).min(track_rect.right()),
                                            track_rect.bottom(),
                                        ),
                                    );
                                    if fill_rect.width() > 0.5 {
                                        ui.painter().rect_filled(
                                            fill_rect,
                                            CornerRadius::same(2),
                                            palette.accent,
                                        );
                                    }
                                    ui.ctx().request_repaint();
                                } else {
                                    let ratio = (percent as f32 / 100.0).clamp(0.0, 1.0);
                                    let fill_w = track_rect.width() * ratio;
                                    if fill_w > 0.5 {
                                        let fill_rect = Rect::from_min_size(
                                            track_rect.min,
                                            vec2(fill_w, track_rect.height()),
                                        );
                                        ui.painter().rect_filled(
                                            fill_rect,
                                            CornerRadius::same(2),
                                            palette.accent,
                                        );
                                    }
                                }
                            }
                        },
                    );

                    if !compact_mobile {
                        ui.add_space(12.0);

                        // 3. Bilah 4 Ikon Aksi Sisi Kanan (Desktop)
                        ui.allocate_ui_with_layout(
                            vec2(ACTIONS_W, thumb_h),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                render_action_icons(ui, &mut action);
                            },
                        );
                    }
                });

                if compact_mobile {
                    // Bilah aksi kanan-bawah yang lega & ramah jari di layar ponsel
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        render_action_icons(ui, &mut action);
                    });
                }
            });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DownloadRequest, Platform};

    fn sample_task(
        preset: DownloadQualityPreset,
        file_ext: Option<&str>,
        format_display: Option<&str>,
    ) -> DownloadTask {
        DownloadTask {
            id: "t-1".to_string(),
            request: DownloadRequest {
                url: "https://www.instagram.com/share/Jyy2lUjh1".to_string(),
                platform: Platform::Instagram,
                output_dir: "C:/Downloads".to_string(),
                preset,
                embed_subtitles: false,
                subtitle_lang: None,
            },
            title: Some("Video by kecap_salafie".to_string()),
            thumbnail_url: None,
            duration_seconds: Some(60),
            file_ext: file_ext.map(ToString::to_string),
            format_display: format_display.map(ToString::to_string),
            status: DownloadStatus::Completed,
            progress: None,
            output_path: Some("C:/Downloads/video.mp4".to_string()),
            error_message: None,
            created_at_epoch_ms: 0,
            updated_at_epoch_ms: 0,
        }
    }

    #[test]
    fn badges_display_clean_ext_and_dimensions_never_raw_dash_ids() {
        let with_meta = sample_task(
            DownloadQualityPreset::Custom("dash-1550706013781557v+dash-999a".to_string()),
            Some("MP4"),
            Some("1080x1920"),
        );
        assert_eq!(
            derive_ext_and_format_badges(&with_meta),
            ("mp4".to_string(), Some("1080x1920".to_string()))
        );

        let fallback = sample_task(
            DownloadQualityPreset::Custom("dash-1550706013781557v".to_string()),
            None,
            None,
        );
        let (ext, fmt) = derive_ext_and_format_badges(&fallback);
        assert_eq!(ext, "mp4");
        assert_eq!(fmt.as_deref(), Some("HD"));
    }

    #[test]
    fn cover_uv_rect_center_crops_portrait_and_preserves_16_9() {
        let same = cover_uv_rect([1280, 720], 160.0, 90.0);
        assert_eq!(same, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));

        let portrait = cover_uv_rect([1080, 1920], 160.0, 90.0);
        assert_eq!(portrait.left(), 0.0);
        assert_eq!(portrait.right(), 1.0);
        assert!(portrait.top() > 0.3 && portrait.bottom() < 0.7);
    }
}
