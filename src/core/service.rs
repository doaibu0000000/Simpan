//! Lapisan layanan aplikasi murni Rust (tanpa Tauri) yang menghubungkan domain `core`
//! dengan antarmuka desktop `egui`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::core::dependencies::{
    cached_binary_in_path, check_all_dependencies, find_binary_in_path, FFMPEG_BINARY,
    YT_DLP_BINARY,
};
use crate::core::engine::audio::{ensure_ffmpeg_for_audio, is_audio_preset, AudioQuality};
use crate::core::engine::carousel::{
    hydrate_carousel_parent_metadata, normalize_carousel_items, supports_multi_media_inspection,
    CarouselMediaItem,
};
use crate::core::engine::download::DownloadCommandOptions;
use crate::core::engine::fast_download::{FastDownloadPlan, PendingHydration};
use crate::core::engine::formats::{
    build_quality_presets_for_platform, normalize_media_info, QualityPresetOption,
};
use crate::core::engine::metadata::{
    fetch_public_threads_metadata_fallback, fetch_raw_metadata_with_binary_full_options,
    DEFAULT_METADATA_TIMEOUT,
};
use crate::core::engine::playlist::{
    fetch_playlist_with_binary_full_options, fetch_youtube_playlist_fast,
    resolve_youtube_playlist_url, PlaylistInfo, DEFAULT_PLAYLIST_TIMEOUT,
};
use crate::core::engine::social_fast::fetch_social_metadata_fast;
use crate::core::engine::youtube_fast::fetch_youtube_metadata_fast;
use crate::core::engine::EngineError;
use crate::core::filesystem::{
    ensure_writable_directory, expected_extension_for_preset, resolve_existing_file_path,
    resolve_reveal_target, resolve_unique_filename_stem, RevealTarget,
};
use crate::core::models::{
    DependencyStatus, DownloadQualityPreset, DownloadRequest, DownloadTask, FormatOption,
    MediaInfo, MediaKind, Platform, SubtitleDownloadMode,
};
use crate::core::platform::{
    detect_platform_url, parse_batch_urls, parse_supported_url, ParsedPlatformUrl,
};
use crate::core::queue::EnqueueTaskSpec;
use crate::core::storage::history::{HistoryEntry, HistoryStore};
use crate::core::storage::settings::AppSettings;

/// Ringkasan status kesehatan dependensi eksternal (`yt-dlp` dan `ffmpeg`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyHealthReport {
    pub all_ready: bool,
    pub missing: Vec<String>,
    pub dependencies: Vec<DependencyStatus>,
    pub platform_os: String,
}

/// Menyusun `DependencyHealthReport` secara deterministik dari daftar status dependensi.
pub fn build_health_report(dependencies: Vec<DependencyStatus>) -> DependencyHealthReport {
    let missing: Vec<String> = dependencies
        .iter()
        .filter(|dep| !dep.installed)
        .map(|dep| dep.name.clone())
        .collect();

    DependencyHealthReport {
        all_ready: !dependencies.is_empty() && missing.is_empty(),
        missing,
        dependencies,
        platform_os: std::env::consts::OS.to_string(),
    }
}

/// Memeriksa kesiapan `yt-dlp` dan `ffmpeg` di sistem pengguna.
pub fn check_dependencies_report() -> DependencyHealthReport {
    build_health_report(check_all_dependencies())
}

/// Payload error terstruktur saat inspeksi metadata atau playlist gagal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFetchErrorPayload {
    pub code: String,
    pub message: String,
    pub is_retryable: bool,
}

/// Respons lengkap inspeksi media (`fetch_media_info`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMediaInfoResponse {
    pub ok: bool,
    pub media: Option<MediaInfo>,
    pub presets: Vec<QualityPresetOption>,
    #[serde(default)]
    pub carousel_items: Vec<CarouselMediaItem>,
    pub parsed_url: Option<ParsedPlatformUrl>,
    pub error: Option<MediaFetchErrorPayload>,
}

