//! Bilah toolbar mengambang bagian atas (input tautan, tombol Unduh Cyan, 5 tombol ikon)
//! serta banner kesalahan lebar penuh dengan aksi cepat.

use egui::{vec2, Color32, CornerRadius, Frame, Key, Margin, Rect, RichText, Stroke, TextEdit, Ui};

use crate::ui::icons::{
    icon_button, paint_icon, primary_action_button, secondary_button, IconKind,
};
use crate::ui::theme::{card_frame, SimpanPalette};

/// Aksi yang dipicu oleh interaksi pengguna di toolbar utama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolbarAction {
    None,
    InspectUrl,
    PasteClipboard,
    OpenBatchWithText(String),
    ClearUrl,
    ToggleHistory,
    ClearFinished,
    OpenBatch,
    OpenSettings { expand_advanced: bool },
    UpdateYtDlp,
    DismissError,
}

/// Parameter tampilan toolbar utama.
pub struct ToolbarProps<'a> {
    pub url_text: &'a mut String,
    pub url_error: Option<&'a str>,
    pub is_inspecting: bool,
    pub is_updating_ytdlp: bool,
    pub finished_count: usize,
    pub history_open: bool,
    pub has_attention_badge: bool,
    pub focus_url_requested: &'a mut bool,
    pub history_button_rect: &'a mut Option<Rect>,
    pub toolbar_rect: &'a mut Option<Rect>,
}

/// Mengembalikan `true` jika teks memuat 2 baris tautan non-komentar atau lebih.
pub fn has_multiple_url_lines(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .take(2)
        .count()
        >= 2
}

