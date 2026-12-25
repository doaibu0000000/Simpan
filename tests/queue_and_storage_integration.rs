use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use simpan::core::engine::download::DownloadCommandOptions;
use simpan::core::engine::runner::{
    CancelToken, DownloadEventSink, DownloadExecutionOutcome, DownloadStatusEvent,
};
use simpan::core::engine::EngineError;
use simpan::core::models::{
    DownloadProgress, DownloadQualityPreset, DownloadRequest, DownloadStatus, Platform,
    SubtitleDownloadMode,
};
use simpan::core::queue::{
    BoxFuture, DownloadQueueManager, EnqueueTaskSpec, QueueEventSink, QueueSnapshot,
    QueueTaskExecutor,
};
use simpan::core::storage::history::{HistoryEntry, HistoryFilter, HistoryStore};
use simpan::core::storage::settings::{AppSettings, SettingsStore};

static INT_QUEUE_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempIntegrationDir {
    dir: PathBuf,
}

impl TempIntegrationDir {
    fn new(prefix: &str) -> Self {
        let id = INT_QUEUE_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "simpan_int_q_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { dir }
    }
}

impl Drop for TempIntegrationDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[derive(Default)]
struct RecordingSink {
    statuses: Mutex<Vec<DownloadStatusEvent>>,
    snapshots: Mutex<Vec<QueueSnapshot>>,
}

impl DownloadEventSink for RecordingSink {
    fn on_progress(&self, _progress: DownloadProgress) {}

    fn on_status(&self, event: DownloadStatusEvent) {
        self.statuses.lock().unwrap().push(event);
    }
}

impl QueueEventSink for RecordingSink {
    fn on_queue_updated(&self, snapshot: QueueSnapshot) {
        self.snapshots.lock().unwrap().push(snapshot);
    }
}

struct BurstCountingExecutor {
    delay: Duration,
    active: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
}

impl QueueTaskExecutor for BurstCountingExecutor {
    fn execute<'a>(
        &'a self,
        task_id: &'a str,
        options: &'a DownloadCommandOptions,
        sink: &'a dyn DownloadEventSink,
        mut cancel_token: CancelToken,
    ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
        let task_id = task_id.to_string();
        let output_path = format!("{}/{task_id}.mp4", options.output_dir);
        let delay = self.delay;
        let active = self.active.clone();
        let peak = self.peak.clone();

        Box::pin(async move {
            let current = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(current, Ordering::SeqCst);

            sink.on_status(DownloadStatusEvent {
                task_id: task_id.clone(),
                status: DownloadStatus::Downloading,
                output_path: None,
                error_message: None,
                postprocessor: None,
            });

            let result = tokio::select! {
                _ = cancel_token.cancelled() => {
                    sink.on_status(DownloadStatusEvent {
                        task_id: task_id.clone(),
                        status: DownloadStatus::Cancelled,
                        output_path: None,
                        error_message: None,
                        postprocessor: None,
                    });
                    Ok(DownloadExecutionOutcome {
                        task_id,
                        status: DownloadStatus::Cancelled,
                        output_path: None,
                        error_message: None,
                    })
                }
                _ = tokio::time::sleep(delay) => {
                    sink.on_status(DownloadStatusEvent {
                        task_id: task_id.clone(),
                        status: DownloadStatus::Completed,
                        output_path: Some(output_path.clone()),
                        error_message: None,
                        postprocessor: None,
                    });
                    Ok(DownloadExecutionOutcome {
                        task_id,
                        status: DownloadStatus::Completed,
                        output_path: Some(output_path),
                        error_message: None,
                    })
                }
            };

            active.fetch_sub(1, Ordering::SeqCst);
            result
        })
    }
}

