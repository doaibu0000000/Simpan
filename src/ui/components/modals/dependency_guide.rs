//! Modal Dokter Dependensi — Panduan pemasangan `yt-dlp` dan `FFmpeg` per sistem operasi
//! (Windows, macOS, Linux) lengkap dengan tombol Salin satu klik & Periksa Ulang.

use std::time::{Duration, Instant};

use egui::{Context, CornerRadius, Frame, Id, Margin, Modal, RichText, Stroke};

use crate::core::engine::auto_install::AutoInstallProgress;
use crate::ui::icons::{icon_button, primary_action_button, secondary_button, IconKind};
use crate::ui::theme::{modal_frame, subtle_box_frame, SimpanPalette};

/// Aksi hasil interaksi di modal Panduan Pemasangan Dependensi.
pub enum DependencyGuideAction {
    None,
    Close,
    AutoInstall,
    CopyCommand {
        id: &'static str,
        command: &'static str,
    },
    Recheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

impl TargetOs {
    pub fn detect_current() -> Self {
        match std::env::consts::OS {
            "windows" => TargetOs::Windows,
            "macos" => TargetOs::MacOs,
            _ => TargetOs::Linux,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            TargetOs::Windows => "Windows",
            TargetOs::MacOs => "macOS",
            TargetOs::Linux => "Linux",
        }
    }
}

struct InstallStep {
    id: &'static str,
    title: &'static str,
    command: &'static str,
    note: &'static str,
}

const WINDOWS_STEPS: [InstallStep; 2] = [
    InstallStep {
        id: "win-ytdlp",
        title: "Pasang yt-dlp (winget)",
        command: "winget install yt-dlp.yt-dlp",
        note: "Wajib: mengambil metadata publik & mengunduh media lintas 7 platform (sering diperbarui).",
    },
    InstallStep {
        id: "win-ffmpeg",
        title: "Pasang FFmpeg (winget)",
        command: "winget install Gyan.FFmpeg",
        note: "Disarankan: menggabungkan stream video+audio HD dan mengekstrak audio MP3/M4A beserta cover.",
    },
];

const MACOS_STEPS: [InstallStep; 1] = [InstallStep {
    id: "mac-all",
    title: "Pasang yt-dlp & FFmpeg (Homebrew)",
    command: "brew install yt-dlp ffmpeg",
    note: "Jalankan perintah ini di Terminal setelah Homebrew terpasang.",
}];

const LINUX_STEPS: [InstallStep; 2] = [
    InstallStep {
        id: "linux-ffmpeg",
        title: "Pasang FFmpeg (Debian / Ubuntu)",
        command: "sudo apt update && sudo apt install -y ffmpeg",
        note: "Untuk Fedora gunakan dnf, dan untuk Arch gunakan pacman.",
    },
    InstallStep {
        id: "linux-ytdlp",
        title: "Pasang yt-dlp (pipx)",
        command: "pipx install yt-dlp",
        note: "Menjaga yt-dlp selalu mutakhir untuk seluruh 7 platform media sosial.",
    },
];

/// State modal Dokter Dependensi.
pub struct DependencyGuideState {
    pub open: bool,
    pub selected_os: TargetOs,
    pub copied_step: Option<(&'static str, Instant)>,
}

impl Default for DependencyGuideState {
    fn default() -> Self {
        Self {
            open: false,
            selected_os: TargetOs::detect_current(),
            copied_step: None,
        }
    }
}

impl DependencyGuideState {
    pub fn open(&mut self) {
        self.selected_os = TargetOs::detect_current();
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn mark_copied(&mut self, id: &'static str) {
        self.copied_step = Some((id, Instant::now()));
    }
}

/// Merender modal Dokter Dependensi.
pub fn show_dependency_guide_modal(
    ctx: &Context,
    palette: &SimpanPalette,
    state: &mut DependencyGuideState,
    missing: &[String],
    auto_install_status: Option<&AutoInstallProgress>,
) -> DependencyGuideAction {
    if !state.open {
        return DependencyGuideAction::None;
    }

    // Hapus status "Disalin" setelah 2 detik
    if let Some((_, ts)) = state.copied_step {
        if ts.elapsed() >= Duration::from_secs(2) {
            state.copied_step = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
    }

    let mut action = DependencyGuideAction::None;

    let modal_resp = Modal::new(Id::new("simpan_dependency_guide_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 48.0).clamp(360.0, 520.0);
            ui.set_width(max_w);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("DOKTER DEPENDENSI")
                            .size(11.0)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.label(
                        RichText::new("Pasang yt-dlp & FFmpeg")
                            .size(16.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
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
                        action = DependencyGuideAction::Close;
                    }
                });
            });

            ui.add_space(4.0);
            let desc = if let Some(progress) = auto_install_status {
                match progress.percent {
                    Some(pct) => format!("{} ({pct}%)", progress.stage_label),
                    None => progress.stage_label.clone(),
                }
            } else if missing.is_empty() {
                "Seluruh dependensi (yt-dlp & FFmpeg) sudah terdeteksi siap pakai di sistem Anda."
                    .to_string()
            } else {
                format!(
                    "Belum ditemukan: {}. Klik Pasang Otomatis di bawah atau pasang manual lewat terminal.",
                    missing.join(", ")
                )
            };
            ui.label(RichText::new(desc).size(12.5).color(if auto_install_status.is_some() {
                palette.accent
            } else {
                palette.text_muted
            }));

            ui.add_space(10.0);

            // Tab pilihan OS
            ui.horizontal(|ui| {
                for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux] {
                    let active = state.selected_os == os;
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
                    let txt = if active {
                        palette.accent
                    } else {
                        palette.text_secondary
                    };

                    let resp = Frame::NONE
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(os.label()).size(12.5).strong().color(txt));
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                    if resp.clicked() {
                        state.selected_os = os;
                    }
                }
            });

