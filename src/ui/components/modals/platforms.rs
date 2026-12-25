//! Modal panduan 7 platform media sosial publik yang didukung Simpan beserta contoh tautan.

use egui::{vec2, Context, Id, Margin, Modal, RichText, ScrollArea};

use crate::core::models::Platform;
use crate::ui::icons::{icon_button, secondary_button, IconKind};
use crate::ui::theme::{modal_frame, subtle_box_frame, SimpanPalette};

/// Aksi hasil interaksi pada modal 7 Platform Didukung.
pub enum PlatformsAction {
    None,
    Close,
    TryExample(String),
}

struct PlatformDetail {
    platform: Platform,
    summary: &'static str,
    example: &'static str,
}

const PLATFORM_DETAILS: [PlatformDetail; 7] = [
    PlatformDetail {
        platform: Platform::TikTok,
        summary: "Video vertikal 9:16 (MP4 H.264), Sound MP3/M4A, tautan pendek vm/vt",
        example: "https://www.tiktok.com/@creator/video/7345678901234567890",
    },
    PlatformDetail {
        platform: Platform::YouTube,
        summary: "Video hingga 4K, Shorts, Audio MP3/M4A, Subtitle .SRT/Embed, Playlist",
        example: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    },
    PlatformDetail {
        platform: Platform::Instagram,
        summary: "Reels HD & pemilih multi-klip Carousel (/p/, /reel/, /share/)",
        example: "https://www.instagram.com/reel/Cx9AbC12345/",
    },
    PlatformDetail {
        platform: Platform::Facebook,
        summary: "Watch, Reels, klip halaman publik, dan tautan fb.watch",
        example: "https://www.facebook.com/reel/987654321098765",
    },
    PlatformDetail {
        platform: Platform::X,
        summary: "Video publik & GIF animasi (x.com / twitter.com)",
        example: "https://x.com/rustlang/status/1890123456789012345",
    },
    PlatformDetail {
        platform: Platform::Pinterest,
        summary: "Video Pin publik, GIF animasi, domain regional & tautan pin.it",
        example: "https://www.pinterest.com/pin/1234567890123456/",
    },
    PlatformDetail {
        platform: Platform::Threads,
        summary: "Video tunggal & postingan multi-media (threads.com / threads.net)",
        example: "https://www.threads.com/@simpan/post/CuX_uyAB012",
    },
];

/// Merender modal daftar 7 platform yang didukung.
pub fn show_platforms_modal(ctx: &Context, palette: &SimpanPalette, open: bool) -> PlatformsAction {
    if !open {
        return PlatformsAction::None;
    }

    let mut action = PlatformsAction::None;

    let modal_resp = Modal::new(Id::unique("simpan_platforms_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 48.0).clamp(360.0, 540.0);
            ui.set_width(max_w);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("7 Platform yang Didukung")
                        .size(16.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        palette,
                        IconKind::Close,
                        28.0,
                        "Tutup (Esc)",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = PlatformsAction::Close;
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Simpan mendukung video & audio publik (non-DRM) secara 100% lokal memakai Full Rust, egui, dan yt-dlp — gratis tanpa akun, tanpa batasan harian, dan tanpa telemetri.",
                )
                .size(12.5)
                .color(palette.text_muted),
            );
            ui.add_space(10.0);

            ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    for item in &PLATFORM_DETAILS {
                        subtle_box_frame(palette)
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let left_w = (ui.available_width() - 108.0).max(160.0);
                                    ui.vertical(|ui| {
                                        ui.set_width(left_w);
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (dot_r, _) = ui.allocate_exact_size(
                                                vec2(8.0, 14.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_r.center(),
                                                4.0,
                                                palette.platform_color(item.platform),
                                            );
                                            ui.label(
                                                RichText::new(item.platform.display_name())
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.text_primary),
                                            );
                                        });
                                        ui.label(
                                            RichText::new(item.summary)
                                                .size(12.0)
                                                .color(palette.text_muted),
                                        );
                                    });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if secondary_button(ui, palette, "Coba contoh", true)
                                                .clicked()
                                            {
                                                action = PlatformsAction::TryExample(
                                                    item.example.to_string(),
                                                );
                                            }
                                        },
                                    );
                                });
                            });
                    }
                });
        });

    if modal_resp.should_close() && matches!(action, PlatformsAction::None) {
        action = PlatformsAction::Close;
    }

    action
}