fn sample_spec(url: &str, platform: Platform, output_dir: &str, title: &str) -> EnqueueTaskSpec {
    let request = DownloadRequest {
        url: url.to_string(),
        platform,
        output_dir: output_dir.to_string(),
        preset: DownloadQualityPreset::P720,
        embed_subtitles: false,
        subtitle_lang: None,
    };

    let options = DownloadCommandOptions {
        url: url.to_string(),
        output_dir: output_dir.to_string(),
        preset: DownloadQualityPreset::P720,
        audio_quality: None,
        custom_filename_stem: Some(title.to_string()),
        ffmpeg_location: None,
        embed_subtitles: false,
        subtitle_mode: SubtitleDownloadMode::None,
        subtitle_lang: None,
        include_auto_subtitles: false,
        embed_metadata: false,
        embed_thumbnail: false,
        allow_playlist: false,
        playlist_items: None,
        rate_limit: Some("2M".to_string()),
        proxy_url: None,
        cookies_from_browser: None,
        cookies_file: None,
        direct_plan: None,
        pending_hydration: None,
    };

    EnqueueTaskSpec {
        request,
        options,
        title: Some(title.to_string()),
        thumbnail_url: None,
        duration_seconds: None,
        file_ext: None,
        format_display: None,
    }
}

async fn wait_until_idle(queue: &DownloadQueueManager) -> QueueSnapshot {
    for _ in 0..200 {
        let snap = queue.snapshot();
        if snap.active_count == 0 && snap.queued_count == 0 {
            return snap;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    panic!(
        "queue did not settle within timeout: {:?}",
        queue.snapshot()
    );
}

#[tokio::test]
async fn queue_enforces_concurrency_limit_of_three_across_eight_burst_tasks() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let executor = Arc::new(BurstCountingExecutor {
        delay: Duration::from_millis(60),
        active: active.clone(),
        peak: peak.clone(),
    });

    let queue = DownloadQueueManager::with_executor(3, executor);
    let sink = Arc::new(RecordingSink::default());

    for idx in 1..=8 {
        let url = format!("https://www.youtube.com/watch?v=dQw4w9WgXc{idx}");
        queue
            .enqueue(
                sample_spec(
                    &url,
                    Platform::YouTube,
                    "/downloads",
                    &format!("Burst #{idx}"),
                ),
                sink.clone(),
            )
            .expect("enqueue burst task");
    }

    let final_snap = wait_until_idle(&queue).await;
    assert_eq!(final_snap.completed_count, 8);
    assert_eq!(final_snap.failed_count, 0);
    assert_eq!(final_snap.cancelled_count, 0);
    assert_eq!(active.load(Ordering::SeqCst), 0);
    assert!(
        peak.load(Ordering::SeqCst) <= 3,
        "peak concurrency exceeded limit 3: {}",
        peak.load(Ordering::SeqCst)
    );
    assert!(peak.load(Ordering::SeqCst) >= 2);
}

#[tokio::test]
async fn queue_cancel_then_retry_completes_cleanly_and_supports_clear_finished() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let executor = Arc::new(BurstCountingExecutor {
        delay: Duration::from_millis(120),
        active,
        peak,
    });

    let queue = DownloadQueueManager::with_executor(1, executor);
    let sink = Arc::new(RecordingSink::default());

    let task = queue
        .enqueue(
            sample_spec(
                "https://www.tiktok.com/@simpan/video/7345678901234567890",
                Platform::TikTok,
                "/downloads",
                "Cancel Retry Clip",
            ),
            sink.clone(),
        )
        .expect("enqueue task");

    // Batalkan tugas saat sedang aktif/queued -> status Cancelled
    tokio::time::sleep(Duration::from_millis(25)).await;
    let cancelled = queue
        .cancel_task(&task.id, sink.clone())
        .expect("cancel active task");
    assert_eq!(cancelled.status, DownloadStatus::Cancelled);

    let after_cancel = wait_until_idle(&queue).await;
    assert_eq!(after_cancel.cancelled_count, 1);

    // Retry tugas yang dibatalkan -> generasi baru selesai hingga Completed
    let retried = queue
        .retry_task(&task.id, sink.clone())
        .expect("retry cancelled task");
    assert_eq!(retried.status, DownloadStatus::Queued);

    let after_retry = wait_until_idle(&queue).await;
    assert_eq!(after_retry.completed_count, 1);
    assert_eq!(after_retry.cancelled_count, 0);

    // Bersihkan tugas selesai -> antrean kembali kosong
    let (removed, after_clear) = queue.clear_finished_tasks(sink);
    assert_eq!(removed, 1);
    assert!(after_clear.tasks.is_empty());
}