            ui.add_space(10.0);

            let steps: &[InstallStep] = match state.selected_os {
                TargetOs::Windows => &WINDOWS_STEPS,
                TargetOs::MacOs => &MACOS_STEPS,
                TargetOs::Linux => &LINUX_STEPS,
            };

            ui.spacing_mut().item_spacing.y = 8.0;
            for step in steps {
                subtle_box_frame(palette)
                    .inner_margin(Margin::same(11))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(step.title)
                                    .size(13.0)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let is_copied =
                                        state.copied_step.is_some_and(|(id, _)| id == step.id);
                                    let btn_lbl = if is_copied { "Disalin" } else { "Salin" };
                                    if secondary_button(ui, palette, btn_lbl, true).clicked() {
                                        action = DependencyGuideAction::CopyCommand {
                                            id: step.id,
                                            command: step.command,
                                        };
                                    }
                                },
                            );
                        });

                        Frame::NONE
                            .fill(palette.bg_canvas)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(step.command)
                                        .monospace()
                                        .size(12.0)
                                        .color(palette.accent),
                                );
                            });

                        ui.label(
                            RichText::new(step.note)
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                    });
            }

            ui.add_space(12.0);

            ui.horizontal(|ui| {
                if !missing.is_empty() {
                    let busy = auto_install_status.is_some();
                    let label = if busy {
                        "Memasang..."
                    } else {
                        "Pasang Otomatis"
                    };
                    if primary_action_button(
                        ui,
                        palette,
                        IconKind::DownloadTray,
                        label,
                        148.0,
                        34.0,
                        !busy,
                        None,
                    )
                    .clicked()
                    {
                        action = DependencyGuideAction::AutoInstall;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_action_button(
                        ui,
                        palette,
                        IconKind::CheckCircle,
                        "Selesai",
                        96.0,
                        34.0,
                        true,
                        None,
                    )
                    .clicked()
                    {
                        action = DependencyGuideAction::Close;
                    }
                    if secondary_button(
                        ui,
                        palette,
                        "Periksa ulang",
                        auto_install_status.is_none(),
                    )
                    .clicked()
                    {
                        action = DependencyGuideAction::Recheck;
                    }
                });
            });
        });

    if modal_resp.should_close() && matches!(action, DependencyGuideAction::None) {
        action = DependencyGuideAction::Close;
    }

    action
}
