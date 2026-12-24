use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::download::{
    apply_network_settings_to_options, build_options_from_payload, StartDownloadPayload,
};
use crate::core::dependencies::{find_binary_in_path, FFMPEG_BINARY};
use crate::core::engine::audio::{ensure_ffmpeg_for_audio, is_audio_preset, AudioQuality};
use crate::core::engine::runner::{
    DownloadEventSink, DownloadStatusEvent, EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATUS,
};
use crate::core::engine::EngineError;
use crate::core::models::{
    DownloadProgress, DownloadQualityPreset, DownloadRequest, DownloadStatus, DownloadTask,
    Platform, SubtitleDownloadMode,
};
use crate::core::platform::{parse_batch_urls, parse_supported_url, ParsedPlatformUrl};
use crate::core::queue::{
    DownloadQueueManager, EnqueueTaskSpec, QueueEventSink, QueueSnapshot, EVENT_QUEUE_UPDATED,
};
use crate::core::storage::history::{HistoryEntry, HistoryStore};
use crate::core::storage::settings::{AppSettings, SettingsStore};

/// Respons terstruktur dari command IPC `enqueue_download`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueDownloadResponse {
    pub ok: bool,
    pub task: Option<DownloadTask>,
    pub queue: QueueSnapshot,
    pub error_message: Option<String>,
}

/// Respons terstruktur dari command IPC kontrol tugas antrean
/// (`cancel_download_task`, `retry_download_task`, `remove_download_task`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueActionResponse {
    pub ok: bool,
    pub task: Option<DownloadTask>,
    pub queue: QueueSnapshot,
    pub error_message: Option<String>,
}

/// Respons terstruktur dari command IPC `clear_finished_tasks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearFinishedTasksResponse {
    pub ok: bool,
    pub removed_count: usize,
    pub queue: QueueSnapshot,
}

/// Payload IPC untuk memasukkan beberapa URL sekaligus (batch multi-baris) ke antrean.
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

/// Detail satu baris/URL yang gagal masuk ke antrean saat operasi batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEnqueueFailure {
    pub line_number: usize,
    pub url: String,
    pub message: String,
}

/// Respons terstruktur dari command IPC `enqueue_batch_downloads`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueBatchResponse {
    pub ok: bool,
    pub enqueued: Vec<DownloadTask>,
    pub skipped_duplicates: usize,
    pub failures: Vec<BatchEnqueueFailure>,
    pub queue: QueueSnapshot,
    pub error_message: Option<String>,
}

/// Membuat judul tampilan ringkas untuk tugas batch sebelum metadata penuh diambil.
pub fn default_batch_task_title(parsed: &ParsedPlatformUrl) -> String {
    let platform_name = parsed.platform.display_name();
    match parsed.content_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(content_id) => format!("{platform_name} • {content_id}"),
        None => format!("Media Publik {platform_name}"),
    }
}

/// Mem-parsing daftar URL batch menjadi payload per item yang siap dimasukkan ke antrean.
pub fn build_batch_item_payloads(
    payload: &EnqueueBatchPayload,
) -> (Vec<(usize, StartDownloadPayload)>, usize, Vec<BatchEnqueueFailure>) {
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
                audio_quality: payload.audio_quality,
                custom_filename_stem: None,
                embed_subtitles: payload.embed_subtitles,
                subtitle_mode: payload.subtitle_mode,
                subtitle_lang: payload.subtitle_lang.clone(),
                include_auto_subtitles: payload.include_auto_subtitles,
                embed_metadata: payload.embed_metadata,
                embed_thumbnail: payload.embed_thumbnail,
                playlist_items: None,
            };
            (item.line_number, single)
        })
        .collect();

    (items, report.duplicate_count, failures)
}

/// Sink Tauri yang menyiarkan event progress, status, dan snapshot antrean ke frontend React.
pub struct TauriQueueSink {
    app: AppHandle,
}

impl TauriQueueSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

