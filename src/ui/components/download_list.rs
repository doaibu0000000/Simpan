//! Area tengah utama: Empty State elegan saat belum ada unduhan,
//! atau daftar kartu progres unduhan real-time dengan thumbnail dan kontrol aksi.

use std::collections::HashMap;

use egui::{
    pos2, vec2, CornerRadius, Frame, Margin, Rect, RichText, ScrollArea, Stroke, StrokeKind, Ui,
};

use crate::core::engine::audio::is_audio_preset;
use crate::core::formatters::{
    format_bytes, format_eta, format_percent, format_preset_label, format_speed,
};
use crate::core::models::{DownloadStatus, DownloadTask};
use crate::ui::icons::{icon_button, paint_icon, IconKind};
use crate::ui::theme::{card_frame, SimpanPalette};
use crate::ui::thumbnails::ThumbnailCache;

/// Aksi pada satu kartu tugas unduhan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadRowAction {
    None,
    Cancel(String),
    Retry(String),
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
            ui.spacing_mut().item_spacing.y = 10.0;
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

    let percent = if is_completed {
        100.0
    } else {
        task.progress
            .as_ref()
            .map(|p| p.percent.clamp(0.0, 100.0))
            .unwrap_or(0.0)
    };

    card_frame(palette)
        .inner_margin(Margin::symmetric(13, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                // 1. Kotak thumbnail 104×60
                let (thumb_rect, _) =
                    ui.allocate_exact_size(vec2(104.0, 60.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(thumb_rect, CornerRadius::same(8), palette.surface_subtle);

                let tex = task
                    .thumbnail_url
                    .as_deref()
                    .and_then(|url| thumbnails.get_or_request(url, proxy_url, runtime, ui.ctx()));
                if let Some(handle) = tex {
                    ui.painter().image(
                        handle.id(),
                        thumb_rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                } else {
                    let fallback_icon = if task.request.preset
                        == crate::core::models::DownloadQualityPreset::SubtitleOnly
                    {
                        IconKind::Subtitles
                    } else if is_audio_preset(&task.request.preset) {
                        IconKind::Music
                    } else {
                        IconKind::Film
                    };
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(thumb_rect.center(), vec2(22.0, 22.0)),
                        fallback_icon,
                        palette.text_muted,
                    );
                }
                ui.painter().rect_stroke(
                    thumb_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, palette.border),
                    StrokeKind::Inside,
                );

                // 2. Konten tengah (judul, meta, progress bar)
                let actions_w = if is_completed {
                    108.0
                } else if is_terminal {
                    72.0
                } else {
                    38.0
                };
                let body_w = (ui.available_width() - actions_w - 12.0).max(120.0);

                ui.vertical(|ui| {
                    ui.set_width(body_w);
                    ui.spacing_mut().item_spacing.y = 5.0;

                    // Baris judul + titik warna platform
                    let title = task
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&task.request.url);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            4.0,
                            palette.platform_color(task.request.platform),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(title)
                                    .size(13.5)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(title);
                    });

                    // Baris tag format + detail status
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                        let preset_label = format_preset_label(&task.request.preset);
                        Frame::NONE
                            .fill(palette.surface_hover)
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(preset_label)
                                        .size(11.0)
                                        .strong()
                                        .color(palette.text_secondary),
                                );
                            });

                        let downloaded_text =
                            format_bytes(task.progress.as_ref().map(|p| p.downloaded_bytes));
                        let total_text =
                            format_bytes(task.progress.as_ref().and_then(|p| p.total_bytes));
                        let speed_text = format_speed(
                            task.progress.as_ref().and_then(|p| p.speed_bytes_per_sec),
                        );
                        let eta_text =
                            format_eta(task.progress.as_ref().and_then(|p| p.eta_seconds));

                        match task.status {
                            DownloadStatus::Completed => {
                                ui.label(
                                    RichText::new("Selesai diunduh")
                                        .size(12.0)
                                        .strong()
                                        .color(palette.success),
                                );
                                if let Some(size) = total_text.or(downloaded_text) {
                                    ui.label(
                                        RichText::new(format!("· {size}"))
                                            .size(12.0)
                                            .color(palette.text_muted),
                                    );
                                }
                            }
                            DownloadStatus::Failed => {
                                let err = task.error_message.as_deref().unwrap_or("Unduhan gagal");
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(err).size(12.0).color(palette.danger),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(err);
                            }
                            DownloadStatus::Cancelled => {
                                ui.label(
                                    RichText::new("Dibatalkan")
                                        .size(12.0)
                                        .color(palette.text_muted),
                                );
                            }
                            DownloadStatus::Queued => {
                                ui.label(
                                    RichText::new("Dalam antrean...")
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
                                    Some(pp) => format!("Memproses FFmpeg ({pp})..."),
                                    None => "Memproses FFmpeg...".to_string(),
                                };
                                ui.label(RichText::new(label).size(12.0).color(palette.accent));
                            }
                            DownloadStatus::Downloading => {
                                if is_connecting {
                                    ui.label(
                                        RichText::new("Menghubungkan paralel...")
                                            .size(12.0)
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
                                        let dl = downloaded_text.as_deref().unwrap_or("0 B");
                                        parts.push(format!("{dl} / {tot}"));
                                    }
                                    ui.label(
                                        RichText::new(parts.join(" · "))
                                            .size(12.0)
                                            .color(palette.text_muted),
                                    );
                                }
                            }
                        }
                    });

                    // Progress bar ramping 4px
                    let (track_rect, _) =
                        ui.allocate_exact_size(vec2(body_w, 5.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        track_rect,
                        CornerRadius::same(3),
                        palette.surface_hover,
                    );

                    let bar_color = if is_completed {
                        palette.success
                    } else if is_failed {
                        palette.danger
                    } else {
                        palette.accent
                    };

                    if is_indeterminate {
                        let t = (ui.ctx().input(|i| i.time) % 1.35) as f32 / 1.35;
                        let seg_w = track_rect.width() * 0.34;
                        let x0 = (track_rect.left() - seg_w) + t * (track_rect.width() + seg_w);
                        let fill_rect = Rect::from_min_max(
                            pos2(x0.max(track_rect.left()), track_rect.top()),
                            pos2((x0 + seg_w).min(track_rect.right()), track_rect.bottom()),
                        );
                        if fill_rect.width() > 0.5 {
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(3), bar_color);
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
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(3), bar_color);
                        }
                    }
                });

                // 3. Tombol aksi sisi kanan
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if is_completed {
                        if icon_button(
                            ui,
                            palette,
                            IconKind::Close,
                            32.0,
                            "Hapus dari daftar",
                            false,
                            true,
                            true,
                            false,
                        )
                        .clicked()
                        {
                            action = DownloadRowAction::Remove(task.id.clone());
                        }
                        if icon_button(
                            ui,
                            palette,
                            IconKind::FolderSolid,
                            32.0,
                            "Tampilkan di folder",
                            false,
                            false,
                            true,
                            false,
                        )
                        .clicked()
                        {
                            action = DownloadRowAction::RevealInFolder {
                                output_path: task.output_path.clone(),
                                fallback_dir: task.request.output_dir.clone(),
                            };
                        }
                        if let Some(out_path) = task.output_path.as_ref() {
                            if icon_button(
                                ui,
                                palette,
                                IconKind::Play,
                                32.0,
                                "Buka berkas",
                                false,
                                false,
                                true,
                                false,
                            )
                            .clicked()
                            {
                                action = DownloadRowAction::OpenFile(out_path.clone());
                            }
                        }
                    } else if is_terminal {
                        if icon_button(
                            ui,
                            palette,
                            IconKind::Close,
                            32.0,
                            "Hapus dari daftar",
                            false,
                            true,
                            true,
                            false,
                        )
                        .clicked()
                        {
                            action = DownloadRowAction::Remove(task.id.clone());
                        }
                        if icon_button(
                            ui,
                            palette,
                            IconKind::Refresh,
                            32.0,
                            "Coba unduh ulang",
                            false,
                            false,
                            true,
                            false,
                        )
                        .clicked()
                        {
                            action = DownloadRowAction::Retry(task.id.clone());
                        }
                    } else if icon_button(
                        ui,
                        palette,
                        IconKind::Close,
                        32.0,
                        "Batalkan unduhan",
                        false,
                        true,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = DownloadRowAction::Cancel(task.id.clone());
                    }
                });
            });
        });

    action
}
