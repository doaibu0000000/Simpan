//! Modal pemilihan kualitas unduhan bergaya tabel bersih (Header thumbnail + durasi + TONTON,
//! tab garis bawah Video / Audio, daftar tabel 4 kolom format/codec/resolusi/ukuran + tombol SIMPAN,
//! serta dukungan pemilih Carousel Instagram/Threads dan Playlist YouTube).

use std::collections::HashSet;

use egui::{
    pos2, vec2, Align, ComboBox, Context, CornerRadius, Frame, Id, Layout, Margin, Modal, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
};

use crate::core::engine::carousel::CarouselMediaItem;
use crate::core::engine::formats::QualityPresetOption;
use crate::core::engine::playlist::{PlaylistEntry, PlaylistInfo};
use crate::core::formatters::{format_bytes, format_duration, format_subtitle_mode_label};
use crate::core::models::{
    DownloadQualityPreset, FormatOption, MediaInfo, Platform, SubtitleDownloadMode,
};
use crate::core::platform::ParsedPlatformUrl;
use crate::ui::icons::{
    close_circle_button, compact_save_button, paint_icon, primary_action_button, secondary_button,
    IconKind,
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
    WatchInBrowser(String),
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

/// Baris siap tampil pada tabel 4 kolom kualitas (Video / Audio).
struct FormatTableRow {
    ext_title: String,
    codec_subtitle: String,
    middle_spec: String,
    size_label: String,
    preset: DownloadQualityPreset,
    is_audio: bool,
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

/// Merender modal pemilihan kualitas bergaya bersih seperti referensi pengguna.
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

    let frame = modal_frame(palette)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::ZERO);

    let modal_resp = Modal::new(Id::unique("simpan_download_options_modal"))
        .backdrop_color(palette.backdrop)
        .frame(frame)
        .show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 40.0).clamp(480.0, 660.0);
            ui.set_width(max_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            let is_playlist_mode = state.playlist.is_some();
            let is_carousel_mode = !is_playlist_mode && state.carousel_items.len() > 1;

            // 1. Header media (thumbnail besar kiri + judul + pil durasi & TONTON + tombol tutup bundar kanan atas)
            Frame::NONE
                .inner_margin(Margin {
                    left: 18,
                    right: 16,
                    top: 16,
                    bottom: 14,
                })
                .show(ui, |ui| {
                    ui.set_width(max_w - 34.0);
                    show_clean_media_header(
                        ui,
                        palette,
                        state,
                        is_playlist_mode,
                        thumbnails,
                        proxy_url,
                        runtime,
                        &mut action,
                    );
                });

            paint_full_divider(ui, max_w, palette.border);

            if is_playlist_mode {
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        ui.set_width(max_w - 36.0);
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        show_playlist_picker(ui, palette, state, &mut action);
                    });
            } else if is_carousel_mode {
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        ui.set_width(max_w - 36.0);
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        show_carousel_picker(ui, palette, state, &mut action);
                    });
            } else {
                show_single_media_table_view(ui, max_w, palette, state, &mut action);
            }
        });

    if modal_resp.should_close() && matches!(action, DownloadOptionsAction::None) {
        action = DownloadOptionsAction::Close;
    }

    action
}

fn paint_full_divider(ui: &mut Ui, width: f32, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.center().y),
            pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, color),
    );
}

