use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::core::engine::metadata::{RawYtDlpFormat, RawYtDlpMetadata, RawYtDlpSubtitleTrack};
use crate::core::models::{
    DownloadQualityPreset, FormatOption, MediaInfo, MediaKind, Platform, SubtitleTrack,
};
use crate::core::platform::facebook::{
    extract_facebook_page_name, format_facebook_clean_title, is_facebook_reel_url,
};
use crate::core::platform::pinterest::format_pinterest_clean_title;
use crate::core::platform::tiktok::{extract_tiktok_handle, format_tiktok_clean_title};
use crate::core::platform::x::{extract_x_handle, format_x_clean_title, is_likely_x_animated_gif};
use crate::core::platform::ParsedPlatformUrl;

const NON_MEDIA_EXTENSIONS: [&str; 9] = [
    "mhtml", "jpg", "jpeg", "png", "webp", "vtt", "srt", "json", "ttml",
];

const VIDEO_EXTENSIONS: [&str; 7] = ["mp4", "webm", "mkv", "mov", "flv", "3gp", "gif"];
const AUDIO_EXTENSIONS: [&str; 7] = ["m4a", "mp3", "opus", "ogg", "aac", "wav", "flac"];

/// Memeriksa apakah daftar format merepresentasikan GIF animasi atau video pendek tanpa audio
/// (sering ditemui pada GIF X/Twitter dan Video/GIF Pin Pinterest).
pub fn is_silent_short_video_or_gif(formats: &[FormatOption]) -> bool {
    if formats.is_empty() {
        return false;
    }

    if formats
        .iter()
        .any(|f| f.extension.eq_ignore_ascii_case("gif"))
    {
        return true;
    }

    let has_video = formats.iter().any(|f| !f.is_audio_only && f.has_video);
    let has_any_audio = formats.iter().any(|f| f.has_audio || f.is_audio_only);
    has_video && !has_any_audio
}

/// Opsi preset kualitas siap pakai untuk UI pemilih kualitas beserta estimasi ukuran file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityPresetOption {
    pub preset: DownloadQualityPreset,
    pub label: String,
    pub description: String,
    pub resolution: Option<String>,
    pub extension: String,
    pub is_audio_only: bool,
    pub estimated_filesize_bytes: Option<u64>,
    pub matched_format_id: Option<String>,
}

/// Mengonversi metadata mentah `yt-dlp` bersama hasil deteksi URL menjadi domain model `MediaInfo`.
pub fn normalize_media_info(raw: &RawYtDlpMetadata, parsed_url: &ParsedPlatformUrl) -> MediaInfo {
    let mut formats = normalize_formats(&raw.formats);
    let subtitles = normalize_subtitles(&raw.subtitles, &raw.automatic_captions);

    let id = non_empty_trimmed(Some(raw.id.as_str()))
        .or_else(|| non_empty_trimmed(parsed_url.content_id.as_deref()))
        .unwrap_or_else(|| "unknown".to_string());

    let url = non_empty_trimmed(raw.webpage_url.as_deref())
        .unwrap_or_else(|| parsed_url.normalized_url.clone());

    let uploader = non_empty_trimmed(raw.uploader.as_deref())
        .or_else(|| non_empty_trimmed(raw.channel.as_deref()))
        .or_else(|| non_empty_trimmed(raw.creator.as_deref()))
        .or_else(|| {
            non_empty_trimmed(raw.uploader_id.as_deref()).map(|uid| {
                if parsed_url.platform == Platform::X && !uid.starts_with('@') {
                    format!("@{uid}")
                } else {
                    uid
                }
            })
        })
        .or_else(|| match parsed_url.platform {
            Platform::TikTok => extract_tiktok_handle(&parsed_url.normalized_url),
            Platform::X => extract_x_handle(&parsed_url.normalized_url),
            Platform::Facebook => extract_facebook_page_name(&parsed_url.normalized_url),
            _ => None,
        });

    let duration_seconds = normalize_duration(raw.duration);

    // Lengkapi estimasi ukuran berkas dari bitrate × durasi bila yt-dlp tidak menyertakan filesize
    if let Some(dur) = duration_seconds.filter(|&d| d > 0) {
        for fmt in &mut formats {
            if fmt.filesize_bytes.is_none() {
                if let Some(kbps) = fmt.bitrate_kbps.filter(|&b| b > 0) {
                    fmt.filesize_bytes =
                        Some(u64::from(kbps).saturating_mul(125).saturating_mul(dur));
                }
            }
        }
    }

    let title = match parsed_url.platform {
        Platform::TikTok => {
            format_tiktok_clean_title(raw.title.as_deref(), uploader.as_deref(), Some(&id))
        }
        Platform::Facebook => format_facebook_clean_title(
            raw.title.as_deref(),
            raw.description.as_deref(),
            uploader.as_deref(),
            Some(&id),
            is_facebook_reel_url(&parsed_url.normalized_url),
        ),
        Platform::X => {
            let is_gif = is_likely_x_animated_gif(&formats, duration_seconds, raw.title.as_deref());
            format_x_clean_title(
                raw.title.as_deref(),
                raw.description.as_deref(),
                uploader.as_deref(),
                Some(&id),
                is_gif,
            )
        }
        Platform::Pinterest => {
            let is_gif = is_silent_short_video_or_gif(&formats);
            format_pinterest_clean_title(
                raw.title.as_deref(),
                raw.description.as_deref(),
                &parsed_url.original_url,
                uploader.as_deref(),
                Some(&id),
                is_gif,
            )
        }
        _ => non_empty_trimmed(raw.title.as_deref())
            .unwrap_or_else(|| format!("Media {}", parsed_url.platform.display_name())),
    };

    let thumbnail_url = non_empty_trimmed(raw.thumbnail.as_deref());
    let kind = infer_media_kind(raw, parsed_url, &formats);

    MediaInfo {
        id,
        url,
        platform: parsed_url.platform,
        kind,
        title,
        uploader,
        duration_seconds,
        thumbnail_url,
        formats,
        subtitles,
    }
}

