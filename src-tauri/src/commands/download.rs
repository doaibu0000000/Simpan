use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::commands::queue::{prepare_enqueue_spec_with_settings, TauriQueueSink};
use crate::core::engine::audio::{is_audio_preset, AudioQuality};
use crate::core::engine::download::DownloadCommandOptions;
use crate::core::filesystem::{expected_extension_for_preset, resolve_unique_filename_stem};
use crate::core::models::{
    DownloadQualityPreset, DownloadStatus, Platform, SubtitleDownloadMode,
};
use crate::core::queue::DownloadQueueManager;
use crate::core::storage::settings::{AppSettings, SettingsStore};

/// Payload IPC untuk memulai atau memasukkan satu unduhan ke antrean async Rust.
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
}

/// Respons segera dari IPC command `start_download`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadResponse {
    pub ok: bool,
    pub task_id: Option<String>,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
}

/// Membangun `DownloadCommandOptions` dari payload IPC beserta path `ffmpeg` bila terdeteksi.
/// Jika `custom_filename_stem` disediakan, otomatis menangani kolisi nama file di `output_dir`
/// agar file lama tidak tertimpa.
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
        // Untuk mode audio MP3/M4A, embed metadata & cover thumbnail aktif default bila tidak dimatikan eksplisit.
        embed_metadata: payload.embed_metadata.unwrap_or(is_audio),
        embed_thumbnail: payload.embed_thumbnail.unwrap_or(is_audio),
        allow_playlist: has_playlist_items,
        playlist_items: payload.playlist_items.clone(),
        rate_limit: None,
        proxy_url: None,
        cookies_from_browser: None,
        cookies_file: None,
    }
}

/// Menerapkan konfigurasi jaringan & cookies opsional (`download_rate_limit`, `proxy_url`,
/// `cookies_from_browser`, dan `cookies_file`) dari `AppSettings` tersimpan bila belum terisi.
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

