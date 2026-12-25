//! Modal pemilihan kualitas unduhan (Video/Audio, Subtitle, Format Kustom,
//! Pemilih Carousel/Multi-Media Instagram & Threads, serta Pemilih Playlist YouTube).

use std::collections::HashSet;

use egui::{
    pos2, vec2, ComboBox, Context, CornerRadius, Frame, Id, Margin, Modal, Rect, RichText,
    ScrollArea, Stroke, StrokeKind, TextEdit, Ui,
};

use crate::core::engine::carousel::CarouselMediaItem;
use crate::core::engine::formats::QualityPresetOption;
use crate::core::engine::playlist::{PlaylistEntry, PlaylistInfo};
use crate::core::formatters::{format_bytes, format_duration, format_subtitle_mode_label};
use crate::core::models::{DownloadQualityPreset, MediaInfo, Platform, SubtitleDownloadMode};
use crate::core::platform::ParsedPlatformUrl;
use crate::ui::icons::{
    accent_link_button, icon_button, paint_icon, primary_action_button, secondary_button, IconKind,
};
use crate::ui::theme::{modal_frame, subtle_box_frame, SimpanPalette};
use crate::ui::thumbnails::ThumbnailCache;

/// Pilihan format tunggal yang dipilih pengguna dari modal kualitas.
#[derive(Debug, Clone)]
pub struct SingleFormatChoice {
    pub preset: DownloadQualityPreset,
    pub subtitle_mode: SubtitleDownloadMode,
    pub subtitle_lang: Option<String>,
    pub include_auto_subtitles: bool,
    pub custom_filename_stem: Option<String>,
}

/// Aksi hasil interaksi di dalam modal pemilihan kualitas.
pub enum DownloadOptionsAction {
    None,
    Close,
    LoadFullPlaylist,
    SelectSingle(SingleFormatChoice),
    SelectCarousel {
        items: Vec<CarouselMediaItem>,
        preset: DownloadQualityPreset,
    },
    SelectPlaylist {
        entries: Vec<PlaylistEntry>,
        preset: DownloadQualityPreset,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaTab {
    Videos,
    Audio,
}

/// Pilihan preset kualitas untuk mode multi-item (Carousel / Playlist).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiPresetKey {
    Best,
    P1080,
    P720,
    P480,
    AudioMp3,
    AudioM4a,
}

impl MultiPresetKey {
    pub const ALL: [MultiPresetKey; 6] = [
        MultiPresetKey::Best,
        MultiPresetKey::P1080,
        MultiPresetKey::P720,
        MultiPresetKey::P480,
        MultiPresetKey::AudioMp3,
        MultiPresetKey::AudioM4a,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            MultiPresetKey::Best => "Kualitas Terbaik (MP4)",
            MultiPresetKey::P1080 => "1080p Full HD",
            MultiPresetKey::P720 => "720p HD",
            MultiPresetKey::P480 => "480p SD",
            MultiPresetKey::AudioMp3 => "Audio MP3",
            MultiPresetKey::AudioM4a => "Audio M4A",
        }
    }

    pub fn to_preset(self) -> DownloadQualityPreset {
        match self {
            MultiPresetKey::Best => DownloadQualityPreset::Best,
            MultiPresetKey::P1080 => DownloadQualityPreset::P1080,
            MultiPresetKey::P720 => DownloadQualityPreset::P720,
            MultiPresetKey::P480 => DownloadQualityPreset::P480,
            MultiPresetKey::AudioMp3 => DownloadQualityPreset::AudioMp3,
            MultiPresetKey::AudioM4a => DownloadQualityPreset::AudioM4a,
        }
    }
}

/// State internal modal pemilihan kualitas.
pub struct DownloadOptionsState {
    pub open: bool,
    pub media: Option<MediaInfo>,
    pub presets: Vec<QualityPresetOption>,
    pub carousel_items: Vec<CarouselMediaItem>,
    pub playlist: Option<PlaylistInfo>,
    pub parsed_url: Option<ParsedPlatformUrl>,
    pub is_loading_playlist: bool,

    active_tab: MediaTab,
    subtitle_mode: SubtitleDownloadMode,
    subtitle_lang: String,
    custom_stem: String,
    selected_carousel_indexes: HashSet<usize>,
    selected_playlist_ids: HashSet<String>,
    multi_preset: MultiPresetKey,
    playlist_filter: String,
}