/// Merekam tugas unduhan yang baru selesai (`DownloadStatus::Completed`) ke `HistoryStore`,
/// sekaligus membaca ukuran berkas aktual dari disk bila `output_path` tersedia.
pub fn record_completed_task_history(
    task: &DownloadTask,
    event_output_path: Option<&str>,
    history: &HistoryStore,
) -> Result<HistoryEntry, String> {
    let entry = HistoryEntry::from_completed_task(task, event_output_path);
    history.record(entry)
}

impl DownloadEventSink for TauriQueueSink {
    fn on_progress(&self, progress: DownloadProgress) {
        let _ = self.app.emit(EVENT_DOWNLOAD_PROGRESS, progress);
    }

    fn on_status(&self, event: DownloadStatusEvent) {
        if event.status == DownloadStatus::Completed {
            if let (Some(queue), Some(history)) = (
                self.app.try_state::<DownloadQueueManager>(),
                self.app.try_state::<HistoryStore>(),
            ) {
                if let Some(task) = queue.get_task(&event.task_id) {
                    let _ = record_completed_task_history(
                        &task,
                        event.output_path.as_deref(),
                        &history,
                    );
                }
            }
        }
        let _ = self.app.emit(EVENT_DOWNLOAD_STATUS, event);
    }
}

impl QueueEventSink for TauriQueueSink {
    fn on_queue_updated(&self, snapshot: QueueSnapshot) {
        let _ = self.app.emit(EVENT_QUEUE_UPDATED, snapshot);
    }
}

/// Menentukan platform tugas dari field eksplisit payload atau deteksi otomatis URL.
pub fn resolve_platform_for_payload(payload: &StartDownloadPayload) -> Platform {
    if let Some(platform) = payload.platform {
        return platform;
    }

    parse_supported_url(&payload.url)
        .map(|parsed| parsed.platform)
        .unwrap_or(Platform::YouTube)
}

/// Menyiapkan `EnqueueTaskSpec` dari payload IPC tanpa override `AppSettings`.
pub fn prepare_enqueue_spec(payload: &StartDownloadPayload) -> Result<EnqueueTaskSpec, EngineError> {
    prepare_enqueue_spec_with_settings(payload, None)
}

/// Menyiapkan `EnqueueTaskSpec` dari payload IPC, termasuk cek ketersediaan FFmpeg
/// untuk preset audio MP3/M4A, resolusi kolisi nama file, dan penerapan opsi jaringan
/// (`download_rate_limit` & `proxy_url`) dari `AppSettings` bila tersedia.
pub fn prepare_enqueue_spec_with_settings(
    payload: &StartDownloadPayload,
    settings: Option<&AppSettings>,
) -> Result<EnqueueTaskSpec, EngineError> {
    let ffmpeg_location = find_binary_in_path(FFMPEG_BINARY);
    if is_audio_preset(&payload.preset) {
        ensure_ffmpeg_for_audio(ffmpeg_location.is_some())?;
    }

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
    })
}

/// Memasukkan satu tugas unduhan baru ke antrean async Rust yang dibatasi Semaphore.
#[tauri::command]
pub async fn enqueue_download(
    app: AppHandle,
    payload: StartDownloadPayload,
) -> EnqueueDownloadResponse {
    let queue = app.state::<DownloadQueueManager>();
    let saved_settings = app.try_state::<SettingsStore>().map(|s| s.get());
    let spec = match prepare_enqueue_spec_with_settings(&payload, saved_settings.as_ref()) {
        Ok(spec) => spec,
        Err(err) => {
            return EnqueueDownloadResponse {
                ok: false,
                task: None,
                queue: queue.snapshot(),
                error_message: Some(err.user_message()),
            };
        }
    };

    let sink = Arc::new(TauriQueueSink::new(app.clone()));
    match queue.enqueue(spec, sink) {
        Ok(task) => EnqueueDownloadResponse {
            ok: true,
            task: Some(task),
            queue: queue.snapshot(),
            error_message: None,
        },
        Err(err) => EnqueueDownloadResponse {
            ok: false,
            task: None,
            queue: queue.snapshot(),
            error_message: Some(err.user_message()),
        },
    }
}

/// Mengambil snapshot terbaru seluruh antrean unduhan dan batas paralelismenya.
#[tauri::command]
pub fn get_download_queue(queue: State<'_, DownloadQueueManager>) -> QueueSnapshot {
    queue.snapshot()
}