#[allow(clippy::too_many_arguments)]
fn show_clean_media_header(
    ui: &mut Ui,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    is_playlist_mode: bool,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
    action: &mut DownloadOptionsAction,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;

        // Thumbnail 16:9 besar di sebelah kiri
        let (thumb_rect, _) = ui.allocate_exact_size(vec2(174.0, 98.0), Sense::hover());
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(4), palette.surface_subtle);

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

        if let Some(handle) =
            thumb_url.and_then(|url| thumbnails.get_or_request(url, proxy_url, runtime, ui.ctx()))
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
                Rect::from_center_size(thumb_rect.center(), vec2(28.0, 28.0)),
                IconKind::Film,
                palette.text_muted,
            );
        }
        ui.painter().rect_stroke(
            thumb_rect,
            CornerRadius::same(4),
            Stroke::new(1.0, palette.border),
            StrokeKind::Inside,
        );

        // Kolom kanan: Judul + tombol tutup bundar + baris pil durasi & TONTON
        let right_w = (ui.available_width()).max(180.0);
        ui.allocate_ui_with_layout(vec2(right_w, 98.0), Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);

            // Baris judul + tombol tutup bundar kanan atas
            ui.horizontal_top(|ui| {
                let title_w = (right_w - 36.0).max(120.0);
                let title = if let Some(pl) = &state.playlist {
                    pl.title.as_str()
                } else if let Some(media) = &state.media {
                    media.title.as_str()
                } else {
                    "Media"
                };

                ui.allocate_ui_with_layout(
                    vec2(title_w, 46.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(title)
                                    .size(15.0)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .wrap(),
                        )
                        .on_hover_text(title);
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if close_circle_button(ui, palette, 28.0, "Tutup (Esc)").clicked() {
                        *action = DownloadOptionsAction::Close;
                    }
                });
            });

            // Baris pil ringkas: Durasi (`00:34`), tombol `TONTON`, info playlist/subtitle
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                if let Some(pl) = &state.playlist {
                    info_chip(
                        ui,
                        palette,
                        IconKind::Film,
                        &format!("{} / {} video", pl.available_count, pl.total_count),
                    );
                } else if let Some(media) = &state.media {
                    if let Some(dur) = format_duration(media.duration_seconds) {
                        info_chip(ui, palette, IconKind::Clock, &dur);
                    }

                    if clickable_chip(
                        ui,
                        palette,
                        IconKind::WatchScreen,
                        "TONTON",
                        "Buka tautan video di browser",
                    )
                    .clicked()
                    {
                        *action = DownloadOptionsAction::WatchInBrowser(media.url.clone());
                    }
                }

                let can_load_playlist = !is_playlist_mode
                    && state
                        .parsed_url
                        .as_ref()
                        .is_some_and(|p| p.platform == Platform::YouTube && p.has_playlist);

                if can_load_playlist {
                    let lbl = if state.is_loading_playlist {
                        "Memuat..."
                    } else {
                        "PLAYLIST"
                    };
                    if !state.is_loading_playlist
                        && clickable_chip(
                            ui,
                            palette,
                            IconKind::BatchList,
                            lbl,
                            "Muat seluruh video di playlist ini",
                        )
                        .clicked()
                    {
                        *action = DownloadOptionsAction::LoadFullPlaylist;
                    }
                }

                // Subtitle ringkas inline khusus bila media punya subtitle & tab Video aktif
                if !is_playlist_mode && state.active_tab == MediaTab::Videos {
                    if let Some(media) = &state.media {
                        if !media.subtitles.is_empty() {
                            ComboBox::from_id_salt("dl_opt_sub_mode_compact")
                                .selected_text(match state.subtitle_mode {
                                    SubtitleDownloadMode::None => "Subtitle: Tidak",
                                    SubtitleDownloadMode::SrtFile => "Subtitle: .SRT",
                                    SubtitleDownloadMode::Embed => "Subtitle: Tanam",
                                })
                                .width(126.0)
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
                                let selected_lang_lbl = media
                                    .subtitles
                                    .iter()
                                    .find(|s| s.lang == state.subtitle_lang)
                                    .map(|s| s.lang.clone())
                                    .unwrap_or_else(|| state.subtitle_lang.clone());
                                ComboBox::from_id_salt("dl_opt_sub_lang_compact")
                                    .selected_text(selected_lang_lbl)
                                    .width(74.0)
                                    .show_ui(ui, |ui| {
                                        for sub in &media.subtitles {
                                            let lbl = format!(
                                                "{} ({}){}",
                                                sub.label,
                                                sub.lang,
                                                if sub.is_auto_generated {
                                                    " · Auto"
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
                        }
                    }
                }
            });
        });
    });
}

fn info_chip(ui: &mut Ui, palette: &SimpanPalette, icon: IconKind, label: &str) {
    Frame::NONE
        .fill(palette.surface_subtle)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_icon(ui.painter(), r, icon, palette.text_secondary);
                ui.label(
                    RichText::new(label)
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
            });
        });
}