impl Default for DownloadOptionsState {
    fn default() -> Self {
        Self {
            open: false,
            media: None,
            presets: Vec::new(),
            carousel_items: Vec::new(),
            playlist: None,
            parsed_url: None,
            is_loading_playlist: false,
            active_tab: MediaTab::Videos,
            subtitle_mode: SubtitleDownloadMode::None,
            subtitle_lang: "id,en".to_string(),
            custom_stem: String::new(),
            selected_carousel_indexes: HashSet::new(),
            selected_playlist_ids: HashSet::new(),
            multi_preset: MultiPresetKey::Best,
            playlist_filter: String::new(),
        }
    }
}

impl DownloadOptionsState {
    pub fn open_media(
        &mut self,
        media: MediaInfo,
        presets: Vec<QualityPresetOption>,
        carousel_items: Vec<CarouselMediaItem>,
        parsed_url: Option<ParsedPlatformUrl>,
        default_sub_mode: SubtitleDownloadMode,
        default_sub_lang: &str,
    ) {
        self.subtitle_mode = default_sub_mode;
        self.subtitle_lang = media
            .subtitles
            .first()
            .map(|s| s.lang.clone())
            .unwrap_or_else(|| default_sub_lang.to_string());
        self.selected_carousel_indexes = carousel_items.iter().map(|c| c.index).collect();
        self.media = Some(media);
        self.presets = presets;
        self.carousel_items = carousel_items;
        self.playlist = None;
        self.parsed_url = parsed_url;
        self.is_loading_playlist = false;
        self.active_tab = MediaTab::Videos;
        self.custom_stem.clear();
        self.multi_preset = MultiPresetKey::Best;
        self.playlist_filter.clear();
        self.open = true;
    }

    pub fn open_playlist(&mut self, playlist: PlaylistInfo, parsed_url: Option<ParsedPlatformUrl>) {
        self.selected_playlist_ids = playlist
            .entries
            .iter()
            .filter(|e| e.is_available)
            .map(|e| e.id.clone())
            .collect();
        self.playlist = Some(playlist);
        self.parsed_url = parsed_url;
        self.is_loading_playlist = false;
        self.multi_preset = MultiPresetKey::Best;
        self.playlist_filter.clear();
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.is_loading_playlist = false;
    }
}

