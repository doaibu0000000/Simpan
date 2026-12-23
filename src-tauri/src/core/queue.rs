use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::core::dependencies::{find_binary_in_path, YT_DLP_BINARY};
use crate::core::engine::download::{build_download_args, DownloadCommandOptions};
use crate::core::engine::runner::{
    generate_task_id, run_download_with_binary, DownloadEventSink, DownloadExecutionOutcome,
    DownloadStatusEvent,
};
use crate::core::engine::EngineError;
use crate::core::models::{DownloadProgress, DownloadRequest, DownloadStatus, DownloadTask};

/// Batas default unduhan paralel secara bersamaan.
pub const DEFAULT_MAX_CONCURRENT_DOWNLOADS: usize = 2;

/// Batas minimum paralelisme antrean unduhan.
pub const MIN_CONCURRENT_DOWNLOADS: usize = 1;

/// Batas maksimum paralelisme antrean unduhan agar jaringan & disk tetap stabil.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 6;

/// Nama channel event Tauri saat snapshot antrean berubah (enqueue, status, concurrency).
pub const EVENT_QUEUE_UPDATED: &str = "download://queue-updated";

/// Membatasi nilai paralelisme ke rentang aman `[1, 6]`.
pub fn clamp_concurrency(limit: usize) -> usize {
    limit.clamp(MIN_CONCURRENT_DOWNLOADS, MAX_CONCURRENT_DOWNLOADS)
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_terminal_status(status: DownloadStatus) -> bool {
    matches!(
        status,
        DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
    )
}

fn is_active_status(status: DownloadStatus) -> bool {
    matches!(
        status,
        DownloadStatus::Inspecting | DownloadStatus::Downloading | DownloadStatus::Muxing
    )
}

/// Spesifikasi lengkap satu tugas yang akan dimasukkan ke dalam `DownloadQueueManager`.
#[derive(Debug, Clone)]
pub struct EnqueueTaskSpec {
    pub request: DownloadRequest,
    pub options: DownloadCommandOptions,
    pub title: Option<String>,
    pub thumbnail_url: Option<String>,
}

/// Ringkasan state antrean yang aman diserialisasi ke frontend React.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueSnapshot {
    pub tasks: Vec<DownloadTask>,
    pub max_concurrency: usize,
    pub active_count: usize,
    pub queued_count: usize,
    pub completed_count: usize,
    pub failed_count: usize,
    pub cancelled_count: usize,
}

/// Extension dari `DownloadEventSink` agar manajer antrean juga bisa menyiarkan
/// pembaruan `QueueSnapshot` ke frontend (misalnya tab Antrean).
pub trait QueueEventSink: DownloadEventSink {
    fn on_queue_updated(&self, _snapshot: QueueSnapshot) {}
}

/// Future boxed yang aman dikirim lintas thread Tokio.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Abstraksi eksekutor tugas unduhan agar `DownloadQueueManager` dapat memakai
/// `yt-dlp` nyata di produksi dan mock deterministik pada unit test paralelisme.
pub trait QueueTaskExecutor: Send + Sync + 'static {
    fn execute<'a>(
        &'a self,
        task_id: &'a str,
        options: &'a DownloadCommandOptions,
        sink: &'a dyn DownloadEventSink,
    ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>>;
}

/// Eksekutor bawaan yang menjalankan binary `yt-dlp` melalui `run_download_with_binary`.
#[derive(Debug, Default)]
pub struct YtDlpQueueExecutor;

impl QueueTaskExecutor for YtDlpQueueExecutor {
    fn execute<'a>(
        &'a self,
        task_id: &'a str,
        options: &'a DownloadCommandOptions,
        sink: &'a dyn DownloadEventSink,
    ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
        Box::pin(async move {
            let binary =
                find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
            run_download_with_binary(task_id, &binary, options, sink).await
        })
    }
}

#[derive(Debug, Clone)]
struct QueueTaskRecord {
    task: DownloadTask,
    // Disimpan bersama record agar PR #26 (retry/kontrol tugas) dapat mengulang
    // tugas gagal dengan opsi unduhan asli tanpa kehilangan konfigurasi.
    #[allow(dead_code)]
    options: DownloadCommandOptions,
}