/// Menormalisasi, menyaring, mendeduplikasi, dan mengurutkan daftar format mentah `yt-dlp`.
///
/// Format non-media (seperti storyboard `mhtml`) disingkirkan, lalu hasil diurutkan mulai dari
/// resolusi video tertinggi hingga format audio-only dengan bitrate tertinggi.
pub fn normalize_formats(raw_formats: &[RawYtDlpFormat]) -> Vec<FormatOption> {
    let mut video_candidates: HashMap<(u32, String, String, bool), RankedFormat> = HashMap::new();
    let mut audio_candidates: HashMap<(String, String, u32), RankedFormat> = HashMap::new();

    for raw in raw_formats {
        let Some(candidate) = parse_single_format(raw) else {
            continue;
        };

        if candidate.option.is_audio_only {
            let acodec_family = codec_family(candidate.option.acodec.as_deref());
            let key = (
                candidate.option.extension.clone(),
                acodec_family,
                candidate.bitrate_kbps,
            );
            match audio_candidates.get(&key) {
                Some(existing) if !candidate.is_better_than(existing) => {}
                _ => {
                    audio_candidates.insert(key, candidate);
                }
            }
        } else {
            let is_high_fps = candidate.option.fps.unwrap_or(0) >= 50;
            let vcodec_family = codec_family(candidate.option.vcodec.as_deref());
            let key = (
                candidate.height.unwrap_or(0),
                candidate.option.extension.clone(),
                vcodec_family,
                is_high_fps,
            );
            match video_candidates.get(&key) {
                Some(existing) if !candidate.is_better_than(existing) => {}
                _ => {
                    video_candidates.insert(key, candidate);
                }
            }
        }
    }

    let mut videos: Vec<RankedFormat> = video_candidates.into_values().collect();
    videos.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| b.option.fps.unwrap_or(0).cmp(&a.option.fps.unwrap_or(0)))
            .then_with(|| {
                video_ext_rank(&a.option.extension).cmp(&video_ext_rank(&b.option.extension))
            })
            .then_with(|| b.option.has_audio.cmp(&a.option.has_audio))
            .then_with(|| b.bitrate_kbps.cmp(&a.bitrate_kbps))
            .then_with(|| {
                b.option
                    .filesize_bytes
                    .unwrap_or(0)
                    .cmp(&a.option.filesize_bytes.unwrap_or(0))
            })
            .then_with(|| a.option.format_id.cmp(&b.option.format_id))
    });

    let mut audios: Vec<RankedFormat> = audio_candidates.into_values().collect();
    audios.sort_by(|a, b| {
        b.bitrate_kbps
            .cmp(&a.bitrate_kbps)
            .then_with(|| {
                audio_ext_rank(&a.option.extension).cmp(&audio_ext_rank(&b.option.extension))
            })
            .then_with(|| {
                b.option
                    .filesize_bytes
                    .unwrap_or(0)
                    .cmp(&a.option.filesize_bytes.unwrap_or(0))
            })
            .then_with(|| a.option.format_id.cmp(&b.option.format_id))
    });

    videos
        .into_iter()
        .chain(audios)
        .map(|entry| entry.option)
        .collect()
}

/// Membangun daftar preset kualitas siap pakai (`Best`, `1080p`, `720p`, `480p`, `Audio M4A`,
/// `Audio MP3`) lengkap dengan estimasi ukuran file bila tersedia.
pub fn build_quality_presets(formats: &[FormatOption]) -> Vec<QualityPresetOption> {
    let videos: Vec<&FormatOption> = formats.iter().filter(|f| !f.is_audio_only).collect();
    let audios: Vec<&FormatOption> = formats.iter().filter(|f| f.is_audio_only).collect();

    let best_audio = pick_best_audio(&audios, None);
    let best_m4a = pick_best_audio(&audios, Some("m4a")).or(best_audio);
    let best_mp3 = pick_best_audio(&audios, Some("mp3")).or(best_audio);
    let best_audio_bytes = best_audio.and_then(|a| a.filesize_bytes);

    let mut presets = Vec::new();

    if let Some(best_video) = pick_preferred_video(&videos) {
        let res_suffix = best_video
            .resolution
            .as_deref()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();

        presets.push(QualityPresetOption {
            preset: DownloadQualityPreset::Best,
            label: format!("Kualitas Terbaik{res_suffix}"),
            description: "Otomatis memilih video & audio kualitas tertinggi".to_string(),
            resolution: best_video.resolution.clone(),
            extension: best_video.extension.clone(),
            is_audio_only: false,
            estimated_filesize_bytes: estimate_video_total_bytes(best_video, best_audio_bytes),
            matched_format_id: Some(best_video.format_id.clone()),
        });

        for (preset, target_label, min_h, max_h) in [
            (DownloadQualityPreset::P1080, "1080p Full HD", 900, 1150),
            (DownloadQualityPreset::P720, "720p HD", 650, 899),
            (DownloadQualityPreset::P480, "480p SD", 400, 649),
        ] {
            if let Some(matched) = pick_video_in_range(&videos, min_h, max_h) {
                presets.push(QualityPresetOption {
                    preset,
                    label: target_label.to_string(),
                    description: format!(
                        "Video {} ({})",
                        target_label,
                        matched.extension.to_uppercase()
                    ),
                    resolution: matched.resolution.clone(),
                    extension: matched.extension.clone(),
                    is_audio_only: false,
                    estimated_filesize_bytes: estimate_video_total_bytes(matched, best_audio_bytes),
                    matched_format_id: Some(matched.format_id.clone()),
                });
            }
        }
    } else if formats.is_empty() {
        presets.push(QualityPresetOption {
            preset: DownloadQualityPreset::Best,
            label: "Kualitas Terbaik".to_string(),
            description: "Otomatis memilih video & audio kualitas tertinggi".to_string(),
            resolution: None,
            extension: "mp4".to_string(),
            is_audio_only: false,
            estimated_filesize_bytes: None,
            matched_format_id: None,
        });
    }

    let has_any_audio_source =
        !audios.is_empty() || videos.iter().any(|v| v.has_audio) || formats.is_empty();

    if has_any_audio_source {
        presets.push(QualityPresetOption {
            preset: DownloadQualityPreset::AudioMp3,
            label: "Audio MP3".to_string(),
            description: "Ekstrak audio saja ke format MP3 via FFmpeg".to_string(),
            resolution: None,
            extension: "mp3".to_string(),
            is_audio_only: true,
            estimated_filesize_bytes: best_mp3.and_then(|a| a.filesize_bytes),
            matched_format_id: best_mp3.map(|a| a.format_id.clone()),
        });

        presets.push(QualityPresetOption {
            preset: DownloadQualityPreset::AudioM4a,
            label: "Audio M4A".to_string(),
            description: "Ekstrak audio saja ke format M4A (AAC)".to_string(),
            resolution: None,
            extension: "m4a".to_string(),
            is_audio_only: true,
            estimated_filesize_bytes: best_m4a.and_then(|a| a.filesize_bytes),
            matched_format_id: best_m4a.map(|a| a.format_id.clone()),
        });
    }

    presets
}

