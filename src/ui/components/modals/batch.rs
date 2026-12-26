//! Modal Unduh Massal (Multi-URL) dengan validasi langsung, deduplikasi otomatis,
//! dukungan baris komentar `#`, dan pemilihan preset kualitas.

#[cfg(target_os = "android")]
use egui::{vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, Sense, Stroke};
use egui::{ComboBox, Context, Id, Modal, RichText, ScrollArea, TextEdit};

use crate::core::models::DownloadQualityPreset;
use crate::core::platform::parse_batch_urls;
use crate::ui::components::modals::download_options::MultiPresetKey;
#[cfg(not(target_os = "android"))]
use crate::ui::icons::{icon_button, primary_action_button, secondary_button, IconKind};
#[cfg(target_os = "android")]
use crate::ui::icons::{paint_icon, IconKind};
use crate::ui::theme::{modal_frame, SimpanPalette};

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

/// Merender modal Unduh Massal (versi ringkas gelap untuk Android).
#[cfg(target_os = "android")]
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

    let text_primary = Color32::from_rgb(0xF3, 0xF1, 0xEC);
    let text_secondary = Color32::from_rgb(0xAE, 0xB6, 0xBE);
    let accent = Color32::from_rgb(0x00, 0xC1, 0xCD);
    let accent_active = Color32::from_rgb(0x00, 0xA5, 0xB0);
    let accent_fg = Color32::from_rgb(0x07, 0x15, 0x18);
    let control_bg = Color32::from_rgb(0x24, 0x28, 0x32);
    let control_pressed = Color32::from_rgb(0x34, 0x3A, 0x48);
    let control_border = Color32::from_rgb(0x5E, 0x65, 0x73);

    let modal_resp = Modal::new(Id::new("simpan_batch_modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 68.0).clamp(260.0, 404.0);
            ui.set_width(max_w);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Unduh massal")
                        .size(17.0)
                        .strong()
                        .color(text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (hit, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                    if ui.is_rect_visible(hit) {
                        let fill = if resp.is_pointer_button_down_on() || resp.hovered() {
                            control_pressed
                        } else {
                            control_bg
                        };
                        ui.painter().circle_filled(hit.center(), 17.0, fill);
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(hit.center(), vec2(15.0, 15.0)),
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

            ui.add_space(6.0);
            ui.label(
                RichText::new("Satu tautan per baris")
                    .size(13.0)
                    .color(text_secondary),
            );
            ui.add_space(6.0);

            ScrollArea::vertical().max_height(168.0).show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut state.raw_text)
                        .font(FontId::proportional(14.0))
                        .desired_rows(6)
                        .desired_width(ui.available_width())
                        .hint_text("https://youtu.be/...\nhttps://www.tiktok.com/..."),
                );
            });

            ui.add_space(6.0);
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

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_min_height(40.0);
                ui.label(RichText::new("Kualitas").size(14.0).color(text_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ComboBox::from_id_salt("batch_modal_preset")
                        .selected_text(state.preset.label())
                        .width(190.0_f32.min((ui.available_width() - 8.0).max(140.0)))
                        .show_ui(ui, |ui| {
                            for opt in MultiPresetKey::ALL {
                                ui.selectable_value(&mut state.preset, opt, opt.label());
                            }
                        });
                });
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let count = report.valid.len();
                    let enabled = count > 0;
                    let lbl = if enabled {
                        format!("Unduh ({count})")
                    } else {
                        "Unduh".to_string()
                    };
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(if enabled { 112.0 } else { 92.0 }, 40.0),
                        if enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    if ui.is_rect_visible(rect) {
                        let fill = if !enabled {
                            control_bg
                        } else if resp.is_pointer_button_down_on() {
                            accent_active
                        } else {
                            accent
                        };
                        let fg = if enabled { accent_fg } else { text_secondary };
                        ui.painter().rect_filled(rect, CornerRadius::same(14), fill);
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            &lbl,
                            FontId::proportional(14.0),
                            fg,
                        );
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

                    let cancel_btn =
                        egui::Button::new(RichText::new("Batal").size(13.5).color(text_primary))
                            .fill(control_bg)
                            .stroke(Stroke::new(1.0_f32, control_border))
                            .corner_radius(CornerRadius::same(14))
                            .min_size(vec2(76.0, 40.0));
                    if ui
                        .add(cancel_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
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
