//! Modal Riwayat Unduhan dengan pencarian instan, filter 7 platform, buka folder,
//! unduh ulang satu klik, dan konfirmasi hapus semua dua langkah.

use egui::{
    vec2, Context, CornerRadius, Frame, Id, Margin, Modal, RichText, ScrollArea, Stroke, TextEdit,
};

use crate::core::formatters::{format_bytes, format_relative_timestamp, now_epoch_ms};
use crate::core::models::Platform;
use crate::core::storage::history::{HistoryEntry, HistoryQueryResult};
use crate::ui::icons::{icon_button, paint_icon, secondary_button, IconKind};
use crate::ui::theme::{modal_frame, subtle_box_frame, SimpanPalette};

/// Aksi yang dipicu dari modal Riwayat Unduhan.
pub enum HistoryAction {
    None,
    Close,
    SelectUrl(String),
    RevealEntry(HistoryEntry),
    DeleteEntry(String),
    ClearAll,
}

/// State modal Riwayat Unduhan.
#[derive(Default)]
pub struct HistoryModalState {
    pub open: bool,
    pub search_query: String,
    pub platform_filter: Option<Platform>,
    pub confirm_clear: bool,
}

impl HistoryModalState {
    pub fn open(&mut self) {
        self.open = true;
        self.confirm_clear = false;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.search_query.clear();
        self.platform_filter = None;
        self.confirm_clear = false;
    }
}

/// Merender modal Riwayat Unduhan.
pub fn show_history_modal(
    ctx: &Context,
    palette: &SimpanPalette,
    state: &mut HistoryModalState,
    data: &HistoryQueryResult,
) -> HistoryAction {
    if !state.open {
        return HistoryAction::None;
    }

    let mut action = HistoryAction::None;
    let now_ms = now_epoch_ms();

    let modal_resp = Modal::new(Id::unique("simpan_history_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 48.0).clamp(360.0, 560.0);
            ui.set_width(max_w);

            // Header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Riwayat Unduhan ({})", data.total_count))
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
                        action = HistoryAction::Close;
                    }

                    if data.total_count > 0 {
                        if state.confirm_clear {
                            if secondary_button(ui, palette, "Batal", true).clicked() {
                                state.confirm_clear = false;
                            }
                            let confirm_btn = egui::Button::new(
                                RichText::new("Ya, hapus semua")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.danger),
                            )
                            .fill(palette.danger_soft)
                            .stroke(Stroke::new(1.0, palette.danger))
                            .corner_radius(CornerRadius::same(8))
                            .min_size(vec2(0.0, 30.0));
                            if ui
                                .add(confirm_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                state.confirm_clear = false;
                                action = HistoryAction::ClearAll;
                            }
                        } else if secondary_button(ui, palette, "Hapus semua", true).clicked() {
                            state.confirm_clear = true;
                        }
                    }
                });
            });

            if data.total_count > 0 {
                ui.add_space(10.0);

                // Baris pencarian
                Frame::NONE
                    .fill(palette.surface_subtle)
                    .stroke(Stroke::new(1.0, palette.border_input))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                            paint_icon(ui.painter(), r, IconKind::Search, palette.text_muted);
                            ui.add(
                                TextEdit::singleline(&mut state.search_query)
                                    .hint_text("Cari judul, tautan, atau kreator...")
                                    .frame(Frame::NONE)
                                    .desired_width(ui.available_width()),
                            );
                        });
                    });

                ui.add_space(8.0);

                // Chip filter 7 platform
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let all_active = state.platform_filter.is_none();
                    if filter_chip(
                        ui,
                        palette,
                        &format!("Semua ({})", data.total_count),
                        all_active,
                        None,
                    )
                    .clicked()
                    {
                        state.platform_filter = None;
                    }

                    for platform in Platform::ALL {
                        let count = data.platform_counts.get(&platform).copied().unwrap_or(0);
                        if count == 0 && state.platform_filter != Some(platform) {
                            continue;
                        }
                        let active = state.platform_filter == Some(platform);
                        if filter_chip(
                            ui,
                            palette,
                            &format!("{} ({count})", platform.display_name()),
                            active,
                            Some(palette.platform_color(platform)),
                        )
                        .clicked()
                        {
                            state.platform_filter = if active { None } else { Some(platform) };
                        }
                    }
                });
            }

            ui.add_space(10.0);

            // Daftar entri riwayat
            if data.entries.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new(if data.total_count == 0 {
                            "Riwayat unduhan masih kosong."
                        } else {
                            "Tidak ada entri riwayat yang cocok dengan pencarian."
                        })
                        .size(13.5)
                        .color(palette.text_muted),
                    );
                    ui.add_space(28.0);
                });
            } else {
                ScrollArea::vertical()
                    .max_height(340.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        for entry in &data.entries {
                            subtle_box_frame(palette)
                                .inner_margin(Margin::symmetric(11, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let main_w = (ui.available_width() - 74.0).max(160.0);
                                        let main_resp = ui
                                            .allocate_ui_with_layout(
                                                vec2(main_w, 38.0),
                                                egui::Layout::top_down(egui::Align::LEFT),
                                                |ui| {
                                                    ui.spacing_mut().item_spacing.y = 3.0;
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&entry.title)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.text_primary),
                                                        )
                                                        .truncate(),
                                                    );
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        let (dot_r, _) = ui.allocate_exact_size(
                                                            vec2(7.0, 12.0),
                                                            egui::Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            dot_r.center(),
                                                            3.5,
                                                            palette.platform_color(entry.platform),
                                                        );
                                                        let size_str =
                                                            format_bytes(entry.filesize_bytes)
                                                                .map(|s| format!(" · {s}"))
                                                                .unwrap_or_default();
                                                        let rel_time = format_relative_timestamp(
                                                            entry.downloaded_at_epoch_ms,
                                                            now_ms,
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{}{} · {}",
                                                                entry.platform.display_name(),
                                                                size_str,
                                                                rel_time
                                                            ))
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                        );
                                                    });
                                                },
                                            )
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text(format!(
                                                "Klik untuk memeriksa & unduh ulang:\n{}",
                                                entry.url
                                            ));

                                        if main_resp.clicked() {
                                            action = HistoryAction::SelectUrl(entry.url.clone());
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    IconKind::Trash,
                                                    30.0,
                                                    "Hapus dari riwayat",
                                                    false,
                                                    true,
                                                    true,
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    action = HistoryAction::DeleteEntry(
                                                        entry.id.clone(),
                                                    );
                                                }
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    IconKind::FolderSolid,
                                                    30.0,
                                                    "Tampilkan di folder",
                                                    false,
                                                    false,
                                                    true,
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    action =
                                                        HistoryAction::RevealEntry(entry.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                        }
                    });
            }
        });

    if modal_resp.should_close() && matches!(action, HistoryAction::None) {
        action = HistoryAction::Close;
    }

    action
}

fn filter_chip(
    ui: &mut egui::Ui,
    palette: &SimpanPalette,
    label: &str,
    active: bool,
    dot_color: Option<egui::Color32>,
) -> egui::Response {
    let fill = if active {
        palette.accent_soft
    } else {
        palette.surface_subtle
    };
    let border = if active {
        palette.accent
    } else {
        palette.border_input
    };
    let text_col = if active {
        palette.accent
    } else {
        palette.text_secondary
    };

    Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(col) = dot_color {
                    let (r, _) = ui.allocate_exact_size(vec2(7.0, 11.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, col);
                }
                ui.label(RichText::new(label).size(11.5).strong().color(text_col));
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
