//! Modal panduan 7 platform media sosial publik yang didukung Simpan beserta contoh tautan.

use egui::{vec2, Context, Id, Margin, RichText};
#[cfg(target_os = "android")]
use egui::{
    Align, Align2, Area, Color32, CornerRadius, Frame, Key, Layout, Order, Rect, Sense, Stroke,
};
#[cfg(not(target_os = "android"))]
use egui::{Modal, ScrollArea};

use crate::core::models::Platform;
#[cfg(target_os = "android")]
use crate::ui::android_ui::{android_safe_bottom, android_smooth_scroll_vertical};
#[cfg(not(target_os = "android"))]
use crate::ui::icons::{icon_button, secondary_button, IconKind};
#[cfg(target_os = "android")]
use crate::ui::icons::{paint_icon, IconKind};
use crate::ui::theme::SimpanPalette;
#[cfg(not(target_os = "android"))]
use crate::ui::theme::{modal_frame, subtle_box_frame};

/// Aksi hasil interaksi pada modal 7 Platform Didukung.
pub enum PlatformsAction {
    None,
    Close,
    TryExample(String),
}

struct PlatformDetail {
    platform: Platform,
    #[cfg_attr(target_os = "android", allow(dead_code))]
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

#[cfg(target_os = "android")]
fn android_platform_short_desc(platform: Platform) -> &'static str {
    match platform {
        Platform::TikTok => "Video & audio",
        Platform::YouTube => "Video, Shorts & playlist",
        Platform::Instagram => "Reels & carousel",
        Platform::Facebook => "Watch & Reels",
        Platform::X => "Video & GIF",
        Platform::Pinterest => "Pin video & GIF",
        Platform::Threads => "Video & multi-media",
    }
}

/// Merender Bottom Sheet daftar 7 platform didukung modern khusus Android.
#[cfg(target_os = "android")]
pub fn show_platforms_modal(ctx: &Context, palette: &SimpanPalette, open: bool) -> PlatformsAction {
    if !open {
        return PlatformsAction::None;
    }

    let mut action = PlatformsAction::None;
    let sheet_bg = Color32::from_rgb(0x13, 0x16, 0x1C);
    let sheet_rim = Color32::from_rgb(0x5E, 0x68, 0x7C);
    let group_bg = Color32::from_rgb(0x1C, 0x20, 0x29);
    let tonal_bg = Color32::from_rgb(0x25, 0x2A, 0x35);
    let tonal_pressed = Color32::from_rgb(0x32, 0x39, 0x48);
    let divider_col = Color32::from_rgb(0x2A, 0x30, 0x3D);
    let text_primary = Color32::from_rgb(0xF3, 0xF4, 0xF6);
    let text_secondary = Color32::from_rgb(0xA1, 0xAB, 0xB8);

    let screen = ctx.content_rect();
    let safe_bottom = android_safe_bottom(ctx);

    Area::new(Id::new("simpan_platforms_sheet_scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(155));
            if resp.clicked() {
                action = PlatformsAction::Close;
            }
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        action = PlatformsAction::Close;
    }

    let sheet_w = screen.width().clamp(300.0, 520.0);
    let inner_w = (sheet_w - 32.0).max(268.0);
    let sheet_corners = CornerRadius {
        nw: 26,
        ne: 26,
        sw: 0,
        se: 0,
    };

    Area::new(Id::new("simpan_platforms_sheet"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(sheet_bg)
                .stroke(Stroke::new(1.0_f32, sheet_rim))
                .corner_radius(sheet_corners)
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 10,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    let (hr, _) = ui.allocate_exact_size(vec2(inner_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_center_size(hr.center(), vec2(38.0, 4.0)),
                        CornerRadius::same(2),
                        Color32::from_rgb(0x52, 0x5A, 0x6C),
                    );
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Platform didukung")
                                .size(18.5)
                                .strong()
                                .color(text_primary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (hit, resp) =
                                ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                            if ui.is_rect_visible(hit) {
                                let fill = if resp.is_pointer_button_down_on() || resp.hovered() {
                                    tonal_pressed
                                } else {
                                    tonal_bg
                                };
                                ui.painter().circle_filled(hit.center(), 17.0, fill);
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(hit.center(), vec2(14.5, 14.5)),
                                    IconKind::Close,
                                    text_secondary,
                                );
                            }
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = PlatformsAction::Close;
                            }
                        });
                    });

                    ui.add_space(10.0);

                    let max_scroll_h = (screen.height() - safe_bottom - 180.0).clamp(220.0, 460.0);
                    android_smooth_scroll_vertical(
                        ui,
                        "simpan_android_platforms_scroll",
                        Some(max_scroll_h),
                        [false, true],
                        Some(sheet_bg),
                        |ui| {
                            Frame::NONE
                                .fill(group_bg)
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::symmetric(14, 4))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 28.0).max(200.0));
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for (idx, item) in PLATFORM_DETAILS.iter().enumerate() {
                                        ui.add_space(10.0);
                                        ui.horizontal(|ui| {
                                            ui.set_min_height(40.0);
                                            let left_w = (ui.available_width() - 78.0).max(140.0);
                                            ui.vertical(|ui| {
                                                ui.set_width(left_w);
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    let (dot_r, _) = ui.allocate_exact_size(
                                                        vec2(8.0, 14.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dot_r.center(),
                                                        4.0,
                                                        palette.platform_color(item.platform),
                                                    );
                                                    ui.label(
                                                        RichText::new(item.platform.display_name())
                                                            .size(14.5)
                                                            .strong()
                                                            .color(text_primary),
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(android_platform_short_desc(
                                                        item.platform,
                                                    ))
                                                    .size(12.5)
                                                    .color(text_secondary),
                                                );
                                            });

                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let btn = egui::Button::new(
                                                        RichText::new("Coba")
                                                            .size(13.0)
                                                            .color(text_primary),
                                                    )
                                                    .fill(tonal_bg)
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(14))
                                                    .min_size(vec2(62.0, 34.0));
                                                    if ui
                                                        .add(btn)
                                                        .on_hover_cursor(
                                                            egui::CursorIcon::PointingHand,
                                                        )
                                                        .clicked()
                                                    {
                                                        action = PlatformsAction::TryExample(
                                                            item.example.to_string(),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(10.0);
                                        if idx + 1 < PLATFORM_DETAILS.len() {
                                            let (div, _) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 1.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                div,
                                                CornerRadius::ZERO,
                                                divider_col,
                                            );
                                        }
                                    }
                                });
                        },
                    );

                    ui.add_space((safe_bottom + 14.0).max(20.0));
                });
        });

    action
}

/// Merender modal daftar 7 platform yang didukung (Desktop).
#[cfg(not(target_os = "android"))]
pub fn show_platforms_modal(ctx: &Context, palette: &SimpanPalette, open: bool) -> PlatformsAction {
    if !open {
        return PlatformsAction::None;
    }

    let mut action = PlatformsAction::None;

    let modal_resp = Modal::new(Id::new("simpan_platforms_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 24.0).clamp(296.0, 540.0);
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