/// Merender modal pemilihan kualitas apabila `state.open` bernilai `true`.
pub fn show_download_options_modal(
    ctx: &Context,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
) -> DownloadOptionsAction {
    if !state.open || (state.media.is_none() && state.playlist.is_none()) {
        return DownloadOptionsAction::None;
    }

    let mut action = DownloadOptionsAction::None;

    let modal_resp = Modal::new(Id::unique("simpan_download_options_modal"))
        .backdrop_color(palette.backdrop)
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 48.0).clamp(360.0, 560.0);
            ui.set_width(max_w);

            let is_playlist_mode = state.playlist.is_some();
            let is_carousel_mode = !is_playlist_mode && state.carousel_items.len() > 1;

            // Header modal
            ui.horizontal(|ui| {
                let heading = if is_playlist_mode {
                    "Pilih video playlist"
                } else if is_carousel_mode {
                    "Pilih item carousel"
                } else {
                    "Pilih kualitas unduhan"
                };
                ui.label(
                    RichText::new(heading)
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
                        action = DownloadOptionsAction::Close;
                    }
                });
            });

            ui.add_space(10.0);

            // Ringkasan media / playlist (thumbnail + judul + meta)
            show_media_summary_header(
                ui,
                palette,
                state,
                is_playlist_mode,
                thumbnails,
                proxy_url,
                runtime,
                &mut action,
            );

            ui.add_space(10.0);

            if is_playlist_mode {
                show_playlist_picker(ui, palette, state, &mut action);
            } else if is_carousel_mode {
                show_carousel_picker(ui, palette, state, &mut action);
            } else {
                show_single_media_picker(ui, palette, state, &mut action);
            }
        });

    if modal_resp.should_close() && matches!(action, DownloadOptionsAction::None) {
        action = DownloadOptionsAction::Close;
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn show_media_summary_header(
    ui: &mut Ui,
    palette: &SimpanPalette,
    state: &DownloadOptionsState,
    is_playlist_mode: bool,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
    action: &mut DownloadOptionsAction,
) {
    subtle_box_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            let (thumb_rect, _) = ui.allocate_exact_size(vec2(104.0, 60.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(thumb_rect, CornerRadius::same(8), palette.surface);

            let thumb_url = state
                .media
                .as_ref()
                .and_then(|m| m.thumbnail_url.as_deref())
                .or_else(|| {
                    state
                        .playlist
                        .as_ref()
                        .and_then(|pl| pl.entries.iter().find_map(|e| e.thumbnail_url.as_deref()))
                });

            if let Some(handle) = thumb_url
                .and_then(|url| thumbnails.get_or_request(url, proxy_url, runtime, ui.ctx()))
            {
                ui.painter().image(
                    handle.id(),
                    thumb_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(thumb_rect.center(), vec2(22.0, 22.0)),
                    IconKind::Film,
                    palette.text_muted,
                );
            }
            ui.painter().rect_stroke(
                thumb_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, palette.border),
                StrokeKind::Inside,
            );

            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 6.0).max(160.0));
                ui.spacing_mut().item_spacing.y = 4.0;

                let title = if let Some(pl) = &state.playlist {
                    pl.title.as_str()
                } else if let Some(media) = &state.media {
                    media.title.as_str()
                } else {
                    "Media"
                };

                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(13.5)
                            .strong()
                            .color(palette.text_primary),
                    )
                    .wrap(),
                );

                let platform = state
                    .media
                    .as_ref()
                    .map(|m| m.platform)
                    .unwrap_or(Platform::YouTube);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                    let (dot_rect, _) =
                        ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        4.0,
                        palette.platform_color(platform),
                    );
                    ui.label(
                        RichText::new(platform.display_name())
                            .size(12.0)
                            .color(palette.text_secondary),
                    );

                    if let Some(pl) = &state.playlist {
                        ui.label(
                            RichText::new(format!(
                                "· {} dari {} video tersedia",
                                pl.available_count, pl.total_count
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                    } else if let Some(media) = &state.media {
                        if let Some(uploader) = &media.uploader {
                            ui.label(
                                RichText::new(format!("· {uploader}"))
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                        }
                        if let Some(dur) = format_duration(media.duration_seconds) {
                            ui.label(
                                RichText::new(format!("· {dur}"))
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                        }
                    }
                });

                let can_load_playlist = !is_playlist_mode
                    && state
                        .parsed_url
                        .as_ref()
                        .is_some_and(|p| p.platform == Platform::YouTube && p.has_playlist);

                if can_load_playlist {
                    let lbl = if state.is_loading_playlist {
                        "Memuat daftar playlist..."
                    } else {
                        "Tautan ini bagian dari playlist — Muat seluruh playlist"
                    };
                    if !state.is_loading_playlist && accent_link_button(ui, palette, lbl).clicked()
                    {
                        *action = DownloadOptionsAction::LoadFullPlaylist;
                    } else if state.is_loading_playlist {
                        ui.label(RichText::new(lbl).size(12.0).color(palette.text_muted));
                    }
                }
            });
        });
    });
}