/// Versi sadar-platform dari `build_quality_presets` untuk menyempurnakan label dan deskripsi
/// khusus platform (seperti preset vertikal 9:16 dan ekstraksi Sound publik TikTok).
pub fn build_quality_presets_for_platform(
    formats: &[FormatOption],
    platform: Platform,
) -> Vec<QualityPresetOption> {
    let mut presets = build_quality_presets(formats);

    if platform == Platform::TikTok {
        for option in &mut presets {
            match option.preset {
                DownloadQualityPreset::Best => {
                    option.label = match option.resolution.as_deref() {
                        Some(res) => format!("Terbaik Vertikal ({res})"),
                        None => "Terbaik Vertikal TikTok".to_string(),
                    };
                    option.description =
                        "Video vertikal TikTok kualitas tertinggi (MP4 H.264)".to_string();
                }
                DownloadQualityPreset::P1080 => {
                    option.label = "1080p Vertikal HD".to_string();
                    option.description =
                        "Video vertikal 9:16 (1080x1920) format MP4 H.264".to_string();
                }
                DownloadQualityPreset::P720 => {
                    option.label = "720p Vertikal".to_string();
                    option.description =
                        "Video vertikal 9:16 (720x1280) hemat kuota (MP4)".to_string();
                }
                DownloadQualityPreset::P480 => {
                    option.label = "SD Vertikal (480p/576p)".to_string();
                    option.description =
                        "Video vertikal ukuran ringan untuk berbagi cepat (MP4)".to_string();
                }
                DownloadQualityPreset::AudioMp3 => {
                    option.label = "Sound TikTok MP3".to_string();
                    option.description =
                        "Ekstrak sound publik TikTok ke MP3 dengan metadata & penamaan rapi"
                            .to_string();
                }
                DownloadQualityPreset::AudioM4a => {
                    option.label = "Sound TikTok M4A".to_string();
                    option.description =
                        "Ekstrak sound publik TikTok ke M4A (AAC) dengan metadata & cover"
                            .to_string();
                }
                DownloadQualityPreset::Custom(_) => {}
            }
        }
    } else if matches!(
        platform,
        Platform::Facebook | Platform::X | Platform::Pinterest
    ) {
        let is_silent_gif = is_silent_short_video_or_gif(formats);
        for option in &mut presets {
            if option.preset == DownloadQualityPreset::Best {
                if is_silent_gif {
                    option.label = match option.resolution.as_deref() {
                        Some(res) => format!("GIF / Video Pendek ({res})"),
                        None => "GIF / Video Pendek Terbaik".to_string(),
                    };
                    option.description =
                        "Klip GIF / video pendek tanpa trek audio (MP4/GIF asli)".to_string();
                } else if platform == Platform::Pinterest {
                    option.description =
                        "Video Pin publik kualitas tertinggi (MP4 H.264)".to_string();
                } else if platform == Platform::X {
                    option.description =
                        "Video publik X (Twitter) kualitas tertinggi (MP4)".to_string();
                } else if platform == Platform::Facebook {
                    option.description =
                        "Video / Reel publik Facebook kualitas tertinggi (MP4)".to_string();
                }
            }
        }
    }

    presets
}

/// Menormalisasi subtitle manual (`subtitles`) dan otomatis (`automatic_captions`) dari `yt-dlp`.
///
/// Subtitle manual diprioritaskan di atas auto-generated untuk kode bahasa yang sama, entri
/// non-subtitle seperti `live_chat` dibuang, lalu hasilnya diurutkan secara deterministik.
pub fn normalize_subtitles(
    manual: &HashMap<String, Vec<RawYtDlpSubtitleTrack>>,
    automatic: &HashMap<String, Vec<RawYtDlpSubtitleTrack>>,
) -> Vec<SubtitleTrack> {
    let mut by_lang: BTreeMap<String, SubtitleTrack> = BTreeMap::new();

    for (lang, tracks) in automatic {
        if let Some(track) = build_subtitle_track(lang, tracks, true) {
            by_lang.insert(track.lang.to_ascii_lowercase(), track);
        }
    }

    // Subtitle manual menimpa auto-generated untuk bahasa yang sama.
    for (lang, tracks) in manual {
        if let Some(track) = build_subtitle_track(lang, tracks, false) {
            by_lang.insert(track.lang.to_ascii_lowercase(), track);
        }
    }

    let mut result: Vec<SubtitleTrack> = by_lang.into_values().collect();
    result.sort_by(|a, b| {
        a.is_auto_generated
            .cmp(&b.is_auto_generated)
            .then_with(|| subtitle_priority(&a.lang).cmp(&subtitle_priority(&b.lang)))
            .then_with(|| {
                a.lang
                    .to_ascii_lowercase()
                    .cmp(&b.lang.to_ascii_lowercase())
            })
    });

    result
}