struct QueueInner {
    tasks: Vec<QueueTaskRecord>,
    max_concurrency: usize,
    /// Jumlah permit yang harus dipensiunkan (`forget`) saat tugas aktif selesai
    /// ketika `max_concurrency` diturunkan saat tugas masih berjalan.
    permits_to_retire: usize,
}

impl QueueInner {
    fn new(max_concurrency: usize) -> Self {
        Self {
            tasks: Vec::new(),
            max_concurrency,
            permits_to_retire: 0,
        }
    }

    fn build_snapshot(&self) -> QueueSnapshot {
        let mut active_count = 0usize;
        let mut queued_count = 0usize;
        let mut completed_count = 0usize;
        let mut failed_count = 0usize;
        let mut cancelled_count = 0usize;

        let tasks: Vec<DownloadTask> = self
            .tasks
            .iter()
            .map(|record| {
                match record.task.status {
                    DownloadStatus::Queued => queued_count += 1,
                    status if is_active_status(status) => active_count += 1,
                    DownloadStatus::Completed => completed_count += 1,
                    DownloadStatus::Failed => failed_count += 1,
                    DownloadStatus::Cancelled => cancelled_count += 1,
                    _ => {}
                }
                record.task.clone()
            })
            .collect();

        QueueSnapshot {
            tasks,
            max_concurrency: self.max_concurrency,
            active_count,
            queued_count,
            completed_count,
            failed_count,
            cancelled_count,
        }
    }

    fn find_task_mut(&mut self, task_id: &str) -> Option<&mut DownloadTask> {
        self.tasks
            .iter_mut()
            .find(|record| record.task.id == task_id)
            .map(|record| &mut record.task)
    }
}

/// Guard RAII atas `OwnedSemaphorePermit` agar penurunan `max_concurrency` saat runtime
/// tetap menjaga invarian `available + active - permits_to_retire == max_concurrency`
/// termasuk bila terjadi error atau panic.
struct ManagedQueuePermit {
    permit: Option<OwnedSemaphorePermit>,
    state: Arc<Mutex<QueueInner>>,
}

impl ManagedQueuePermit {
    fn new(permit: OwnedSemaphorePermit, state: Arc<Mutex<QueueInner>>) -> Self {
        Self {
            permit: Some(permit),
            state,
        }
    }
}

impl Drop for ManagedQueuePermit {
    fn drop(&mut self) {
        if let Some(permit) = self.permit.take() {
            let should_retire = {
                let mut inner = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if inner.permits_to_retire > 0 {
                    inner.permits_to_retire -= 1;
                    true
                } else {
                    false
                }
            };

            if should_retire {
                permit.forget();
            }
        }
    }
}

/// Sink jembatan yang memperbarui state `Arc<Mutex<QueueInner>>` secara thread-safe
/// lalu meneruskan event ke sink tujuan (Tauri Emitter atau test recorder)
/// tanpa pernah menahan lock `Mutex` saat memanggil callback eksternal.
struct QueueBridgeSink {
    state: Arc<Mutex<QueueInner>>,
    downstream: Arc<dyn QueueEventSink>,
}

impl DownloadEventSink for QueueBridgeSink {
    fn on_progress(&self, progress: DownloadProgress) {
        {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(task) = inner.find_task_mut(&progress.task_id) {
                if !is_terminal_status(task.status) {
                    if task.status == DownloadStatus::Queued {
                        task.status = DownloadStatus::Downloading;
                    }
                    task.progress = Some(progress.clone());
                    task.updated_at_epoch_ms = now_epoch_ms();
                }
            }
        }

        self.downstream.on_progress(progress);
    }

    fn on_status(&self, event: DownloadStatusEvent) {
        let snapshot = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(task) = inner.find_task_mut(&event.task_id) {
                task.status = event.status;
                if let Some(path) = event.output_path.as_ref() {
                    task.output_path = Some(path.clone());
                }
                if event.status == DownloadStatus::Failed {
                    task.error_message = event.error_message.clone();
                } else if event.error_message.is_some() {
                    task.error_message = event.error_message.clone();
                } else if event.status == DownloadStatus::Completed {
                    task.error_message = None;
                    if let Some(progress) = task.progress.as_mut() {
                        progress.percent = 100.0;
                        progress.speed_bytes_per_sec = None;
                        progress.eta_seconds = Some(0);
                    }
                }
                task.updated_at_epoch_ms = now_epoch_ms();
            }
            inner.build_snapshot()
        };