fn show_single_media_picker(
    ui: &mut Ui,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    action: &mut DownloadOptionsAction,
) {
    // Tab Pivot Video / Audio
    ui.horizontal(|ui| {
        for (tab, icon, label) in [
            (MediaTab::Videos, IconKind::Film, "Video"),
            (MediaTab::Audio, IconKind::Music, "Audio"),
        ] {
            let active = state.active_tab == tab;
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

            let resp = Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                        paint_icon(ui.painter(), r, icon, text_col);
                        ui.label(RichText::new(label).size(13.0).strong().color(text_col));
                    });
                })
                .response
                .interact(egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            if resp.clicked() {
                state.active_tab = tab;
            }
        }
    });

    ui.add_space(6.0);

    // Pemilih subtitle (khusus tab Video bila media memiliki subtitle)
    if state.active_tab == MediaTab::Videos {
        if let Some(media) = &state.media {
            if !media.subtitles.is_empty() {
                subtle_box_frame(palette)
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(15.0, 15.0), egui::Sense::hover());
                            paint_icon(ui.painter(), r, IconKind::Subtitles, palette.accent);
                            ui.label(
                                RichText::new("Subtitle:")
                                    .size(12.5)
                                    .color(palette.text_secondary),
                            );

                            ComboBox::from_id_salt("dl_opt_sub_mode")
                                .selected_text(format_subtitle_mode_label(state.subtitle_mode))
                                .show_ui(ui, |ui| {
                                    for mode in [
                                        SubtitleDownloadMode::None,
                                        SubtitleDownloadMode::SrtFile,
                                        SubtitleDownloadMode::Embed,
                                    ] {
                                        ui.selectable_value(
                                            &mut state.subtitle_mode,
                                            mode,
                                            format_subtitle_mode_label(mode),
                                        );
                                    }
                                });

                            if state.subtitle_mode != SubtitleDownloadMode::None {
                                let selected_label = media
                                    .subtitles
                                    .iter()
                                    .find(|s| s.lang == state.subtitle_lang)
                                    .map(|s| {
                                        format!(
                                            "{} ({}){}",
                                            s.label,
                                            s.lang,
                                            if s.is_auto_generated {
                                                " · Otomatis"
                                            } else {
                                                ""
                                            }
                                        )
                                    })
                                    .unwrap_or_else(|| state.subtitle_lang.clone());

                                ComboBox::from_id_salt("dl_opt_sub_lang")
                                    .selected_text(selected_label)
                                    .show_ui(ui, |ui| {
                                        for sub in &media.subtitles {
                                            let lbl = format!(
                                                "{} ({}){}",
                                                sub.label,
                                                sub.lang,
                                                if sub.is_auto_generated {
                                                    " · Otomatis"
                                                } else {
                                                    ""
                                                }
                                            );
                                            ui.selectable_value(
                                                &mut state.subtitle_lang,
                                                sub.lang.clone(),
                                                lbl,
                                            );
                                        }
                                    });
                            }
                        });
                    });
                ui.add_space(6.0);
            }
        }
    }

    // Input nama file kustom opsional
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Nama berkas (opsional):")
                .size(12.0)
                .color(palette.text_muted),
        );
        ui.add(
            TextEdit::singleline(&mut state.custom_stem)
                .hint_text("Kosongkan untuk memakai judul otomatis")
                .desired_width(ui.available_width()),
        );
    });

    ui.add_space(6.0);

    let want_audio = state.active_tab == MediaTab::Audio;
    let filtered_presets: Vec<QualityPresetOption> = state
        .presets
        .iter()
        .filter(|p| p.is_audio_only == want_audio)
        .cloned()
        .collect();

    let is_auto_sub = state
        .media
        .as_ref()
        .and_then(|m| m.subtitles.iter().find(|s| s.lang == state.subtitle_lang))
        .is_some_and(|s| s.is_auto_generated);

    ScrollArea::vertical()
        .max_height(280.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            if filtered_presets.is_empty() {
                ui.label(
                    RichText::new("Tidak ada preset yang tersedia pada kategori ini.")
                        .size(13.0)
                        .color(palette.text_muted),
                );
            }

            for option in &filtered_presets {
                subtle_box_frame(palette)
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let info_w = (ui.available_width() - 110.0).max(160.0);
                            ui.vertical(|ui| {
                                ui.set_width(info_w);
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&option.label)
                                            .size(13.5)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    Frame::NONE
                                        .fill(palette.surface_hover)
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(6, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(
                                                    option.extension.to_ascii_uppercase(),
                                                )
                                                .size(10.5)
                                                .strong()
                                                .color(palette.text_secondary),
                                            );
                                        });
                                });

                                let size_prefix = format_bytes(option.estimated_filesize_bytes)
                                    .map(|s| format!("~{s} · "))
                                    .unwrap_or_default();
                                ui.label(
                                    RichText::new(format!("{size_prefix}{}", option.description))
                                        .size(12.0)
                                        .color(palette.text_muted),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if primary_action_button(
                                        ui,
                                        palette,
                                        IconKind::DownloadTray,
                                        "Unduh",
                                        96.0,
                                        32.0,
                                        true,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        let custom_stem = (!state.custom_stem.trim().is_empty())
                                            .then(|| state.custom_stem.trim().to_string());
                                        *action = DownloadOptionsAction::SelectSingle(
                                            SingleFormatChoice {
                                                preset: option.preset.clone(),
                                                subtitle_mode: if want_audio {
                                                    SubtitleDownloadMode::None
                                                } else {
                                                    state.subtitle_mode
                                                },
                                                subtitle_lang: if !want_audio
                                                    && state.subtitle_mode
                                                        != SubtitleDownloadMode::None
                                                {
                                                    Some(state.subtitle_lang.clone())
                                                } else {
                                                    None
                                                },
                                                include_auto_subtitles: is_auto_sub,
                                                custom_filename_stem: custom_stem,
                                            },
                                        );
                                    }
                                },
                            );
                        });
                    });
            }

            // Bagian lanjutan opsional: pilih ID format mentah yt-dlp secara langsung
            if let Some(media) = &state.media {
                let raw_formats: Vec<_> = media
                    .formats
                    .iter()
                    .filter(|f| f.is_audio_only == want_audio)
                    .collect();
                if !raw_formats.is_empty() {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(
                        RichText::new(format!(
                            "Format lanjutan / ID spesifik yt-dlp ({})",
                            raw_formats.len()
                        ))
                        .size(12.0)
                        .color(palette.text_secondary),
                    )
                    .id_salt("raw_formats_collapsible")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        for fmt in raw_formats {
                            ui.horizontal(|ui| {
                                let size = format_bytes(fmt.filesize_bytes)
                                    .map(|s| format!(" · ~{s}"))
                                    .unwrap_or_default();
                                let audio_tag = if !fmt.is_audio_only && !fmt.has_audio {
                                    " (video saja)"
                                } else {
                                    ""
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "#{} — {}{}{}",
                                        fmt.format_id, fmt.label, audio_tag, size
                                    ))
                                    .size(12.0)
                                    .color(palette.text_secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if secondary_button(ui, palette, "Pilih", true).clicked() {
                                            let custom_stem =
                                                (!state.custom_stem.trim().is_empty())
                                                    .then(|| state.custom_stem.trim().to_string());
                                            *action = DownloadOptionsAction::SelectSingle(
                                                SingleFormatChoice {
                                                    preset: DownloadQualityPreset::Custom(
                                                        fmt.format_id.clone(),
                                                    ),
                                                    subtitle_mode: if want_audio {
                                                        SubtitleDownloadMode::None
                                                    } else {
                                                        state.subtitle_mode
                                                    },
                                                    subtitle_lang: if !want_audio
                                                        && state.subtitle_mode
                                                            != SubtitleDownloadMode::None
                                                    {
                                                        Some(state.subtitle_lang.clone())
                                                    } else {
                                                        None
                                                    },
                                                    include_auto_subtitles: is_auto_sub,
                                                    custom_filename_stem: custom_stem,
                                                },
                                            );
                                        }
                                    },
                                );
                            });
                        }
                    });
                }
            }
        });
}