/// Mengambil detail satu tugas unduhan berdasarkan `task_id`.
#[tauri::command]
pub fn get_download_task(
    queue: State<'_, DownloadQueueManager>,
    task_id: String,
) -> Option<DownloadTask> {
    queue.get_task(&task_id)
}

/// Memperbarui batas maksimum unduhan paralel (`1..=6`) dan memancarkan snapshot terbaru.
#[tauri::command]
pub fn set_queue_concurrency(
    app: AppHandle,
    queue: State<'_, DownloadQueueManager>,
    max_concurrency: usize,
) -> QueueSnapshot {
    let _ = queue.set_max_concurrency(max_concurrency);
    let snapshot = queue.snapshot();
    let _ = app.emit(EVENT_QUEUE_UPDATED, snapshot.clone());
    snapshot
}

/// Membatalkan satu tugas unduhan yang sedang menunggu (`Queued`) atau aktif (`Downloading`/`Muxing`).
#[tauri::command]
pub async fn cancel_download_task(app: AppHandle, task_id: String) -> QueueActionResponse {
    let queue = app.state::<DownloadQueueManager>();
    let sink = Arc::new(TauriQueueSink::new(app.clone()));

    match queue.cancel_task(&task_id, sink) {
        Ok(task) => QueueActionResponse {
            ok: true,
            task: Some(task),
            queue: queue.snapshot(),
            error_message: None,
        },
        Err(err) => QueueActionResponse {
            ok: false,
            task: queue.get_task(&task_id),
            queue: queue.snapshot(),
            error_message: Some(err.user_message()),
        },
    }
}

/// Mengulang satu tugas unduhan berstatus `Failed` atau `Cancelled` memakai konfigurasi aslinya.
#[tauri::command]
pub async fn retry_download_task(app: AppHandle, task_id: String) -> QueueActionResponse {
    let queue = app.state::<DownloadQueueManager>();
    let sink = Arc::new(TauriQueueSink::new(app.clone()));

    match queue.retry_task(&task_id, sink) {
        Ok(task) => QueueActionResponse {
            ok: true,
            task: Some(task),
            queue: queue.snapshot(),
            error_message: None,
        },
        Err(err) => QueueActionResponse {
            ok: false,
            task: queue.get_task(&task_id),
            queue: queue.snapshot(),
            error_message: Some(err.user_message()),
        },
    }
}

/// Menghapus satu tugas berstatus terminal (`Completed`/`Failed`/`Cancelled`) dari antrean.
#[tauri::command]
pub fn remove_download_task(app: AppHandle, task_id: String) -> QueueActionResponse {
    let queue = app.state::<DownloadQueueManager>();
    let sink = Arc::new(TauriQueueSink::new(app.clone()));

    match queue.remove_task(&task_id, sink) {
        Ok(task) => QueueActionResponse {
            ok: true,
            task: Some(task),
            queue: queue.snapshot(),
            error_message: None,
        },
        Err(err) => QueueActionResponse {
            ok: false,
            task: queue.get_task(&task_id),
            queue: queue.snapshot(),
            error_message: Some(err.user_message()),
        },
    }
}

/// Menghapus seluruh tugas berstatus terminal (`Completed`/`Failed`/`Cancelled`)
/// dan memancarkan `download://queue-updated`.
#[tauri::command]
pub fn clear_finished_tasks(app: AppHandle) -> ClearFinishedTasksResponse {
    let queue = app.state::<DownloadQueueManager>();
    let sink = Arc::new(TauriQueueSink::new(app.clone()));
    let (removed_count, snapshot) = queue.clear_finished_tasks(sink);

    ClearFinishedTasksResponse {
        ok: true,
        removed_count,
        queue: snapshot,
    }
}