        self.downstream.on_status(event);
        self.downstream.on_queue_updated(snapshot);
    }
}

/// Manajer antrean unduhan async lintas thread menggunakan `tokio::sync::Semaphore`
/// untuk membatasi jumlah unduhan paralel dan `Arc<Mutex<...>>` untuk state tugas.
#[derive(Clone)]
pub struct DownloadQueueManager {
    state: Arc<Mutex<QueueInner>>,
    semaphore: Arc<Semaphore>,
    executor: Arc<dyn QueueTaskExecutor>,
}

impl Default for DownloadQueueManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadQueueManager {
    /// Membuat manajer antrean baru dengan batas default 2 unduhan paralel.
    pub fn new() -> Self {
        Self::with_concurrency(DEFAULT_MAX_CONCURRENT_DOWNLOADS)
    }

    /// Membuat manajer antrean dengan batas paralelisme kustom (di-clamp ke `1..=6`).
    pub fn with_concurrency(max_concurrency: usize) -> Self {
        Self::with_executor(max_concurrency, Arc::new(YtDlpQueueExecutor))
    }

    /// Membuat manajer antrean dengan eksekutor kustom (dipakai untuk unit/integration testing).
    pub fn with_executor(
        max_concurrency: usize,
        executor: Arc<dyn QueueTaskExecutor>,
    ) -> Self {
        let effective = clamp_concurrency(max_concurrency);
        Self {
            state: Arc::new(Mutex::new(QueueInner::new(effective))),
            semaphore: Arc::new(Semaphore::new(effective)),
            executor,
        }
    }

    /// Mengembalikan batas maksimum unduhan paralel saat ini.
    pub fn max_concurrency(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .max_concurrency
    }

    /// Mengubah batas paralelisme secara dinamis dan aman terhadap tugas yang sedang berjalan.
    /// Mengembalikan nilai paralelisme efektif (setelah di-clamp ke `1..=6`).
    pub fn set_max_concurrency(&self, new_limit: usize) -> usize {
        let clamped = clamp_concurrency(new_limit);
        let mut inner = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let old = inner.max_concurrency;

        if clamped > old {
            let delta = clamped - old;
            let cancel_retire = inner.permits_to_retire.min(delta);
            inner.permits_to_retire -= cancel_retire;
            let to_add = delta - cancel_retire;
            if to_add > 0 {
                self.semaphore.add_permits(to_add);
            }
        } else if clamped < old {
            let mut to_remove = old - clamped;
            while to_remove > 0 {
                match self.semaphore.try_acquire() {
                    Ok(permit) => {
                        permit.forget();
                        to_remove -= 1;
                    }
                    Err(_) => break,
                }
            }
            inner.permits_to_retire += to_remove;
        }

        inner.max_concurrency = clamped;
        clamped
    }

    /// Mengambil snapshot terbaru seluruh tugas dan ringkasan hitungan status antrean.
    pub fn snapshot(&self) -> QueueSnapshot {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .build_snapshot()
    }

