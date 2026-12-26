//! Modal Unduh Massal (Multi-URL) dengan validasi langsung, deduplikasi otomatis,
//! dukungan baris komentar `#`, dan pemilihan preset kualitas.

#[cfg(target_os = "android")]
use egui::{
    pos2, vec2, Align, Align2, Area, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin,
    Order, Rect, Sense, Stroke, StrokeKind,
};
#[cfg(not(target_os = "android"))]
use egui::{ComboBox, Modal};
use egui::{Context, Id, RichText, ScrollArea, TextEdit};

use crate::core::models::DownloadQualityPreset;
use crate::core::platform::parse_batch_urls;
#[cfg(target_os = "android")]
use crate::ui::android_ui::android_safe_bottom;
use crate::ui::components::modals::download_options::MultiPresetKey;
#[cfg(not(target_os = "android"))]
use crate::ui::icons::{icon_button, primary_action_button, secondary_button, IconKind};
#[cfg(target_os = "android")]
use crate::ui::icons::{paint_icon, IconKind};
#[cfg(not(target_os = "android"))]
use crate::ui::theme::modal_frame;
use crate::ui::theme::SimpanPalette;

/// Aksi hasil interaksi di modal Unduh Massal.
pub enum BatchAction {
    None,
    Close,
    Submit {
        raw_text: String,
        preset: DownloadQualityPreset,
    },
}

/// State modal Unduh Massal.
pub struct BatchModalState {
    pub open: bool,
    pub raw_text: String,
    pub preset: MultiPresetKey,
}

impl Default for BatchModalState {
    fn default() -> Self {
        Self {
            open: false,
            raw_text: String::new(),
            preset: MultiPresetKey::Best,
        }
    }
}

impl BatchModalState {
    pub fn open_with_text(&mut self, text: String) {
        self.raw_text = text;
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }
}

#[cfg(target_os = "android")]
const ANDROID_BATCH_PRESET_CHIPS: [(MultiPresetKey, &str); 6] = [
    (MultiPresetKey::Best, "Terbaik"),
    (MultiPresetKey::P1080, "1080p"),
    (MultiPresetKey::P720, "720p"),
    (MultiPresetKey::P480, "480p"),
    (MultiPresetKey::AudioMp3, "MP3"),
    (MultiPresetKey::AudioM4a, "M4A"),
];