fn clickable_chip(
    ui: &mut Ui,
    palette: &SimpanPalette,
    icon: IconKind,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let resp = Frame::NONE
        .fill(palette.surface_subtle)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_icon(ui.painter(), r, icon, palette.text_secondary);
                ui.label(
                    RichText::new(label)
                        .size(12.0)
                        .strong()
                        .color(palette.text_primary),
                );
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip);

    if resp.hovered() {
        ui.painter().rect_stroke(
            resp.rect,
            CornerRadius::same(6),
            Stroke::new(1.0, palette.accent),
            StrokeKind::Inside,
        );
    }

    resp
}

fn show_single_media_table_view(
    ui: &mut Ui,
    max_w: f32,
    palette: &SimpanPalette,
    state: &mut DownloadOptionsState,
    action: &mut DownloadOptionsAction,
) {
    // 2. Tab garis bawah Video / Audio (tanpa kotak tebal, garis indikator aktif di bawah)
    Frame::NONE
        .inner_margin(Margin {
            left: 18,
            right: 18,
            top: 4,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_width(max_w - 36.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                for (tab, label) in [(MediaTab::Videos, "Video"), (MediaTab::Audio, "Audio")] {
                    let active = state.active_tab == tab;
                    let text_col = if active {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    };

                    let tab_resp = ui
                        .allocate_ui_with_layout(
                            vec2(78.0, 38.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (icon_r, _) =
                                    ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                paint_icon(ui.painter(), icon_r, IconKind::DownloadTray, text_col);
                                let lbl = RichText::new(label).size(13.5).color(text_col);
                                ui.label(if active { lbl.strong() } else { lbl });
                            },
                        )
                        .response
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                    if active {
                        let r = tab_resp.rect;
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                pos2(r.left() - 2.0, r.bottom() - 2.5),
                                pos2(r.right() + 2.0, r.bottom()),
                            ),
                            CornerRadius::same(2),
                            palette.accent,
                        );
                    }

                    if tab_resp.clicked() {
                        state.active_tab = tab;
                    }
                }
            });
        });

    paint_full_divider(ui, max_w, palette.border);

    // 3. Susun baris tabel 4 kolom bersih dari daftar format asli yt-dlp
    let rows = build_format_table_rows(state);
    let is_auto_sub = state
        .media
        .as_ref()
        .and_then(|m| m.subtitles.iter().find(|s| s.lang == state.subtitle_lang))
        .is_some_and(|s| s.is_auto_generated);

    let scroll_max_h = (ui.ctx().content_rect().height() - 250.0).clamp(300.0, 440.0);
    let desired_h = if rows.is_empty() {
        80.0
    } else {
        (rows.len() as f32 * 55.0 + 8.0).min(scroll_max_h)
    };

    ScrollArea::vertical()
        .min_scrolled_height(desired_h)
        .max_height(scroll_max_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(max_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            if rows.is_empty() {
                Frame::NONE
                    .inner_margin(Margin::symmetric(20, 28))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Tidak ada format yang tersedia untuk kategori ini.")
                                    .size(13.5)
                                    .color(palette.text_muted),
                            );
                        });
                    });
                return;
            }

            let row_count = rows.len();
            let row_h = 54.0;
            let btn_w = 88.0;
            let btn_h = 32.0;

            for (idx, row) in rows.into_iter().enumerate() {
                let (row_rect, _) = ui.allocate_exact_size(vec2(max_w, row_h), Sense::hover());

                if ui.is_rect_visible(row_rect) {
                    if ui.rect_contains_pointer(row_rect) {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::ZERO,
                            palette.surface_hover.gamma_multiply(0.42),
                        );
                    }

                    let pad_x = 20.0;
                    let content_left = row_rect.left() + pad_x;
                    let content_right = row_rect.right() - pad_x;
                    let usable_w = (content_right - content_left - btn_w - 12.0).max(200.0);

                    let col1_x = content_left;
                    let col2_x = content_left + (usable_w * 0.42);
                    let col3_x = content_left + (usable_w * 0.72);
                    let cy = row_rect.center().y;

                    // Kolom 1: Format (tebal) + Codec (kecil redup)
                    ui.painter().text(
                        pos2(col1_x, cy - 8.5),
                        egui::Align2::LEFT_CENTER,
                        &row.ext_title,
                        egui::FontId::proportional(14.0),
                        palette.text_primary,
                    );
                    let codec_display = if row.codec_subtitle.chars().count() > 24 {
                        let cut: String = row.codec_subtitle.chars().take(23).collect();
                        format!("{cut}…")
                    } else {
                        row.codec_subtitle.clone()
                    };
                    ui.painter().text(
                        pos2(col1_x, cy + 9.5),
                        egui::Align2::LEFT_CENTER,
                        codec_display,
                        egui::FontId::proportional(11.5),
                        palette.text_muted,
                    );

                    // Kolom 2: Resolusi tepat (mis. 1080x1920) atau bitrate audio
                    ui.painter().text(
                        pos2(col2_x, cy),
                        egui::Align2::LEFT_CENTER,
                        &row.middle_spec,
                        egui::FontId::proportional(13.5),
                        palette.text_primary,
                    );

                    // Kolom 3: Ukuran berkas (mis. 6,8 MB)
                    ui.painter().text(
                        pos2(col3_x, cy),
                        egui::Align2::LEFT_CENTER,
                        &row.size_label,
                        egui::FontId::proportional(13.5),
                        palette.text_primary,
                    );

                    // Kolom 4: Tombol SIMPAN solid rata kanan
                    let btn_rect = Rect::from_min_size(
                        pos2(content_right - btn_w, cy - btn_h * 0.5),
                        vec2(btn_w, btn_h),
                    );
                    let mut btn_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
                    if compact_save_button(&mut btn_ui, palette, "SIMPAN", btn_w, btn_h).clicked() {
                        *action = DownloadOptionsAction::SelectSingle(SingleFormatChoice {
                            preset: row.preset,
                            subtitle_mode: if row.is_audio {
                                SubtitleDownloadMode::None
                            } else {
                                state.subtitle_mode
                            },
                            subtitle_lang: if !row.is_audio
                                && state.subtitle_mode != SubtitleDownloadMode::None
                            {
                                Some(state.subtitle_lang.clone())
                            } else {
                                None
                            },
                            include_auto_subtitles: is_auto_sub,
                            custom_filename_stem: None,
                        });
                    }
                }

                // Garis pemisah tipis antar baris
                if idx + 1 < row_count {
                    let divider_color = palette.border.gamma_multiply(0.75);
                    let (drect, _) = ui.allocate_exact_size(vec2(max_w, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            pos2(drect.left() + 20.0, drect.center().y),
                            pos2(drect.right() - 20.0, drect.center().y),
                        ],
                        Stroke::new(1.0, divider_color),
                    );
                }
            }

            ui.add_space(6.0);
        });
}