fn subtitle_priority(lang: &str) -> u8 {
    match lang.to_ascii_lowercase().as_str() {
        "id" | "in" => 0,
        "en" | "en-us" | "en-gb" | "en-orig" => 1,
        "ms" => 2,
        _ => 3,
    }
}

#[derive(Debug, Clone)]
struct RankedFormat {
    option: FormatOption,
    height: Option<u32>,
    bitrate_kbps: u32,
}

impl RankedFormat {
    fn is_better_than(&self, other: &Self) -> bool {
        (
            self.option.has_audio,
            self.option.filesize_bytes.is_some(),
            self.option.fps.unwrap_or(0),
            self.bitrate_kbps,
            self.option.filesize_bytes.unwrap_or(0),
        ) > (
            other.option.has_audio,
            other.option.filesize_bytes.is_some(),
            other.option.fps.unwrap_or(0),
            other.bitrate_kbps,
            other.option.filesize_bytes.unwrap_or(0),
        )
    }
}

fn parse_single_format(raw: &RawYtDlpFormat) -> Option<RankedFormat> {
    let format_id = raw.format_id.trim();
    if format_id.is_empty() {
        return None;
    }

    let ext_raw = raw
        .ext
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if let Some(ext) = ext_raw.as_deref() {
        if NON_MEDIA_EXTENSIONS.contains(&ext) {
            return None;
        }
    }

    if let Some(note) = raw.format_note.as_deref() {
        if note.to_ascii_lowercase().contains("storyboard") {
            return None;
        }
    }

    let resolution_is_audio_only = raw
        .resolution
        .as_deref()
        .map(|r| r.trim().eq_ignore_ascii_case("audio only"))
        .unwrap_or(false);

    let has_video = match raw.vcodec.as_deref() {
        Some(v) => codec_is_present(v),
        None => {
            !resolution_is_audio_only
                && (raw.height.is_some()
                    || raw.width.is_some()
                    || ext_raw
                        .as_deref()
                        .map(|e| VIDEO_EXTENSIONS.contains(&e))
                        .unwrap_or(false))
        }
    };

    let is_gif_ext = ext_raw.as_deref() == Some("gif");

    let has_audio = match raw.acodec.as_deref() {
        Some(a) => !is_gif_ext && codec_is_present(a),
        None => {
            !is_gif_ext
                && (raw.abr.is_some()
                    || ext_raw
                        .as_deref()
                        .map(|e| AUDIO_EXTENSIONS.contains(&e))
                        .unwrap_or(false)
                    || (has_video && raw.vcodec.is_none()))
        }
    };

    if !has_video && !has_audio {
        return None;
    }

    let is_audio_only = !has_video && has_audio;
    let extension = ext_raw.unwrap_or_else(|| {
        if is_audio_only {
            "m4a".to_string()
        } else {
            "mp4".to_string()
        }
    });

    let height = if is_audio_only {
        None
    } else {
        extract_effective_height(raw)
    };

    let resolution = height.map(|h| format!("{h}p"));

    let fps = if is_audio_only {
        None
    } else {
        raw.fps
            .filter(|f| f.is_finite() && *f > 0.0)
            .map(|f| f.round() as u32)
    };

    let filesize_bytes = raw
        .filesize
        .filter(|&b| b > 0)
        .or_else(|| raw.filesize_approx.filter(|&b| b > 0));

    let bitrate_raw = if is_audio_only {
        raw.abr.or(raw.tbr)
    } else {
        raw.tbr.or(raw.vbr)
    };
    let bitrate_kbps = bitrate_raw
        .filter(|b| b.is_finite() && *b > 0.0)
        .map(|b| b.round() as u32)
        .unwrap_or(0);

    let label = build_format_label(
        is_audio_only,
        resolution.as_deref(),
        &extension,
        fps,
        bitrate_kbps,
    );

    let vcodec = raw
        .vcodec
        .as_deref()
        .map(str::trim)
        .filter(|c| codec_is_present(c))
        .map(ToString::to_string);
    let acodec = raw
        .acodec
        .as_deref()
        .map(str::trim)
        .filter(|c| !is_gif_ext && codec_is_present(c))
        .map(ToString::to_string);

    let (raw_width, raw_height) = if is_audio_only {
        (None, None)
    } else {
        (raw.width.filter(|&w| w > 0), raw.height.filter(|&h| h > 0))
    };

    Some(RankedFormat {
        option: FormatOption {
            format_id: format_id.to_string(),
            label,
            extension,
            resolution,
            width: raw_width,
            height: raw_height,
            vcodec,
            acodec,
            bitrate_kbps: (bitrate_kbps > 0).then_some(bitrate_kbps),
            fps,
            filesize_bytes,
            has_video,
            has_audio,
            is_audio_only,
        },
        height,
        bitrate_kbps,
    })
}

