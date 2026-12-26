use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::core::dependencies::{cached_binary_in_path, find_binary_in_path, YT_DLP_BINARY};
use crate::core::engine::download::{build_download_args, DownloadCommandOptions};
use crate::core::engine::fast_download::FastDownloadPlan;
use crate::core::engine::formats::{normalize_media_info, resolve_fast_plan_from_formats};
use crate::core::engine::runner::{
    generate_task_id, run_download_with_binary_cancellable, CancelHandle, CancelToken,
    DownloadEventSink, DownloadExecutionOutcome, DownloadStatusEvent,
};
use crate::core::engine::social_fast::fetch_social_metadata_fast;
use crate::core::engine::youtube_fast::fetch_youtube_metadata_fast;
use crate::core::engine::EngineError;
use crate::core::models::{
    DownloadProgress, DownloadQualityPreset, DownloadRequest, DownloadStatus, DownloadTask,
    Platform, SubtitleDownloadMode,
};
use crate::core::platform::detect_platform_url;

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

fn is_cancellable_status(status: DownloadStatus) -> bool {
    status == DownloadStatus::Queued || is_active_status(status)
}

fn is_retryable_status(status: DownloadStatus) -> bool {
    matches!(status, DownloadStatus::Failed | DownloadStatus::Cancelled)
}

/// Error terstruktur untuk operasi kontrol tugas pada `DownloadQueueManager`
/// (cancel, retry, remove).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueActionError {
    TaskNotFound {
        task_id: String,
    },
    InvalidTaskState {
        task_id: String,
        status: DownloadStatus,
        action: &'static str,
    },
}

impl QueueActionError {
    /// Pesan ramah berbahasa Indonesia untuk ditampilkan pada UI frontend.
    pub fn user_message(&self) -> String {
        match self {
            QueueActionError::TaskNotFound { task_id } => {
                format!("Tugas unduhan '{task_id}' tidak ditemukan di antrean.")
            }
            QueueActionError::InvalidTaskState { action, .. } => match *action {
                "cancel" => {
                    "Tugas yang sudah selesai, gagal, atau dibatalkan tidak dapat dibatalkan lagi."
                        .to_string()
                }
                "retry" => {
                    "Hanya tugas berstatus Gagal atau Dibatalkan yang dapat dicoba ulang."
                        .to_string()
                }
                "remove" => {
                    "Tugas yang masih menunggu atau berjalan tidak dapat dihapus. Batalkan terlebih dahulu."
                        .to_string()
                }
                _ => "Status tugas saat ini tidak mengizinkan tindakan tersebut.".to_string(),
            },
        }
    }
}

/// Spesifikasi lengkap satu tugas yang akan dimasukkan ke dalam `DownloadQueueManager`.
#[derive(Debug, Clone)]
pub struct EnqueueTaskSpec {
    pub request: DownloadRequest,
    pub options: DownloadCommandOptions,
    pub title: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration_seconds: Option<u64>,
    pub file_ext: Option<String>,
    pub format_display: Option<String>,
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
        cancel_token: CancelToken,
    ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>>;
}

/// Menentukan apakah satu tugas antrean layak memakai resolusi Just-In-Time (JIT) murni Rust
/// sebelum masuk ke mesin unduhan paralel 16-worker (berlaku untuk seluruh episode Playlist,
/// Unduh Massal/Batch, serta Coba Ulang agar tidak jatuh ke single-stream `yt-dlp` yang lambat).
pub(crate) fn is_jit_fast_eligible(options: &DownloadCommandOptions) -> bool {
    options.direct_plan.is_none()
        && options.pending_hydration.is_none()
        && options.effective_subtitle_mode() == SubtitleDownloadMode::None
        && options.playlist_items.is_none()
        && !options.allow_playlist
        && options.cookies_from_browser.is_none()
        && options.cookies_file.is_none()
        && !matches!(options.preset, DownloadQualityPreset::SubtitleOnly)
}

/// Mengekstrak URL stream langsung segar Just-In-Time (~130 ms YouTube VISIONOS / ~250–600 ms sosial)
/// tepat saat tugas mendapat giliran antrean agar seluruh video playlist & batch langsung memakai
/// mesin unduhan paralel 16-worker murni Rust tanpa jeda boot `yt-dlp` & tanpa kedaluwarsa URL CDN.
async fn resolve_jit_fast_plan(
    options: &DownloadCommandOptions,
    cancel_token: &mut CancelToken,
) -> Option<FastDownloadPlan> {
    if !is_jit_fast_eligible(options) || cancel_token.is_cancelled() {
        return None;
    }

    let parsed = detect_platform_url(&options.url).ok()?;
    let proxy = options.proxy_url.as_deref();

    let raw_meta = match parsed.platform {
        Platform::YouTube => {
            let video_id = parsed.content_id.as_deref()?;
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => return None,
                res = fetch_youtube_metadata_fast(video_id, &parsed.normalized_url, proxy) => res?,
            }
        }
        _ => {
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => return None,
                res = fetch_social_metadata_fast(&parsed, proxy) => res?,
            }
        }
    };

    let media = normalize_media_info(&raw_meta, &parsed);
    resolve_fast_plan_from_formats(
        &options.preset,
        &media.formats,
        &media.title,
        &media.id,
        media.uploader.as_deref(),
        options.audio_quality.unwrap_or_default(),
    )
}

/// Eksekutor bawaan yang menjalankan mesin paralel murni Rust (JIT 16-worker) dengan fallback
/// otomatis ke binary `yt-dlp` melalui `run_download_with_binary_cancellable`.
#[derive(Debug, Default)]
pub struct YtDlpQueueExecutor;