/// Tauri async IPC command untuk memulai unduhan melalui `DownloadQueueManager`
/// (dibatasi `Semaphore` paralelisme) dan mengalirkan progress via event
/// `download://progress`, `download://status`, serta `download://queue-updated`.
#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    payload: StartDownloadPayload,
) -> StartDownloadResponse {
    let queue = app.state::<DownloadQueueManager>();
    let saved_settings = app.try_state::<SettingsStore>().map(|s| s.get());
    let spec = match prepare_enqueue_spec_with_settings(&payload, saved_settings.as_ref()) {
        Ok(spec) => spec,
        Err(err) => {
            return StartDownloadResponse {
                ok: false,
                task_id: None,
                status: DownloadStatus::Failed,
                error_message: Some(err.user_message()),
            };
        }
    };

    let sink = Arc::new(TauriQueueSink::new(app.clone()));
    match queue.enqueue(spec, sink) {
        Ok(task) => StartDownloadResponse {
            ok: true,
            task_id: Some(task.id),
            status: task.status,
            error_message: None,
        },
        Err(err) => StartDownloadResponse {
            ok: false,
            task_id: None,
            status: DownloadStatus::Failed,
            error_message: Some(err.user_message()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::download::build_download_args;

    #[test]
    fn start_download_payload_and_response_roundtrip_camel_case_json() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::P1080,
            platform: Some(Platform::YouTube),
            title: Some("Simpan Demo".to_string()),
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: Some("Simpan Demo".to_string()),
            embed_subtitles: true,
            subtitle_mode: Some(SubtitleDownloadMode::Embed),
            subtitle_lang: Some("id".to_string()),
            include_auto_subtitles: false,
            embed_metadata: Some(true),
            embed_thumbnail: Some(false),
            playlist_items: None,
        };

        let json = serde_json::to_string(&payload).expect("serialize StartDownloadPayload");
        assert!(json.contains("\"outputDir\""));
        assert!(json.contains("\"customFilenameStem\""));
        assert!(json.contains("\"embedSubtitles\""));

        let parsed: StartDownloadPayload =
            serde_json::from_str(&json).expect("deserialize StartDownloadPayload");
        assert_eq!(parsed, payload);

        let opts = build_options_from_payload(&parsed, None);
        assert!(build_download_args(&opts).is_ok());

        let resp = StartDownloadResponse {
            ok: true,
            task_id: Some("dl-123-1".to_string()),
            status: DownloadStatus::Queued,
            error_message: None,
        };
        let resp_json = serde_json::to_string(&resp).expect("serialize StartDownloadResponse");
        assert!(resp_json.contains("\"taskId\""));
    }

    #[test]
    fn build_options_from_payload_resolves_colliding_custom_filename_stem() {
        let dir = std::env::temp_dir().join(format!(
            "simpan_cmd_dl_collision_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        std::fs::write(dir.join("Simpan Clip.mp4"), b"existing").expect("write existing file");

        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: dir.to_string_lossy().into_owned(),
            preset: DownloadQualityPreset::P1080,
            platform: None,
            title: None,
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: Some("Simpan Clip".to_string()),
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: Some(false),
            embed_thumbnail: Some(false),
            playlist_items: None,
        };

        let opts = build_options_from_payload(&payload, None);
        assert_eq!(
            opts.custom_filename_stem.as_deref(),
            Some("Simpan Clip (1)")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_options_defaults_metadata_and_thumbnail_embedding_for_audio_presets() {
        let payload = StartDownloadPayload {
            url: "https://youtu.be/dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Music".to_string(),
            preset: DownloadQualityPreset::AudioM4a,
            platform: None,
            title: None,
            thumbnail_url: None,
            audio_quality: Some(AudioQuality::Kbps192),
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: None,
        };

        let opts = build_options_from_payload(&payload, None);
        assert!(opts.embed_metadata);
        assert!(opts.embed_thumbnail);
        assert_eq!(opts.audio_quality, Some(AudioQuality::Kbps192));

        let args = build_download_args(&opts).expect("build M4A args");
        assert!(args.contains(&"--audio-format".to_string()));
        assert!(args.contains(&"m4a".to_string()));
        assert!(args.contains(&"192K".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
    }

    #[test]
    fn build_options_respects_explicit_false_embedding_overrides_for_audio_presets() {
        let payload = StartDownloadPayload {
            url: "https://youtu.be/dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Music".to_string(),
            preset: DownloadQualityPreset::AudioMp3,
            platform: None,
            title: None,
            thumbnail_url: None,
            audio_quality: Some(AudioQuality::Kbps320),
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: Some(false),
            embed_thumbnail: Some(false),
            playlist_items: None,
        };

        let opts = build_options_from_payload(&payload, None);
        assert!(!opts.embed_metadata);
        assert!(!opts.embed_thumbnail);

        let args = build_download_args(&opts).expect("build MP3 opt-out args");
        assert!(args.contains(&"--audio-format".to_string()));
        assert!(args.contains(&"mp3".to_string()));
        assert!(args.contains(&"320K".to_string()));
        assert!(!args.contains(&"--embed-metadata".to_string()));
        assert!(!args.contains(&"--embed-thumbnail".to_string()));
        assert!(!args.contains(&"--convert-thumbnails".to_string()));
    }

    #[test]
    fn build_options_maps_srt_file_subtitle_mode_and_auto_captions_from_payload() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::P1080,
            platform: Some(Platform::YouTube),
            title: Some("YouTube CC Demo".to_string()),
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: Some(SubtitleDownloadMode::SrtFile),
            subtitle_lang: Some("id,en".to_string()),
            include_auto_subtitles: true,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: None,
        };

        let json = serde_json::to_string(&payload).expect("serialize subtitle payload");
        assert!(json.contains("\"subtitleMode\":\"srt_file\""));
        assert!(json.contains("\"includeAutoSubtitles\":true"));

        let opts = build_options_from_payload(&payload, None);
        assert_eq!(opts.subtitle_mode, SubtitleDownloadMode::SrtFile);
        assert!(!opts.embed_subtitles);
        assert!(opts.include_auto_subtitles);

        let args = build_download_args(&opts).expect("build SRT args from payload");
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--write-auto-subs".to_string()));
        assert!(args.contains(&"--convert-subs".to_string()));
        assert!(args.contains(&"srt".to_string()));
        assert!(!args.contains(&"--embed-subs".to_string()));
    }

    #[test]
    fn build_options_preserves_legacy_embed_subtitles_fallback_when_subtitle_mode_is_none() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::Best,
            platform: Some(Platform::YouTube),
            title: None,
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: None,
            embed_subtitles: true,
            subtitle_mode: None,
            subtitle_lang: Some("id".to_string()),
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: None,
        };

        let opts = build_options_from_payload(&payload, None);
        assert_eq!(opts.subtitle_mode, SubtitleDownloadMode::Embed);
        assert_eq!(opts.effective_subtitle_mode(), SubtitleDownloadMode::Embed);
        assert!(opts.embed_subtitles);
        assert!(!opts.include_auto_subtitles);

        let args = build_download_args(&opts).expect("build legacy embed subtitle args");
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--embed-subs".to_string()));
        assert!(args.contains(&"id".to_string()));
        assert!(!args.contains(&"--write-auto-subs".to_string()));
        assert!(!args.contains(&"--convert-subs".to_string()));
    }

    #[test]
    fn build_options_forwards_playlist_items_and_serializes_camel_case() {
        let payload = StartDownloadPayload {
            url: "https://www.instagram.com/p/Cx9AbC12345/".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::Best,
            platform: Some(Platform::Instagram),
            title: Some("Carousel Bali".to_string()),
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: Some("Carousel Bali".to_string()),
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: Some("1,3".to_string()),
        };

        let json = serde_json::to_string(&payload).expect("serialize carousel payload");
        assert!(json.contains("\"playlistItems\":\"1,3\""));

        let opts = build_options_from_payload(&payload, None);
        assert!(opts.allow_playlist);
        assert_eq!(opts.playlist_items.as_deref(), Some("1,3"));

        let args = build_download_args(&opts).expect("build carousel download args");
        assert!(args.contains(&"--playlist-items".to_string()));
        assert!(args.contains(&"1,3".to_string()));
        assert!(!args.contains(&"--no-playlist".to_string()));
    }

    #[test]
    fn apply_network_settings_to_options_fills_missing_fields_and_preserves_explicit_overrides() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::P720,
            platform: Some(Platform::YouTube),
            title: None,
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: None,
        };

        let settings = AppSettings {
            download_rate_limit: Some("2M".to_string()),
            proxy_url: Some("socks5://127.0.0.1:1080".to_string()),
            ..AppSettings::default()
        };

        let mut opts = build_options_from_payload(&payload, None);
        apply_network_settings_to_options(&mut opts, &settings);
        assert_eq!(opts.rate_limit.as_deref(), Some("2M"));
        assert_eq!(opts.proxy_url.as_deref(), Some("socks5://127.0.0.1:1080"));

        let args = build_download_args(&opts).expect("build args with applied network settings");
        let rate_idx = args.iter().position(|a| a == "--limit-rate").expect("--limit-rate");
        let proxy_idx = args.iter().position(|a| a == "--proxy").expect("--proxy");
        let sep_idx = args.iter().position(|a| a == "--").expect("--");
        assert_eq!(args.get(rate_idx + 1).map(String::as_str), Some("2M"));
        assert_eq!(args.get(proxy_idx + 1).map(String::as_str), Some("socks5://127.0.0.1:1080"));
        assert!(rate_idx < sep_idx && proxy_idx < sep_idx);

        // Nilai eksplisit yang sudah ada di options tidak boleh tertimpa oleh settings
        let mut overridden = build_options_from_payload(&payload, None);
        overridden.rate_limit = Some("500K".to_string());
        overridden.proxy_url = Some("http://127.0.0.1:8080".to_string());
        apply_network_settings_to_options(&mut overridden, &settings);
        assert_eq!(overridden.rate_limit.as_deref(), Some("500K"));
        assert_eq!(overridden.proxy_url.as_deref(), Some("http://127.0.0.1:8080"));
    }
}