/// Merender Bottom Sheet Unduh Massal modern khusus Android (tanpa dropdown jadul, chip kualitas 1-ketuk).
#[cfg(target_os = "android")]
pub fn show_batch_modal(
    ctx: &Context,
    _palette: &SimpanPalette,
    state: &mut BatchModalState,
) -> BatchAction {
    if !state.open {
        return BatchAction::None;
    }

    let mut action = BatchAction::None;
    let report = parse_batch_urls(&state.raw_text);

    let sheet_bg = Color32::from_rgb(0x13, 0x16, 0x1C);
    let sheet_rim = Color32::from_rgb(0x5E, 0x68, 0x7C);
    let card_bg = Color32::from_rgb(0x1C, 0x20, 0x29);
    let tonal_bg = Color32::from_rgb(0x25, 0x2A, 0x35);
    let tonal_pressed = Color32::from_rgb(0x32, 0x39, 0x48);
    let border_interactive = Color32::from_rgb(0x64, 0x6E, 0x82);
    let chip_active_bg = Color32::from_rgb(0x22, 0x25, 0x3E);
    let chip_active_border = Color32::from_rgb(0x7C, 0x66, 0xFF);
    let text_primary = Color32::from_rgb(0xF3, 0xF4, 0xF6);
    let text_secondary = Color32::from_rgb(0xA1, 0xAB, 0xB8);
    let accent = Color32::from_rgb(0x00, 0xC1, 0xCD);
    let accent_active = Color32::from_rgb(0x00, 0xA5, 0xB0);
    let accent_fg = Color32::from_rgb(0x06, 0x13, 0x17);

    let screen = ctx.content_rect();
    let safe_bottom = android_safe_bottom(ctx);

    Area::new(Id::new("simpan_batch_sheet_scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(155));
            if resp.clicked() {
                action = BatchAction::Close;
            }
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        action = BatchAction::Close;
    }

    let sheet_w = screen.width().clamp(300.0, 520.0);
    let inner_w = (sheet_w - 32.0).max(268.0);
    let sheet_corners = CornerRadius {
        nw: 26,
        ne: 26,
        sw: 0,
        se: 0,
    };

    Area::new(Id::new("simpan_batch_sheet"))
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
                            RichText::new("Unduh massal")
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
                                action = BatchAction::Close;
                            }
                        });
                    });

                    ui.add_space(10.0);

                    let input_max_h = (screen.height() - safe_bottom - 340.0).clamp(110.0, 175.0);
                    Frame::NONE
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0_f32, border_interactive))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width((inner_w - 28.0).max(200.0));
                            ScrollArea::vertical()
                                .max_height(input_max_h)
                                .show(ui, |ui| {
                                    ui.add(
                                        TextEdit::multiline(&mut state.raw_text)
                                            .font(FontId::proportional(14.5))
                                            .text_color(text_primary)
                                            .frame(false)
                                            .desired_rows(5)
                                            .desired_width(ui.available_width())
                                            .hint_text(
                                                RichText::new("Tempel satu tautan per baris...")
                                                    .size(14.0)
                                                    .color(text_secondary),
                                            ),
                                    );
                                });
                        });

                    ui.add_space(8.0);
                    let mut summary = format!("{} tautan valid", report.valid.len());
                    if report.duplicate_count > 0 {
                        summary.push_str(&format!(" · {} duplikat", report.duplicate_count));
                    }
                    if !report.invalid.is_empty() {
                        summary.push_str(&format!(" · {} tidak valid", report.invalid.len()));
                    }
                    let summary_color = if !report.invalid.is_empty() {
                        Color32::from_rgb(0xFB, 0xBF, 0x24)
                    } else if !report.valid.is_empty() {
                        Color32::from_rgb(0x4A, 0xDE, 0x80)
                    } else {
                        text_secondary
                    };
                    ui.label(RichText::new(summary).size(12.5).color(summary_color));

                    ui.add_space(14.0);
                    ui.label(RichText::new("Kualitas").size(13.5).color(text_secondary));
                    ui.add_space(8.0);

                    ScrollArea::horizontal()
                        .id_salt("batch_preset_chips_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for &(preset_key, lbl) in &ANDROID_BATCH_PRESET_CHIPS {
                                    let active = state.preset == preset_key;
                                    let galley = ui.painter().layout_no_wrap(
                                        lbl.to_string(),
                                        FontId::proportional(13.5),
                                        text_primary,
                                    );
                                    let w = (galley.size().x + 26.0).max(58.0);
                                    let (hit, resp) =
                                        ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
                                    if ui.is_rect_visible(hit) {
                                        let pill =
                                            Rect::from_center_size(hit.center(), vec2(w, 36.0));
                                        let fill = if active {
                                            chip_active_bg
                                        } else if resp.is_pointer_button_down_on() {
                                            tonal_pressed
                                        } else {
                                            card_bg
                                        };
                                        let stroke = if active {
                                            Stroke::new(1.3_f32, chip_active_border)
                                        } else {
                                            Stroke::NONE
                                        };
                                        ui.painter().rect(
                                            pill,
                                            CornerRadius::same(12),
                                            fill,
                                            stroke,
                                            StrokeKind::Inside,
                                        );
                                        let tp = pos2(
                                            pill.center().x - galley.size().x * 0.5,
                                            pill.center().y - galley.size().y * 0.5,
                                        );
                                        ui.painter().galley(tp, galley.clone(), text_primary);
                                        if active {
                                            ui.painter().galley(
                                                pos2(tp.x + 0.35, tp.y),
                                                galley,
                                                text_primary,
                                            );
                                        }
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        state.preset = preset_key;
                                    }
                                }
                            });
                        });

                    ui.add_space(16.0);

                    let half_w = ((inner_w - 10.0) * 0.5).max(110.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let cancel_btn = egui::Button::new(
                            RichText::new("Batal").size(14.5).color(text_primary),
                        )
                        .fill(tonal_bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(22))
                        .min_size(vec2(half_w, 46.0));
                        if ui
                            .add(cancel_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            action = BatchAction::Close;
                        }

                        let count = report.valid.len();
                        let enabled = count > 0;
                        let lbl = if enabled {
                            format!("Unduh ({count})")
                        } else {
                            "Unduh".to_string()
                        };
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(half_w, 46.0),
                            if enabled {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        if ui.is_rect_visible(rect) {
                            let fill = if !enabled {
                                tonal_bg
                            } else if resp.is_pointer_button_down_on() {
                                accent_active
                            } else {
                                accent
                            };
                            let fg = if enabled { accent_fg } else { text_secondary };
                            ui.painter().rect_filled(rect, CornerRadius::same(23), fill);
                            let galley = ui.painter().layout_no_wrap(
                                lbl.clone(),
                                FontId::proportional(14.5),
                                fg,
                            );
                            let tp = pos2(
                                rect.center().x - galley.size().x * 0.5,
                                rect.center().y - galley.size().y * 0.5,
                            );
                            ui.painter().galley(tp, galley.clone(), fg);
                            if enabled {
                                ui.painter().galley(pos2(tp.x + 0.35, tp.y), galley, fg);
                            }
                        }
                        if enabled
                            && resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        {
                            action = BatchAction::Submit {
                                raw_text: state.raw_text.clone(),
                                preset: state.preset.to_preset(),
                            };
                        }
                    });

                    ui.add_space((safe_bottom + 14.0).max(20.0));
                });
        });

    action
}