impl QueueTaskExecutor for YtDlpQueueExecutor {
    fn execute<'a>(
        &'a self,
        task_id: &'a str,
        options: &'a DownloadCommandOptions,
        sink: &'a dyn DownloadEventSink,
        cancel_token: CancelToken,
    ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
        Box::pin(async move {
            let binary = cached_binary_in_path(YT_DLP_BINARY)
                .or_else(|| find_binary_in_path(YT_DLP_BINARY))
                .unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));

            let mut jit_cancel = cancel_token.clone();
            if let Some(jit_plan) = resolve_jit_fast_plan(options, &mut jit_cancel).await {
                let mut boosted = options.clone();
                boosted.direct_plan = Some(jit_plan);
                return run_download_with_binary_cancellable(
                    task_id,
                    &binary,
                    &boosted,
                    sink,
                    Some(cancel_token),
                )
                .await;
            }

            run_download_with_binary_cancellable(
                task_id,
                &binary,
                options,
                sink,
                Some(cancel_token),
            )
            .await
        })
    }
}

#[derive(Debug, Clone)]
struct QueueTaskRecord {
    task: DownloadTask,
    options: DownloadCommandOptions,
    /// Nomor generasi percobaan eksekusi (naik tiap kali `retry_task` dipanggil)
    /// agar event terlambat dari percobaan lama tidak menimpa percobaan terbaru.
    generation: u64,
    /// Handle pembatalan aktif untuk percobaan yang sedang menunggu/berjalan.
    cancel_handle: Option<CancelHandle>,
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

    fn find_record_mut(&mut self, task_id: &str) -> Option<&mut QueueTaskRecord> {
        self.tasks
            .iter_mut()
            .find(|record| record.task.id == task_id)
    }
}

/// Guard RAII atas `OwnedSemaphorePermit` agar penurunan `max_concurrency` saat runtime
/// tetap menjaga invarian `available + active - permits_to_retire == max_concurrency`
/// termasuk bila terjadi error, pembatalan, atau panic.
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
    generation: u64,
}

impl DownloadEventSink for QueueBridgeSink {
    fn on_progress(&self, progress: DownloadProgress) {
        let should_forward = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(record) = inner.find_record_mut(&progress.task_id) {
                if record.generation == self.generation && !is_terminal_status(record.task.status) {
                    if record.task.status == DownloadStatus::Queued {
                        record.task.status = DownloadStatus::Downloading;
                    }
                    record.task.progress = Some(progress.clone());
                    record.task.updated_at_epoch_ms = now_epoch_ms();
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };

        if should_forward {
            self.downstream.on_progress(progress);
        }
    }

    fn on_status(&self, event: DownloadStatusEvent) {
        let snapshot_to_emit = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut updated = false;
            if let Some(record) = inner.find_record_mut(&event.task_id) {
                if record.generation == self.generation && !is_terminal_status(record.task.status) {
                    record.task.status = event.status;
                    if let Some(path) = event.output_path.as_ref() {
                        record.task.output_path = Some(path.clone());
                    }
                    if event.status == DownloadStatus::Failed || event.error_message.is_some() {
                        record.task.error_message = event.error_message.clone();
                    } else if event.status == DownloadStatus::Completed {
                        record.task.error_message = None;
                        if let Some(progress) = record.task.progress.as_mut() {
                            progress.percent = 100.0;
                            progress.speed_bytes_per_sec = None;
                            progress.eta_seconds = Some(0);
                        }
                    } else if event.status == DownloadStatus::Cancelled {
                        record.task.error_message = None;
                        if let Some(progress) = record.task.progress.as_mut() {
                            progress.speed_bytes_per_sec = None;
                            progress.eta_seconds = None;
                        }
                    }
                    if is_terminal_status(event.status) {
                        record.cancel_handle = None;
                        // Lepas rencana stream URL & watch channel hydration agar RAM segera menyusut
                        record.options.direct_plan = None;
                        record.options.pending_hydration = None;
                    }
                    record.task.updated_at_epoch_ms = now_epoch_ms();
                    updated = true;
                }
            }

            if updated {
                Some(inner.build_snapshot())
            } else {
                None
            }
        };

        if let Some(snapshot) = snapshot_to_emit {
            self.downstream.on_status(event);
            self.downstream.on_queue_updated(snapshot);
        }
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
    pub fn with_executor(max_concurrency: usize, executor: Arc<dyn QueueTaskExecutor>) -> Self {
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
        let (cancel_handle, cancel_token) = CancelToken::new_pair();
        let generation = 1u64;

        let task = DownloadTask {
            id: task_id.clone(),
            request: spec.request,
            title: spec.title,
            thumbnail_url: spec.thumbnail_url,
            duration_seconds: spec.duration_seconds,
            file_ext: spec.file_ext,
            format_display: spec.format_display,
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
                generation,
                cancel_handle: Some(cancel_handle),
            });
            inner.build_snapshot()
        };

        sink.on_queue_updated(snapshot);
        self.spawn_task_runner(task_id, spec.options, generation, cancel_token, sink);