fn build_format_table_rows(state: &DownloadOptionsState) -> Vec<FormatTableRow> {
    let want_audio = state.active_tab == MediaTab::Audio;
    let Some(media) = &state.media else {
        return Vec::new();
    };

    let has_any_audio = media.formats.iter().any(|f| f.has_audio || f.is_audio_only);
    let best_audio_bytes = media
        .formats
        .iter()
        .filter(|f| f.is_audio_only)
        .filter_map(|f| f.filesize_bytes)
        .max();

    if !want_audio {
        let video_formats: Vec<&FormatOption> =
            media.formats.iter().filter(|f| !f.is_audio_only).collect();

        if !video_formats.is_empty() {
            return video_formats
                .into_iter()
                .map(|fmt| {
                    let ext_title = fmt.extension.to_ascii_lowercase();
                    let codec_subtitle = fmt
                        .vcodec
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| {
                            if fmt.has_audio {
                                "Video + Audio".to_string()
                            } else {
                                format!("Format #{}", fmt.format_id)
                            }
                        });

                    let middle_spec = match (fmt.width, fmt.height) {
                        (Some(w), Some(h)) => format!("{w}x{h}"),
                        _ => fmt
                            .resolution
                            .clone()
                            .unwrap_or_else(|| "Terbaik".to_string()),
                    };

                    let total_bytes = if fmt.has_audio {
                        fmt.filesize_bytes
                    } else {
                        match (fmt.filesize_bytes, best_audio_bytes) {
                            (Some(v), Some(a)) => Some(v.saturating_add(a)),
                            (Some(v), None) => Some(v),
                            (None, _) => None,
                        }
                    };
                    let size_label = format_bytes(total_bytes).unwrap_or_else(|| "—".to_string());

                    // Untuk stream video adaptif tanpa audio (DASH YouTube), gabungkan otomatis dengan audio terbaik
                    let selector = if !fmt.has_audio && has_any_audio {
                        format!("{}+ba/{}", fmt.format_id, fmt.format_id)
                    } else {
                        fmt.format_id.clone()
                    };

                    FormatTableRow {
                        ext_title,
                        codec_subtitle,
                        middle_spec,
                        size_label,
                        preset: DownloadQualityPreset::Custom(selector),
                        is_audio: false,
                    }
                })
                .collect();
        }

        // Fallback jika extractor tidak mengembalikan daftar `formats` rinci
        return state
            .presets
            .iter()
            .filter(|p| !p.is_audio_only)
            .map(|p| FormatTableRow {
                ext_title: p.extension.to_ascii_lowercase(),
                codec_subtitle: p.label.clone(),
                middle_spec: p
                    .resolution
                    .clone()
                    .unwrap_or_else(|| "Terbaik".to_string()),
                size_label: format_bytes(p.estimated_filesize_bytes)
                    .unwrap_or_else(|| "—".to_string()),
                preset: p.preset.clone(),
                is_audio: false,
            })
            .collect();
    }

    // Tab Audio: tampilkan opsi konversi MP3/M4A (FFmpeg) + stream audio asli dari yt-dlp
    let mut rows = Vec::new();

    for p in state.presets.iter().filter(|p| p.is_audio_only) {
        let codec_sub = match p.preset {
            DownloadQualityPreset::AudioMp3 => "Ekstraksi MP3 (FFmpeg)".to_string(),
            DownloadQualityPreset::AudioM4a => "Ekstraksi AAC (FFmpeg)".to_string(),
            _ => p.description.clone(),
        };
        rows.push(FormatTableRow {
            ext_title: p.extension.to_ascii_lowercase(),
            codec_subtitle: codec_sub,
            middle_spec: "Terbaik".to_string(),
            size_label: format_bytes(p.estimated_filesize_bytes).unwrap_or_else(|| "—".to_string()),
            preset: p.preset.clone(),
            is_audio: true,
        });
    }

    for fmt in media.formats.iter().filter(|f| f.is_audio_only) {
        let codec_sub = fmt
            .acodec
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Format #{}", fmt.format_id));
        let bitrate_lbl = fmt
            .bitrate_kbps
            .map(|kbps| format!("{kbps} kbps"))
            .unwrap_or_else(|| "Audio asli".to_string());
        rows.push(FormatTableRow {
            ext_title: fmt.extension.to_ascii_lowercase(),
            codec_subtitle: codec_sub,
            middle_spec: bitrate_lbl,
            size_label: format_bytes(fmt.filesize_bytes).unwrap_or_else(|| "—".to_string()),
            preset: DownloadQualityPreset::Custom(fmt.format_id.clone()),
            is_audio: true,
        });
    }

    rows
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
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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

    ScrollArea::vertical()
        .max_height(260.0)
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
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                            });
                        });
                    });
            }
        });

    show_multi_preset_selector(ui, palette, "carousel_preset", &mut state.multi_preset);

    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = state.selected_carousel_indexes.len();
            if primary_action_button(
                ui,
                palette,
                IconKind::DownloadTray,
                &format!("Simpan {count} item"),
                136.0,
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

    let needle = state.playlist_filter.trim().to_lowercase();

    ScrollArea::vertical()
        .max_height(260.0)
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

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(dur) = format_duration(entry.duration_seconds) {
                                    ui.label(
                                        RichText::new(dur).size(11.5).color(palette.text_muted),
                                    );
                                }
                            });
                        });
                    });
            }
        });

    show_multi_preset_selector(ui, palette, "playlist_preset", &mut state.multi_preset);

    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = state.selected_playlist_ids.len();
            if primary_action_button(
                ui,
                palette,
                IconKind::DownloadTray,
                &format!("Simpan {count} video"),
                142.0,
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