    /// Mengambil detail satu tugas berdasarkan `task_id`.
    pub fn get_task(&self, task_id: &str) -> Option<DownloadTask> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .tasks
            .iter()
            .find(|record| record.task.id == task_id)
            .map(|record| record.task.clone())
    }

    /// Memvalidasi dan memasukkan tugas ke antrean, lalu menjadwalkan eksekusi async
    /// yang menunggu slot permit dari `tokio::sync::Semaphore`.
    pub fn enqueue(
        &self,
        spec: EnqueueTaskSpec,
        sink: Arc<dyn QueueEventSink>,
    ) -> Result<DownloadTask, EngineError> {
        // Validasi argumen & URL secara sinkron agar input tidak valid langsung ditolak
        // tanpa mengotori daftar antrean.
        build_download_args(&spec.options)?;

        let task_id = generate_task_id();
        let now = now_epoch_ms();
        let task = DownloadTask {
            id: task_id.clone(),
            request: spec.request,
            title: spec.title,
            thumbnail_url: spec.thumbnail_url,
            status: DownloadStatus::Queued,
            progress: None,
            output_path: None,
            error_message: None,
            created_at_epoch_ms: now,
            updated_at_epoch_ms: now,
        };

        let snapshot = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.tasks.push(QueueTaskRecord {
                task: task.clone(),
                options: spec.options.clone(),
            });
            inner.build_snapshot()
        };

        sink.on_queue_updated(snapshot);

        let state = Arc::clone(&self.state);
        let semaphore = Arc::clone(&self.semaphore);
        let executor = Arc::clone(&self.executor);
        let options = spec.options;
        let spawned_task_id = task_id.clone();

        let future = async move {
            let Ok(permit) = semaphore.acquire_owned().await else {
                return;
            };
            let _managed_permit = ManagedQueuePermit::new(permit, Arc::clone(&state));

            let bridge_sink = QueueBridgeSink {
                state: Arc::clone(&state),
                downstream: Arc::clone(&sink),
            };

            let outcome = executor
                .execute(&spawned_task_id, &options, &bridge_sink)
                .await;

            // Pengaman: pastikan tugas selalu berakhir di status terminal walau eksekutor
            // mengembalikan hasil tanpa sempat memancarkan event status terakhir.
            let needs_final_event = {
                let inner = state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                inner
                    .tasks
                    .iter()
                    .find(|record| record.task.id == spawned_task_id)
                    .map(|record| !is_terminal_status(record.task.status))
                    .unwrap_or(false)
            };

            if needs_final_event {
                match outcome {
                    Ok(done) => {
                        bridge_sink.on_status(DownloadStatusEvent {
                            task_id: spawned_task_id,
                            status: done.status,
                            output_path: done.output_path,
                            error_message: done.error_message,
                            postprocessor: None,
                        });
                    }
                    Err(err) => {
                        bridge_sink.on_status(DownloadStatusEvent {
                            task_id: spawned_task_id,
                            status: DownloadStatus::Failed,
                            output_path: None,
                            error_message: Some(err.user_message()),
                            postprocessor: None,
                        });
                    }
                }
            }
        };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(future);
        } else {
            tauri::async_runtime::spawn(future);
        }

        Ok(task)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DownloadQualityPreset, Platform};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    #[derive(Default)]
    struct TestQueueSink {
        progress_events: Mutex<Vec<DownloadProgress>>,
        status_events: Mutex<Vec<DownloadStatusEvent>>,
        snapshots: Mutex<Vec<QueueSnapshot>>,
    }

    impl DownloadEventSink for TestQueueSink {
        fn on_progress(&self, progress: DownloadProgress) {
            self.progress_events.lock().unwrap().push(progress);
        }

        fn on_status(&self, event: DownloadStatusEvent) {
            self.status_events.lock().unwrap().push(event);
        }
    }

    impl QueueEventSink for TestQueueSink {
        fn on_queue_updated(&self, snapshot: QueueSnapshot) {
            self.snapshots.lock().unwrap().push(snapshot);
        }
    }

    struct TrackingMockExecutor {
        delay: Duration,
        current_active: AtomicUsize,
        peak_active: AtomicUsize,
        fail_url_substring: Option<String>,
    }

    impl TrackingMockExecutor {
        fn new(delay: Duration) -> Self {
            Self {
                delay,
                current_active: AtomicUsize::new(0),
                peak_active: AtomicUsize::new(0),
                fail_url_substring: None,
            }
        }

        fn failing_on(delay: Duration, needle: &str) -> Self {
            Self {
                delay,
                current_active: AtomicUsize::new(0),
                peak_active: AtomicUsize::new(0),
                fail_url_substring: Some(needle.to_string()),
            }
        }

        fn peak(&self) -> usize {
            self.peak_active.load(Ordering::SeqCst)
        }
    }

    impl QueueTaskExecutor for TrackingMockExecutor {
        fn execute<'a>(
            &'a self,
            task_id: &'a str,
            options: &'a DownloadCommandOptions,
            sink: &'a dyn DownloadEventSink,
        ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
            Box::pin(async move {
                let active_now = self.current_active.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak_active.fetch_max(active_now, Ordering::SeqCst);

                sink.on_status(DownloadStatusEvent {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Downloading,
                    output_path: None,
                    error_message: None,
                    postprocessor: None,
                });

                sink.on_progress(DownloadProgress {
                    task_id: task_id.to_string(),
                    percent: 50.0,
                    downloaded_bytes: 512_000,
                    total_bytes: Some(1_024_000),
                    speed_bytes_per_sec: Some(256_000),
                    eta_seconds: Some(2),
                });

                tokio::time::sleep(self.delay).await;

                let should_fail = self
                    .fail_url_substring
                    .as_deref()
                    .map(|needle| options.url.contains(needle))
                    .unwrap_or(false);

                self.current_active.fetch_sub(1, Ordering::SeqCst);

                if should_fail {
                    let err = EngineError::DrmProtected;
                    sink.on_status(DownloadStatusEvent {
                        task_id: task_id.to_string(),
                        status: DownloadStatus::Failed,
                        output_path: None,
                        error_message: Some(err.user_message()),
                        postprocessor: None,
                    });
                    return Err(err);
                }

                let output_path = format!("{}/{task_id}.mp4", options.output_dir);
                sink.on_status(DownloadStatusEvent {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Completed,
                    output_path: Some(output_path.clone()),
                    error_message: None,
                    postprocessor: None,
                });

                Ok(DownloadExecutionOutcome {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Completed,
                    output_path: Some(output_path),
                    error_message: None,
                })
            })
        }
    }

    struct GatedMockExecutor {
        started: AtomicUsize,
        current_active: AtomicUsize,
        peak_active: AtomicUsize,
        gate: Arc<Notify>,
    }

    impl QueueTaskExecutor for GatedMockExecutor {
        fn execute<'a>(
            &'a self,
            task_id: &'a str,
            options: &'a DownloadCommandOptions,
            sink: &'a dyn DownloadEventSink,
        ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
            Box::pin(async move {
                self.started.fetch_add(1, Ordering::SeqCst);
                let active_now = self.current_active.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak_active.fetch_max(active_now, Ordering::SeqCst);

                sink.on_status(DownloadStatusEvent {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Downloading,
                    output_path: None,
                    error_message: None,
                    postprocessor: None,
                });

                self.gate.notified().await;
                self.current_active.fetch_sub(1, Ordering::SeqCst);

                let output_path = format!("{}/{task_id}.mp4", options.output_dir);
                sink.on_status(DownloadStatusEvent {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Completed,
                    output_path: Some(output_path.clone()),
                    error_message: None,
                    postprocessor: None,
                });

                Ok(DownloadExecutionOutcome {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Completed,
                    output_path: Some(output_path),
                    error_message: None,
                })
            })
        }
    }

    fn make_spec(index: usize, url: &str) -> EnqueueTaskSpec {
        let request = DownloadRequest {
            url: url.to_string(),
            platform: Platform::YouTube,
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset: DownloadQualityPreset::P1080,
            embed_subtitles: false,
            subtitle_lang: None,
        };
        let options = DownloadCommandOptions::from(&request);
        EnqueueTaskSpec {
            request,
            options,
            title: Some(format!("Video Publik #{index}")),
            thumbnail_url: None,
        }
    }

    async fn wait_for_all_terminal(manager: &DownloadQueueManager, expected_total: usize) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let snap = manager.snapshot();
            let done = snap.completed_count + snap.failed_count + snap.cancelled_count;
            if snap.tasks.len() == expected_total && done == expected_total {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timeout waiting for queue completion: {snap:?}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[test]
    fn default_queue_uses_two_concurrent_downloads_and_clamps_bounds() {
        let manager = DownloadQueueManager::new();
        assert_eq!(manager.max_concurrency(), DEFAULT_MAX_CONCURRENT_DOWNLOADS);
        assert_eq!(DEFAULT_MAX_CONCURRENT_DOWNLOADS, 2);

        assert_eq!(manager.set_max_concurrency(0), MIN_CONCURRENT_DOWNLOADS);
        assert_eq!(manager.max_concurrency(), 1);

        assert_eq!(manager.set_max_concurrency(99), MAX_CONCURRENT_DOWNLOADS);
        assert_eq!(manager.max_concurrency(), 6);

        assert_eq!(manager.set_max_concurrency(3), 3);
        assert_eq!(manager.snapshot().max_concurrency, 3);
    }

    #[tokio::test]
    async fn semaphore_enforces_max_two_concurrent_downloads_across_five_tasks() {
        let executor = Arc::new(TrackingMockExecutor::new(Duration::from_millis(45)));
        let manager = DownloadQueueManager::with_executor(
            DEFAULT_MAX_CONCURRENT_DOWNLOADS,
            executor.clone(),
        );
        let sink = Arc::new(TestQueueSink::default());

        let mut ids = Vec::new();
        for i in 1..=5 {
            let task = manager
                .enqueue(
                    make_spec(i, &format!("https://youtu.be/dQw4w9WgXc{i}")),
                    sink.clone(),
                )
                .expect("enqueue valid task");
            assert_eq!(task.status, DownloadStatus::Queued);
            ids.push(task.id);
        }

        wait_for_all_terminal(&manager, 5).await;

        assert_eq!(
            executor.peak(),
            2,
            "semaphore must cap concurrent executions at exactly 2"
        );

        let snap = manager.snapshot();
        assert_eq!(snap.tasks.len(), 5);
        assert_eq!(snap.completed_count, 5);
        assert_eq!(snap.active_count, 0);
        assert_eq!(snap.queued_count, 0);
        assert_eq!(snap.failed_count, 0);

        for id in ids {
            let stored = manager.get_task(&id).expect("task stored in queue");
            assert_eq!(stored.status, DownloadStatus::Completed);
            assert!(stored.output_path.is_some());
            assert_eq!(stored.progress.as_ref().map(|p| p.percent), Some(100.0));
        }

        assert!(sink.progress_events.lock().unwrap().len() >= 5);
        assert!(sink.snapshots.lock().unwrap().len() >= 5);
    }

    #[tokio::test]
    async fn failed_download_records_error_and_releases_semaphore_for_next_tasks() {
        let executor = Arc::new(TrackingMockExecutor::failing_on(
            Duration::from_millis(25),
            "drmItem0001",
        ));
        let manager = DownloadQueueManager::with_executor(1, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        let failed_task = manager
            .enqueue(make_spec(1, "https://youtu.be/drmItem0001"), sink.clone())
            .expect("enqueue drm task");
        let ok_task = manager
            .enqueue(make_spec(2, "https://youtu.be/publicOk002"), sink.clone())
            .expect("enqueue ok task");

        wait_for_all_terminal(&manager, 2).await;

        assert_eq!(executor.peak(), 1);

        let snap = manager.snapshot();
        assert_eq!(snap.failed_count, 1);
        assert_eq!(snap.completed_count, 1);
        assert_eq!(snap.active_count, 0);

        let stored_failed = manager.get_task(&failed_task.id).unwrap();
        assert_eq!(stored_failed.status, DownloadStatus::Failed);
        assert!(stored_failed
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("DRM"));

        let stored_ok = manager.get_task(&ok_task.id).unwrap();
        assert_eq!(stored_ok.status, DownloadStatus::Completed);
    }

    #[tokio::test]
    async fn dynamic_concurrency_reduction_and_increase_keeps_semaphore_accurate() {
        let gate = Arc::new(Notify::new());
        let executor = Arc::new(GatedMockExecutor {
            started: AtomicUsize::new(0),
            current_active: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            gate: Arc::clone(&gate),
        });
        let manager = DownloadQueueManager::with_executor(3, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        for i in 1..=4 {
            manager
                .enqueue(
                    make_spec(i, &format!("https://youtu.be/dynTest000{i}")),
                    sink.clone(),
                )
                .expect("enqueue gated task");
        }

        // Tunggu sampai 3 tugas pertama memegang permit.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 3 {
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(executor.current_active.load(Ordering::SeqCst), 3);

        // Turunkan batas paralel dari 3 -> 1 saat 3 tugas masih berjalan.
        assert_eq!(manager.set_max_concurrency(1), 1);

        // Lepaskan 1 tugas: permit harus dipensiunkan sehingga tugas ke-4 belum boleh mulai.
        gate.notify_one();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(executor.started.load(Ordering::SeqCst), 3);
        assert_eq!(executor.current_active.load(Ordering::SeqCst), 2);

        // Lepaskan 1 lagi: permit ke-2 juga dipensiunkan; tersisa 1 aktif sesuai batas baru = 1.
        gate.notify_one();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(executor.started.load(Ordering::SeqCst), 3);
        assert_eq!(executor.current_active.load(Ordering::SeqCst), 1);

        // Naikkan batas ke 2: tugas ke-4 kini segera mendapat slot dan berjalan.
        assert_eq!(manager.set_max_concurrency(2), 2);
        let start_deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 4 {
            assert!(tokio::time::Instant::now() < start_deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Selesaikan sisa 2 tugas aktif.
        gate.notify_waiters();
        wait_for_all_terminal(&manager, 4).await;

        let snap = manager.snapshot();
        assert_eq!(snap.completed_count, 4);
        assert_eq!(snap.max_concurrency, 2);
        assert_eq!(executor.peak_active.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn enqueue_rejects_invalid_url_without_polluting_queue() {
        let manager = DownloadQueueManager::new();
        let sink = Arc::new(TestQueueSink::default());

        let invalid_spec = make_spec(1, "javascript:alert(1)");
        let err = manager
            .enqueue(invalid_spec, sink.clone())
            .expect_err("non-http URL must be rejected");

        assert!(matches!(err, EngineError::InvalidOrUnsupportedUrl { .. }));
        assert!(manager.snapshot().tasks.is_empty());
        assert!(sink.snapshots.lock().unwrap().is_empty());
        assert!(manager.get_task("dl-does-not-exist").is_none());
    }

    struct SilentResultExecutor;

    impl QueueTaskExecutor for SilentResultExecutor {
        fn execute<'a>(
            &'a self,
            task_id: &'a str,
            options: &'a DownloadCommandOptions,
            _sink: &'a dyn DownloadEventSink,
        ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
            Box::pin(async move {
                if options.url.contains("silentErr") {
                    return Err(EngineError::TimedOut {
                        timeout_seconds: 30,
                    });
                }

                Ok(DownloadExecutionOutcome {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Completed,
                    output_path: Some(format!("{}/{task_id}-silent.mp4", options.output_dir)),
                    error_message: None,
                })
            })
        }
    }

    #[tokio::test]
    async fn executor_returning_ok_or_err_without_status_events_still_reaches_terminal_state() {
        let manager = DownloadQueueManager::with_executor(2, Arc::new(SilentResultExecutor));
        let sink = Arc::new(TestQueueSink::default());

        let ok_task = manager
            .enqueue(make_spec(1, "https://youtu.be/silentOk001"), sink.clone())
            .expect("enqueue silent ok task");
        let err_task = manager
            .enqueue(make_spec(2, "https://youtu.be/silentErr02"), sink.clone())
            .expect("enqueue silent err task");

        wait_for_all_terminal(&manager, 2).await;

        let stored_ok = manager.get_task(&ok_task.id).expect("ok task present");
        assert_eq!(stored_ok.status, DownloadStatus::Completed);
        assert!(stored_ok
            .output_path
            .as_deref()
            .unwrap_or_default()
            .ends_with("-silent.mp4"));
        assert!(stored_ok.error_message.is_none());

        let stored_err = manager.get_task(&err_task.id).expect("err task present");
        assert_eq!(stored_err.status, DownloadStatus::Failed);
        assert!(stored_err
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("30"));

        assert!(manager.get_task("dl-unknown-id").is_none());

        let emitted_statuses = sink.status_events.lock().unwrap();
        assert_eq!(emitted_statuses.len(), 2);
    }
}