/// Respons lengkap inspeksi playlist publik YouTube (`fetch_playlist_info`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchPlaylistInfoResponse {
    pub ok: bool,
    pub playlist: Option<PlaylistInfo>,
    pub parsed_url: Option<ParsedPlatformUrl>,
    pub error: Option<MediaFetchErrorPayload>,
}

/// Memetakan `EngineError` menjadi `MediaFetchErrorPayload` lengkap dengan status retryable.
pub fn map_engine_error(err: &EngineError) -> MediaFetchErrorPayload {
    let (code, is_retryable) = match err {
        EngineError::YtDlpNotFound => ("yt_dlp_not_found", false),
        EngineError::FfmpegNotFound => ("ffmpeg_not_found", false),
        EngineError::InvalidOrUnsupportedUrl { .. } => ("invalid_or_unsupported_url", false),
        EngineError::DrmProtected => ("drm_protected", false),
        EngineError::PrivateOrAuthRequired => ("private_or_auth_required", false),
        EngineError::GeoRestricted => ("geo_restricted", false),
        EngineError::MediaUnavailable => ("media_unavailable", false),
        EngineError::RateLimited => ("rate_limited", true),
        EngineError::TimedOut { .. } => ("timed_out", true),
        EngineError::ProcessFailed { .. } => ("process_failed", true),
        EngineError::InvalidMetadataJson { .. } => ("invalid_metadata_json", false),
    };

    MediaFetchErrorPayload {
        code: code.to_string(),
        message: err.user_message(),
        is_retryable,
    }
}

/// Alur lengkap inspeksi media dengan binary `yt-dlp` tertentu.
pub async fn fetch_media_info_with_binary_full_options(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
    timeout: Duration,
) -> FetchMediaInfoResponse {
    let parsed_url = match detect_platform_url(raw_url) {
        Ok(parsed) => parsed,
        Err(err) => {
            let engine_err = EngineError::InvalidOrUnsupportedUrl {
                message: err.message(),
            };
            return FetchMediaInfoResponse {
                ok: false,
                media: None,
                presets: Vec::new(),
                carousel_items: Vec::new(),
                parsed_url: None,
                error: Some(map_engine_error(&engine_err)),
            };
        }
    };

    let allow_multi_media = supports_multi_media_inspection(&parsed_url);

    let meta_result = fetch_raw_metadata_with_binary_full_options(
        binary,
        &parsed_url.normalized_url,
        allow_multi_media,
        proxy_url,
        cookies_from_browser,
        cookies_file,
        timeout,
    )
    .await;

    let resolved_result = match meta_result {
        Ok(raw_meta) => Ok(raw_meta),
        Err(EngineError::InvalidOrUnsupportedUrl { .. })
            if parsed_url.platform == Platform::Threads =>
        {
            match fetch_public_threads_metadata_fallback(
                &parsed_url.normalized_url,
                proxy_url,
                timeout,
            )
            .await
            {
                Some((threads_meta, _)) => Ok(threads_meta),
                None => Err(EngineError::MediaUnavailable),
            }
        }
        Err(other) => Err(other),
    };

    match resolved_result {
        Ok(raw_meta) => {
            let carousel_items = normalize_carousel_items(&raw_meta, &parsed_url);
            let effective_meta = if carousel_items.len() > 1 {
                hydrate_carousel_parent_metadata(&raw_meta)
            } else {
                raw_meta
            };

            let mut media = normalize_media_info(&effective_meta, &parsed_url);
            if carousel_items.len() > 1 {
                media.kind = MediaKind::Carousel;
            }
            let presets = build_quality_presets_for_platform(&media.formats, media.platform);

            FetchMediaInfoResponse {
                ok: true,
                media: Some(media),
                presets,
                carousel_items,
                parsed_url: Some(parsed_url),
                error: None,
            }
        }
        Err(err) => FetchMediaInfoResponse {
            ok: false,
            media: None,
            presets: Vec::new(),
            carousel_items: Vec::new(),
            parsed_url: Some(parsed_url),
            error: Some(map_engine_error(&err)),
        },
    }
}