fn codec_family(codec: Option<&str>) -> String {
    codec
        .and_then(|c| c.split('.').next())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn build_format_label(
    is_audio_only: bool,
    resolution: Option<&str>,
    extension: &str,
    fps: Option<u32>,
    bitrate_kbps: u32,
) -> String {
    let ext_upper = extension.to_ascii_uppercase();

    if is_audio_only {
        if bitrate_kbps > 0 {
            format!("Audio {ext_upper} ({bitrate_kbps}kbps)")
        } else {
            format!("Audio {ext_upper}")
        }
    } else {
        let base = match resolution {
            Some(res) => format!("{res} {ext_upper}"),
            None => format!("Video {ext_upper}"),
        };

        match fps {
            Some(f) if f >= 50 => format!("{base} ({f}fps)"),
            _ => base,
        }
    }
}

fn codec_is_present(codec: &str) -> bool {
    let normalized = codec.trim().to_ascii_lowercase();
    !normalized.is_empty() && normalized != "none" && normalized != "null"
}

fn extract_effective_height(raw: &RawYtDlpFormat) -> Option<u32> {
    match (raw.width, raw.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(w.min(h)),
        (_, Some(h)) if h > 0 => Some(h),
        _ => parse_height_from_resolution_text(raw.resolution.as_deref())
            .or_else(|| parse_height_from_resolution_text(raw.format_note.as_deref())),
    }
}

fn parse_height_from_resolution_text(text: Option<&str>) -> Option<u32> {
    let trimmed = text?.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "audio only" {
        return None;
    }

    if let Some((w_str, h_str)) = trimmed.split_once('x') {
        if let (Ok(w), Ok(h)) = (w_str.parse::<u32>(), h_str.parse::<u32>()) {
            if w > 0 && h > 0 {
                return Some(w.min(h));
            }
        }
    }

    if let Some(p_prefix) = trimmed.split_whitespace().next() {
        let digits: String = p_prefix
            .strip_suffix('p')
            .or_else(|| {
                p_prefix
                    .split('p')
                    .next()
                    .filter(|_| p_prefix.contains('p'))
            })
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(h) = digits.parse::<u32>() {
            if h >= 144 {
                return Some(h);
            }
        }
    }

    None
}

fn parse_resolution_number(option: &FormatOption) -> Option<u32> {
    option
        .resolution
        .as_deref()?
        .strip_suffix('p')?
        .parse::<u32>()
        .ok()
}

fn pick_preferred_video<'a>(videos: &[&'a FormatOption]) -> Option<&'a FormatOption> {
    let max_height = videos
        .iter()
        .filter_map(|v| parse_resolution_number(v))
        .max();

    match max_height {
        Some(h) => videos
            .iter()
            .copied()
            .filter(|v| parse_resolution_number(v) == Some(h))
            .min_by_key(|v| video_ext_rank(&v.extension))
            .or_else(|| videos.first().copied()),
        None => videos.first().copied(),
    }
}

fn pick_video_in_range<'a>(
    videos: &[&'a FormatOption],
    min_height: u32,
    max_height: u32,
) -> Option<&'a FormatOption> {
    videos
        .iter()
        .copied()
        .filter(|v| {
            parse_resolution_number(v)
                .map(|h| (min_height..=max_height).contains(&h))
                .unwrap_or(false)
        })
        .min_by(|a, b| {
            let ha = parse_resolution_number(a).unwrap_or(0);
            let hb = parse_resolution_number(b).unwrap_or(0);
            hb.cmp(&ha)
                .then_with(|| video_ext_rank(&a.extension).cmp(&video_ext_rank(&b.extension)))
                .then_with(|| b.has_audio.cmp(&a.has_audio))
        })
}

fn pick_best_audio<'a>(
    audios: &[&'a FormatOption],
    preferred_ext: Option<&str>,
) -> Option<&'a FormatOption> {
    if let Some(ext) = preferred_ext {
        if let Some(matched) = audios
            .iter()
            .copied()
            .find(|a| a.extension.eq_ignore_ascii_case(ext))
        {
            return Some(matched);
        }
    }
    audios.first().copied()
}

fn estimate_video_total_bytes(video: &FormatOption, best_audio_bytes: Option<u64>) -> Option<u64> {
    if video.has_audio {
        return video.filesize_bytes;
    }

    match (video.filesize_bytes, best_audio_bytes) {
        (Some(v), Some(a)) => Some(v.saturating_add(a)),
        (Some(v), None) => Some(v),
        (None, _) => None,
    }
}

fn build_subtitle_track(
    raw_lang: &str,
    tracks: &[RawYtDlpSubtitleTrack],
    is_auto_generated: bool,
) -> Option<SubtitleTrack> {
    let lang = raw_lang.trim();
    if lang.is_empty() || lang.eq_ignore_ascii_case("live_chat") || tracks.is_empty() {
        return None;
    }

    let label = tracks
        .iter()
        .find_map(|t| non_empty_trimmed(t.name.as_deref()))
        .unwrap_or_else(|| fallback_language_label(lang));

    Some(SubtitleTrack {
        lang: lang.to_string(),
        label,
        is_auto_generated,
    })
}

fn fallback_language_label(lang: &str) -> String {
    match lang.to_ascii_lowercase().as_str() {
        "id" | "in" => "Indonesian".to_string(),
        "en" | "en-us" | "en-gb" => "English".to_string(),
        "en-orig" => "English (Original)".to_string(),
        "ms" => "Bahasa Melayu".to_string(),
        "ja" => "Japanese".to_string(),
        "ko" => "Korean".to_string(),
        "es" => "Spanish".to_string(),
        "fr" => "French".to_string(),
        "de" => "German".to_string(),
        "pt" | "pt-br" => "Portuguese".to_string(),
        "zh" | "zh-hans" | "zh-hant" => "Chinese".to_string(),
        "ar" => "Arabic".to_string(),
        _ => lang.to_ascii_uppercase(),
    }
}

fn infer_media_kind(
    raw: &RawYtDlpMetadata,
    parsed_url: &ParsedPlatformUrl,
    formats: &[FormatOption],
) -> MediaKind {
    if raw
        .entry_type
        .as_deref()
        .map(|t| t.eq_ignore_ascii_case("playlist"))
        .unwrap_or(false)
    {
        return MediaKind::Playlist;
    }

    if parsed_url.kind_hint == MediaKind::Carousel {
        return MediaKind::Carousel;
    }

    if !formats.is_empty() && formats.iter().all(|f| f.is_audio_only) {
        return MediaKind::Audio;
    }

    parsed_url.kind_hint
}

fn normalize_duration(duration: Option<f64>) -> Option<u64> {
    duration
        .filter(|d| d.is_finite() && *d >= 0.0)
        .map(|d| d.round() as u64)
}

fn non_empty_trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn video_ext_rank(ext: &str) -> u8 {
    match ext {
        "mp4" => 0,
        "webm" => 1,
        "mkv" => 2,
        _ => 3,
    }
}

