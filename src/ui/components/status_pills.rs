//! Baris pil status ringkas di bawah toolbar utama:
//! deteksi platform live, info 7 platform, batas kecepatan, peringatan dependensi, dan clipboard.

use egui::{vec2, RichText, Ui};

use crate::core::engine::updater::YtDlpUpdateStatus;
use crate::core::models::MediaKind;
use crate::core::platform::ParsedPlatformUrl;
use crate::ui::icons::{accent_link_button, icon_button, paint_icon, IconKind};
use crate::ui::theme::{pill_frame, SimpanPalette};

/// Aksi yang dipicu pengguna dari baris pil status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusPillAction {
    None,
    OpenPlatforms,
    RemoveSpeedLimit,
    OpenInstallGuide,
    UpdateYtDlp,
    AcceptClipboard(String),
    DismissClipboard,
}

/// Status speculative prefetch metadata untuk tautan yang sedang ditempel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrefetchBadgeState {
    #[default]
    Idle,
    Loading,
    Ready,
}

/// Data tampilan untuk baris pil status.
pub struct StatusPillsProps<'a> {
    pub live_detected: Option<&'a ParsedPlatformUrl>,
    pub prefetch_state: PrefetchBadgeState,
    pub rate_limit: Option<&'a str>,
    pub missing_deps: &'a [String],
    pub yt_dlp_status: Option<&'a YtDlpUpdateStatus>,
    pub is_updating_ytdlp: bool,
    pub clipboard_suggestion: Option<&'a ParsedPlatformUrl>,
}

/// Merender baris pil status ringkas.
pub fn show_status_pills(
    ui: &mut Ui,
    palette: &SimpanPalette,
    props: StatusPillsProps<'_>,
) -> StatusPillAction {
    let mut action = StatusPillAction::None;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

        // 1. Pil deteksi tautan live ATAU pil default "Gratis & lokal: 7 platform"
        if let Some(parsed) = props.live_detected {
            pill_frame(palette, false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dot_rect, _) =
                        ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        4.0,
                        palette.platform_color(parsed.platform),
                    );
                    ui.label(
                        RichText::new(parsed.platform.display_name())
                            .size(12.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                    match props.prefetch_state {
                        PrefetchBadgeState::Ready => {
                            ui.label(
                                RichText::new("· Siap instan")
                                    .size(12.0)
                                    .strong()
                                    .color(palette.accent),
                            );
                        }
                        PrefetchBadgeState::Loading => {
                            ui.label(
                                RichText::new("· Menyiapkan cepat...")
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            );
                        }
                        PrefetchBadgeState::Idle => {
                            let kind_label = if parsed.kind_hint == MediaKind::Playlist {
                                "Playlist"
                            } else if parsed.kind_hint == MediaKind::Carousel {
                                "Carousel"
                            } else if parsed.is_short_link {
                                "Tautan pendek"
                            } else {
                                "Video publik"
                            };
                            ui.label(
                                RichText::new(format!("· {kind_label}"))
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            );
                        }
                    }
                });
            });
        } else {
            pill_frame(palette, false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(icon_rect.center(), vec2(13.0, 13.0)),
                        IconKind::DownloadTray,
                        palette.accent,
                    );
                    ui.label(
                        RichText::new("Gratis & lokal:")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.label(
                        RichText::new("7 platform")
                            .size(12.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                    if accent_link_button(ui, palette, "Lihat daftar").clicked() {
                        action = StatusPillAction::OpenPlatforms;
                    }
                });
            });
        }

        // 2. Pil batas kecepatan aktif
        if let Some(limit) = props.rate_limit {
            pill_frame(palette, false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(format!("Batas {limit}/dtk"))
                            .size(12.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                    if accent_link_button(ui, palette, "Hapus batas").clicked() {
                        action = StatusPillAction::RemoveSpeedLimit;
                    }
                });
            });
        }

        // 3. Pil peringatan dependensi hilang (yt-dlp / ffmpeg)
        if !props.missing_deps.is_empty() {
            pill_frame(palette, true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(icon_rect.center(), vec2(13.0, 13.0)),
                        IconKind::AlertTriangle,
                        palette.warning,
                    );
                    ui.label(
                        RichText::new(format!(
                            "Belum terpasang: {}",
                            props.missing_deps.join(" & ")
                        ))
                        .size(12.0)
                        .color(palette.text_secondary),
                    );
                    if accent_link_button(ui, palette, "Panduan pasang").clicked() {
                        action = StatusPillAction::OpenInstallGuide;
                    }
                });
            });
        } else if let Some(yt_status) = props.yt_dlp_status {
            // 4. Pil peringatan jika versi yt-dlp sudah usang
            if yt_status.is_outdated {
                pill_frame(palette, true).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                        paint_icon(
                            ui.painter(),
                            egui::Rect::from_center_size(icon_rect.center(), vec2(13.0, 13.0)),
                            IconKind::AlertTriangle,
                            palette.warning,
                        );
                        ui.label(
                            RichText::new("yt-dlp sudah usang")
                                .size(12.0)
                                .color(palette.text_secondary),
                        );
                        let label = if props.is_updating_ytdlp {
                            "Memperbarui..."
                        } else {
                            "Perbarui sekarang"
                        };
                        if !props.is_updating_ytdlp
                            && accent_link_button(ui, palette, label).clicked()
                        {
                            action = StatusPillAction::UpdateYtDlp;
                        }
                    });
                });
            }
        }

        // 5. Pil saran tautan dari Clipboard Watcher (opt-in)
        if let Some(clip) = props.clipboard_suggestion {
            pill_frame(palette, false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dot_rect, _) =
                        ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        4.0,
                        palette.platform_color(clip.platform),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Tautan {} di clipboard",
                            clip.platform.display_name()
                        ))
                        .size(12.0)
                        .color(palette.text_secondary),
                    );
                    if accent_link_button(ui, palette, "Unduh").clicked() {
                        action = StatusPillAction::AcceptClipboard(clip.normalized_url.clone());
                    }
                    if icon_button(
                        ui,
                        palette,
                        IconKind::Close,
                        18.0,
                        "Abaikan saran clipboard",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = StatusPillAction::DismissClipboard;
                    }
                });
            });
        }
    });

    action
}