/// Inspeksi media menggunakan jalur akselerasi murni Rust (~100–450 ms untuk seluruh 7 platform publik)
/// dengan fallback otomatis ke binary `yt-dlp` di sistem dan pengaturan aktif pengguna.
pub async fn fetch_media_info(url: &str, settings: &AppSettings) -> FetchMediaInfoResponse {
    // Jalur kilat murni Rust untuk seluruh 7 platform publik tanpa cookies kustom
    // (menghilangkan cold-start Python `yt-dlp.exe` 1,3–5 detik!)
    let no_custom_cookies = settings
        .cookies_from_browser
        .as_deref()
        .map(str::trim)
        .is_none_or(str::is_empty)
        && settings
            .cookies_file
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty);

    if no_custom_cookies {
        if let Ok(parsed_url) = detect_platform_url(url) {
            if parsed_url.platform == Platform::YouTube
                && parsed_url.kind_hint != MediaKind::Playlist
            {
                if let Some(video_id) = parsed_url.content_id.as_deref() {
                    if let Some(raw_meta) = fetch_youtube_metadata_fast(
                        video_id,
                        &parsed_url.normalized_url,
                        settings.proxy_url.as_deref(),
                    )
                    .await
                    {
                        let media = normalize_media_info(&raw_meta, &parsed_url);
                        let presets =
                            build_quality_presets_for_platform(&media.formats, media.platform);
                        return FetchMediaInfoResponse {
                            ok: true,
                            media: Some(media),
                            presets,
                            carousel_items: Vec::new(),
                            parsed_url: Some(parsed_url),
                            error: None,
                        };
                    }
                }
            } else if parsed_url.platform != Platform::YouTube {
                if let Some(raw_meta) =
                    fetch_social_metadata_fast(&parsed_url, settings.proxy_url.as_deref()).await
                {
                    let carousel_items = normalize_carousel_items(&raw_meta, &parsed_url);
                    let effective_meta = if carousel_items.len() > 1 {
                        hydrate_carousel_parent_metadata(&raw_meta)
                    } else {
                        raw_meta
                    };
                    let mut media = normalize_media_info(&effective_meta, &parsed_url);
                    if carousel_items.len() > 1 {
                        media.kind = MediaKind::Carousel;
                    }
                    let presets =
                        build_quality_presets_for_platform(&media.formats, media.platform);
                    return FetchMediaInfoResponse {
                        ok: true,
                        media: Some(media),
                        presets,
                        carousel_items,
                        parsed_url: Some(parsed_url),
                        error: None,
                    };
                }
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        let parsed = detect_platform_url(url).ok();
        let err = match parsed {
            None => EngineError::InvalidOrUnsupportedUrl {
                message: "Tautan tidak valid atau platform tidak didukung.".to_string(),
            },
            Some(_) => EngineError::MediaUnavailable,
        };
        FetchMediaInfoResponse {
            ok: false,
            media: None,
            presets: Vec::new(),
            carousel_items: Vec::new(),
            parsed_url: parsed,
            error: Some(map_engine_error(&err)),
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        let binary = cached_binary_in_path(YT_DLP_BINARY)
            .or_else(|| find_binary_in_path(YT_DLP_BINARY))
            .unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
        fetch_media_info_with_binary_full_options(
            &binary,
            url,
            settings.proxy_url.as_deref(),
            settings.cookies_from_browser.as_deref(),
            settings.cookies_file.as_deref(),
            DEFAULT_METADATA_TIMEOUT,
        )
        .await
    }
}

/// Menghidrasi daftar `FormatOption` lengkap dengan URL stream bertanda tangan penuh
/// melalui `yt-dlp` di latar belakang (dipakai sebagai jaring pengaman otomatis bila jalur
/// kilat YouTube mengembalikan metadata tanpa URL stream).
pub async fn hydrate_media_formats_with_ytdlp(
    url: &str,
    settings: &AppSettings,
) -> Option<Vec<FormatOption>> {
    let binary = cached_binary_in_path(YT_DLP_BINARY)
        .or_else(|| find_binary_in_path(YT_DLP_BINARY))
        .unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
    let resp = fetch_media_info_with_binary_full_options(
        &binary,
        url,
        settings.proxy_url.as_deref(),
        settings.cookies_from_browser.as_deref(),
        settings.cookies_file.as_deref(),
        DEFAULT_METADATA_TIMEOUT,
    )
    .await;
    if resp.ok {
        resp.media.map(|m| m.formats)
    } else {
        None
    }
}

/// Alur lengkap inspeksi playlist YouTube dengan binary `yt-dlp` tertentu.
pub async fn fetch_playlist_info_with_binary_full_options(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
    timeout: Duration,
) -> FetchPlaylistInfoResponse {
    let parsed_url = match detect_platform_url(raw_url) {
        Ok(parsed) => parsed,
        Err(err) => {
            let engine_err = EngineError::InvalidOrUnsupportedUrl {
                message: err.message(),
            };
            return FetchPlaylistInfoResponse {
                ok: false,
                playlist: None,
                parsed_url: None,
                error: Some(map_engine_error(&engine_err)),
            };
        }
    };

    let playlist_url = match resolve_youtube_playlist_url(&parsed_url) {
        Ok(url) => url,
        Err(err) => {
            return FetchPlaylistInfoResponse {
                ok: false,
                playlist: None,
                parsed_url: Some(parsed_url),
                error: Some(map_engine_error(&err)),
            };
        }
    };

    match fetch_playlist_with_binary_full_options(
        binary,
        &playlist_url,
        proxy_url,
        cookies_from_browser,
        cookies_file,
        timeout,
    )
    .await
    {
        Ok(playlist) => FetchPlaylistInfoResponse {
            ok: true,
            playlist: Some(playlist),
            parsed_url: Some(parsed_url),
            error: None,
        },
        Err(err) => FetchPlaylistInfoResponse {
            ok: false,
            playlist: None,
            parsed_url: Some(parsed_url),
            error: Some(map_engine_error(&err)),
        },
    }
}

/// Inspeksi playlist YouTube: mencoba jalur kilat murni Rust (~200 ms, berfungsi penuh di Android)
/// dengan fallback otomatis ke `yt-dlp` di desktop.
pub async fn fetch_playlist_info(url: &str, settings: &AppSettings) -> FetchPlaylistInfoResponse {
    if let Ok(parsed_url) = detect_platform_url(url) {
        if let Ok(playlist_url) = resolve_youtube_playlist_url(&parsed_url) {
            if let Some(playlist) =
                fetch_youtube_playlist_fast(&playlist_url, settings.proxy_url.as_deref()).await
            {
                return FetchPlaylistInfoResponse {
                    ok: true,
                    playlist: Some(playlist),
                    parsed_url: Some(parsed_url),
                    error: None,
                };
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        let parsed = detect_platform_url(url).ok();
        FetchPlaylistInfoResponse {
            ok: false,
            playlist: None,
            parsed_url: parsed,
            error: Some(map_engine_error(&EngineError::MediaUnavailable)),
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        let binary = cached_binary_in_path(YT_DLP_BINARY)
            .or_else(|| find_binary_in_path(YT_DLP_BINARY))
            .unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
        fetch_playlist_info_with_binary_full_options(
            &binary,
            url,
            settings.proxy_url.as_deref(),
            settings.cookies_from_browser.as_deref(),
            settings.cookies_file.as_deref(),
            DEFAULT_PLAYLIST_TIMEOUT,
        )
        .await
    }
}

/// Payload permintaan memulai satu tugas unduhan baru.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadPayload {
    pub url: String,
    pub output_dir: String,
    pub preset: DownloadQualityPreset,
    #[serde(default)]
    pub platform: Option<Platform>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub duration_seconds: Option<u64>,
    #[serde(default)]
    pub file_ext: Option<String>,
    #[serde(default)]
    pub format_display: Option<String>,
    #[serde(default)]
    pub audio_quality: Option<AudioQuality>,
    #[serde(default)]
    pub custom_filename_stem: Option<String>,
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default)]
    pub subtitle_mode: Option<SubtitleDownloadMode>,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub include_auto_subtitles: bool,
    #[serde(default)]
    pub embed_metadata: Option<bool>,
    #[serde(default)]
    pub embed_thumbnail: Option<bool>,
    #[serde(default)]
    pub playlist_items: Option<String>,
    #[serde(skip)]
    pub direct_plan: Option<FastDownloadPlan>,
    #[serde(skip)]
    pub pending_hydration: Option<PendingHydration>,
}

/// Payload untuk memasukkan beberapa tautan sekaligus ke antrean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueBatchPayload {
    pub urls: Vec<String>,
    pub output_dir: String,
    pub preset: DownloadQualityPreset,
    #[serde(default)]
    pub audio_quality: Option<AudioQuality>,
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default)]
    pub subtitle_mode: Option<SubtitleDownloadMode>,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub include_auto_subtitles: bool,
    #[serde(default)]
    pub embed_metadata: Option<bool>,
    #[serde(default)]
    pub embed_thumbnail: Option<bool>,
}