fn audio_ext_rank(ext: &str) -> u8 {
    match ext {
        "m4a" => 0,
        "mp3" => 1,
        "opus" => 2,
        "webm" => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::Platform;

    fn sample_parsed_url(platform: Platform, kind_hint: MediaKind) -> ParsedPlatformUrl {
        ParsedPlatformUrl {
            platform,
            original_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            normalized_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            content_id: Some("dQw4w9WgXcQ".to_string()),
            kind_hint,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn raw_video(
        id: &str,
        ext: &str,
        width: u32,
        height: u32,
        fps: Option<f64>,
        acodec: &str,
        filesize: Option<u64>,
        tbr: Option<f64>,
    ) -> RawYtDlpFormat {
        RawYtDlpFormat {
            format_id: id.to_string(),
            ext: Some(ext.to_string()),
            width: Some(width),
            height: Some(height),
            fps,
            vcodec: Some("avc1".to_string()),
            acodec: Some(acodec.to_string()),
            filesize,
            tbr,
            ..Default::default()
        }
    }

    fn raw_audio(id: &str, ext: &str, abr: f64, filesize_approx: Option<u64>) -> RawYtDlpFormat {
        RawYtDlpFormat {
            format_id: id.to_string(),
            ext: Some(ext.to_string()),
            vcodec: Some("none".to_string()),
            acodec: Some("mp4a".to_string()),
            abr: Some(abr),
            filesize_approx,
            ..Default::default()
        }
    }

    #[test]
    fn normalize_formats_filters_storyboards_deduplicates_and_sorts() {
        let raw_formats = vec![
            RawYtDlpFormat {
                format_id: "sb0".to_string(),
                ext: Some("mhtml".to_string()),
                format_note: Some("storyboard".to_string()),
                vcodec: Some("none".to_string()),
                acodec: Some("none".to_string()),
                ..Default::default()
            },
            raw_audio("139", "m4a", 48.0, Some(1_000_000)),
            raw_video(
                "135",
                "mp4",
                854,
                480,
                Some(30.0),
                "none",
                Some(8_000_000),
                Some(800.0),
            ),
            raw_video(
                "22",
                "mp4",
                1280,
                720,
                Some(30.0),
                "mp4a",
                Some(15_000_000),
                Some(1500.0),
            ),
            // Duplikat 1080p 60fps MP4 — bitrate lebih tinggi harus menang.
            raw_video(
                "299-low",
                "mp4",
                1920,
                1080,
                Some(60.0),
                "none",
                Some(28_000_000),
                Some(3200.0),
            ),
            raw_video(
                "299",
                "mp4",
                1920,
                1080,
                Some(60.0),
                "none",
                Some(35_000_000),
                Some(4500.0),
            ),
            raw_video(
                "248",
                "webm",
                1920,
                1080,
                Some(30.0),
                "none",
                Some(25_000_000),
                Some(2400.0),
            ),
            raw_audio("140", "m4a", 128.4, Some(3_200_000)),
        ];

        let normalized = normalize_formats(&raw_formats);

        // Storyboard & duplikat 299-low tersaring -> tersisa 6 format.
        assert_eq!(normalized.len(), 6);

        // Urutan video tertinggi (1080p 60fps MP4 -> 1080p WebM -> 720p MP4 -> 480p MP4)
        assert_eq!(normalized[0].format_id, "299");
        assert_eq!(normalized[0].label, "1080p MP4 (60fps)");
        assert_eq!(normalized[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(normalized[0].width, Some(1920));
        assert_eq!(normalized[0].height, Some(1080));
        assert_eq!(normalized[0].vcodec.as_deref(), Some("avc1"));
        assert_eq!(normalized[0].fps, Some(60));
        assert!(
            normalized[0].has_video && !normalized[0].has_audio && !normalized[0].is_audio_only
        );

        assert_eq!(normalized[1].format_id, "248");
        assert_eq!(normalized[1].label, "1080p WEBM");

        assert_eq!(normalized[2].format_id, "22");
        assert_eq!(normalized[2].label, "720p MP4");
        assert!(normalized[2].has_video && normalized[2].has_audio);

        assert_eq!(normalized[3].format_id, "135");
        assert_eq!(normalized[3].label, "480p MP4");

        // Audio-only di bagian akhir, diurutkan bitrate tertinggi dulu
        assert_eq!(normalized[4].format_id, "140");
        assert_eq!(normalized[4].label, "Audio M4A (128kbps)");
        assert!(normalized[4].is_audio_only);
        assert_eq!(normalized[4].filesize_bytes, Some(3_200_000));

        assert_eq!(normalized[5].format_id, "139");
        assert_eq!(normalized[5].label, "Audio M4A (48kbps)");
    }

    #[test]
    fn normalize_formats_handles_vertical_portrait_video_resolution() {
        let vertical = vec![raw_video(
            "h264_1080",
            "mp4",
            1080,
            1920,
            Some(30.0),
            "mp4a",
            Some(12_000_000),
            Some(2500.0),
        )];

        let normalized = normalize_formats(&vertical);
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(normalized[0].label, "1080p MP4");
    }

    #[test]
    fn build_quality_presets_creates_video_and_audio_presets_with_muxed_size_estimates() {
        let formats = normalize_formats(&[
            raw_video(
                "137",
                "mp4",
                1920,
                1080,
                Some(30.0),
                "none",
                Some(30_000_000),
                Some(3000.0),
            ),
            raw_video(
                "22",
                "mp4",
                1280,
                720,
                Some(30.0),
                "mp4a",
                Some(18_000_000),
                Some(1600.0),
            ),
            raw_video(
                "135",
                "mp4",
                854,
                480,
                Some(30.0),
                "none",
                Some(8_000_000),
                Some(800.0),
            ),
            raw_audio("140", "m4a", 128.0, Some(3_000_000)),
        ]);

        let presets = build_quality_presets(&formats);
        let preset_kinds: Vec<&DownloadQualityPreset> = presets.iter().map(|p| &p.preset).collect();

        assert_eq!(
            preset_kinds,
            vec![
                &DownloadQualityPreset::Best,
                &DownloadQualityPreset::P1080,
                &DownloadQualityPreset::P720,
                &DownloadQualityPreset::P480,
                &DownloadQualityPreset::AudioMp3,
                &DownloadQualityPreset::AudioM4a,
            ]
        );

        // Best & 1080p adalah video-only -> estimasi ukuran = video (30MB) + audio terbaik (3MB)
        assert_eq!(presets[0].estimated_filesize_bytes, Some(33_000_000));
        assert_eq!(presets[1].estimated_filesize_bytes, Some(33_000_000));
        // 720p sudah muxed -> ukuran langsung dari stream 720p
        assert_eq!(presets[2].estimated_filesize_bytes, Some(18_000_000));
        // 480p video-only -> 8MB + 3MB
        assert_eq!(presets[3].estimated_filesize_bytes, Some(11_000_000));
        // Audio presets
        assert_eq!(presets[4].estimated_filesize_bytes, Some(3_000_000));
        assert!(presets[4].is_audio_only);
        assert_eq!(presets[5].estimated_filesize_bytes, Some(3_000_000));
        assert!(presets[5].is_audio_only);
    }

    #[test]
    fn normalize_subtitles_prioritizes_manual_skips_live_chat_and_sorts() {
        let mut manual = HashMap::new();
        manual.insert(
            "id".to_string(),
            vec![RawYtDlpSubtitleTrack {
                ext: Some("vtt".to_string()),
                name: Some("Bahasa Indonesia".to_string()),
                url: None,
            }],
        );
        manual.insert(
            "live_chat".to_string(),
            vec![RawYtDlpSubtitleTrack {
                ext: Some("json".to_string()),
                name: Some("Live Chat".to_string()),
                url: None,
            }],
        );

        let mut auto = HashMap::new();
        // Auto 'id' harus ditimpa manual 'id'.
        auto.insert(
            "id".to_string(),
            vec![RawYtDlpSubtitleTrack {
                ext: Some("vtt".to_string()),
                name: Some("Indonesian (auto)".to_string()),
                url: None,
            }],
        );
        auto.insert(
            "en".to_string(),
            vec![RawYtDlpSubtitleTrack {
                ext: Some("vtt".to_string()),
                name: None,
                url: None,
            }],
        );
        auto.insert("ja".to_string(), vec![]);

        let subs = normalize_subtitles(&manual, &auto);
        assert_eq!(subs.len(), 2);

        assert_eq!(subs[0].lang, "id");
        assert_eq!(subs[0].label, "Bahasa Indonesia");
        assert!(!subs[0].is_auto_generated);

        assert_eq!(subs[1].lang, "en");
        assert_eq!(subs[1].label, "English");
        assert!(subs[1].is_auto_generated);
    }

    #[test]
    fn normalize_subtitles_prioritizes_indonesian_and_english_before_alphabetical() {
        let mut manual = HashMap::new();
        for lang in ["ar", "de", "en", "fr", "id", "ms"] {
            manual.insert(
                lang.to_string(),
                vec![RawYtDlpSubtitleTrack {
                    ext: Some("vtt".to_string()),
                    name: None,
                    url: None,
                }],
            );
        }

        let subs = normalize_subtitles(&manual, &HashMap::new());
        let langs: Vec<&str> = subs.iter().map(|s| s.lang.as_str()).collect();
        assert_eq!(langs, vec!["id", "en", "ms", "ar", "de", "fr"]);
        assert_eq!(subs[2].label, "Bahasa Melayu");
    }

    #[test]
    fn normalize_media_info_applies_fallbacks_for_title_uploader_and_duration() {
        let parsed_url = sample_parsed_url(Platform::X, MediaKind::Video);
        let raw = RawYtDlpMetadata {
            id: "  ".to_string(),
            title: Some("   ".to_string()),
            uploader: None,
            channel: Some("  ".to_string()),
            creator: Some("  @rustlang  ".to_string()),
            duration: Some(92.6),
            thumbnail: Some(" https://pbs.twimg.com/thumb.jpg ".to_string()),
            formats: vec![raw_audio("audio0", "m4a", 128.0, Some(500_000))],
            ..Default::default()
        };

        let info = normalize_media_info(&raw, &parsed_url);
        assert_eq!(info.id, "dQw4w9WgXcQ");
        assert_eq!(info.url, parsed_url.normalized_url);
        assert_eq!(info.platform, Platform::X);
        assert_eq!(info.kind, MediaKind::Audio);
        assert_eq!(info.title, "Postingan X @rustlang (dQw4w9WgXcQ)");
        assert_eq!(info.uploader.as_deref(), Some("@rustlang"));
        assert_eq!(info.duration_seconds, Some(93));
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://pbs.twimg.com/thumb.jpg")
        );
    }

    #[test]
    fn normalize_media_info_handles_invalid_duration_values_gracefully() {
        let parsed_url = sample_parsed_url(Platform::YouTube, MediaKind::Video);
        let mut raw = RawYtDlpMetadata {
            id: "vid1".to_string(),
            title: Some("Livestream".to_string()),
            duration: Some(f64::NAN),
            ..Default::default()
        };

        assert_eq!(
            normalize_media_info(&raw, &parsed_url).duration_seconds,
            None
        );

        raw.duration = Some(-5.0);
        assert_eq!(
            normalize_media_info(&raw, &parsed_url).duration_seconds,
            None
        );

        raw.duration = Some(f64::INFINITY);
        assert_eq!(
            normalize_media_info(&raw, &parsed_url).duration_seconds,
            None
        );
    }

    #[test]
    fn build_quality_presets_handles_empty_formats_and_serializes_camel_case() {
        let fallback_presets = build_quality_presets(&[]);
        assert!(!fallback_presets.is_empty());
        assert_eq!(fallback_presets[0].preset, DownloadQualityPreset::Best);
        assert!(fallback_presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::AudioMp3));

        let json =
            serde_json::to_string(&fallback_presets).expect("serialize QualityPresetOption list");
        assert!(json.contains("\"isAudioOnly\""));
        assert!(json.contains("\"estimatedFilesizeBytes\""));
        assert!(json.contains("\"matchedFormatId\""));

        let parsed: Vec<QualityPresetOption> =
            serde_json::from_str(&json).expect("deserialize QualityPresetOption list");
        assert_eq!(parsed, fallback_presets);
    }

    #[test]
    fn tiktok_normalization_cleans_hashtags_and_builds_vertical_and_sound_presets() {
        let parsed_url = ParsedPlatformUrl {
            platform: Platform::TikTok,
            original_url: "https://www.tiktok.com/@kopi/video/7345678901234567890".to_string(),
            normalized_url: "https://www.tiktok.com/@kopi/video/7345678901234567890".to_string(),
            content_id: Some("7345678901234567890".to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        };

        let raw = RawYtDlpMetadata {
            id: "7345678901234567890".to_string(),
            title: Some("Latte Art Pemula #fyp #viral #tiktok".to_string()),
            uploader: None,
            formats: vec![
                RawYtDlpFormat {
                    format_id: "h264_1080".to_string(),
                    ext: Some("mp4".to_string()),
                    width: Some(1080),
                    height: Some(1920),
                    fps: Some(30.0),
                    vcodec: Some("avc1".to_string()),
                    acodec: Some("mp4a".to_string()),
                    filesize: Some(9_200_000),
                    ..Default::default()
                },
                RawYtDlpFormat {
                    format_id: "h264_576".to_string(),
                    ext: Some("mp4".to_string()),
                    width: Some(576),
                    height: Some(1024),
                    fps: Some(30.0),
                    vcodec: Some("avc1".to_string()),
                    acodec: Some("mp4a".to_string()),
                    filesize: Some(4_100_000),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let media = normalize_media_info(&raw, &parsed_url);
        assert_eq!(media.title, "Latte Art Pemula");
        assert_eq!(media.uploader.as_deref(), Some("@kopi"));
        assert_eq!(media.formats[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(media.formats[1].resolution.as_deref(), Some("576p"));

        let presets = build_quality_presets_for_platform(&media.formats, Platform::TikTok);
        assert!(presets[0].label.contains("Vertikal"));
        assert!(presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::AudioMp3 && p.label == "Sound TikTok MP3"));
        assert!(presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::AudioM4a && p.label == "Sound TikTok M4A"));
    }

    #[test]
    fn normalizes_x_gif_facebook_blank_title_and_pinterest_slug_video_cleanly() {
        // 1. X (Twitter) GIF tanpa judul (MP4 tanpa audio) -> fallback GIF X & tanpa preset Audio
        let x_parsed = ParsedPlatformUrl {
            platform: Platform::X,
            original_url: "https://x.com/rustlang/status/1890123456789012345".to_string(),
            normalized_url: "https://x.com/rustlang/status/1890123456789012345".to_string(),
            content_id: Some("1890123456789012345".to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        };
        let x_raw = RawYtDlpMetadata {
            id: "1890123456789012345".to_string(),
            title: Some("   ".to_string()),
            duration: Some(3.4),
            formats: vec![RawYtDlpFormat {
                format_id: "http-480".to_string(),
                ext: Some("mp4".to_string()),
                width: Some(480),
                height: Some(270),
                vcodec: Some("avc1".to_string()),
                acodec: Some("none".to_string()),
                filesize: Some(380_000),
                ..Default::default()
            }],
            ..Default::default()
        };
        let x_media = normalize_media_info(&x_raw, &x_parsed);
        assert_eq!(x_media.uploader.as_deref(), Some("@rustlang"));
        assert_eq!(x_media.title, "GIF X @rustlang (1890123456789012345)");
        let x_presets = build_quality_presets_for_platform(&x_media.formats, Platform::X);
        assert!(x_presets[0].label.contains("GIF / Video Pendek"));
        assert!(
            !x_presets.iter().any(|p| p.is_audio_only),
            "silent X GIF must not offer broken audio-only extraction presets"
        );

        // 2. Pinterest GIF tanpa vcodec/acodec tidak dianggap punya audio & fallback judul dari slug
        let pin_parsed = ParsedPlatformUrl {
            platform: Platform::Pinterest,
            original_url: "https://www.pinterest.com/pin/cozy-rain-loop--1234567890123456/"
                .to_string(),
            normalized_url: "https://www.pinterest.com/pin/1234567890123456/".to_string(),
            content_id: Some("1234567890123456".to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        };
        let pin_raw = RawYtDlpMetadata {
            id: "1234567890123456".to_string(),
            title: Some("Pinterest".to_string()),
            formats: vec![RawYtDlpFormat {
                format_id: "gif-0".to_string(),
                ext: Some("gif".to_string()),
                width: Some(500),
                height: Some(500),
                ..Default::default()
            }],
            ..Default::default()
        };
        let pin_media = normalize_media_info(&pin_raw, &pin_parsed);
        assert_eq!(pin_media.title, "Cozy Rain Loop");
        assert_eq!(pin_media.formats.len(), 1);
        assert!(!pin_media.formats[0].has_audio);
        assert!(is_silent_short_video_or_gif(&pin_media.formats));

        // 3. Facebook Reel dengan judul generik "Reel" -> fallback ke deskripsi & nama halaman
        let fb_parsed = ParsedPlatformUrl {
            platform: Platform::Facebook,
            original_url: "https://www.facebook.com/reel/987654321098765".to_string(),
            normalized_url: "https://www.facebook.com/reel/987654321098765".to_string(),
            content_id: Some("987654321098765".to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        };
        let fb_raw = RawYtDlpMetadata {
            id: "987654321098765".to_string(),
            title: Some("Reel".to_string()),
            description: Some("Tips Fotografi Malam Hari di Kota\n#photography".to_string()),
            uploader: Some("Lensa Nusantara".to_string()),
            formats: vec![raw_video(
                "hd",
                "mp4",
                1080,
                1920,
                Some(30.0),
                "mp4a",
                Some(6_500_000),
                None,
            )],
            ..Default::default()
        };
        let fb_media = normalize_media_info(&fb_raw, &fb_parsed);
        assert_eq!(fb_media.title, "Tips Fotografi Malam Hari di Kota");
        let fb_presets = build_quality_presets_for_platform(&fb_media.formats, Platform::Facebook);
        assert!(fb_presets[0].description.contains("Facebook"));
    }
}