/// Merender bilah toolbar utama dan banner error aksi cepat (jika ada).
pub fn show_toolbar(
    ui: &mut Ui,
    palette: &SimpanPalette,
    props: ToolbarProps<'_>,
) -> ToolbarAction {
    let mut action = ToolbarAction::None;

    let card_resp = card_frame(palette)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let compact_mobile = ui.available_width() < 540.0;

            if compact_mobile {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let input_border = if props.url_error.is_some() {
                        palette.danger
                    } else {
                        palette.border_input
                    };
                    let inner_input_w = (ui.available_width() - 24.0).max(120.0);

                    // Baris 1 (Ponsel): Kotak tautan penuh & ramah sentuhan (40 dp)
                    Frame::NONE
                        .fill(palette.surface_subtle)
                        .stroke(Stroke::new(1.0_f32, input_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            ui.set_height(40.0);
                            ui.set_width(inner_input_w);
                            ui.horizontal_centered(|ui| {
                                let clear_w = if props.url_text.is_empty() { 0.0 } else { 28.0 };
                                let text_edit_w = (inner_input_w - clear_w).max(80.0);
                                let edit = TextEdit::singleline(props.url_text)
                                    .hint_text(
                                        RichText::new("Tempel tautan video di sini...")
                                            .color(palette.text_muted),
                                    )
                                    .frame(false)
                                    .vertical_align(egui::Align::Center)
                                    .min_size(vec2(text_edit_w, 36.0))
                                    .desired_width(text_edit_w);
                                let resp = ui.add(edit);

                                if *props.focus_url_requested {
                                    resp.request_focus();
                                    *props.focus_url_requested = false;
                                }

                                if resp.changed() && has_multiple_url_lines(props.url_text) {
                                    let captured = std::mem::take(props.url_text);
                                    action = ToolbarAction::OpenBatchWithText(captured);
                                }

                                if resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                    && !props.is_inspecting
                                {
                                    action = ToolbarAction::InspectUrl;
                                }

                                if !props.url_text.is_empty()
                                    && icon_button(
                                        ui,
                                        palette,
                                        IconKind::Close,
                                        26.0,
                                        "Bersihkan tautan",
                                        false,
                                        false,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                {
                                    action = ToolbarAction::ClearUrl;
                                }
                            });
                        });

                    // Baris 2 (Ponsel): Tombol Tempel 1-ketuk + Unduh + 4 ikon utilitas
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if secondary_button(ui, palette, "Tempel", true).clicked() {
                            action = ToolbarAction::PasteClipboard;
                        }

                        let spin = if props.is_inspecting {
                            let t = ui.ctx().input(|i| i.time) as f32;
                            ui.ctx().request_repaint();
                            Some(t * 5.0)
                        } else {
                            None
                        };

                        let icons_total_w = 4.0 * 34.0 + 3.0 * 2.0 + 8.0;
                        let dl_w = (ui.available_width() - icons_total_w).clamp(88.0, 140.0);
                        let dl_btn = primary_action_button(
                            ui,
                            palette,
                            IconKind::DownloadTray,
                            if props.is_inspecting {
                                "Cek..."
                            } else {
                                "Unduh"
                            },
                            dl_w,
                            36.0,
                            !props.is_inspecting,
                            spin,
                        );
                        if dl_btn.clicked() {
                            action = ToolbarAction::InspectUrl;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if icon_button(
                                ui,
                                palette,
                                IconKind::Settings,
                                34.0,
                                "Pengaturan",
                                false,
                                false,
                                true,
                                props.has_attention_badge,
                            )
                            .clicked()
                            {
                                action = ToolbarAction::OpenSettings {
                                    expand_advanced: false,
                                };
                            }
                            if icon_button(
                                ui,
                                palette,
                                IconKind::BatchList,
                                34.0,
                                "Unduh massal",
                                false,
                                false,
                                true,
                                false,
                            )
                            .clicked()
                            {
                                action = ToolbarAction::OpenBatch;
                            }
                            if icon_button(
                                ui,
                                palette,
                                IconKind::Trash,
                                34.0,
                                "Bersihkan selesai",
                                false,
                                false,
                                props.finished_count > 0,
                                false,
                            )
                            .clicked()
                            {
                                action = ToolbarAction::ClearFinished;
                            }
                            let hist_resp = icon_button(
                                ui,
                                palette,
                                IconKind::History,
                                34.0,
                                "Riwayat",
                                props.history_open,
                                false,
                                true,
                                false,
                            );
                            *props.history_button_rect = Some(hist_resp.rect);
                            if hist_resp.clicked() {
                                action = ToolbarAction::ToggleHistory;
                            }
                        });
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // Hitung lebar kotak input agar kartu toolbar sejajar presisi dengan bilah bawah
                    let right_controls_width =
                        118.0 + 8.0 + 5.0 + 8.0 + 4.0 * 36.0 + 3.0 * 3.0 + 16.0;
                    let outer_input_w = (ui.available_width() - right_controls_width).max(160.0);
                    let inner_input_w = (outer_input_w - 24.0).max(120.0);

                    let input_border = if props.url_error.is_some() {
                        palette.danger
                    } else {
                        palette.border_input
                    };

                    Frame::NONE
                        .fill(palette.surface_subtle)
                        .stroke(Stroke::new(1.0_f32, input_border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 0))
                        .show(ui, |ui| {
                            ui.set_height(34.0);
                            ui.set_width(inner_input_w);
                            ui.horizontal_centered(|ui| {
                                let clear_w = if props.url_text.is_empty() { 0.0 } else { 28.0 };
                                let text_edit_w = (inner_input_w - clear_w).max(80.0);
                                let edit = TextEdit::singleline(props.url_text)
                                    .hint_text(
                                        RichText::new("Tempel tautan video di sini...")
                                            .color(palette.text_muted),
                                    )
                                    .frame(false)
                                    .vertical_align(egui::Align::Center)
                                    .min_size(vec2(text_edit_w, 32.0))
                                    .desired_width(text_edit_w);
                                let resp = ui.add(edit);

                                if *props.focus_url_requested {
                                    resp.request_focus();
                                    *props.focus_url_requested = false;
                                }

                                // Deteksi paste multi-baris otomatis -> buka modal Unduh Massal
                                if resp.changed() && has_multiple_url_lines(props.url_text) {
                                    let captured = std::mem::take(props.url_text);
                                    action = ToolbarAction::OpenBatchWithText(captured);
                                }

                                if resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                    && !props.is_inspecting
                                {
                                    action = ToolbarAction::InspectUrl;
                                }

                                if !props.url_text.is_empty()
                                    && icon_button(
                                        ui,
                                        palette,
                                        IconKind::Close,
                                        24.0,
                                        "Bersihkan tautan",
                                        false,
                                        false,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                {
                                    action = ToolbarAction::ClearUrl;
                                }
                            });
                        });

                    // Tombol primer Unduh / Memeriksa...
                    let spin = if props.is_inspecting {
                        let t = ui.ctx().input(|i| i.time) as f32;
                        ui.ctx().request_repaint();
                        Some(t * 5.0)
                    } else {
                        None
                    };

                    let dl_btn = primary_action_button(
                        ui,
                        palette,
                        IconKind::DownloadTray,
                        if props.is_inspecting {
                            "Memeriksa..."
                        } else {
                            "Unduh"
                        },
                        118.0,
                        36.0,
                        !props.is_inspecting,
                        spin,
                    );
                    if dl_btn.clicked() {
                        action = ToolbarAction::InspectUrl;
                    }

                    // Garis pemisah vertikal tipis (Height=24 persis MainPage.xbf)
                    let (sep_rect, _) =
                        ui.allocate_exact_size(vec2(5.0, 24.0), egui::Sense::hover());
                    ui.painter().line_segment(
                        [
                            egui::pos2(sep_rect.center().x, sep_rect.top()),
                            egui::pos2(sep_rect.center().x, sep_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, palette.border),
                    );

                    // 4 tombol ikon kanan: Riwayat, Bersihkan, Massal, Pengaturan
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let hist_resp = icon_button(
                        ui,
                        palette,
                        IconKind::History,
                        36.0,
                        "Riwayat unduhan (Ctrl+H)",
                        props.history_open,
                        false,
                        true,
                        false,
                    );
                    *props.history_button_rect = Some(hist_resp.rect);
                    if hist_resp.clicked() {
                        action = ToolbarAction::ToggleHistory;
                    }

                    if icon_button(
                        ui,
                        palette,
                        IconKind::Trash,
                        36.0,
                        "Bersihkan tugas selesai",
                        false,
                        false,
                        props.finished_count > 0,
                        false,
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ClearFinished;
                    }

                    if icon_button(
                        ui,
                        palette,
                        IconKind::BatchList,
                        36.0,
                        "Unduh massal / multi-tautan (Ctrl+B)",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = ToolbarAction::OpenBatch;
                    }

                    if icon_button(
                        ui,
                        palette,
                        IconKind::Settings,
                        36.0,
                        "Pengaturan (Ctrl+,)",
                        false,
                        false,
                        true,
                        props.has_attention_badge,
                    )
                    .clicked()
                    {
                        action = ToolbarAction::OpenSettings {
                            expand_advanced: false,
                        };
                    }
                });
            }
        });
    *props.toolbar_rect = Some(card_resp.response.rect);

    // Banner error lebar penuh yang tidak pernah menimpa tombol toolbar
    if let Some(error_text) = props.url_error {
        ui.add_space(6.0);
        let err_border = Color32::from_rgba_unmultiplied(
            palette.danger.r(),
            palette.danger.g(),
            palette.danger.b(),
            120,
        );
        Frame::NONE
            .fill(palette.surface)
            .stroke(Stroke::new(1.0_f32, err_border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(16.0, 18.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(icon_rect.center(), vec2(15.0, 15.0)),
                        IconKind::AlertTriangle,
                        palette.danger,
                    );

                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 32.0).max(120.0));
                        ui.label(RichText::new(error_text).size(12.5).color(palette.danger));

                        let lower = error_text.to_ascii_lowercase();
                        let show_update = lower.contains("yt-dlp")
                            || lower.contains("extract")
                            || lower.contains("latest version")
                            || lower.contains("cannot parse")
                            || lower.contains("tiktok");
                        let show_cookies = lower.contains("cookie")
                            || lower.contains("login")
                            || lower.contains("rate-limit")
                            || lower.contains("rate limit")
                            || lower.contains("429")
                            || lower.contains("privat");

                        if show_update || show_cookies {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if show_update
                                    && secondary_button(
                                        ui,
                                        palette,
                                        if props.is_updating_ytdlp {
                                            "Memperbarui yt-dlp..."
                                        } else {
                                            "Perbarui yt-dlp"
                                        },
                                        !props.is_updating_ytdlp,
                                    )
                                    .clicked()
                                {
                                    action = ToolbarAction::UpdateYtDlp;
                                }
                                if show_cookies
                                    && secondary_button(ui, palette, "Pengaturan Cookies", true)
                                        .clicked()
                                {
                                    action = ToolbarAction::OpenSettings {
                                        expand_advanced: true,
                                    };
                                }
                            });
                        }
                    });

                    if icon_button(
                        ui,
                        palette,
                        IconKind::Close,
                        24.0,
                        "Tutup peringatan",
                        false,
                        false,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        action = ToolbarAction::DismissError;
                    }
                });
            });
    }

    action
}