/// Detail satu baris yang gagal masuk antrean saat operasi batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEnqueueFailure {
    pub line_number: usize,
    pub url: String,
    pub message: String,
}

/// Membangun `DownloadCommandOptions` dari payload unduhan beserta path `ffmpeg`.
pub fn build_options_from_payload(
    payload: &StartDownloadPayload,
    ffmpeg_location: Option<PathBuf>,
) -> DownloadCommandOptions {
    let output_dir_trimmed = payload.output_dir.trim();
    let resolved_stem = payload
        .custom_filename_stem
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|stem| {
            if output_dir_trimmed.is_empty() {
                stem.to_string()
            } else {
                let ext = expected_extension_for_preset(&payload.preset);
                resolve_unique_filename_stem(Path::new(output_dir_trimmed), stem, ext)
            }
        });

    let is_audio = is_audio_preset(&payload.preset);
    let subtitle_mode = payload.subtitle_mode.unwrap_or(if payload.embed_subtitles {
        SubtitleDownloadMode::Embed
    } else {
        SubtitleDownloadMode::None
    });

    let has_playlist_items = payload
        .playlist_items
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();

    DownloadCommandOptions {
        url: payload.url.clone(),
        output_dir: payload.output_dir.clone(),
        preset: payload.preset.clone(),
        audio_quality: payload.audio_quality,
        custom_filename_stem: resolved_stem,
        ffmpeg_location,
        embed_subtitles: subtitle_mode == SubtitleDownloadMode::Embed,
        subtitle_mode,
        subtitle_lang: payload.subtitle_lang.clone(),
        include_auto_subtitles: payload.include_auto_subtitles,
        embed_metadata: payload.embed_metadata.unwrap_or(is_audio),
        embed_thumbnail: payload.embed_thumbnail.unwrap_or(is_audio),
        allow_playlist: has_playlist_items,
        playlist_items: payload.playlist_items.clone(),
        rate_limit: None,
        proxy_url: None,
        cookies_from_browser: None,
        cookies_file: None,
        direct_plan: payload.direct_plan.clone(),
        pending_hydration: payload.pending_hydration.clone(),
    }
}

