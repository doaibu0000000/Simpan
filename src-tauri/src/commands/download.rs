use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::core::dependencies::{find_binary_in_path, FFMPEG_BINARY, YT_DLP_BINARY};
use crate::core::engine::audio::{ensure_ffmpeg_for_audio, is_audio_preset, AudioQuality};
use crate::core::engine::download::{build_download_args, DownloadCommandOptions};
use crate::core::engine::runner::{
    generate_task_id, run_download_with_binary, DownloadEventSink, DownloadStatusEvent,
    EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATUS,
};
use crate::core::filesystem::{expected_extension_for_preset, resolve_unique_filename_stem};
use crate::core::models::{DownloadProgress, DownloadQualityPreset, DownloadStatus};

/// Payload IPC untuk memulai satu unduhan dengan streaming progress via Tauri Emitter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadPayload {
    pub url: String,
    pub output_dir: String,
    pub preset: DownloadQualityPreset,
    #[serde(default)]
    pub audio_quality: Option<AudioQuality>,
    #[serde(default)]
    pub custom_filename_stem: Option<String>,
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub embed_metadata: Option<bool>,
    #[serde(default)]
    pub embed_thumbnail: Option<bool>,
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

struct TauriDownloadSink {
    app: AppHandle,
}

impl DownloadEventSink for TauriDownloadSink {
    fn on_progress(&self, progress: DownloadProgress) {
        let _ = self.app.emit(EVENT_DOWNLOAD_PROGRESS, progress);
    }

    fn on_status(&self, event: DownloadStatusEvent) {
        let _ = self.app.emit(EVENT_DOWNLOAD_STATUS, event);
    }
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

    DownloadCommandOptions {
        url: payload.url.clone(),
        output_dir: payload.output_dir.clone(),
        preset: payload.preset.clone(),
        audio_quality: payload.audio_quality,
        custom_filename_stem: resolved_stem,
        ffmpeg_location,
        embed_subtitles: payload.embed_subtitles,
        subtitle_lang: payload.subtitle_lang.clone(),
        // Untuk mode audio MP3/M4A, embed metadata & cover thumbnail aktif default bila tidak dimatikan eksplisit.
        embed_metadata: payload.embed_metadata.unwrap_or(is_audio),
        embed_thumbnail: payload.embed_thumbnail.unwrap_or(is_audio),
        allow_playlist: false,
    }
}

/// Tauri async IPC command untuk memulai unduhan dan mengalirkan progress via
/// event `download://progress` serta `download://status`.
#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    payload: StartDownloadPayload,
) -> StartDownloadResponse {
    let ffmpeg_location = find_binary_in_path(FFMPEG_BINARY);
    if is_audio_preset(&payload.preset) {
        if let Err(err) = ensure_ffmpeg_for_audio(ffmpeg_location.is_some()) {
            return StartDownloadResponse {
                ok: false,
                task_id: None,
                status: DownloadStatus::Failed,
                error_message: Some(err.user_message()),
            };
        }
    }

    let options = build_options_from_payload(&payload, ffmpeg_location);

    // Validasi URL, direktori tujuan, dan preset secara sinkron sebelum spawn proses.
    if let Err(err) = build_download_args(&options) {
        return StartDownloadResponse {
            ok: false,
            task_id: None,
            status: DownloadStatus::Failed,
            error_message: Some(err.user_message()),
        };
    }

    let task_id = generate_task_id();
    let binary =
        find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));

    let spawned_task_id = task_id.clone();
    let sink = TauriDownloadSink { app };

    tauri::async_runtime::spawn(async move {
        let _ = run_download_with_binary(&spawned_task_id, &binary, &options, &sink).await;
    });

    StartDownloadResponse {
        ok: true,
        task_id: Some(task_id),
        status: DownloadStatus::Queued,
        error_message: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_download_payload_and_response_roundtrip_camel_case_json() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::P1080,
            audio_quality: None,
            custom_filename_stem: Some("Simpan Demo".to_string()),
            embed_subtitles: true,
            subtitle_lang: Some("id".to_string()),
            embed_metadata: Some(true),
            embed_thumbnail: Some(false),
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
            audio_quality: None,
            custom_filename_stem: Some("Simpan Clip".to_string()),
            embed_subtitles: false,
            subtitle_lang: None,
            embed_metadata: Some(false),
            embed_thumbnail: Some(false),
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
            audio_quality: Some(AudioQuality::Kbps192),
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_lang: None,
            embed_metadata: None,
            embed_thumbnail: None,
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
            audio_quality: Some(AudioQuality::Kbps320),
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_lang: None,
            embed_metadata: Some(false),
            embed_thumbnail: Some(false),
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
}
