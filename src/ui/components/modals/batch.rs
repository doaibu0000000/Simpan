//! Modal Unduh Massal (Multi-URL) dengan validasi langsung, deduplikasi otomatis,
//! dukungan baris komentar `#`, dan pemilihan preset kualitas.

use egui::{ComboBox, Context, Id, Modal, RichText, ScrollArea, TextEdit};

use crate::core::models::DownloadQualityPreset;
use crate::core::platform::parse_batch_urls;
use crate::ui::components::modals::download_options::MultiPresetKey;
use crate::ui::icons::{icon_button, primary_action_button, secondary_button, IconKind};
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

/// Merender modal Unduh Massal (Multi-URL).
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

    let modal_resp = Modal::new(Id::unique("simpan_batch_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 48.0).clamp(360.0, 540.0);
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