/// Merender modal Unduh Massal (Multi-URL) untuk Desktop.
#[cfg(not(target_os = "android"))]
pub fn show_batch_modal(
    ctx: &Context,
    palette: &SimpanPalette,
    state: &mut BatchModalState,
) -> BatchAction {
    if !state.open {
        return BatchAction::None;
    }

    let mut action = BatchAction::None;
    let report = parse_batch_urls(&state.raw_text);

    let modal_resp = Modal::new(Id::new("simpan_batch_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 24.0).clamp(296.0, 540.0);
            ui.set_width(max_w);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Unduh Massal (Multi-Tautan)")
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
                        action = BatchAction::Close;
                    }
                });
            });

            ui.add_space(10.0);

            ui.label(
                RichText::new("Tempel satu tautan video publik per baris (baris diawali # diabaikan):")
                    .size(12.5)
                    .color(palette.text_secondary),
            );
            ui.add_space(4.0);

            ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut state.raw_text)
                            .code_editor()
                            .desired_rows(7)
                            .desired_width(ui.available_width())
                            .hint_text(
                                "https://www.youtube.com/watch?v=...\nhttps://www.tiktok.com/@pengguna/video/...\nhttps://www.instagram.com/reel/...",
                            ),
                    );
                });

            ui.add_space(6.0);

            // Ringkasan status parsing live
            let mut summary = format!("{} valid", report.valid.len());
            if report.duplicate_count > 0 {
                summary.push_str(&format!(" · {} duplikat dilewati", report.duplicate_count));
            }
            if !report.invalid.is_empty() {
                summary.push_str(&format!(" · {} tidak didukung", report.invalid.len()));
            }
            let summary_color = if !report.invalid.is_empty() {
                palette.warning
            } else if !report.valid.is_empty() {
                palette.success
            } else {
                palette.text_muted
            };
            ui.label(RichText::new(summary).size(12.0).color(summary_color));

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Preset kualitas:")
                        .size(13.0)
                        .color(palette.text_secondary),
                );
                ComboBox::from_id_salt("batch_modal_preset")
                    .selected_text(state.preset.label())
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        for opt in MultiPresetKey::ALL {
                            ui.selectable_value(&mut state.preset, opt, opt.label());
                        }
                    });
            });

            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let count = report.valid.len();
                    if primary_action_button(
                        ui,
                        palette,
                        IconKind::DownloadTray,
                        &format!("Unduh {count} tautan"),
                        142.0,
                        34.0,
                        count > 0,
                        None,
                    )
                    .clicked()
                    {
                        action = BatchAction::Submit {
                            raw_text: state.raw_text.clone(),
                            preset: state.preset.to_preset(),
                        };
                    }
                    if secondary_button(ui, palette, "Batal", true).clicked() {
                        action = BatchAction::Close;
                    }
                });
            });
        });

    if modal_resp.should_close() && matches!(action, BatchAction::None) {
        action = BatchAction::Close;
    }

    action
}
