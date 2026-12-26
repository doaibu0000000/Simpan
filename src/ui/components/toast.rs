//! Sistem notifikasi Toast melayang di pojok kanan bawah tanpa mengganggu alur kerja.

use std::time::{Duration, Instant};

use egui::{vec2, Align2, Area, CornerRadius, Frame, Id, Margin, Order, RichText, Shadow, Stroke};

use crate::ui::icons::{accent_link_button, icon_button, IconKind};
use crate::ui::theme::{SimpanPalette, ThemeMode};

const TOAST_LIFETIME: Duration = Duration::from_secs(5);
const MAX_VISIBLE_TOASTS: usize = 3;

/// Nada visual notifikasi toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Success,
    Info,
    Warning,
    Error,
}

/// Aksi opsional di dalam toast (misalnya "Tampilkan di folder").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastActionKind {
    RevealPath {
        path: Option<String>,
        fallback_dir: String,
    },
}

/// Satu entri notifikasi toast.
#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub tone: ToastTone,
    pub title: String,
    pub message: Option<String>,
    pub action_label: Option<String>,
    pub action: Option<ToastActionKind>,
    pub created_at: Instant,
}

/// Penyimpan daftar toast aktif.
#[derive(Default)]
pub struct ToastManager {
    next_id: u64,
    items: Vec<ToastItem>,
}

impl ToastManager {
    pub fn push(
        &mut self,
        tone: ToastTone,
        title: impl Into<String>,
        message: Option<String>,
        action: Option<(String, ToastActionKind)>,
    ) {
        self.next_id += 1;
        let (action_label, action_kind) = match action {
            Some((lbl, kind)) => (Some(lbl), Some(kind)),
            None => (None, None),
        };
        self.items.push(ToastItem {
            id: self.next_id,
            tone,
            title: title.into(),
            message,
            action_label,
            action: action_kind,
            created_at: Instant::now(),
        });
        if self.items.len() > MAX_VISIBLE_TOASTS {
            let overflow = self.items.len() - MAX_VISIBLE_TOASTS;
            self.items.drain(0..overflow);
        }
    }

    pub fn prune_expired(&mut self) {
        let now = Instant::now();
        self.items
            .retain(|item| now.duration_since(item.created_at) < TOAST_LIFETIME);
    }

    pub fn has_active(&self) -> bool {
        !self.items.is_empty()
    }

    /// Merender tumpukan toast di kanan bawah dan mengembalikan aksi jika tombol toast diklik.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        palette: &SimpanPalette,
    ) -> Option<ToastActionKind> {
        self.prune_expired();
        if self.items.is_empty() {
            return None;
        }

        // Jadwalkan repaint ringan agar toast hilang otomatis tepat waktu
        ctx.request_repaint_after(Duration::from_millis(250));

        let mut triggered_action = None;
        let mut dismiss_id = None;

        let (toast_anchor, toast_offset) = if cfg!(target_os = "android") {
            (Align2::CENTER_TOP, vec2(0.0, 100.0))
        } else {
            (Align2::RIGHT_BOTTOM, vec2(-18.0, -76.0))
        };

        Area::new(Id::new("simpan_toast_stack"))
            .order(Order::Tooltip)
            .anchor(toast_anchor, toast_offset)
            .show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.spacing_mut().item_spacing.y = 8.0;

                for toast in &self.items {
                    let tone_color = match toast.tone {
                        ToastTone::Success => palette.success,
                        ToastTone::Info => palette.accent,
                        ToastTone::Warning => palette.warning,
                        ToastTone::Error => palette.danger,
                    };

                    Frame::NONE
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0_f32, tone_color.gamma_multiply(0.55)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 10))
                        .shadow(Shadow {
                            offset: [0, 8],
                            blur: 24,
                            spread: 0,
                            color: egui::Color32::from_black_alpha(
                                if palette.mode == ThemeMode::Dark {
                                    150
                                } else {
                                    40
                                },
                            ),
                        })
                        .show(ui, |ui| {
                            ui.set_width(310.0);
                            ui.horizontal_top(|ui| {
                                // Strip indikator warna kiri
                                let (bar_rect, _) =
                                    ui.allocate_exact_size(vec2(3.5, 32.0), egui::Sense::hover());
                                ui.painter().rect_filled(
                                    bar_rect,
                                    CornerRadius::same(2),
                                    tone_color,
                                );

                                ui.vertical(|ui| {
                                    ui.set_width(256.0);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(
                                        RichText::new(&toast.title)
                                            .size(13.0)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    if let Some(msg) = &toast.message {
                                        ui.label(
                                            RichText::new(msg)
                                                .size(12.0)
                                                .color(palette.text_secondary),
                                        );
                                    }
                                    if let (Some(lbl), Some(act)) =
                                        (&toast.action_label, &toast.action)
                                    {
                                        ui.add_space(2.0);
                                        if accent_link_button(ui, palette, lbl).clicked() {
                                            triggered_action = Some(act.clone());
                                            dismiss_id = Some(toast.id);
                                        }
                                    }
                                });

                                if icon_button(
                                    ui,
                                    palette,
                                    IconKind::Close,
                                    22.0,
                                    "Tutup",
                                    false,
                                    false,
                                    true,
                                    false,
                                )
                                .clicked()
                                {
                                    dismiss_id = Some(toast.id);
                                }
                            });
                        });
                }
            });

        if let Some(id) = dismiss_id {
            self.items.retain(|t| t.id != id);
        }

        triggered_action
    }
}