/// Menerapkan konfigurasi jaringan & cookies opsional dari `AppSettings` tersimpan.
pub fn apply_network_settings_to_options(
    options: &mut DownloadCommandOptions,
    settings: &AppSettings,
) {
    if options.rate_limit.is_none() {
        options.rate_limit = settings.download_rate_limit.clone();
    }
    if options.proxy_url.is_none() {
        options.proxy_url = settings.proxy_url.clone();
    }
    if options.cookies_from_browser.is_none() {
        options.cookies_from_browser = settings.cookies_from_browser.clone();
    }
    if options.cookies_file.is_none() {
        options.cookies_file = settings.cookies_file.clone();
    }
}

/// Menentukan platform tugas dari field eksplisit payload atau deteksi URL otomatis.
pub fn resolve_platform_for_payload(payload: &StartDownloadPayload) -> Platform {
    if let Some(platform) = payload.platform {
        return platform;
    }

    parse_supported_url(&payload.url)
        .map(|parsed| parsed.platform)
        .unwrap_or(Platform::YouTube)
}

/// Menyiapkan `EnqueueTaskSpec` dari payload unduhan termasuk pengecekan FFmpeg untuk audio
/// dan penerapan preferensi jaringan & cookies dari `AppSettings`.
pub fn prepare_enqueue_spec_with_settings(
    payload: &StartDownloadPayload,
    settings: Option<&AppSettings>,
) -> Result<EnqueueTaskSpec, EngineError> {
    #[cfg(target_os = "android")]
    let ffmpeg_location: Option<PathBuf> = None;
    #[cfg(not(target_os = "android"))]
    let ffmpeg_location = {
        let loc = cached_binary_in_path(FFMPEG_BINARY);
        if is_audio_preset(&payload.preset) {
            ensure_ffmpeg_for_audio(loc.is_some())?;
        }
        loc
    };

    let mut options = build_options_from_payload(payload, ffmpeg_location);
    if let Some(saved) = settings {
        apply_network_settings_to_options(&mut options, saved);
    }
    let platform = resolve_platform_for_payload(payload);
    let title = payload
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| options.custom_filename_stem.clone());

    let request = DownloadRequest {
        url: payload.url.clone(),
        platform,
        output_dir: payload.output_dir.clone(),
        preset: payload.preset.clone(),
        embed_subtitles: options.subtitle_mode == SubtitleDownloadMode::Embed,
        subtitle_lang: payload.subtitle_lang.clone(),
    };

    Ok(EnqueueTaskSpec {
        request,
        options,
        title,
        thumbnail_url: payload.thumbnail_url.clone(),
        duration_seconds: payload.duration_seconds,
        file_ext: payload.file_ext.clone(),
        format_display: payload.format_display.clone(),
    })
}