fn show_carousel_picker(
    ui: &mut Ui,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    action: &mut DownloadOptionsAction,
) {
    let total = state.carousel_items.len();
    let selected_count = state.selected_carousel_indexes.len();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{selected_count} dari {total} klip dipilih"))
                .size(12.5)
                .color(palette.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle_label = if selected_count == total {
                "Batal pilih semua"
            } else {
                "Pilih semua"
            };
            if secondary_button(ui, palette, toggle_label, true).clicked() {
                if selected_count == total {
                    state.selected_carousel_indexes.clear();
                } else {
                    state.selected_carousel_indexes =
                        state.carousel_items.iter().map(|c| c.index).collect();
                }
            }
        });
    });

    ui.add_space(6.0);

    ScrollArea::vertical()
        .max_height(240.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for item in &state.carousel_items {
                let mut checked = state.selected_carousel_indexes.contains(&item.index);
                subtle_box_frame(palette)
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    state.selected_carousel_indexes.insert(item.index);
                                } else {
                                    state.selected_carousel_indexes.remove(&item.index);
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("#{} {}", item.index, item.title))
                                        .size(13.0)
                                        .color(palette.text_primary),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if let Some(dur) = format_duration(item.duration_seconds) {
                                        ui.label(
                                            RichText::new(dur).size(11.5).color(palette.text_muted),
                                        );
                                    }
                                    if let Some(res) = &item.resolution {
                                        ui.label(
                                            RichText::new(res)
                                                .size(11.0)
                                                .strong()
                                                .color(palette.text_secondary),
                                        );
                                    }
                                },
                            );
                        });
                    });
            }
        });

    ui.add_space(8.0);
    show_multi_preset_selector(ui, palette, "carousel_preset", &mut state.multi_preset);
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let count = state.selected_carousel_indexes.len();
            if primary_action_button(
                ui,
                palette,
                IconKind::DownloadTray,
                &format!("Unduh {count} item"),
                130.0,
                34.0,
                count > 0,
                None,
            )
            .clicked()
            {
                let chosen: Vec<CarouselMediaItem> = state
                    .carousel_items
                    .iter()
                    .filter(|c| state.selected_carousel_indexes.contains(&c.index))
                    .cloned()
                    .collect();
                *action = DownloadOptionsAction::SelectCarousel {
                    items: chosen,
                    preset: state.multi_preset.to_preset(),
                };
            }
            if secondary_button(ui, palette, "Batal", true).clicked() {
                *action = DownloadOptionsAction::Close;
            }
        });
    });
}