/// Memasukkan beberapa tautan sekaligus ke `DownloadQueueManager` (dengan deduplikasi
/// URL ternormalisasi dan laporan terpisah untuk baris yang tidak valid).
#[tauri::command]
pub async fn enqueue_batch_downloads(
    app: AppHandle,
    payload: EnqueueBatchPayload,
) -> EnqueueBatchResponse {
    let queue = app.state::<DownloadQueueManager>();

    if payload.output_dir.trim().is_empty() {
        return EnqueueBatchResponse {
            ok: false,
            enqueued: Vec::new(),
            skipped_duplicates: 0,
            failures: Vec::new(),
            queue: queue.snapshot(),
            error_message: Some("Pilih folder tujuan unduhan terlebih dahulu.".to_string()),
        };
    }

    if is_audio_preset(&payload.preset) {
        let ffmpeg_installed = find_binary_in_path(FFMPEG_BINARY).is_some();
        if let Err(err) = ensure_ffmpeg_for_audio(ffmpeg_installed) {
            return EnqueueBatchResponse {
                ok: false,
                enqueued: Vec::new(),
                skipped_duplicates: 0,
                failures: Vec::new(),
                queue: queue.snapshot(),
                error_message: Some(err.user_message()),
            };
        }
    }

    let (items, skipped_duplicates, mut failures) = build_batch_item_payloads(&payload);
    if items.is_empty() {
        return EnqueueBatchResponse {
            ok: false,
            enqueued: Vec::new(),
            skipped_duplicates,
            failures,
            queue: queue.snapshot(),
            error_message: Some(
                "Tidak ada tautan publik valid dari 7 platform yang dapat dimasukkan ke antrean."
                    .to_string(),
            ),
        };
    }

    let sink = Arc::new(TauriQueueSink::new(app.clone()));
    let saved_settings = app.try_state::<SettingsStore>().map(|s| s.get());
    let mut enqueued = Vec::with_capacity(items.len());

    for (line_number, item_payload) in items {
        let url_for_error = item_payload.url.clone();
        match prepare_enqueue_spec_with_settings(&item_payload, saved_settings.as_ref())
            .and_then(|spec| queue.enqueue(spec, sink.clone()))
        {
            Ok(task) => enqueued.push(task),
            Err(err) => failures.push(BatchEnqueueFailure {
                line_number,
                url: url_for_error,
                message: err.user_message(),
            }),
        }
    }

    let ok = !enqueued.is_empty();
    let error_message = if ok {
        None
    } else {
        Some("Semua tautan gagal dimasukkan ke antrean. Periksa detail kesalahan di bawah.".to_string())
    };

    EnqueueBatchResponse {
        ok,
        enqueued,
        skipped_duplicates,
        failures,
        queue: queue.snapshot(),
        error_message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DownloadQualityPreset, DownloadStatus};

    #[test]
    fn resolve_platform_detects_supported_urls_and_honors_explicit_platform() {
        let tiktok_payload = StartDownloadPayload {
            url: "https://www.tiktok.com/@simpan/video/7345678901234567890".to_string(),
            output_dir: "C:/Downloads".to_string(),
            preset: DownloadQualityPreset::Best,
            platform: None,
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
        assert_eq!(resolve_platform_for_payload(&tiktok_payload), Platform::TikTok);

        let explicit_payload = StartDownloadPayload {
            platform: Some(Platform::Pinterest),
            ..tiktok_payload
        };
        assert_eq!(
            resolve_platform_for_payload(&explicit_payload),
            Platform::Pinterest
        );
    }

    #[test]
    fn enqueue_response_and_queue_snapshot_serialize_as_camel_case() {
        let resp = EnqueueDownloadResponse {
            ok: true,
            task: None,
            queue: QueueSnapshot {
                tasks: Vec::new(),
                max_concurrency: 2,
                active_count: 0,
                queued_count: 1,
                completed_count: 0,
                failed_count: 0,
                cancelled_count: 0,
            },
            error_message: None,
        };

        let json = serde_json::to_string(&resp).expect("serialize EnqueueDownloadResponse");
        assert!(json.contains("\"maxConcurrency\":2"));
        assert!(json.contains("\"activeCount\":0"));
        assert!(json.contains("\"queuedCount\":1"));
        assert!(json.contains("\"errorMessage\":null"));

        let parsed: EnqueueDownloadResponse =
            serde_json::from_str(&json).expect("deserialize EnqueueDownloadResponse");
        assert_eq!(parsed, resp);
    }

    #[test]
    fn prepare_enqueue_spec_maps_title_fallback_and_platform() {
        let payload = StartDownloadPayload {
            url: "https://x.com/simpan/status/1800000000000000001".to_string(),
            output_dir: "C:/Downloads".to_string(),
            preset: DownloadQualityPreset::P720,
            platform: None,
            title: Some("  Clip X Publik  ".to_string()),
            thumbnail_url: Some("https://pbs.twimg.com/thumb.jpg".to_string()),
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

        let spec = prepare_enqueue_spec(&payload).expect("build enqueue spec");
        assert_eq!(spec.request.platform, Platform::X);
        assert_eq!(spec.title.as_deref(), Some("Clip X Publik"));
        assert_eq!(
            spec.thumbnail_url.as_deref(),
            Some("https://pbs.twimg.com/thumb.jpg")
        );
        assert_eq!(DownloadStatus::Queued, DownloadStatus::Queued);
    }

    #[test]
    fn prepare_enqueue_spec_falls_back_title_to_custom_filename_stem_when_blank() {
        let payload = StartDownloadPayload {
            url: "https://www.instagram.com/reel/C8AbCdEfGhI/".to_string(),
            output_dir: String::new(),
            preset: DownloadQualityPreset::P1080,
            platform: None,
            title: Some("   ".to_string()),
            thumbnail_url: None,
            audio_quality: None,
            custom_filename_stem: Some("Reel Liburan Publik".to_string()),
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: None,
            embed_thumbnail: None,
            playlist_items: None,
        };

        let spec = prepare_enqueue_spec(&payload).expect("build fallback spec");
        assert_eq!(spec.request.platform, Platform::Instagram);
        assert_eq!(spec.title.as_deref(), Some("Reel Liburan Publik"));
        assert_eq!(
            spec.options.custom_filename_stem.as_deref(),
            Some("Reel Liburan Publik")
        );
    }

    #[test]
    fn queue_action_and_clear_responses_serialize_as_camel_case() {
        let snapshot = QueueSnapshot {
            tasks: Vec::new(),
            max_concurrency: 2,
            active_count: 0,
            queued_count: 0,
            completed_count: 0,
            failed_count: 0,
            cancelled_count: 1,
        };

        let action_resp = QueueActionResponse {
            ok: false,
            task: None,
            queue: snapshot.clone(),
            error_message: Some("Tugas tidak ditemukan.".to_string()),
        };
        let action_json =
            serde_json::to_string(&action_resp).expect("serialize QueueActionResponse");
        assert!(action_json.contains("\"errorMessage\":\"Tugas tidak ditemukan.\""));
        assert!(action_json.contains("\"cancelledCount\":1"));
        let parsed_action: QueueActionResponse =
            serde_json::from_str(&action_json).expect("deserialize QueueActionResponse");
        assert_eq!(parsed_action, action_resp);

        let clear_resp = ClearFinishedTasksResponse {
            ok: true,
            removed_count: 3,
            queue: snapshot,
        };
        let clear_json =
            serde_json::to_string(&clear_resp).expect("serialize ClearFinishedTasksResponse");
        assert!(clear_json.contains("\"removedCount\":3"));
        let parsed_clear: ClearFinishedTasksResponse =
            serde_json::from_str(&clear_json).expect("deserialize ClearFinishedTasksResponse");
        assert_eq!(parsed_clear, clear_resp);
    }

    #[test]
    fn build_batch_item_payloads_deduplicates_normalizes_and_preserves_failures() {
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

        let (items, duplicates, failures) = build_batch_item_payloads(&payload);
        assert_eq!(items.len(), 2);
        assert_eq!(duplicates, 1);
        assert_eq!(failures.len(), 1);

        assert_eq!(items[0].0, 1);
        assert_eq!(items[0].1.platform, Some(Platform::YouTube));
        assert_eq!(
            items[0].1.url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            items[0].1.title.as_deref(),
            Some("YouTube • dQw4w9WgXcQ")
        );

        assert_eq!(items[1].0, 3);
        assert_eq!(items[1].1.platform, Some(Platform::TikTok));
        assert_eq!(failures[0].line_number, 4);

        let batch_resp = EnqueueBatchResponse {
            ok: true,
            enqueued: Vec::new(),
            skipped_duplicates: duplicates,
            failures,
            queue: QueueSnapshot {
                tasks: Vec::new(),
                max_concurrency: 2,
                active_count: 0,
                queued_count: 2,
                completed_count: 0,
                failed_count: 0,
                cancelled_count: 0,
            },
            error_message: None,
        };

        let json = serde_json::to_string(&batch_resp).expect("serialize EnqueueBatchResponse");
        assert!(json.contains("\"skippedDuplicates\":1"));
        assert!(json.contains("\"lineNumber\":4"));

        let parsed: EnqueueBatchResponse =
            serde_json::from_str(&json).expect("deserialize EnqueueBatchResponse");
        assert_eq!(parsed, batch_resp);
    }

    #[test]
    fn default_batch_task_title_falls_back_when_content_id_is_missing_or_blank() {
        use crate::core::models::MediaKind;

        let base = ParsedPlatformUrl {
            platform: Platform::Pinterest,
            original_url: "https://pin.it/6AbCdEf99".to_string(),
            normalized_url: "https://pin.it/6AbCdEf99".to_string(),
            content_id: None,
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: false,
            playlist_id: None,
        };
        assert_eq!(default_batch_task_title(&base), "Media Publik Pinterest");

        let blank_id = ParsedPlatformUrl {
            content_id: Some("   \t  ".to_string()),
            ..base.clone()
        };
        assert_eq!(default_batch_task_title(&blank_id), "Media Publik Pinterest");

        let trimmed_id = ParsedPlatformUrl {
            content_id: Some("  6AbCdEf99  ".to_string()),
            ..base
        };
        assert_eq!(
            default_batch_task_title(&trimmed_id),
            "Pinterest • 6AbCdEf99"
        );
    }

    #[test]
    fn record_completed_task_history_persists_entry_with_real_file_size() {
        let temp_dir = std::env::temp_dir().join(format!(
            "simpan_queue_history_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).expect("create temp test dir");

        let media_path = temp_dir.join("simpan-demo.mp4");
        std::fs::write(&media_path, vec![7u8; 2048]).expect("write temp media file");

        let history_path = temp_dir.join("history.json");
        let store = HistoryStore::load_from_path(history_path);

        let task = DownloadTask {
            id: "task-history-1".to_string(),
            request: DownloadRequest {
                url: "https://www.tiktok.com/@kreator.id/video/7345678901234567890".to_string(),
                platform: Platform::TikTok,
                output_dir: temp_dir.to_string_lossy().into_owned(),
                preset: DownloadQualityPreset::Best,
                embed_subtitles: false,
                subtitle_lang: None,
            },
            title: Some("Video TikTok Publik".to_string()),
            thumbnail_url: None,
            status: DownloadStatus::Completed,
            progress: None,
            output_path: None,
            error_message: None,
            created_at_epoch_ms: 1_700_000_000_000,
            updated_at_epoch_ms: 1_700_000_001_000,
        };

        let recorded = record_completed_task_history(
            &task,
            Some(&media_path.to_string_lossy()),
            &store,
        )
        .expect("record completed task in history");

        assert_eq!(recorded.platform, Platform::TikTok);
        assert_eq!(recorded.title, "Video TikTok Publik");
        assert_eq!(recorded.filesize_bytes, Some(2048));
        assert_eq!(store.len(), 1);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn prepare_enqueue_spec_with_settings_applies_rate_limit_and_proxy_url() {
        let payload = StartDownloadPayload {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: "/tmp/simpan-downloads".to_string(),
            preset: DownloadQualityPreset::P720,
            platform: Some(Platform::YouTube),
            title: Some("Demo Network Settings".to_string()),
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
            proxy_url: Some("http://127.0.0.1:8080".to_string()),
            ..AppSettings::default()
        };

        let spec = prepare_enqueue_spec_with_settings(&payload, Some(&settings))
            .expect("prepare spec with saved network settings");
        assert_eq!(spec.options.rate_limit.as_deref(), Some("2M"));
        assert_eq!(
            spec.options.proxy_url.as_deref(),
            Some("http://127.0.0.1:8080")
        );
    }
}