/// Membuat judul tampilan ringkas untuk tugas batch sebelum metadata penuh diambil.
pub fn default_batch_task_title(parsed: &ParsedPlatformUrl) -> String {
    let platform_name = parsed.platform.display_name();
    match parsed
        .content_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(content_id) => format!("{platform_name} • {content_id}"),
        None => format!("Media Publik {platform_name}"),
    }
}

/// Mem-parsing daftar URL batch menjadi payload per item yang siap dimasukkan ke antrean.
pub fn build_batch_item_payloads(
    payload: &EnqueueBatchPayload,
) -> (
    Vec<(usize, StartDownloadPayload)>,
    usize,
    Vec<BatchEnqueueFailure>,
) {
    let joined = payload.urls.join("\n");
    let report = parse_batch_urls(&joined);

    let failures: Vec<BatchEnqueueFailure> = report
        .invalid
        .into_iter()
        .map(|item| BatchEnqueueFailure {
            line_number: item.line_number,
            url: item.raw_url,
            message: item.message,
        })
        .collect();

    let items: Vec<(usize, StartDownloadPayload)> = report
        .valid
        .into_iter()
        .map(|item| {
            let title = default_batch_task_title(&item.parsed);
            let single = StartDownloadPayload {
                url: item.parsed.normalized_url,
                output_dir: payload.output_dir.clone(),
                preset: payload.preset.clone(),
                platform: Some(item.parsed.platform),
                title: Some(title),
                thumbnail_url: None,
                duration_seconds: None,
                file_ext: None,
                format_display: None,
                audio_quality: payload.audio_quality,
                custom_filename_stem: None,
                embed_subtitles: payload.embed_subtitles,
                subtitle_mode: payload.subtitle_mode,
                subtitle_lang: payload.subtitle_lang.clone(),
                include_auto_subtitles: payload.include_auto_subtitles,
                embed_metadata: payload.embed_metadata,
                embed_thumbnail: payload.embed_thumbnail,
                playlist_items: None,
                direct_plan: None,
                pending_hydration: None,
            };
            (item.line_number, single)
        })
        .collect();

    (items, report.duplicate_count, failures)
}