#[tokio::test]
async fn queue_handles_rapid_dynamic_concurrency_changes_without_permit_deadlock() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let executor = Arc::new(BurstCountingExecutor {
        delay: Duration::from_millis(45),
        active,
        peak,
    });

    let queue = DownloadQueueManager::with_executor(2, executor);
    let sink = Arc::new(RecordingSink::default());

    for idx in 1..=6 {
        queue
            .enqueue(
                sample_spec(
                    &format!("https://x.com/rustlang/status/189012345678901234{idx}"),
                    Platform::X,
                    "/downloads",
                    &format!("Dynamic #{idx}"),
                ),
                sink.clone(),
            )
            .expect("enqueue dynamic task");
    }

    assert_eq!(queue.set_max_concurrency(1), 1);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(queue.set_max_concurrency(6), 6);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(queue.set_max_concurrency(99), 6);
    assert_eq!(queue.set_max_concurrency(0), 1);

    let final_snap = wait_until_idle(&queue).await;
    assert_eq!(final_snap.completed_count, 6);
    assert_eq!(final_snap.max_concurrency, 1);
}

#[tokio::test]
async fn end_to_end_completed_task_persists_into_history_and_settings_stores() {
    let temp = TempIntegrationDir::new("e2e_storage");
    let media_file = temp.dir.join("simpan-e2e-result.mp4");
    fs::write(&media_file, vec![42u8; 6144]).expect("write simulated output file");

    // 1. Persistensi SettingsStore termasuk rate limit & proxy
    let settings_path = temp.dir.join("settings.json");
    let settings_store = SettingsStore::load_from_path(settings_path.clone());
    let saved_settings = settings_store
        .update(AppSettings {
            default_download_dir: Some(temp.dir.to_string_lossy().into_owned()),
            max_concurrent_downloads: 4,
            download_rate_limit: Some("3.5m".to_string()),
            proxy_url: Some("SOCKS5://127.0.0.1:1080".to_string()),
            clipboard_watcher_enabled: true,
            ..AppSettings::default()
        })
        .expect("save settings");
    assert_eq!(saved_settings.download_rate_limit.as_deref(), Some("3.5M"));
    assert_eq!(
        saved_settings.proxy_url.as_deref(),
        Some("socks5://127.0.0.1:1080")
    );

    let reloaded_settings = SettingsStore::load_from_path(settings_path).get();
    assert_eq!(reloaded_settings, saved_settings);

    // 2. Jalankan antrean sampai selesai lalu catat ke HistoryStore & uji query
    let executor = Arc::new(BurstCountingExecutor {
        delay: Duration::from_millis(20),
        active: Arc::new(AtomicUsize::new(0)),
        peak: Arc::new(AtomicUsize::new(0)),
    });
    let queue = DownloadQueueManager::with_executor(2, executor);
    let sink = Arc::new(RecordingSink::default());

    let task = queue
        .enqueue(
            sample_spec(
                "https://www.instagram.com/reel/Cx9AbC12345/",
                Platform::Instagram,
                &temp.dir.to_string_lossy(),
                "Reel E2E Integration",
            ),
            sink,
        )
        .expect("enqueue e2e task");

    let _ = wait_until_idle(&queue).await;
    let completed_task = queue.get_task(&task.id).expect("get completed task");
    assert_eq!(completed_task.status, DownloadStatus::Completed);

    let history_path = temp.dir.join("history.json");
    let history_store = HistoryStore::load_from_path(history_path.clone());
    let entry =
        HistoryEntry::from_completed_task(&completed_task, Some(&media_file.to_string_lossy()));
    let recorded = history_store.record(entry).expect("record history");
    assert_eq!(recorded.filesize_bytes, Some(6144));

    let reloaded_history = HistoryStore::load_from_path(history_path);
    let query_res = reloaded_history.query(Some(HistoryFilter {
        query: Some("e2e integration".to_string()),
        platform: Some(Platform::Instagram),
        limit: Some(10),
    }));
    assert_eq!(query_res.total_count, 1);
    assert_eq!(query_res.filtered_count, 1);
    assert_eq!(query_res.entries[0].filesize_bytes, Some(6144));
    assert_eq!(
        query_res.platform_counts.get(&Platform::Instagram),
        Some(&1)
    );
}
