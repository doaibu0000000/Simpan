//! Baris pil status ringkas di bawah toolbar utama (tinggi kapsul presisi 30 px
//! persis `MainPage.xbf` Video+Downloader: `Padding=12,6,12,6`, `CornerRadius=14`):
//! deteksi platform live, info 7 platform, batas kecepatan, peringatan dependensi, dan clipboard.

use egui::{vec2, RichText, Ui};

use crate::core::engine::auto_install::AutoInstallProgress;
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
    AutoInstallDeps,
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
    pub playlist_preview_count: Option<usize>,
    pub rate_limit: Option<&'a str>,
    pub missing_deps: &'a [String],
    pub auto_install_status: Option<&'a AutoInstallProgress>,
    pub yt_dlp_status: Option<&'a YtDlpUpdateStatus>,
    pub is_updating_ytdlp: bool,
    pub clipboard_suggestion: Option<&'a ParsedPlatformUrl>,
}

/// Merender kapsul pil presisi 30 px (`16 px` baris 12pt rata tengah + `6+6 px` padding + `1+1 px` border)
/// persis `MainPage.xbf` Video+Downloader, tanpa terpengaruh tinggi minimum global `interact_size.y`.
fn show_capsule_pill(
    ui: &mut Ui,
    palette: &SimpanPalette,
    is_warning: bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    pill_frame(palette, is_warning).show(ui, |ui| {
        ui.spacing_mut().interact_size.y = 16.0;
        ui.set_min_height(16.0);
        ui.set_max_height(16.0);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            add_contents(ui);
        });
    });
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
        ui.spacing_mut().interact_size.y = 30.0;

        // 1. Pil deteksi tautan live ATAU pil default "Gratis & lokal: 7 platform"
        if let Some(parsed) = props.live_detected {
            show_capsule_pill(ui, palette, false, |ui| {
                let (dot_rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    dot_rect.center(),
                    3.8,
                    palette.platform_color(parsed.platform),
                );
                ui.label(
                    RichText::new(parsed.platform.display_name())
                        .size(12.0)
                        .strong()
                        .color(palette.text_primary),
                );
                let is_playlist = parsed.kind_hint == MediaKind::Playlist;
                match props.prefetch_state {
                    PrefetchBadgeState::Ready => {
                        let ready_text = if is_playlist {
                            match props.playlist_preview_count {
                                Some(n) => format!("· Playlist ({n} video) · Siap instan"),
                                None => "· Playlist · Siap instan".to_string(),
                            }
                        } else {
                            "· Siap instan".to_string()
                        };
                        ui.label(
                            RichText::new(ready_text)
                                .size(12.0)
                                .strong()
                                .color(palette.accent),
                        );
                    }
                    PrefetchBadgeState::Loading => {
                        let loading_text = if is_playlist {
                            "· Playlist · Menyiapkan daftar..."
                        } else {
                            "· Menyiapkan cepat..."
                        };
                        ui.label(
                            RichText::new(loading_text)
                                .size(12.0)
                                .color(palette.text_secondary),
                        );
                    }
                    PrefetchBadgeState::Idle => {
                        let kind_label = if is_playlist {
                            "Playlist (semua video)"
                        } else if parsed.kind_hint == MediaKind::Carousel {
                            "Carousel"
                        } else if parsed.is_short_link {
                            "Video tunggal"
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
        } else {
            show_capsule_pill(ui, palette, false, |ui| {
                // Spasi internal presisi MainPage.xbf: ikon(12) + 8 px + label + 4 px + angka + 10 px + tautan
                ui.spacing_mut().item_spacing.x = 0.0;
                let (icon_rect, _) = ui.allocate_exact_size(vec2(12.0, 14.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(icon_rect.center(), vec2(12.0, 12.0)),
                    IconKind::DownloadTray,
                    palette.accent,
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Gratis & lokal:")
                        .size(12.0)
                        .color(palette.text_secondary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("7 platform")
                        .size(12.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(10.0);
                if accent_link_button(ui, palette, "Lihat daftar").clicked() {
                    action = StatusPillAction::OpenPlatforms;
                }
            });
        }

        // 2. Pil batas kecepatan aktif
        if let Some(limit) = props.rate_limit {
            show_capsule_pill(ui, palette, false, |ui| {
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
        }

        // 3. Pil pemasangan otomatis atau peringatan dependensi hilang (yt-dlp / ffmpeg)
        if let Some(progress) = props.auto_install_status {
            show_capsule_pill(ui, palette, false, |ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(icon_rect.center(), vec2(12.5, 12.5)),
                    IconKind::DownloadTray,
                    palette.accent,
                );
                let label = match progress.percent {
                    Some(pct) => format!("{} ({pct}%)", progress.stage_label),
                    None => progress.stage_label.clone(),
                };
                ui.label(
                    RichText::new(label)
                        .size(12.0)
                        .strong()
                        .color(palette.accent),
                );
            });
        } else if !props.missing_deps.is_empty() {
            show_capsule_pill(ui, palette, true, |ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(icon_rect.center(), vec2(12.5, 12.5)),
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
                if accent_link_button(ui, palette, "Pasang otomatis").clicked() {
                    action = StatusPillAction::AutoInstallDeps;
                }
                if accent_link_button(ui, palette, "Panduan").clicked() {
                    action = StatusPillAction::OpenInstallGuide;
                }
            });
        } else if let Some(yt_status) = props.yt_dlp_status {
            // 4. Pil peringatan jika versi yt-dlp sudah usang
            if yt_status.is_outdated {
                show_capsule_pill(ui, palette, true, |ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(13.0, 14.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(icon_rect.center(), vec2(12.5, 12.5)),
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
                    if !props.is_updating_ytdlp && accent_link_button(ui, palette, label).clicked()
                    {
                        action = StatusPillAction::UpdateYtDlp;
                    }
                });
            }
        }

        // 5. Pil saran tautan dari Clipboard Watcher (opt-in)
        if let Some(clip) = props.clipboard_suggestion {
            show_capsule_pill(ui, palette, false, |ui| {
                let (dot_rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    dot_rect.center(),
                    3.8,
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
                    16.0,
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
        }
    });

    action
}