/// Merekam tugas unduhan yang baru selesai (`Completed`) ke `HistoryStore`.
pub fn record_completed_task_history(
    task: &DownloadTask,
    event_output_path: Option<&str>,
    history: &HistoryStore,
) -> Result<HistoryEntry, String> {
    let entry = HistoryEntry::from_completed_task(task, event_output_path);
    history.record(entry)
}

/// Hasil validasi folder tujuan unduhan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadDirValidation {
    pub valid: bool,
    pub normalized_path: Option<String>,
    pub writable: bool,
    pub message: Option<String>,
}

/// Memvalidasi dan memastikan folder tujuan unduhan dapat ditulisi.
pub fn validate_download_dir(path: &str) -> DownloadDirValidation {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return DownloadDirValidation {
            valid: true,
            normalized_path: Some(crate::core::android_bridge::android_display_download_dir()),
            writable: true,
            message: None,
        };
    }

    #[cfg(not(target_os = "android"))]
    {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return DownloadDirValidation {
                valid: false,
                normalized_path: None,
                writable: false,
                message: Some("Folder tujuan unduhan belum dipilih.".to_string()),
            };
        }

        match ensure_writable_directory(Path::new(trimmed)) {
            Ok(verified) => DownloadDirValidation {
                valid: true,
                normalized_path: Some(verified.to_string_lossy().into_owned()),
                writable: true,
                message: None,
            },
            Err(message) => DownloadDirValidation {
                valid: false,
                normalized_path: None,
                writable: false,
                message: Some(message),
            },
        }
    }
}

/// Membuka berkas media hasil unduhan dengan aplikasi pemutar bawaan sistem operasi.
pub fn open_downloaded_file(path: &str) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("Path berkas hasil unduhan tidak tersedia.".to_string());
        }
        let ext = Path::new(trimmed)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4");
        let mime = crate::core::android_bridge::mime_type_for_extension(ext);
        if trimmed.starts_with("content://") {
            return crate::core::android_bridge::android_open_uri(trimmed, Some(mime));
        }
        crate::core::android_bridge::android_open_downloads_folder()
    }

    #[cfg(not(target_os = "android"))]
    {
        let resolved = resolve_existing_file_path(path)?;
        let target_str = resolved.to_string_lossy().into_owned();
        opener::open(&resolved)
            .map(|()| target_str)
            .map_err(|err| format!("Gagal membuka berkas dengan aplikasi bawaan sistem: {err}"))
    }
}

