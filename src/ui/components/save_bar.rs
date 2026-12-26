//! Bilah bawah mengambang "Simpan ke" untuk melihat, membuka, dan mengubah folder tujuan.

use egui::{vec2, Margin, RichText, Ui};

use crate::ui::icons::{icon_button, paint_icon, IconKind};
use crate::ui::theme::{card_frame, SimpanPalette};

/// Aksi pada bilah folder tujuan bagian bawah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveBarAction {
    None,
    OpenFolder,
    ChangeFolder,
}

/// Merender bilah mengambang "Simpan ke".
pub fn show_save_bar(ui: &mut Ui, palette: &SimpanPalette, download_dir: &str) -> SaveBarAction {
    let mut action = SaveBarAction::None;

    card_frame(palette)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    icon_rect,
                    IconKind::FolderOutline,
                    palette.text_muted,
                );

                ui.label(
                    RichText::new("Simpan ke")
                        .size(13.0)
                        .color(palette.text_muted),
                );

                let display_path = if download_dir.trim().is_empty() {
                    "Folder Unduhan Bawaan"
                } else {
                    download_dir
                };

                let path_max_w = (ui.available_width() - 82.0).max(80.0);
                ui.allocate_ui_with_layout(
                    vec2(path_max_w, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(display_path)
                                    .size(13.0)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(display_path);
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    #[cfg(not(target_os = "android"))]
                    if icon_button(
                        ui,
                        palette,
                        IconKind::Pencil,
                        34.0,
                        "Ubah folder tujuan unduhan",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = SaveBarAction::ChangeFolder;
                    }
                    if icon_button(
                        ui,
                        palette,
                        IconKind::FolderSolid,
                        34.0,
                        "Buka folder tujuan unduhan",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = SaveBarAction::OpenFolder;
                    }
                });
            });
        });

    action
}