        Ok(task)
    }

    /// Membatalkan tugas yang masih menunggu (`Queued`) atau sedang aktif (`Downloading`/`Muxing`).
    /// Jika masih `Queued`, tugas langsung ditandai `Cancelled` sehingga tidak pernah dijalankan.
    /// Jika sedang aktif, sinyal pembatalan dikirim ke eksekutor agar child process `yt-dlp`
    /// berhenti bersih dan permit `Semaphore` segera dibebaskan.
    pub fn cancel_task(
        &self,
        task_id: &str,
        sink: Arc<dyn QueueEventSink>,
    ) -> Result<DownloadTask, QueueActionError> {
        let (cancelled_task, cancel_handle, snapshot) = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let record =
                inner
                    .find_record_mut(task_id)
                    .ok_or_else(|| QueueActionError::TaskNotFound {
                        task_id: task_id.to_string(),
                    })?;

            if !is_cancellable_status(record.task.status) {
                return Err(QueueActionError::InvalidTaskState {
                    task_id: task_id.to_string(),
                    status: record.task.status,
                    action: "cancel",
                });
            }

            let handle = record.cancel_handle.take();
            record.options.direct_plan = None;
            record.options.pending_hydration = None;
            record.task.status = DownloadStatus::Cancelled;
            record.task.error_message = None;
            if let Some(progress) = record.task.progress.as_mut() {
                progress.speed_bytes_per_sec = None;
                progress.eta_seconds = None;
            }
            record.task.updated_at_epoch_ms = now_epoch_ms();

            let task = record.task.clone();
            let snapshot = inner.build_snapshot();
            (task, handle, snapshot)
        };

        if let Some(handle) = cancel_handle {
            handle.cancel();
        }

        sink.on_status(DownloadStatusEvent {
            task_id: cancelled_task.id.clone(),
            status: DownloadStatus::Cancelled,
            output_path: None,
            error_message: None,
            postprocessor: None,
        });
        sink.on_queue_updated(snapshot);

        Ok(cancelled_task)
    }

    /// Membatalkan seluruh tugas aktif & antrean sekaligus secara instan (dipakai saat pengguna
    /// menutup jendela aplikasi agar seluruh worker paralel, `yt-dlp`, dan `ffmpeg` langsung
    /// berhenti bersih tanpa membeku atau meninggalkan proses yatim).
    pub fn cancel_all_active(&self) -> usize {
        let handles: Vec<CancelHandle> = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut collected = Vec::new();
            for record in &mut inner.tasks {
                if is_cancellable_status(record.task.status) {
                    if let Some(h) = record.cancel_handle.take() {
                        collected.push(h);
                    }
                    record.task.status = DownloadStatus::Cancelled;
                    record.task.error_message = None;
                    if let Some(progress) = record.task.progress.as_mut() {
                        progress.speed_bytes_per_sec = None;
                        progress.eta_seconds = None;
                    }
                    record.task.updated_at_epoch_ms = now_epoch_ms();
                }
            }
            collected
        };

        let count = handles.len();
        for handle in handles {
            handle.cancel();
        }
        count
    }

    /// Mengulang tugas berstatus `Failed` atau `Cancelled` menggunakan konfigurasi `options`
    /// yang tersimpan pada `QueueTaskRecord`: mereset progress/error, mengembalikan status
    /// ke `Queued`, lalu menjadwalkannya kembali pada `Semaphore`.
    pub fn retry_task(
        &self,
        task_id: &str,
        sink: Arc<dyn QueueEventSink>,
    ) -> Result<DownloadTask, QueueActionError> {
        let (retried_task, options, generation, cancel_token, snapshot) = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let record =
                inner
                    .find_record_mut(task_id)
                    .ok_or_else(|| QueueActionError::TaskNotFound {
                        task_id: task_id.to_string(),
                    })?;

            if !is_retryable_status(record.task.status) {
                return Err(QueueActionError::InvalidTaskState {
                    task_id: task_id.to_string(),
                    status: record.task.status,
                    action: "retry",
                });
            }

            let (cancel_handle, cancel_token) = CancelToken::new_pair();
            record.generation = record.generation.saturating_add(1);
            record.cancel_handle = Some(cancel_handle);
            record.task.status = DownloadStatus::Queued;
            record.task.progress = None;
            record.task.output_path = None;
            record.task.error_message = None;
            record.task.updated_at_epoch_ms = now_epoch_ms();

            let task = record.task.clone();
            let options = record.options.clone();
            let generation = record.generation;
            let snapshot = inner.build_snapshot();
            (task, options, generation, cancel_token, snapshot)
        };

        sink.on_status(DownloadStatusEvent {
            task_id: retried_task.id.clone(),
            status: DownloadStatus::Queued,
            output_path: None,
            error_message: None,
            postprocessor: None,
        });
        sink.on_queue_updated(snapshot);
        self.spawn_task_runner(
            retried_task.id.clone(),
            options,
            generation,
            cancel_token,
            sink,
        );

        Ok(retried_task)
    }

    /// Menghapus satu tugas berstatus terminal (`Completed`/`Failed`/`Cancelled`) dari antrean
    /// tanpa mengganggu tugas lain yang masih menunggu atau berjalan.
    pub fn remove_task(
        &self,
        task_id: &str,
        sink: Arc<dyn QueueEventSink>,
    ) -> Result<DownloadTask, QueueActionError> {
        let (removed_task, snapshot) = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let idx = inner
                .tasks
                .iter()
                .position(|record| record.task.id == task_id)
                .ok_or_else(|| QueueActionError::TaskNotFound {
                    task_id: task_id.to_string(),
                })?;

            let status = inner.tasks[idx].task.status;
            if !is_terminal_status(status) {
                return Err(QueueActionError::InvalidTaskState {
                    task_id: task_id.to_string(),
                    status,
                    action: "remove",
                });
            }

            let removed = inner.tasks.remove(idx).task;
            let snapshot = inner.build_snapshot();
            (removed, snapshot)
        };

        sink.on_queue_updated(snapshot);
        Ok(removed_task)
    }

    /// Menghapus seluruh tugas berstatus terminal (`Completed`/`Failed`/`Cancelled`)
    /// sekaligus mempertahankan tugas yang sedang aktif atau menunggu.
    pub fn clear_finished_tasks(&self, sink: Arc<dyn QueueEventSink>) -> (usize, QueueSnapshot) {
        let (removed_count, snapshot) = {
            let mut inner = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let before = inner.tasks.len();
            inner
                .tasks
                .retain(|record| !is_terminal_status(record.task.status));
            let removed_count = before.saturating_sub(inner.tasks.len());
            let snapshot = inner.build_snapshot();
            (removed_count, snapshot)
        };

        sink.on_queue_updated(snapshot.clone());
        (removed_count, snapshot)
    }

    fn spawn_task_runner(
        &self,
        task_id: String,
        options: DownloadCommandOptions,
        generation: u64,
        cancel_token: CancelToken,
        sink: Arc<dyn QueueEventSink>,
    ) {
        let state = Arc::clone(&self.state);
        let semaphore = Arc::clone(&self.semaphore);
        let executor = Arc::clone(&self.executor);

        let future = async move {
            let mut wait_cancel = cancel_token.clone();
            let permit = tokio::select! {
                biased;
                _ = wait_cancel.cancelled() => {
                    return;
                }
                acquired = semaphore.acquire_owned() => match acquired {
                    Ok(permit) => permit,
                    Err(_) => return,
                }
            };

            let _managed_permit = ManagedQueuePermit::new(permit, Arc::clone(&state));

            // Pastikan tugas belum dibatalkan saat bersamaan dengan diperolehnya permit.
            let should_execute = {
                let inner = state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                inner
                    .tasks
                    .iter()
                    .find(|record| record.task.id == task_id)
                    .map(|record| {
                        record.generation == generation
                            && !is_terminal_status(record.task.status)
                            && !cancel_token.is_cancelled()
                    })
                    .unwrap_or(false)
            };

            if !should_execute {
                return;
            }

            let bridge_sink = QueueBridgeSink {
                state: Arc::clone(&state),
                downstream: Arc::clone(&sink),
                generation,
            };

            let outcome = executor
                .execute(&task_id, &options, &bridge_sink, cancel_token.clone())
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
                    .find(|record| record.task.id == task_id)
                    .map(|record| {
                        record.generation == generation && !is_terminal_status(record.task.status)
                    })
                    .unwrap_or(false)
            };

            if needs_final_event {
                if cancel_token.is_cancelled() {
                    bridge_sink.on_status(DownloadStatusEvent {
                        task_id,
                        status: DownloadStatus::Cancelled,
                        output_path: None,
                        error_message: None,
                        postprocessor: None,
                    });
                } else {
                    match outcome {
                        Ok(done) => {
                            bridge_sink.on_status(DownloadStatusEvent {
                                task_id,
                                status: done.status,
                                output_path: done.output_path,
                                error_message: done.error_message,
                                postprocessor: None,
                            });
                        }
                        Err(err) => {
                            bridge_sink.on_status(DownloadStatusEvent {
                                task_id,
                                status: DownloadStatus::Failed,
                                output_path: None,
                                error_message: Some(err.user_message()),
                                postprocessor: None,
                            });
                        }
                    }
                }
            }
        };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(future);
        } else {
            // Fallback aman bila `enqueue`/`retry` dipanggil di luar konteks Tokio aktif.
            std::thread::Builder::new()
                .name("simpan-queue-fallback".to_string())
                .spawn(move || {
                    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        rt.block_on(future);
                    }
                })
                .expect("gagal membuat thread fallback antrean unduhan");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DownloadQualityPreset, Platform};
    use std::fs;
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    static QUEUE_TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let id = QUEUE_TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simpan_queue_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp queue test dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_mock_script(dir: &Path, name: &str, unix_body: &str, win_body: &str) -> PathBuf {
        #[cfg(unix)]
        {
            let _ = win_body;
            use std::os::unix::fs::PermissionsExt;

            let file_path = dir.join(name);
            {
                let mut file = fs::File::create(&file_path).expect("create unix mock");
                writeln!(file, "#!/bin/sh").expect("write shebang");
                writeln!(file, "{unix_body}").expect("write unix body");
                file.sync_all().expect("sync unix mock");
            }
            let mut perms = fs::metadata(&file_path).expect("metadata").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&file_path, perms).expect("chmod +x");
            file_path
        }

        #[cfg(windows)]
        {
            let _ = unix_body;
            let file_path = dir.join(format!("{name}.cmd"));
            {
                let mut file = fs::File::create(&file_path).expect("create win mock");
                writeln!(file, "@echo off").expect("write header");
                writeln!(file, "{win_body}").expect("write body");
                file.sync_all().expect("sync win mock");
            }
            file_path
        }
    }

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
            _cancel_token: CancelToken,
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
            mut cancel_token: CancelToken,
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

                let cancelled = tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => true,
                    _ = self.gate.notified() => false,
                };
                self.current_active.fetch_sub(1, Ordering::SeqCst);

                if cancelled {
                    sink.on_status(DownloadStatusEvent {
                        task_id: task_id.to_string(),
                        status: DownloadStatus::Cancelled,
                        output_path: None,
                        error_message: None,
                        postprocessor: None,
                    });
                    return Ok(DownloadExecutionOutcome {
                        task_id: task_id.to_string(),
                        status: DownloadStatus::Cancelled,
                        output_path: None,
                        error_message: None,
                    });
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

    struct FailOnceThenSucceedExecutor {
        attempts: AtomicUsize,
        last_seen_options: Mutex<Option<DownloadCommandOptions>>,
    }

    impl QueueTaskExecutor for FailOnceThenSucceedExecutor {
        fn execute<'a>(
            &'a self,
            task_id: &'a str,
            options: &'a DownloadCommandOptions,
            sink: &'a dyn DownloadEventSink,
            _cancel_token: CancelToken,
        ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
            Box::pin(async move {
                *self.last_seen_options.lock().unwrap() = Some(options.clone());
                let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;

                sink.on_status(DownloadStatusEvent {
                    task_id: task_id.to_string(),
                    status: DownloadStatus::Downloading,
                    output_path: None,
                    error_message: None,
                    postprocessor: None,
                });

                if attempt == 1 {
                    let err = EngineError::TimedOut {
                        timeout_seconds: 15,
                    };
                    sink.on_status(DownloadStatusEvent {
                        task_id: task_id.to_string(),
                        status: DownloadStatus::Failed,
                        output_path: None,
                        error_message: Some(err.user_message()),
                        postprocessor: None,
                    });
                    return Err(err);
                }

                let output_path = format!("{}/{task_id}-retried.mp4", options.output_dir);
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

    struct MockBinaryDispatchExecutor {
        slow_binary: PathBuf,
        fast_binary: PathBuf,
    }

    impl QueueTaskExecutor for MockBinaryDispatchExecutor {
        fn execute<'a>(
            &'a self,
            task_id: &'a str,
            options: &'a DownloadCommandOptions,
            sink: &'a dyn DownloadEventSink,
            cancel_token: CancelToken,
        ) -> BoxFuture<'a, Result<DownloadExecutionOutcome, EngineError>> {
            let binary = if options.url.contains("slowChild") {
                self.slow_binary.clone()
            } else {
                self.fast_binary.clone()
            };
            Box::pin(async move {
                run_download_with_binary_cancellable(
                    task_id,
                    &binary,
                    options,
                    sink,
                    Some(cancel_token),
                )
                .await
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
            duration_seconds: None,
            file_ext: None,
            format_display: None,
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
        let manager =
            DownloadQueueManager::with_executor(DEFAULT_MAX_CONCURRENT_DOWNLOADS, executor.clone());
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
            _cancel_token: CancelToken,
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

    #[tokio::test]
    async fn cancel_task_while_queued_prevents_execution_when_permit_frees() {
        let gate = Arc::new(Notify::new());
        let executor = Arc::new(GatedMockExecutor {
            started: AtomicUsize::new(0),
            current_active: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            gate: Arc::clone(&gate),
        });
        let manager = DownloadQueueManager::with_executor(1, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        let first = manager
            .enqueue(make_spec(1, "https://youtu.be/qCancel0001"), sink.clone())
            .expect("enqueue first");
        let second = manager
            .enqueue(make_spec(2, "https://youtu.be/qCancel0002"), sink.clone())
            .expect("enqueue second");

        // Tunggu tugas pertama mulai dan menahan satu-satunya permit.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 1 {
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            manager.get_task(&second.id).unwrap().status,
            DownloadStatus::Queued
        );

        // Batalkan tugas kedua saat masih Queued.
        let cancelled = manager
            .cancel_task(&second.id, sink.clone())
            .expect("cancel queued task");
        assert_eq!(cancelled.status, DownloadStatus::Cancelled);

        // Membatalkan lagi harus ditolak karena sudah terminal.
        let second_cancel = manager.cancel_task(&second.id, sink.clone());
        assert!(matches!(
            second_cancel,
            Err(QueueActionError::InvalidTaskState {
                action: "cancel",
                ..
            })
        ));

        // Lepaskan tugas pertama agar permit bebas; tugas kedua tidak boleh pernah dijalankan.
        gate.notify_waiters();
        wait_for_all_terminal(&manager, 2).await;

        assert_eq!(
            executor.started.load(Ordering::SeqCst),
            1,
            "cancelled queued task must never invoke executor"
        );
        assert_eq!(
            manager.get_task(&first.id).unwrap().status,
            DownloadStatus::Completed
        );
        assert_eq!(
            manager.get_task(&second.id).unwrap().status,
            DownloadStatus::Cancelled
        );

        let snap = manager.snapshot();
        assert_eq!(snap.completed_count, 1);
        assert_eq!(snap.cancelled_count, 1);
        assert_eq!(snap.active_count, 0);
        assert_eq!(snap.queued_count, 0);
    }

    #[tokio::test]
    async fn cancel_running_child_process_kills_process_and_releases_semaphore_permit() {
        let dir = TempDirGuard::new("cancel_child_permit");
        let slow_bin = write_mock_script(
            &dir.path,
            "mock-slow-ytdlp",
            "echo 'SIMPAN_PROGRESS|downloading|100|1000|NA|50|18'\nexec sleep 30",
            "echo SIMPAN_PROGRESS^|downloading^|100^|1000^|NA^|50^|18\r\nping -n 30 127.0.0.1 >nul",
        );
        let fast_bin = write_mock_script(
            &dir.path,
            "mock-fast-ytdlp",
            "echo 'SIMPAN_PROGRESS|finished|1000|1000|NA|1000|0'\necho 'SIMPAN_FILEPATH|/tmp/next-task.mp4'",
            "echo SIMPAN_PROGRESS^|finished^|1000^|1000^|NA^|1000^|0\r\necho SIMPAN_FILEPATH^|C:\\Downloads\\next-task.mp4",
        );

        let executor = Arc::new(MockBinaryDispatchExecutor {
            slow_binary: slow_bin,
            fast_binary: fast_bin,
        });
        let manager = DownloadQueueManager::with_executor(1, executor);
        let sink = Arc::new(TestQueueSink::default());

        let slow_task = manager
            .enqueue(make_spec(1, "https://youtu.be/slowChild01"), sink.clone())
            .expect("enqueue slow child");
        let next_task = manager
            .enqueue(make_spec(2, "https://youtu.be/fastChild02"), sink.clone())
            .expect("enqueue fast follower");

        // Tunggu sampai proses child lambat benar-benar berjalan & mengirim progress.
        let start_deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(task) = manager.get_task(&slow_task.id) {
                if task.status == DownloadStatus::Downloading && task.progress.is_some() {
                    break;
                }
            }
            assert!(
                tokio::time::Instant::now() < start_deadline,
                "slow child did not start downloading in time"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            manager.get_task(&next_task.id).unwrap().status,
            DownloadStatus::Queued
        );

        // Batalkan proses child yang sedang berjalan; permit Semaphore harus segera bebas
        // sehingga `next_task` langsung berjalan dan selesai jauh sebelum 30 detik.
        let cancelled = manager
            .cancel_task(&slow_task.id, sink.clone())
            .expect("cancel active child task");
        assert_eq!(cancelled.status, DownloadStatus::Cancelled);

        wait_for_all_terminal(&manager, 2).await;

        assert_eq!(
            manager.get_task(&slow_task.id).unwrap().status,
            DownloadStatus::Cancelled
        );
        let stored_next = manager.get_task(&next_task.id).unwrap();
        assert_eq!(stored_next.status, DownloadStatus::Completed);
        assert!(stored_next.output_path.is_some());
    }

    #[tokio::test]
    async fn retry_task_resets_failed_task_and_reuses_stored_options() {
        let executor = Arc::new(FailOnceThenSucceedExecutor {
            attempts: AtomicUsize::new(0),
            last_seen_options: Mutex::new(None),
        });
        let manager = DownloadQueueManager::with_executor(1, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        let mut spec = make_spec(1, "https://youtu.be/retryDemo01");
        spec.options.custom_filename_stem = Some("Custom Stem Retry".to_string());

        let task = manager
            .enqueue(spec, sink.clone())
            .expect("enqueue retryable task");

        wait_for_all_terminal(&manager, 1).await;
        let failed = manager.get_task(&task.id).unwrap();
        assert_eq!(failed.status, DownloadStatus::Failed);
        assert!(failed.error_message.is_some());

        // Coba ulang tugas gagal; harus kembali Queued lalu Completed.
        let retried = manager
            .retry_task(&task.id, sink.clone())
            .expect("retry failed task");
        assert_eq!(retried.status, DownloadStatus::Queued);
        assert!(retried.error_message.is_none());
        assert!(retried.progress.is_none());

        wait_for_all_terminal(&manager, 1).await;

        let completed = manager.get_task(&task.id).unwrap();
        assert_eq!(completed.status, DownloadStatus::Completed);
        assert!(completed.error_message.is_none());
        assert!(completed
            .output_path
            .as_deref()
            .unwrap_or_default()
            .ends_with("-retried.mp4"));
        assert_eq!(executor.attempts.load(Ordering::SeqCst), 2);
        assert_eq!(
            executor
                .last_seen_options
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|o| o.custom_filename_stem.as_deref()),
            Some("Custom Stem Retry")
        );

        // Tugas yang sudah Completed tidak boleh bisa di-retry.
        let retry_completed = manager.retry_task(&task.id, sink.clone());
        assert!(matches!(
            retry_completed,
            Err(QueueActionError::InvalidTaskState {
                action: "retry",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn remove_and_clear_finished_only_delete_terminal_tasks_safely() {
        let gate = Arc::new(Notify::new());
        let executor = Arc::new(GatedMockExecutor {
            started: AtomicUsize::new(0),
            current_active: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            gate: Arc::clone(&gate),
        });
        let manager = DownloadQueueManager::with_executor(1, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        let active_task = manager
            .enqueue(make_spec(1, "https://youtu.be/keepActv001"), sink.clone())
            .expect("enqueue active");
        let queued_to_cancel = manager
            .enqueue(make_spec(2, "https://youtu.be/rmCancel002"), sink.clone())
            .expect("enqueue cancelable");
        let queued_to_keep = manager
            .enqueue(make_spec(3, "https://youtu.be/keepQue0003"), sink.clone())
            .expect("enqueue queued");

        // Tunggu tugas pertama aktif memegang permit.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 1 {
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Tidak boleh menghapus tugas yang masih aktif atau Queued.
        assert!(matches!(
            manager.remove_task(&active_task.id, sink.clone()),
            Err(QueueActionError::InvalidTaskState {
                action: "remove",
                ..
            })
        ));
        assert!(matches!(
            manager.remove_task(&queued_to_keep.id, sink.clone()),
            Err(QueueActionError::InvalidTaskState {
                action: "remove",
                ..
            })
        ));

        // Batalkan tugas ke-2 -> kini berstatus Cancelled sehingga aman dihapus.
        manager
            .cancel_task(&queued_to_cancel.id, sink.clone())
            .expect("cancel task 2");
        let removed = manager
            .remove_task(&queued_to_cancel.id, sink.clone())
            .expect("remove cancelled task");
        assert_eq!(removed.id, queued_to_cancel.id);
        assert!(manager.get_task(&queued_to_cancel.id).is_none());

        // Tugas tidak dikenal harus mengembalikan TaskNotFound.
        assert!(matches!(
            manager.remove_task("dl-missing", sink.clone()),
            Err(QueueActionError::TaskNotFound { .. })
        ));

        // Lepaskan 1 tugas agar `active_task` selesai (Completed), sementara `queued_to_keep`
        // mulai berjalan lalu ditahan gate.
        gate.notify_one();
        let wait_second = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 2 {
            assert!(tokio::time::Instant::now() < wait_second);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Tunggu sampai `active_task` benar-benar Completed.
        let wait_completed = tokio::time::Instant::now() + Duration::from_secs(2);
        while manager.get_task(&active_task.id).unwrap().status != DownloadStatus::Completed {
            assert!(tokio::time::Instant::now() < wait_completed);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // `clear_finished_tasks` hanya menghapus `active_task` (Completed) dan
        // tetap mempertahankan `queued_to_keep` yang masih aktif.
        let (cleared_count, snap_after_clear) = manager.clear_finished_tasks(sink.clone());
        assert_eq!(cleared_count, 1);
        assert_eq!(snap_after_clear.tasks.len(), 1);
        assert_eq!(snap_after_clear.tasks[0].id, queued_to_keep.id);

        // Selesaikan tugas terakhir agar bersih.
        gate.notify_waiters();
        wait_for_all_terminal(&manager, 1).await;
        assert_eq!(
            manager.get_task(&queued_to_keep.id).unwrap().status,
            DownloadStatus::Completed
        );
    }

    #[tokio::test]
    async fn retry_cancelled_task_runs_on_new_generation_and_action_errors_have_clear_messages() {
        let gate = Arc::new(Notify::new());
        let executor = Arc::new(GatedMockExecutor {
            started: AtomicUsize::new(0),
            current_active: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            gate: Arc::clone(&gate),
        });
        let manager = DownloadQueueManager::with_executor(1, executor.clone());
        let sink = Arc::new(TestQueueSink::default());

        let first = manager
            .enqueue(make_spec(1, "https://youtu.be/genFirst001"), sink.clone())
            .expect("enqueue first");
        let second = manager
            .enqueue(make_spec(2, "https://youtu.be/genSecnd002"), sink.clone())
            .expect("enqueue second");

        let start_deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 1 {
            assert!(tokio::time::Instant::now() < start_deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Batalkan tugas kedua saat masih Queued, lalu selesaikan tugas pertama.
        let cancelled = manager
            .cancel_task(&second.id, sink.clone())
            .expect("cancel queued task");
        assert_eq!(cancelled.status, DownloadStatus::Cancelled);

        gate.notify_one();
        wait_for_all_terminal(&manager, 2).await;
        assert_eq!(
            manager.get_task(&first.id).unwrap().status,
            DownloadStatus::Completed
        );

        // Retry tugas berstatus Cancelled harus berjalan pada generasi baru dengan CancelToken baru.
        let retried = manager
            .retry_task(&second.id, sink.clone())
            .expect("retry cancelled task");
        assert_eq!(retried.status, DownloadStatus::Queued);

        let retry_start_deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while executor.started.load(Ordering::SeqCst) < 2 {
            assert!(tokio::time::Instant::now() < retry_start_deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        gate.notify_waiters();
        wait_for_all_terminal(&manager, 2).await;
        assert_eq!(
            manager.get_task(&second.id).unwrap().status,
            DownloadStatus::Completed
        );

        // Pastikan seluruh pesan error QueueActionError ramah dalam bahasa Indonesia.
        assert!(QueueActionError::TaskNotFound {
            task_id: "dl-404".to_string()
        }
        .user_message()
        .contains("dl-404"));
        assert!(QueueActionError::InvalidTaskState {
            task_id: "dl-1".to_string(),
            status: DownloadStatus::Completed,
            action: "cancel",
        }
        .user_message()
        .contains("dibatalkan"));
        assert!(QueueActionError::InvalidTaskState {
            task_id: "dl-2".to_string(),
            status: DownloadStatus::Completed,
            action: "retry",
        }
        .user_message()
        .contains("dicoba ulang"));
        assert!(QueueActionError::InvalidTaskState {
            task_id: "dl-3".to_string(),
            status: DownloadStatus::Downloading,
            action: "remove",
        }
        .user_message()
        .contains("berjalan"));
        assert!(QueueActionError::InvalidTaskState {
            task_id: "dl-4".to_string(),
            status: DownloadStatus::Queued,
            action: "unknown",
        }
        .user_message()
        .contains("tidak mengizinkan"));
    }

    #[test]
    fn jit_fast_eligibility_enables_playlist_and_batch_but_skips_cookies_and_subtitles() {
        let mut opts = DownloadCommandOptions::from(&DownloadRequest {
            url: "https://www.youtube.com/watch?v=kOsElFkZy1w".to_string(),
            output_dir: ".".to_string(),
            platform: Platform::YouTube,
            preset: DownloadQualityPreset::Best,
            embed_subtitles: false,
            subtitle_lang: None,
        });
        assert!(is_jit_fast_eligible(&opts));

        opts.cookies_from_browser = Some("chrome".to_string());
        assert!(!is_jit_fast_eligible(&opts));
        opts.cookies_from_browser = None;

        opts.subtitle_mode = SubtitleDownloadMode::SrtFile;
        assert!(!is_jit_fast_eligible(&opts));
        opts.subtitle_mode = SubtitleDownloadMode::None;

        opts.playlist_items = Some("1,2".to_string());
        assert!(!is_jit_fast_eligible(&opts));
    }

    #[tokio::test]
    async fn cancel_all_active_stops_running_and_queued_tasks_cleanly_for_shutdown() {
        let gate = Arc::new(tokio::sync::Notify::new());
        let executor = Arc::new(GatedMockExecutor {
            started: AtomicUsize::new(0),
            current_active: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            gate: Arc::clone(&gate),
        });
        let manager = DownloadQueueManager::with_executor(2, executor);
        let sink = Arc::new(TestQueueSink::default());

        for idx in 1..=5 {
            manager
                .enqueue(
                    make_spec(idx, &format!("https://www.youtube.com/watch?v=ep{idx:09}")),
                    sink.clone(),
                )
                .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(30)).await;

        let cancelled = manager.cancel_all_active();
        assert_eq!(cancelled, 5);

        let snap = manager.snapshot();
        assert_eq!(snap.active_count, 0);
        assert_eq!(snap.queued_count, 0);
        assert_eq!(snap.cancelled_count, 5);
    }

    #[tokio::test]
    #[ignore = "benchmark jaringan langsung episode playlist Nabi Yusuf via JIT Rust 16-worker"]
    async fn live_benchmark_playlist_episode_jit_rust() {
        use crate::core::engine::fast_download::{run_fast_download, FastDownloadMode};
        use std::time::Instant;

        let dir = std::env::temp_dir().join("simpan_jit_playlist_bench");
        let _ = std::fs::create_dir_all(&dir);

        let opts = DownloadCommandOptions::from(&DownloadRequest {
            url: "https://www.youtube.com/watch?v=kOsElFkZy1w".to_string(),
            output_dir: dir.to_string_lossy().into_owned(),
            platform: Platform::YouTube,
            preset: DownloadQualityPreset::Best,
            embed_subtitles: false,
            subtitle_lang: None,
        });
        let (_h, mut tok) = CancelToken::new_pair();
        let t0 = Instant::now();
        let plan = resolve_jit_fast_plan(&opts, &mut tok)
            .await
            .expect("JIT Rust harus menemukan stream langsung untuk kOsElFkZy1w");
        let jit_ms = t0.elapsed().as_millis();

        let total_sz = match &plan.mode {
            FastDownloadMode::DualStreamRemux { video, audio, .. } => {
                println!(
                    "JIT PLAN: DualStreamRemux ({jit_ms} ms) | video={:?} bytes ({}) + audio={:?} bytes ({})",
                    video.filesize_bytes, video.extension, audio.filesize_bytes, audio.extension
                );
                video.filesize_bytes.unwrap_or(0) + audio.filesize_bytes.unwrap_or(0)
            }
            FastDownloadMode::SingleStream { stream, output_ext } => {
                println!(
                    "JIT PLAN: SingleStream ({jit_ms} ms) | size={:?} bytes ({output_ext})",
                    stream.filesize_bytes
                );
                stream.filesize_bytes.unwrap_or(0)
            }
            _ => 0,
        };

        // Ukur kecepatan 16-worker paralel selama 4 detik pertama (lalu cancel bersih agar tidak boros disk)
        struct SpeedSink {
            started: Instant,
            max_speed: Mutex<u64>,
            max_bytes: Mutex<u64>,
            first_byte_ms: Mutex<Option<u128>>,
            cancel: CancelHandle,
        }
        impl DownloadEventSink for SpeedSink {
            fn on_progress(&self, p: DownloadProgress) {
                if p.downloaded_bytes > 0 {
                    let mut fb = self.first_byte_ms.lock().unwrap();
                    if fb.is_none() {
                        *fb = Some(self.started.elapsed().as_millis());
                    }
                }
                if let Some(s) = p.speed_bytes_per_sec {
                    let mut ms = self.max_speed.lock().unwrap();
                    if s > *ms {
                        *ms = s;
                    }
                }
                let mut mb = self.max_bytes.lock().unwrap();
                if p.downloaded_bytes > *mb {
                    *mb = p.downloaded_bytes;
                }
                if self.started.elapsed() >= Duration::from_secs(4) {
                    self.cancel.cancel();
                }
            }
            fn on_status(&self, _e: DownloadStatusEvent) {}
        }

        let (ch, ct) = CancelToken::new_pair();
        let sink = SpeedSink {
            started: Instant::now(),
            max_speed: Mutex::new(0),
            max_bytes: Mutex::new(0),
            first_byte_ms: Mutex::new(None),
            cancel: ch,
        };
        let ff = crate::core::dependencies::find_binary_in_path(
            crate::core::dependencies::FFMPEG_BINARY,
        );
        let t_dl = Instant::now();
        let _ = run_fast_download(
            "bench-ep1",
            &plan,
            &dir.to_string_lossy(),
            ff.as_deref(),
            None,
            None,
            &sink,
            Some(ct),
        )
        .await;
        let dl_secs = t_dl.elapsed().as_secs_f64().max(0.01);
        let dl_bytes = *sink.max_bytes.lock().unwrap();
        let peak_bps = *sink.max_speed.lock().unwrap();
        let ttfp = *sink.first_byte_ms.lock().unwrap();
        println!(
            "LIVE JIT BENCHMARK (kOsElFkZy1w, total={} MB): JIT={} ms | TTFP={:?} ms | downloaded={:.2} MB in {:.2}s | avg={:.2} MB/s | peak={:.2} MB/s",
            total_sz / (1024 * 1024),
            jit_ms,
            ttfp,
            dl_bytes as f64 / (1024.0 * 1024.0),
            dl_secs,
            (dl_bytes as f64 / (1024.0 * 1024.0)) / dl_secs,
            peak_bps as f64 / (1024.0 * 1024.0)
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            dl_bytes > 5 * 1024 * 1024,
            "kecepatan JIT harus jauh melampaui yt-dlp"
        );
    }
}