/// Menyorot berkas di Explorer/Finder/file manager OS, atau membuka folder tujuan.
pub fn reveal_in_folder(path: Option<&str>, fallback_dir: Option<&str>) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (path, fallback_dir);
        crate::core::android_bridge::android_open_downloads_folder()
    }

    #[cfg(not(target_os = "android"))]
    {
        match resolve_reveal_target(path, fallback_dir)? {
            RevealTarget::File(file_path) => {
                let target_str = file_path.to_string_lossy().into_owned();
                opener::reveal(&file_path)
                    .map(|()| target_str)
                    .map_err(|err| format!("Gagal menampilkan berkas di folder sistem: {err}"))
            }
            RevealTarget::Directory(dir_path) => {
                let target_str = dir_path.to_string_lossy().into_owned();
                opener::open(&dir_path)
                    .map(|()| target_str)
                    .map_err(|err| format!("Gagal membuka folder tujuan: {err}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::download::build_download_args;

    #[test]
    fn health_report_detects_missing_and_ready_states() {
        let ready = build_health_report(vec![
            DependencyStatus {
                name: YT_DLP_BINARY.to_string(),
                installed: true,
                version: Some("2026.12.01".to_string()),
                path: Some("/usr/bin/yt-dlp".to_string()),
            },
            DependencyStatus {
                name: FFMPEG_BINARY.to_string(),
                installed: true,
                version: Some("8.0.1".to_string()),
                path: Some("/usr/bin/ffmpeg".to_string()),
            },
        ]);
        assert!(ready.all_ready);
        assert!(ready.missing.is_empty());

        let missing = build_health_report(vec![
            DependencyStatus {
                name: YT_DLP_BINARY.to_string(),
                installed: false,
                version: None,
                path: None,
            },
            DependencyStatus {
                name: FFMPEG_BINARY.to_string(),
                installed: true,
                version: Some("8.0.1".to_string()),
                path: None,
            },
        ]);
        assert!(!missing.all_ready);
        assert_eq!(missing.missing, vec![YT_DLP_BINARY.to_string()]);
    }

    #[test]
    fn build_options_and_network_settings_apply_cleanly() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Downloads".to_string(),
            preset: DownloadQualityPreset::P1080,
            platform: Some(Platform::YouTube),
            title: Some("Demo Rust".to_string()),
            thumbnail_url: None,
            duration_seconds: None,
            file_ext: None,
            format_display: None,
            audio_quality: None,
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: Some(SubtitleDownloadMode::SrtFile),
            subtitle_lang: Some("id,en".to_string()),
            include_auto_subtitles: true,
            embed_metadata: Some(true),
            embed_thumbnail: Some(false),
            playlist_items: None,
            direct_plan: None,
            pending_hydration: None,
        };

        let settings = AppSettings {
            download_rate_limit: Some("2M".to_string()),
            proxy_url: Some("socks5://127.0.0.1:1080".to_string()),
            cookies_from_browser: Some("chrome".to_string()),
            ..AppSettings::default()
        };

        let mut opts = build_options_from_payload(&payload, None);
        apply_network_settings_to_options(&mut opts, &settings);
        assert_eq!(opts.rate_limit.as_deref(), Some("2M"));
        assert_eq!(opts.proxy_url.as_deref(), Some("socks5://127.0.0.1:1080"));
        assert_eq!(opts.cookies_from_browser.as_deref(), Some("chrome"));

        let args = build_download_args(&opts).expect("build download args");
        assert!(args.contains(&"--limit-rate".to_string()));
        assert!(args.contains(&"--proxy".to_string()));
        assert!(args.contains(&"--cookies-from-browser".to_string()));
    }

    #[test]
    fn build_batch_item_payloads_deduplicates_and_reports_failures() {
        let payload = EnqueueBatchPayload {
            urls: vec![
                "https://youtu.be/dQw4w9WgXcQ?si=abc".to_string(),
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
                "https://www.tiktok.com/@simpan/video/7345678901234567890".to_string(),
                "https://unsupported.example/watch/1".to_string(),
            ],
            output_dir: "C:/Downloads".to_string(),
            preset: DownloadQualityPreset::P720,
            audio_quality: None,
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
        };

        let (items, dupes, failures) = build_batch_item_payloads(&payload);
        assert_eq!(items.len(), 2);
        assert_eq!(dupes, 1);
        assert_eq!(failures.len(), 1);
        assert_eq!(items[0].1.platform, Some(Platform::YouTube));
        assert_eq!(items[1].1.platform, Some(Platform::TikTok));
    }

    #[test]
    fn map_engine_error_sets_expected_codes_and_retryable_flags() {
        let drm = map_engine_error(&EngineError::DrmProtected);
        assert_eq!(drm.code, "drm_protected");
        assert!(!drm.is_retryable);

        let rate = map_engine_error(&EngineError::RateLimited);
        assert_eq!(rate.code, "rate_limited");
        assert!(rate.is_retryable);
    }
}