fn show_playlist_picker(
    ui: &mut Ui,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    action: &mut DownloadOptionsAction,
) {
    let Some(playlist) = state.playlist.clone() else {
        return;
    };

    ui.horizontal(|ui| {
        let search_w = (ui.available_width() - 140.0).max(150.0);
        ui.add(
            TextEdit::singleline(&mut state.playlist_filter)
                .hint_text("Saring judul video playlist...")
                .desired_width(search_w),
        );

        let all_selected = state.selected_playlist_ids.len() == playlist.available_count
            && playlist.available_count > 0;
        let toggle_lbl = if all_selected {
            "Batal pilih semua"
        } else {
            "Pilih semua"
        };
        if secondary_button(ui, palette, toggle_lbl, playlist.available_count > 0).clicked() {
            if all_selected {
                state.selected_playlist_ids.clear();
            } else {
                state.selected_playlist_ids = playlist
                    .entries
                    .iter()
                    .filter(|e| e.is_available)
                    .map(|e| e.id.clone())
                    .collect();
            }
        }
    });

    ui.add_space(6.0);

    let needle = state.playlist_filter.trim().to_lowercase();

    ScrollArea::vertical()
        .max_height(240.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for entry in &playlist.entries {
                if !needle.is_empty() && !entry.title.to_lowercase().contains(&needle) {
                    continue;
                }
                let mut checked = state.selected_playlist_ids.contains(&entry.id);
                subtle_box_frame(palette)
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let cb = ui.add_enabled(
                                entry.is_available,
                                egui::Checkbox::without_text(&mut checked),
                            );
                            if cb.changed() {
                                if checked {
                                    state.selected_playlist_ids.insert(entry.id.clone());
                                } else {
                                    state.selected_playlist_ids.remove(&entry.id);
                                }
                            }
                            let text_col = if entry.is_available {
                                palette.text_primary
                            } else {
                                palette.text_muted
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{}. {}", entry.index, entry.title))
                                        .size(12.5)
                                        .color(text_col),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&entry.title);

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if let Some(dur) = format_duration(entry.duration_seconds) {
                                        ui.label(
                                            RichText::new(dur).size(11.5).color(palette.text_muted),
                                        );
                                    }
                                },
                            );
                        });
                    });
            }
        });

    ui.add_space(8.0);
    show_multi_preset_selector(ui, palette, "playlist_preset", &mut state.multi_preset);
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let count = state.selected_playlist_ids.len();
            if primary_action_button(
                ui,
                palette,
                IconKind::DownloadTray,
                &format!("Unduh {count} video"),
                138.0,
                34.0,
                count > 0,
                None,
            )
            .clicked()
            {
                let chosen: Vec<PlaylistEntry> = playlist
                    .entries
                    .into_iter()
                    .filter(|e| e.is_available && state.selected_playlist_ids.contains(&e.id))
                    .collect();
                *action = DownloadOptionsAction::SelectPlaylist {
                    entries: chosen,
                    preset: state.multi_preset.to_preset(),
                };
            }
            if secondary_button(ui, palette, "Batal", true).clicked() {
                *action = DownloadOptionsAction::Close;
            }
        });
    });
}

fn show_multi_preset_selector(
    ui: &mut Ui,
    palette: &SimpanPalette,
    id_salt: &str,
    selected: &mut MultiPresetKey,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Preset kualitas:")
                .size(13.0)
                .color(palette.text_secondary),
        );
        ComboBox::from_id_salt(id_salt)
            .selected_text(selected.label())
            .width(210.0)
            .show_ui(ui, |ui| {
                for opt in MultiPresetKey::ALL {
                    ui.selectable_value(selected, opt, opt.label());
                }
            });
    });
}
