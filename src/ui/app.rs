//! State dan loop utama aplikasi desktop Simpan berbasis `eframe` + `egui` + `tokio`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use egui::{Context, Frame, Key, Margin, Modifiers};

use crate::core::diagnostics::build_diagnostics_report;
use crate::core::engine::auto_install::{
    install_missing_dependencies, AutoInstallProgress, AutoInstallSummary,
};
use crate::core::engine::carousel::CarouselMediaItem;
use crate::core::engine::fast_download::{
    prewarm_cdn_connections, release_idle_download_pools, FastDownloadMode, HydrationState,
    PendingHydration,
};
use crate::core::engine::formats::resolve_fast_plan_from_formats;
use crate::core::engine::playlist::PlaylistEntry;
use crate::core::engine::runner::{DownloadEventSink, DownloadStatusEvent};
use crate::core::engine::social_fast::{prewarm_social_connections, release_idle_social_pools};
use crate::core::engine::updater::{
    check_current_ytdlp_status, run_current_ytdlp_update, YtDlpUpdateActionResult,
    YtDlpUpdateStatus,
};
use crate::core::engine::youtube_fast::{prewarm_youtube_connection, release_idle_youtube_pools};
use crate::core::filesystem::default_os_download_dir;
use crate::core::models::{
    DownloadProgress, DownloadQualityPreset, DownloadStatus, DownloadTask, FormatOption, MediaKind,
    Platform,
};
use crate::core::platform::{detect_platform_url, ParsedPlatformUrl};
use crate::core::queue::{DownloadQueueManager, QueueEventSink, QueueSnapshot};
use crate::core::service::{
    build_batch_item_payloads, check_dependencies_report, fetch_media_info, fetch_playlist_info,
    hydrate_media_formats_with_ytdlp, open_downloaded_file, prepare_enqueue_spec_with_settings,
    record_completed_task_history, reveal_in_folder, validate_download_dir, DependencyHealthReport,
    EnqueueBatchPayload, FetchMediaInfoResponse, FetchPlaylistInfoResponse, StartDownloadPayload,
};
use crate::core::storage::history::HistoryStore;
use crate::core::storage::settings::{AppSettings, SettingsStore};
use crate::ui::components::download_list::{show_download_stage, DownloadRowAction};
use crate::ui::components::modals::batch::{show_batch_modal, BatchAction, BatchModalState};
use crate::ui::components::modals::dependency_guide::{
    show_dependency_guide_modal, DependencyGuideAction, DependencyGuideState,
};
use crate::ui::components::modals::download_options::{
    show_download_options_modal, DownloadOptionsAction, DownloadOptionsState, SingleFormatChoice,
};
use crate::ui::components::modals::history::{
    show_history_modal, HistoryAction, HistoryModalState,
};
use crate::ui::components::modals::platforms::{show_platforms_modal, PlatformsAction};
use crate::ui::components::modals::settings::{
    show_settings_modal, SettingsAction, SettingsModalState,
};
use crate::ui::components::save_bar::{show_save_bar, SaveBarAction};
use crate::ui::components::status_pills::{
    show_status_pills, PrefetchBadgeState, StatusPillAction, StatusPillsProps,
};
use crate::ui::components::toast::{ToastActionKind, ToastManager, ToastTone};
use crate::ui::components::toolbar::{
    has_multiple_url_lines, show_toolbar, ToolbarAction, ToolbarProps,
};
use crate::ui::theme::{apply_simpan_theme, install_system_fonts, SimpanPalette, ThemeMode};
use crate::ui::thumbnails::ThumbnailCache;

/// Masa berlaku cache metadata & URL stream langsung hasil speculative prefetch (90 detik).
const PREFETCH_CACHE_TTL: Duration = Duration::from_secs(90);
/// Jumlah maksimum tautan yang disimpan di cache RAM (ramping agar memori tidak membengkak).
const PREFETCH_CACHE_MAX_ENTRIES: usize = 6;
/// Debounce sangat singkat sebelum memulai speculative prefetch setelah input URL berubah.
const PREFETCH_DEBOUNCE: Duration = Duration::from_millis(60);

/// Event asinkron dari worker Tokio menuju loop UI `egui`.
enum AppEvent {
    DependenciesChecked {
        health: DependencyHealthReport,
        ytdlp: YtDlpUpdateStatus,
    },
    AutoInstallProgress(AutoInstallProgress),
    AutoInstallFinished(AutoInstallSummary),
    YtDlpUpdateFinished(YtDlpUpdateActionResult),
    MediaPrefetched {
        normalized_url: String,
        response: FetchMediaInfoResponse,
    },
    StreamUrlsHydrated {
        normalized_url: String,
        formats: Vec<FormatOption>,
    },
    PlaylistPrefetched {
        normalized_url: String,
        response: FetchPlaylistInfoResponse,
    },
    PlaylistInspected {
        response: FetchPlaylistInfoResponse,
        from_modal: bool,
    },
    DownloadProgress(DownloadProgress),
    DownloadStatus(DownloadStatusEvent),
    QueueUpdated(QueueSnapshot),
    DownloadDirPicked(PathBuf),
    CookiesFilePicked(PathBuf),
}

/// Sink jembatan langsung antara `DownloadQueueManager` dan loop UI `egui` (tanpa IPC/JSON).
struct EguiQueueSink {
    tx: mpsc::Sender<AppEvent>,
    ctx: Context,
    queue: DownloadQueueManager,
    history: HistoryStore,
}

impl DownloadEventSink for EguiQueueSink {
    fn on_progress(&self, progress: DownloadProgress) {
        let _ = self.tx.send(AppEvent::DownloadProgress(progress));
        self.ctx.request_repaint();
    }

    fn on_status(&self, event: DownloadStatusEvent) {
        if event.status == DownloadStatus::Completed {
            if let Some(task) = self.queue.get_task(&event.task_id) {
                let _ = record_completed_task_history(
                    &task,
                    event.output_path.as_deref(),
                    &self.history,
                );
            }
        }
        let _ = self.tx.send(AppEvent::DownloadStatus(event));
        self.ctx.request_repaint();
    }
}

impl QueueEventSink for EguiQueueSink {
    fn on_queue_updated(&self, snapshot: QueueSnapshot) {
        let _ = self.tx.send(AppEvent::QueueUpdated(snapshot));
        self.ctx.request_repaint();
    }
}

fn is_terminal_status(status: DownloadStatus) -> bool {
    matches!(
        status,
        DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
    )
}

/// Pembungkus RAII untuk `tokio::runtime::Runtime` agar saat jendela ditutup (`×`),
/// runtime berhenti bersih dalam batas maksimal 250 ms (`shutdown_timeout`) dan tidak pernah
/// membekukan thread UI utama Windows ketika ada worker jaringan yang masih aktif.
struct GracefulRuntime(Option<tokio::runtime::Runtime>);

impl GracefulRuntime {
    fn new(rt: tokio::runtime::Runtime) -> Self {
        Self(Some(rt))
    }

    fn shutdown_gracefully(&mut self, timeout: Duration) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_timeout(timeout);
        }
    }
}

impl std::ops::Deref for GracefulRuntime {
    type Target = tokio::runtime::Runtime;

    fn deref(&self) -> &Self::Target {
        self.0
            .as_ref()
            .expect("Tokio runtime sudah dimatikan saat penutupan aplikasi")
    }
}

impl Drop for GracefulRuntime {
    fn drop(&mut self) {
        self.shutdown_gracefully(Duration::from_millis(250));
    }
}

/// Aplikasi desktop utama Simpan berbasis Full Rust + `egui`.
pub struct SimpanApp {
    runtime: GracefulRuntime,
    is_shutting_down: bool,
    settings_store: SettingsStore,
    history_store: HistoryStore,
    queue: DownloadQueueManager,
    tx: mpsc::Sender<AppEvent>,
    rx: mpsc::Receiver<AppEvent>,
    ctx: Context,

    // Tema & aset grafis
    theme_mode: ThemeMode,
    palette: SimpanPalette,
    thumbnails: ThumbnailCache,

    // Pengaturan & status dependensi
    settings: AppSettings,
    download_dir: String,
    dependencies: Option<DependencyHealthReport>,
    yt_dlp_status: Option<YtDlpUpdateStatus>,
    is_updating_ytdlp: bool,
    is_auto_installing_deps: bool,
    auto_install_attempted: bool,
    auto_install_status: Option<AutoInstallProgress>,

    // Input utama & daftar tugas unduhan
    url_text: String,
    url_error: Option<String>,
    is_inspecting: bool,
    focus_url_requested: bool,
    tasks: Vec<DownloadTask>,
    postprocessors: HashMap<String, String>,
    last_notified_status: HashMap<String, DownloadStatus>,

    // Pemantau clipboard (opt-in)
    clipboard_suggestion: Option<ParsedPlatformUrl>,
    clipboard_dismissed_url: Option<String>,
    last_clipboard_poll: Instant,

    // Speculative prefetch & cache metadata untuk pembukaan modal instan (< 1 ms)
    prefetch_cache: HashMap<String, (Instant, FetchMediaInfoResponse)>,
    prefetch_in_flight: HashSet<String>,
    pending_inspect_url: Option<String>,
    prefetch_debounce_candidate: Option<(String, bool, Instant)>,
    // Speculative prefetch & cache daftar playlist YouTube (mis. /playlist?list= & /show/VL...)
    playlist_prefetch_cache: HashMap<String, (Instant, FetchPlaylistInfoResponse)>,
    playlist_prefetch_in_flight: HashSet<String>,
    pending_playlist_url: Option<String>,
    // Saluran hidrasi latar belakang URL stream (cadangan otomatis bila jalur cepat tanpa URL)
    hydration_channels: HashMap<String, tokio::sync::watch::Receiver<HydrationState>>,
    // Penanda permintaan pemangkasan RAM OS setelah unduhan selesai / daftar dibersihkan
    memory_trim_requested: bool,
    // Area aman layar Android [atas, bawah, kiri, kanan] dalam logical dp (0 pada desktop)
    safe_insets: [f32; 4],
    #[cfg(target_os = "android")]
    last_android_clip_ts: Option<i64>,
    #[cfg(target_os = "android")]
    android_ui_state: crate::ui::android_ui::AndroidVisualState,

    // State modal & toast
    download_options: DownloadOptionsState,
    history_modal: HistoryModalState,
    toolbar_rect: Option<egui::Rect>,
    history_button_rect: Option<egui::Rect>,
    batch_modal: BatchModalState,
    platforms_open: bool,
    settings_modal: SettingsModalState,
    dependency_guide: DependencyGuideState,
    toasts: ToastManager,
}

impl SimpanApp {
    #[cfg(all(not(windows), not(target_os = "android")))]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_with_context(cc.egui_ctx.clone())
    }

    pub fn new_with_context(ctx: Context) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .max_blocking_threads(64)
            .thread_keep_alive(Duration::from_secs(2))
            .thread_name("simpan-worker")
            .build()
            .expect("gagal membuat runtime Tokio untuk Simpan");

        let settings_store = SettingsStore::load_from_config_dir(None);
        let history_store = HistoryStore::load_from_config_dir(None);
        let settings = settings_store.get();
        let queue = DownloadQueueManager::with_concurrency(settings.max_concurrent_downloads);

        let download_dir = settings
            .default_download_dir
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| default_os_download_dir().to_string_lossy().into_owned());

        install_system_fonts(&ctx);
        let theme_mode = if cfg!(target_os = "android") {
            ThemeMode::Dark
        } else {
            ThemeMode::from_setting(settings.theme.as_deref())
        };
        let palette = apply_simpan_theme(&ctx, theme_mode);

        let (tx, rx) = mpsc::channel();

        let app = Self {
            runtime: GracefulRuntime::new(runtime),
            is_shutting_down: false,
            settings_store,
            history_store,
            queue,
            tx,
            rx,
            ctx,
            theme_mode,
            palette,
            thumbnails: ThumbnailCache::new(),
            settings,
            download_dir,
            dependencies: None,
            yt_dlp_status: None,
            is_updating_ytdlp: false,
            is_auto_installing_deps: false,
            auto_install_attempted: false,
            auto_install_status: None,
            url_text: String::new(),
            url_error: None,
            is_inspecting: false,
            focus_url_requested: !cfg!(target_os = "android"),
            tasks: Vec::new(),
            postprocessors: HashMap::new(),
            last_notified_status: HashMap::new(),
            clipboard_suggestion: None,
            clipboard_dismissed_url: None,
            last_clipboard_poll: Instant::now() - Duration::from_secs(5),
            prefetch_cache: HashMap::new(),
            prefetch_in_flight: HashSet::new(),
            pending_inspect_url: None,
            prefetch_debounce_candidate: None,
            playlist_prefetch_cache: HashMap::new(),
            playlist_prefetch_in_flight: HashSet::new(),
            pending_playlist_url: None,
            hydration_channels: HashMap::new(),
            memory_trim_requested: false,
            safe_insets: [0.0; 4],
            #[cfg(target_os = "android")]
            last_android_clip_ts: None,
            #[cfg(target_os = "android")]
            android_ui_state: crate::ui::android_ui::AndroidVisualState::default(),
            download_options: DownloadOptionsState::default(),
            history_modal: HistoryModalState::default(),
            toolbar_rect: None,
            history_button_rect: None,
            batch_modal: BatchModalState::default(),
            platforms_open: false,
            settings_modal: SettingsModalState::default(),
            dependency_guide: DependencyGuideState::default(),
            toasts: ToastManager::default(),
        };

        #[cfg(not(target_os = "android"))]
        app.spawn_dependency_check();
        if app
            .settings
            .proxy_url
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            app.runtime.spawn_blocking(prewarm_youtube_connection);
            app.runtime.spawn_blocking(prewarm_social_connections);
        }
        app
    }

    fn make_queue_sink(&self) -> Arc<dyn QueueEventSink> {
        Arc::new(EguiQueueSink {
            tx: self.tx.clone(),
            ctx: self.ctx.clone(),
            queue: self.queue.clone(),
            history: self.history_store.clone(),
        })
    }

    fn apply_theme(&mut self, mode: ThemeMode) {
        if self.theme_mode != mode {
            self.theme_mode = mode;
            self.palette = apply_simpan_theme(&self.ctx, mode);
        }
    }

    fn spawn_dependency_check(&self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.runtime.spawn_blocking(move || {
            let health = check_dependencies_report();
            let ytdlp = check_current_ytdlp_status();
            let _ = tx.send(AppEvent::DependenciesChecked { health, ytdlp });
            ctx.request_repaint();
        });
    }

    fn spawn_auto_install_dependencies(&mut self, missing: Vec<String>) {
        if self.is_auto_installing_deps || missing.is_empty() {
            return;
        }
        self.is_auto_installing_deps = true;
        self.auto_install_status = Some(AutoInstallProgress {
            stage_label: format!("Menyiapkan {} otomatis...", missing.join(" & ")),
            percent: Some(0),
        });
        self.toasts.push(
            ToastTone::Info,
            "Memasang komponen otomatis",
            Some(format!(
                "Sedang mengunduh & memasang {} di latar belakang...",
                missing.join(" & ")
            )),
            None,
        );

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let proxy = self.settings.proxy_url.clone();
        self.runtime.spawn_blocking(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx.clone();
            let summary = install_missing_dependencies(&missing, proxy.as_deref(), move |prog| {
                let _ = tx_prog.send(AppEvent::AutoInstallProgress(prog));
                ctx_prog.request_repaint();
            });
            let _ = tx.send(AppEvent::AutoInstallFinished(summary));
            ctx.request_repaint();
        });
    }

    fn spawn_ytdlp_update(&mut self) {
        if self.is_updating_ytdlp {
            return;
        }
        self.is_updating_ytdlp = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.runtime.spawn(async move {
            let result = run_current_ytdlp_update().await;
            let _ = tx.send(AppEvent::YtDlpUpdateFinished(result));
            ctx.request_repaint();
        });
    }

    fn get_cached_media(&mut self, normalized_url: &str) -> Option<FetchMediaInfoResponse> {
        if let Some((stored_at, resp)) = self.prefetch_cache.get(normalized_url) {
            if stored_at.elapsed() < PREFETCH_CACHE_TTL {
                return Some(resp.clone());
            }
        }
        self.prefetch_cache.remove(normalized_url);
        None
    }

    fn insert_cached_media(&mut self, normalized_url: String, resp: FetchMediaInfoResponse) {
        if self.prefetch_cache.len() >= PREFETCH_CACHE_MAX_ENTRIES {
            if let Some(oldest_key) = self
                .prefetch_cache
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                self.prefetch_cache.remove(&oldest_key);
            }
        }
        self.prefetch_cache
            .insert(normalized_url, (Instant::now(), resp));
    }

    fn get_cached_playlist(&mut self, normalized_url: &str) -> Option<FetchPlaylistInfoResponse> {
        if let Some((stored_at, resp)) = self.playlist_prefetch_cache.get(normalized_url) {
            if stored_at.elapsed() < PREFETCH_CACHE_TTL {
                return Some(resp.clone());
            }
        }
        self.playlist_prefetch_cache.remove(normalized_url);
        None
    }

    fn insert_cached_playlist(&mut self, normalized_url: String, resp: FetchPlaylistInfoResponse) {
        if self.playlist_prefetch_cache.len() >= PREFETCH_CACHE_MAX_ENTRIES {
            if let Some(oldest_key) = self
                .playlist_prefetch_cache
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                self.playlist_prefetch_cache.remove(&oldest_key);
            }
        }
        self.playlist_prefetch_cache
            .insert(normalized_url, (Instant::now(), resp));
    }

    fn maybe_schedule_playlist_prefetch(&mut self, normalized_url: &str) {
        if self.get_cached_playlist(normalized_url).is_some()
            || self.playlist_prefetch_in_flight.contains(normalized_url)
            || self.playlist_prefetch_in_flight.len() >= 2
        {
            return;
        }
        let url = normalized_url.to_string();
        self.playlist_prefetch_in_flight.insert(url.clone());

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let settings = self.settings.clone();

        self.runtime.spawn(async move {
            let response = fetch_playlist_info(&url, &settings).await;
            let _ = tx.send(AppEvent::PlaylistPrefetched {
                normalized_url: url,
                response,
            });
            ctx.request_repaint();
        });
    }

    fn maybe_schedule_prefetch(&mut self, normalized_url: &str) {
        if self.get_cached_media(normalized_url).is_some()
            || self.prefetch_in_flight.contains(normalized_url)
        {
            return;
        }
        // Jangan jalankan prefetch paralel berlebihan bila sudah ada 2 prefetch aktif
        if self.prefetch_in_flight.len() >= 2 {
            return;
        }
        let url = normalized_url.to_string();
        self.prefetch_in_flight.insert(url.clone());

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let settings = self.settings.clone();

        self.runtime.spawn(async move {
            let response = fetch_media_info(&url, &settings).await;
            let _ = tx.send(AppEvent::MediaPrefetched {
                normalized_url: url,
                response,
            });
            ctx.request_repaint();
        });
    }

    fn media_has_direct_urls(media: &crate::core::models::MediaInfo) -> bool {
        media
            .formats
            .iter()
            .any(|f| f.is_direct_http && f.stream_url.is_some())
    }

    fn prewarm_formats_cdn(&self, formats: &[FormatOption]) {
        if let Some(fmt) = formats
            .iter()
            .find(|f| !f.is_audio_only && f.is_direct_http && f.stream_url.is_some())
            .or_else(|| {
                formats
                    .iter()
                    .find(|f| f.is_direct_http && f.stream_url.is_some())
            })
        {
            if let Some(url) = fmt.stream_url.clone() {
                let headers: Vec<(String, String)> = fmt
                    .http_headers
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                let proxy = self.settings.proxy_url.clone();
                self.runtime.spawn_blocking(move || {
                    prewarm_cdn_connections(&url, &headers, proxy.as_deref());
                });
            }
        }
    }

    fn prewarm_media_cdn(&self, media: &crate::core::models::MediaInfo) {
        self.prewarm_formats_cdn(&media.formats);
    }

    fn start_background_hydration_if_needed(
        &mut self,
        normalized_url: &str,
        media: &crate::core::models::MediaInfo,
    ) {
        #[cfg(target_os = "android")]
        {
            let _ = (normalized_url, media);
        }
        #[cfg(not(target_os = "android"))]
        {
            if Self::media_has_direct_urls(media) {
                return;
            }
            if let Some(existing) = self.hydration_channels.get(normalized_url) {
                if !matches!(*existing.borrow(), HydrationState::Failed) {
                    return;
                }
            }
            let (tx_watch, rx_watch) = tokio::sync::watch::channel(HydrationState::InFlight);
            self.hydration_channels
                .insert(normalized_url.to_string(), rx_watch);

            let url = normalized_url.to_string();
            let settings = self.settings.clone();
            let ui_tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let proxy = settings.proxy_url.clone();

            self.runtime.spawn(async move {
                match hydrate_media_formats_with_ytdlp(&url, &settings).await {
                    Some(formats) => {
                        // Panaskan 4 soket Keep-Alive CDN segera setelah URL stream tiba
                        if let Some(fmt) = formats
                            .iter()
                            .find(|f| {
                                !f.is_audio_only && f.is_direct_http && f.stream_url.is_some()
                            })
                            .or_else(|| {
                                formats
                                    .iter()
                                    .find(|f| f.is_direct_http && f.stream_url.is_some())
                            })
                        {
                            if let Some(u) = fmt.stream_url.clone() {
                                let h: Vec<(String, String)> = fmt
                                    .http_headers
                                    .iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect();
                                let p = proxy.clone();
                                tokio::task::spawn_blocking(move || {
                                    prewarm_cdn_connections(&u, &h, p.as_deref());
                                });
                            }
                        }
                        let _ = tx_watch.send(HydrationState::Ready(formats.clone()));
                        let _ = ui_tx.send(AppEvent::StreamUrlsHydrated {
                            normalized_url: url,
                            formats,
                        });
                        ctx.request_repaint();
                    }
                    None => {
                        let _ = tx_watch.send(HydrationState::Failed);
                    }
                }
            });
        }
    }

    fn open_media_response(&mut self, resp: FetchMediaInfoResponse) {
        if resp.ok {
            if let Some(media) = resp.media {
                let norm_url = resp
                    .parsed_url
                    .as_ref()
                    .map(|p| p.normalized_url.clone())
                    .unwrap_or_else(|| media.url.clone());
                self.prewarm_media_cdn(&media);
                self.start_background_hydration_if_needed(&norm_url, &media);
                self.download_options.open_media(
                    media,
                    resp.presets,
                    resp.carousel_items,
                    resp.parsed_url,
                    self.settings.default_subtitle_mode,
                    &self.settings.default_subtitle_lang,
                );
            }
        } else {
            self.url_error = Some(resp.error.map(|e| e.message).unwrap_or_else(|| {
                "Gagal membaca info media. Pastikan tautan bersifat publik dan non-DRM.".to_string()
            }));
        }
    }

    fn inspect_url_and_open_options(&mut self, raw_input: String) {
        let trimmed = raw_input.trim().to_string();
        if trimmed.is_empty() {
            self.url_error = Some("Tempel tautan video terlebih dahulu.".to_string());
            self.focus_url_requested = true;
            return;
        }

        if has_multiple_url_lines(&trimmed) {
            self.batch_modal.open_with_text(trimmed);
            return;
        }

        let parsed = match detect_platform_url(&trimmed) {
            Ok(p) => p,
            Err(err) => {
                self.url_error = Some(err.message());
                return;
            }
        };

        self.url_error = None;

        if parsed.platform == Platform::YouTube && parsed.kind_hint == MediaKind::Playlist {
            let url = parsed.normalized_url.clone();
            // 1. Cache HIT playlist -> modal Pemilih Playlist terbuka INSTAN dalam 0 ms!
            if let Some(cached) = self.get_cached_playlist(&url) {
                self.is_inspecting = false;
                self.pending_playlist_url = None;
                if cached.ok {
                    if let Some(playlist) = cached.playlist {
                        self.download_options.open_playlist(
                            playlist,
                            cached.parsed_url,
                            self.settings.max_concurrent_downloads,
                        );
                    }
                } else {
                    self.url_error = Some(
                        cached
                            .error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "Gagal memeriksa playlist YouTube.".to_string()),
                    );
                }
                return;
            }

            // 2. Prefetch playlist sedang berjalan -> tempel langsung tanpa spawn yt-dlp ganda!
            self.is_inspecting = true;
            self.pending_playlist_url = Some(url.clone());
            if self.playlist_prefetch_in_flight.contains(&url) {
                return;
            }

            // 3. Cache MISS -> ambil daftar playlist sekarang
            self.playlist_prefetch_in_flight.insert(url.clone());
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let settings = self.settings.clone();
            self.runtime.spawn(async move {
                let response = fetch_playlist_info(&url, &settings).await;
                let _ = tx.send(AppEvent::PlaylistPrefetched {
                    normalized_url: url,
                    response,
                });
                ctx.request_repaint();
            });
            return;
        }

        let url = parsed.normalized_url.clone();

        // 1. Cache HIT -> modal terbuka INSTAN dalam 0 ms!
        if let Some(cached) = self.get_cached_media(&url) {
            self.is_inspecting = false;
            self.pending_inspect_url = None;
            self.open_media_response(cached);
            return;
        }

        // 2. Prefetch sedang berjalan -> tempel langsung tanpa spawn yt-dlp ganda!
        self.is_inspecting = true;
        self.pending_inspect_url = Some(url.clone());
        if self.prefetch_in_flight.contains(&url) {
            return;
        }

        // 3. Cache MISS -> jalankan ekstraksi sekarang dan simpan ke cache saat selesai
        self.prefetch_in_flight.insert(url.clone());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let settings = self.settings.clone();

        self.runtime.spawn(async move {
            let response = fetch_media_info(&url, &settings).await;
            let _ = tx.send(AppEvent::MediaPrefetched {
                normalized_url: url,
                response,
            });
            ctx.request_repaint();
        });
    }

    fn load_playlist_from_modal(&mut self) {
        let Some(parsed) = self.download_options.parsed_url.clone() else {
            return;
        };
        self.download_options.is_loading_playlist = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let settings = self.settings.clone();
        let url = parsed.normalized_url;

        self.runtime.spawn(async move {
            let response = fetch_playlist_info(&url, &settings).await;
            let _ = tx.send(AppEvent::PlaylistInspected {
                response,
                from_modal: true,
            });
            ctx.request_repaint();
        });
    }

    fn ensure_target_dir(&self) -> Result<String, String> {
        let validation = validate_download_dir(&self.download_dir);
        if validation.valid {
            Ok(validation
                .normalized_path
                .unwrap_or_else(|| self.download_dir.clone()))
        } else {
            Err(validation
                .message
                .unwrap_or_else(|| "Folder tujuan unduhan tidak dapat ditulisi.".to_string()))
        }
    }

    fn enqueue_single_choice(&mut self, choice: SingleFormatChoice) {
        let Some(media) = self.download_options.media.clone() else {
            return;
        };
        let target_dir = match self.ensure_target_dir() {
            Ok(dir) => dir,
            Err(msg) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Folder tujuan tidak valid",
                    Some(msg),
                    None,
                );
                return;
            }
        };

        let norm_url = self
            .download_options
            .parsed_url
            .as_ref()
            .map(|p| p.normalized_url.clone())
            .unwrap_or_else(|| media.url.clone());

        self.download_options.close();
        self.url_text.clear();
        self.url_error = None;
        self.prefetch_debounce_candidate = None;
        self.clipboard_dismissed_url = Some(norm_url.clone());
        self.clipboard_suggestion = None;

        let mut direct_plan = choice.direct_plan;
        let mut pending_hydration = None;

        if direct_plan.is_none()
            && choice.subtitle_mode == crate::core::models::SubtitleDownloadMode::None
        {
            if let Some(rx) = self.hydration_channels.get(&norm_url) {
                let state = rx.borrow().clone();
                match state {
                    HydrationState::Ready(formats) => {
                        direct_plan = resolve_fast_plan_from_formats(
                            &choice.preset,
                            &formats,
                            &media.title,
                            &media.id,
                            media.uploader.as_deref(),
                            self.settings.default_audio_quality,
                        );
                    }
                    HydrationState::InFlight => {
                        pending_hydration = Some(PendingHydration {
                            rx: rx.clone(),
                            preset: choice.preset.clone(),
                            title: media.title.clone(),
                            media_id: media.id.clone(),
                            uploader: media.uploader.clone(),
                            audio_quality: self.settings.default_audio_quality,
                        });
                    }
                    HydrationState::Failed => {}
                }
            }
        }

        if let Some(plan) = direct_plan.as_mut() {
            if let FastDownloadMode::AudioTranscode { quality_arg, .. } = &mut plan.mode {
                *quality_arg = self
                    .settings
                    .default_audio_quality
                    .ytdlp_arg()
                    .to_ascii_lowercase();
            }
        }

        let payload = StartDownloadPayload {
            url: media.url,
            output_dir: target_dir,
            preset: choice.preset,
            platform: Some(media.platform),
            title: Some(media.title),
            thumbnail_url: media.thumbnail_url,
            duration_seconds: media.duration_seconds,
            file_ext: choice.file_ext,
            format_display: choice.format_display,
            audio_quality: Some(self.settings.default_audio_quality),
            custom_filename_stem: choice.custom_filename_stem,
            embed_subtitles: choice.subtitle_mode
                == crate::core::models::SubtitleDownloadMode::Embed,
            subtitle_mode: Some(choice.subtitle_mode),
            subtitle_lang: choice.subtitle_lang,
            include_auto_subtitles: choice.include_auto_subtitles,
            embed_metadata: Some(self.settings.embed_metadata),
            embed_thumbnail: Some(self.settings.embed_thumbnail),
            playlist_items: None,
            direct_plan,
            pending_hydration,
        };

        let _enter = self.runtime.enter();
        match prepare_enqueue_spec_with_settings(&payload, Some(&self.settings))
            .and_then(|spec| self.queue.enqueue(spec, self.make_queue_sink()))
        {
            Ok(_) => {}
            Err(err) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Gagal memulai unduhan",
                    Some(err.user_message()),
                    None,
                );
            }
        }
    }

    fn enqueue_carousel_items(
        &mut self,
        items: Vec<CarouselMediaItem>,
        preset: DownloadQualityPreset,
    ) {
        let Some(media) = self.download_options.media.clone() else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let target_dir = match self.ensure_target_dir() {
            Ok(dir) => dir,
            Err(msg) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Folder tujuan tidak valid",
                    Some(msg),
                    None,
                );
                return;
            }
        };

        let mut indexes: Vec<usize> = items.iter().map(|i| i.index).collect();
        indexes.sort_unstable();
        indexes.dedup();
        let playlist_items = indexes
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");

        self.download_options.close();
        self.url_text.clear();
        self.url_error = None;
        self.prefetch_debounce_candidate = None;
        self.clipboard_dismissed_url = Some(media.url.clone());
        self.clipboard_suggestion = None;

        let payload = StartDownloadPayload {
            url: media.url,
            output_dir: target_dir,
            preset,
            platform: Some(media.platform),
            title: Some(format!("{} ({} item)", media.title, indexes.len())),
            thumbnail_url: media.thumbnail_url,
            duration_seconds: media.duration_seconds,
            file_ext: None,
            format_display: None,
            audio_quality: Some(self.settings.default_audio_quality),
            custom_filename_stem: None,
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: Some(self.settings.embed_metadata),
            embed_thumbnail: Some(self.settings.embed_thumbnail),
            playlist_items: Some(playlist_items),
            direct_plan: None,
            pending_hydration: None,
        };

        let _enter = self.runtime.enter();
        if let Err(err) = prepare_enqueue_spec_with_settings(&payload, Some(&self.settings))
            .and_then(|spec| self.queue.enqueue(spec, self.make_queue_sink()))
        {
            self.toasts.push(
                ToastTone::Error,
                "Gagal mengunduh carousel",
                Some(err.user_message()),
                None,
            );
        }
    }

    fn enqueue_playlist_entries(
        &mut self,
        entries: Vec<PlaylistEntry>,
        preset: DownloadQualityPreset,
        concurrency: usize,
    ) {
        if entries.is_empty() {
            return;
        }
        // Terapkan paralelisme pilihan pengguna secara instan agar playlist langsung melesat!
        let clamped_concurrency = concurrency.clamp(1, 6);
        if clamped_concurrency != self.queue.max_concurrency() {
            self.queue.set_max_concurrency(clamped_concurrency);
            let mut next_settings = self.settings.clone();
            next_settings.max_concurrent_downloads = clamped_concurrency;
            self.save_settings(next_settings);
        }
        let target_dir = match self.ensure_target_dir() {
            Ok(dir) => dir,
            Err(msg) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Folder tujuan tidak valid",
                    Some(msg),
                    None,
                );
                return;
            }
        };

        let norm_playlist_url = self
            .download_options
            .parsed_url
            .as_ref()
            .map(|p| p.normalized_url.clone());

        self.download_options.close();
        self.url_text.clear();
        self.url_error = None;
        self.prefetch_debounce_candidate = None;
        if let Some(u) = norm_playlist_url {
            self.clipboard_dismissed_url = Some(u);
        }
        self.clipboard_suggestion = None;

        let (preset_ext, preset_fmt) = match &preset {
            DownloadQualityPreset::AudioMp3 => (Some("mp3".to_string()), Some("MP3".to_string())),
            DownloadQualityPreset::AudioM4a => (Some("m4a".to_string()), Some("M4A".to_string())),
            DownloadQualityPreset::P1080 => (Some("mp4".to_string()), Some("1080p".to_string())),
            DownloadQualityPreset::P720 => (Some("mp4".to_string()), Some("720p".to_string())),
            DownloadQualityPreset::P480 => (Some("mp4".to_string()), Some("480p".to_string())),
            DownloadQualityPreset::Best => (Some("mp4".to_string()), Some("Terbaik".to_string())),
            DownloadQualityPreset::SubtitleOnly => {
                (Some("srt".to_string()), Some("Subtitle".to_string()))
            }
            DownloadQualityPreset::Custom(_) => (None, None),
        };

        let sink = self.make_queue_sink();
        let _enter = self.runtime.enter();
        let mut enqueued = 0usize;
        let mut last_err: Option<String> = None;

        for entry in entries {
            let payload = StartDownloadPayload {
                url: entry.url,
                output_dir: target_dir.clone(),
                preset: preset.clone(),
                platform: Some(Platform::YouTube),
                title: Some(entry.title),
                thumbnail_url: entry.thumbnail_url,
                duration_seconds: entry.duration_seconds,
                file_ext: preset_ext.clone(),
                format_display: preset_fmt.clone(),
                audio_quality: Some(self.settings.default_audio_quality),
                custom_filename_stem: None,
                embed_subtitles: false,
                subtitle_mode: None,
                subtitle_lang: None,
                include_auto_subtitles: false,
                embed_metadata: Some(self.settings.embed_metadata),
                embed_thumbnail: Some(self.settings.embed_thumbnail),
                playlist_items: None,
                direct_plan: None,
                pending_hydration: None,
            };
            match prepare_enqueue_spec_with_settings(&payload, Some(&self.settings))
                .and_then(|spec| self.queue.enqueue(spec, sink.clone()))
            {
                Ok(_) => enqueued += 1,
                Err(err) => last_err = Some(err.user_message()),
            }
        }

        if enqueued > 0 {
            self.toasts.push(
                ToastTone::Info,
                "Playlist masuk antrean",
                Some(format!("{enqueued} video ditambahkan ke daftar unduhan.")),
                None,
            );
        } else if let Some(msg) = last_err {
            self.toasts.push(
                ToastTone::Error,
                "Gagal memproses playlist",
                Some(msg),
                None,
            );
        }
    }

    fn enqueue_batch_text(&mut self, raw_text: String, preset: DownloadQualityPreset) {
        let target_dir = match self.ensure_target_dir() {
            Ok(dir) => dir,
            Err(msg) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Folder tujuan tidak valid",
                    Some(msg),
                    None,
                );
                return;
            }
        };

        let batch_payload = EnqueueBatchPayload {
            urls: raw_text.lines().map(str::to_string).collect(),
            output_dir: target_dir,
            preset,
            audio_quality: Some(self.settings.default_audio_quality),
            embed_subtitles: false,
            subtitle_mode: None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: Some(self.settings.embed_metadata),
            embed_thumbnail: Some(self.settings.embed_thumbnail),
        };

        let (items, _dupes, _invalid) = build_batch_item_payloads(&batch_payload);
        let sink = self.make_queue_sink();
        let _enter = self.runtime.enter();
        let mut count = 0usize;
        let mut last_err = None;

        for (_line, single) in items {
            match prepare_enqueue_spec_with_settings(&single, Some(&self.settings))
                .and_then(|spec| self.queue.enqueue(spec, sink.clone()))
            {
                Ok(_) => count += 1,
                Err(err) => last_err = Some(err.user_message()),
            }
        }

        self.batch_modal.close();
        self.batch_modal.raw_text.clear();

        if count > 0 {
            self.toasts.push(
                ToastTone::Success,
                "Unduhan massal masuk antrean",
                Some(format!("{count} tautan ditambahkan ke antrean.")),
                None,
            );
        } else if let Some(msg) = last_err {
            self.toasts
                .push(ToastTone::Warning, "Unduhan massal gagal", Some(msg), None);
        }
    }

    fn save_settings(&mut self, next: AppSettings) {
        match self.settings_store.update(next) {
            Ok(saved) => {
                let next_theme = if cfg!(target_os = "android") {
                    ThemeMode::Dark
                } else {
                    ThemeMode::from_setting(saved.theme.as_deref())
                };
                self.apply_theme(next_theme);
                let _ = self
                    .queue
                    .set_max_concurrency(saved.max_concurrent_downloads);
                if let Some(dir) = saved.default_download_dir.as_ref() {
                    if !dir.trim().is_empty() {
                        self.download_dir = dir.clone();
                    }
                }
                if !saved.clipboard_watcher_enabled {
                    self.clipboard_suggestion = None;
                }
                self.settings = saved;
                self.prefetch_cache.clear();
                self.hydration_channels.clear();
                self.settings_modal.close();
                self.toasts
                    .push(ToastTone::Success, "Pengaturan disimpan", None, None);
            }
            Err(err) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Gagal menyimpan pengaturan",
                    Some(err),
                    None,
                );
            }
        }
    }

    fn reset_settings(&mut self) {
        match self.settings_store.reset() {
            Ok(defaults) => {
                let next_theme = if cfg!(target_os = "android") {
                    ThemeMode::Dark
                } else {
                    ThemeMode::from_setting(defaults.theme.as_deref())
                };
                self.apply_theme(next_theme);
                let _ = self
                    .queue
                    .set_max_concurrency(defaults.max_concurrent_downloads);
                self.download_dir = default_os_download_dir().to_string_lossy().into_owned();
                self.settings = defaults.clone();
                self.prefetch_cache.clear();
                self.hydration_channels.clear();
                self.settings_modal.open_with(&defaults, false);
                self.toasts.push(
                    ToastTone::Info,
                    "Pengaturan dikembalikan ke bawaan",
                    None,
                    None,
                );
            }
            Err(err) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Gagal mereset pengaturan",
                    Some(err),
                    None,
                );
            }
        }
    }

    fn pick_download_folder_async(&self) {
        #[cfg(target_os = "android")]
        {
            let _ = self;
        }
        #[cfg(not(target_os = "android"))]
        {
            let current = self.download_dir.clone();
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();

            self.runtime.spawn_blocking(move || {
                let mut dialog = rfd::FileDialog::new().set_title("Pilih Folder Tujuan Unduhan");
                if !current.trim().is_empty() {
                    let p = PathBuf::from(&current);
                    if p.is_dir() {
                        dialog = dialog.set_directory(p);
                    }
                }
                if let Some(selected) = dialog.pick_folder() {
                    let _ = tx.send(AppEvent::DownloadDirPicked(selected));
                    ctx.request_repaint();
                }
            });
        }
    }

    fn pick_cookies_file_async(&self) {
        #[cfg(target_os = "android")]
        {
            let _ = self;
        }
        #[cfg(not(target_os = "android"))]
        {
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();

            self.runtime.spawn_blocking(move || {
                let dialog = rfd::FileDialog::new()
                    .set_title("Pilih Berkas Netscape cookies.txt")
                    .add_filter("Cookies Text", &["txt"]);
                if let Some(selected) = dialog.pick_file() {
                    let _ = tx.send(AppEvent::CookiesFilePicked(selected));
                    ctx.request_repaint();
                }
            });
        }
    }

    fn read_clipboard_text(&self) -> Option<String> {
        #[cfg(target_os = "android")]
        {
            crate::core::android_bridge::android_clipboard_get()
        }
        #[cfg(not(target_os = "android"))]
        {
            arboard::Clipboard::new().ok()?.get_text().ok()
        }
    }

    fn copy_to_clipboard(&mut self, text: &str) -> bool {
        #[cfg(target_os = "android")]
        let res = crate::core::android_bridge::android_clipboard_set(text);
        #[cfg(not(target_os = "android"))]
        let res = arboard::Clipboard::new()
            .and_then(|mut cb| cb.set_text(text.to_string()))
            .map_err(|e| e.to_string());

        match res {
            Ok(()) => true,
            Err(err) => {
                self.toasts.push(
                    ToastTone::Error,
                    "Gagal menyalin ke clipboard",
                    Some(err),
                    None,
                );
                false
            }
        }
    }

    fn poll_clipboard_if_enabled(&mut self) {
        if !self.settings.clipboard_watcher_enabled {
            return;
        }
        // Jangan pernah membaca clipboard saat modal/Bottom Sheet terbuka agar tidak mengganggu
        // (dan mencegah notifikasi privasi sistem Android muncul di atas pilihan kualitas).
        let any_modal_open = self.download_options.open
            || self.history_modal.open
            || self.batch_modal.open
            || self.platforms_open
            || self.settings_modal.open
            || self.dependency_guide.open;
        if any_modal_open {
            return;
        }
        let focused = self.ctx.input(|i| i.focused);
        if !focused {
            return;
        }
        if self.last_clipboard_poll.elapsed() < Duration::from_millis(1200) {
            return;
        }
        self.last_clipboard_poll = Instant::now();

        // Pada Android 12+, cek dulu timestamp deskripsi clipboard (tidak memicu popup sistem)
        // sehingga `getPrimaryClip()` hanya dipanggil 1 kali saat pengguna benar-benar menyalin teks baru.
        #[cfg(target_os = "android")]
        {
            let Some(ts) = crate::core::android_bridge::android_clipboard_timestamp() else {
                return;
            };
            if self.last_android_clip_ts == Some(ts) {
                return;
            }
            self.last_android_clip_ts = Some(ts);
        }

        let Some(text) = self.read_clipboard_text() else {
            return;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.contains('\n') {
            return;
        }

        if let Ok(parsed) = detect_platform_url(trimmed) {
            let same_as_input =
                self.url_text.trim() == parsed.normalized_url || self.url_text.trim() == trimmed;
            let same_as_dismissed = self
                .clipboard_dismissed_url
                .as_deref()
                .is_some_and(|d| d == parsed.normalized_url);

            if !same_as_input && !same_as_dismissed {
                if parsed.kind_hint != MediaKind::Playlist {
                    self.maybe_schedule_prefetch(&parsed.normalized_url);
                }
                self.clipboard_suggestion = Some(parsed);
            }
        }
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                AppEvent::DependenciesChecked { health, ytdlp } => {
                    let missing_to_install = if !health.all_ready
                        && !self.auto_install_attempted
                        && !self.is_auto_installing_deps
                    {
                        Some(health.missing.clone())
                    } else {
                        None
                    };
                    self.dependencies = Some(health);
                    self.yt_dlp_status = Some(ytdlp);
                    if let Some(missing) = missing_to_install {
                        self.auto_install_attempted = true;
                        self.spawn_auto_install_dependencies(missing);
                    }
                }
                AppEvent::AutoInstallProgress(progress) => {
                    self.auto_install_status = Some(progress);
                }
                AppEvent::AutoInstallFinished(summary) => {
                    self.is_auto_installing_deps = false;
                    self.auto_install_status = None;
                    if summary.all_ready {
                        self.toasts.push(
                            ToastTone::Success,
                            "Komponen siap dipakai",
                            Some(
                                "yt-dlp & FFmpeg berhasil dipasang otomatis di komputer Anda."
                                    .to_string(),
                            ),
                            None,
                        );
                    } else if !summary.failed_items.is_empty() {
                        let detail = summary
                            .failed_items
                            .iter()
                            .map(|(k, v)| format!("{k}: {v}"))
                            .collect::<Vec<_>>()
                            .join(" · ");
                        self.toasts.push(
                            ToastTone::Warning,
                            "Pemasangan otomatis belum tuntas",
                            Some(detail),
                            None,
                        );
                    }
                    self.spawn_dependency_check();
                }
                AppEvent::YtDlpUpdateFinished(res) => {
                    self.is_updating_ytdlp = false;
                    self.toasts.push(
                        if res.ok {
                            ToastTone::Success
                        } else {
                            ToastTone::Warning
                        },
                        if res.ok {
                            "Pembaruan yt-dlp"
                        } else {
                            "Catatan pembaruan yt-dlp"
                        },
                        Some(res.message),
                        None,
                    );
                    self.spawn_dependency_check();
                }
                AppEvent::MediaPrefetched {
                    normalized_url,
                    response,
                } => {
                    self.prefetch_in_flight.remove(&normalized_url);
                    if response.ok {
                        // Hangatkan cache thumbnail di GPU + 4 soket CDN sejak dini!
                        if let Some(media) = response.media.as_ref() {
                            if let Some(thumb) = media.thumbnail_url.as_deref() {
                                let _ = self.thumbnails.get_or_request(
                                    thumb,
                                    self.settings.proxy_url.as_deref(),
                                    self.runtime.handle(),
                                    &self.ctx,
                                );
                            }
                            self.prewarm_media_cdn(media);
                            self.start_background_hydration_if_needed(&normalized_url, media);
                        }
                        self.insert_cached_media(normalized_url.clone(), response.clone());
                    }

                    if self.pending_inspect_url.as_deref() == Some(normalized_url.as_str()) {
                        self.pending_inspect_url = None;
                        self.is_inspecting = false;
                        self.open_media_response(response);
                    }
                }
                AppEvent::StreamUrlsHydrated {
                    normalized_url,
                    formats,
                } => {
                    self.prewarm_formats_cdn(&formats);
                    if let Some((_, resp)) = self.prefetch_cache.get_mut(&normalized_url) {
                        if let Some(media) = resp.media.as_mut() {
                            media.formats = formats.clone();
                        }
                    }
                    self.download_options
                        .hydrate_formats(&normalized_url, &formats);
                }
                AppEvent::PlaylistPrefetched {
                    normalized_url,
                    response,
                } => {
                    self.playlist_prefetch_in_flight.remove(&normalized_url);
                    if response.ok {
                        if let Some(pl) = response.playlist.as_ref() {
                            if let Some(thumb) =
                                pl.entries.iter().find_map(|e| e.thumbnail_url.as_deref())
                            {
                                let _ = self.thumbnails.get_or_request(
                                    thumb,
                                    self.settings.proxy_url.as_deref(),
                                    self.runtime.handle(),
                                    &self.ctx,
                                );
                            }
                        }
                        self.insert_cached_playlist(normalized_url.clone(), response.clone());
                    }

                    if self.pending_playlist_url.as_deref() == Some(normalized_url.as_str()) {
                        self.pending_playlist_url = None;
                        self.is_inspecting = false;
                        if response.ok {
                            if let Some(playlist) = response.playlist {
                                self.download_options.open_playlist(
                                    playlist,
                                    response.parsed_url,
                                    self.settings.max_concurrent_downloads,
                                );
                            }
                        } else {
                            self.url_error =
                                Some(response.error.map(|e| e.message).unwrap_or_else(|| {
                                    "Gagal memeriksa playlist YouTube.".to_string()
                                }));
                        }
                    }
                }
                AppEvent::PlaylistInspected {
                    response,
                    from_modal,
                } => {
                    self.is_inspecting = false;
                    self.download_options.is_loading_playlist = false;
                    if response.ok {
                        if let Some(playlist) = response.playlist {
                            self.download_options.open_playlist(
                                playlist,
                                response.parsed_url,
                                self.settings.max_concurrent_downloads,
                            );
                        }
                    } else {
                        let msg = response
                            .error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "Gagal memeriksa playlist YouTube.".to_string());
                        if from_modal {
                            self.toasts.push(
                                ToastTone::Error,
                                "Gagal memuat playlist",
                                Some(msg),
                                None,
                            );
                        } else {
                            self.url_error = Some(msg);
                        }
                    }
                }
                AppEvent::DownloadProgress(progress) => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == progress.task_id) {
                        task.progress = Some(progress);
                    }
                }
                AppEvent::DownloadStatus(ev) => {
                    if let Some(pp) = ev.postprocessor.clone() {
                        self.postprocessors.insert(ev.task_id.clone(), pp);
                    }

                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == ev.task_id) {
                        task.status = ev.status;
                        if let Some(path) = ev.output_path.clone() {
                            task.output_path = Some(path);
                        }
                        match ev.status {
                            DownloadStatus::Failed => {
                                if ev.error_message.is_some() {
                                    task.error_message = ev.error_message.clone();
                                }
                            }
                            DownloadStatus::Completed => {
                                task.error_message = None;
                                if let Some(p) = task.progress.as_mut() {
                                    p.percent = 100.0;
                                    p.speed_bytes_per_sec = None;
                                    p.eta_seconds = Some(0);
                                }
                                // Kembalikan kotak input tautan ke kondisi awal yang bersih setelah selesai mengunduh
                                let completed_url = task.request.url.clone();
                                let completed_norm = detect_platform_url(&completed_url)
                                    .map(|p| p.normalized_url)
                                    .unwrap_or_else(|_| completed_url.clone());
                                let input_norm = detect_platform_url(self.url_text.trim())
                                    .map(|p| p.normalized_url)
                                    .ok();
                                if self.url_text.trim() == completed_url
                                    || input_norm.as_deref() == Some(completed_norm.as_str())
                                {
                                    self.url_text.clear();
                                    self.url_error = None;
                                    self.prefetch_debounce_candidate = None;
                                }
                                self.prefetch_cache.remove(&completed_norm);
                                self.hydration_channels.remove(&completed_norm);
                                self.clipboard_dismissed_url = Some(completed_norm);
                                self.clipboard_suggestion = None;
                            }
                            DownloadStatus::Cancelled => {
                                task.error_message = None;
                            }
                            _ => {}
                        }
                    }

                    if is_terminal_status(ev.status) && !self.has_active_work() {
                        self.memory_trim_requested = true;
                    }

                    if matches!(
                        ev.status,
                        DownloadStatus::Queued
                            | DownloadStatus::Inspecting
                            | DownloadStatus::Downloading
                    ) {
                        self.last_notified_status.remove(&ev.task_id);
                    } else if is_terminal_status(ev.status)
                        && self.last_notified_status.get(&ev.task_id) != Some(&ev.status)
                    {
                        self.last_notified_status
                            .insert(ev.task_id.clone(), ev.status);
                        if ev.status == DownloadStatus::Completed {
                            let file_name = ev
                                .output_path
                                .as_deref()
                                .and_then(|p| std::path::Path::new(p).file_name())
                                .and_then(|n| n.to_str())
                                .unwrap_or("Tersimpan di folder tujuan")
                                .to_string();
                            let action = Some((
                                "Tampilkan di folder".to_string(),
                                ToastActionKind::RevealPath {
                                    path: ev.output_path.clone(),
                                    fallback_dir: self.download_dir.clone(),
                                },
                            ));
                            self.toasts.push(
                                ToastTone::Success,
                                "Unduhan selesai",
                                Some(file_name),
                                action,
                            );
                        } else if ev.status == DownloadStatus::Failed {
                            self.toasts.push(
                                ToastTone::Error,
                                "Unduhan gagal",
                                Some(
                                    ev.error_message.unwrap_or_else(|| {
                                        "Media tidak dapat diunduh.".to_string()
                                    }),
                                ),
                                None,
                            );
                        }
                    }
                }
                AppEvent::QueueUpdated(snapshot) => {
                    self.tasks = snapshot.tasks;
                }
                AppEvent::DownloadDirPicked(path) => {
                    let path_str = path.to_string_lossy().into_owned();
                    let validation = validate_download_dir(&path_str);
                    if !validation.valid {
                        self.toasts.push(
                            ToastTone::Error,
                            "Folder tidak valid",
                            validation.message,
                            None,
                        );
                    } else {
                        let resolved = validation.normalized_path.unwrap_or(path_str);
                        self.download_dir = resolved.clone();
                        let mut updated = self.settings.clone();
                        updated.default_download_dir = Some(resolved);
                        if let Ok(saved) = self.settings_store.update(updated.clone()) {
                            self.settings = saved;
                        } else {
                            self.settings = updated;
                        }
                        self.toasts.push(
                            ToastTone::Success,
                            "Folder unduhan diperbarui",
                            Some(self.download_dir.clone()),
                            None,
                        );
                    }
                }
                AppEvent::CookiesFilePicked(path) => {
                    self.settings_modal.cookies_file_input = path.to_string_lossy().into_owned();
                }
            }
        }
    }

    fn handle_global_shortcuts(&mut self) {
        let any_modal_open = self.download_options.open
            || self.history_modal.open
            || self.batch_modal.open
            || self.platforms_open
            || self.settings_modal.open
            || self.dependency_guide.open;

        if any_modal_open {
            return;
        }

        let (focus_url, open_hist, open_batch, open_settings, open_platforms) =
            self.ctx.input(|i| {
                let cmd = i.modifiers.matches_logically(Modifiers::COMMAND);
                (
                    cmd && (i.key_pressed(Key::L) || i.key_pressed(Key::K)),
                    cmd && i.key_pressed(Key::H),
                    cmd && i.key_pressed(Key::B),
                    cmd && i.key_pressed(Key::Comma),
                    i.key_pressed(Key::F1),
                )
            });

        if focus_url {
            self.focus_url_requested = true;
        } else if open_hist {
            self.history_modal.open();
        } else if open_batch {
            self.batch_modal.open_with_text(String::new());
        } else if open_settings {
            self.settings_modal.open_with(&self.settings, false);
        } else if open_platforms {
            self.platforms_open = true;
        }
    }

    /// Memicu penutupan bersih seluruh antrean unduhan, child process `yt-dlp`/`ffmpeg`,
    /// dan prefetch latar belakang segera saat pengguna menekan tombol tutup (`×`).
    fn begin_clean_shutdown(&mut self) {
        if self.is_shutting_down {
            return;
        }
        self.is_shutting_down = true;
        self.is_inspecting = false;
        self.pending_inspect_url = None;
        self.pending_playlist_url = None;
        self.prefetch_debounce_candidate = None;
        let _ = self.queue.cancel_all_active();
    }
}

impl Drop for SimpanApp {
    fn drop(&mut self) {
        self.begin_clean_shutdown();
        self.runtime.shutdown_gracefully(Duration::from_millis(250));
    }
}

impl SimpanApp {
    /// Menyetel padding area aman layar ponsel (status bar / notch / bilah navigasi Android).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn set_safe_area_insets(&mut self, top: f32, bottom: f32, left: f32, right: f32) {
        self.safe_insets = [top.max(0.0), bottom.max(0.0), left.max(0.0), right.max(0.0)];
    }

    /// Menutup satu lapisan menu atau Bottom Sheet aktif teratas saat tombol Back Android ditekan.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn dismiss_active_android_overlay(&mut self) -> bool {
        #[cfg(target_os = "android")]
        if self.android_ui_state.dismiss_top_menu() {
            return true;
        }
        if self.dependency_guide.open {
            self.dependency_guide.open = false;
            return true;
        }
        if self.download_options.open {
            self.download_options.close();
            return true;
        }
        if self.settings_modal.open {
            self.settings_modal.close();
            return true;
        }
        if self.batch_modal.open {
            self.batch_modal.close();
            return true;
        }
        if self.platforms_open {
            self.platforms_open = false;
            return true;
        }
        if self.history_modal.open {
            self.history_modal.close();
            return true;
        }
        false
    }

    /// Menangani tautan eksternal yang dikirim lewat **Share → Simpan** di Android.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn handle_external_shared_url(&mut self, raw_url: String) {
        let trimmed = raw_url.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.url_text = trimmed.clone();
        self.url_error = None;
        self.inspect_url_and_open_options(trimmed);
    }

    /// Menunjukkan apakah masih ada unduhan/inspeksi/pemasangan aktif yang sedang berjalan.
    pub fn has_active_work(&self) -> bool {
        self.is_inspecting
            || self.is_updating_ytdlp
            || self.is_auto_installing_deps
            || self.tasks.iter().any(|t| !is_terminal_status(t.status))
    }

    /// Mengambil & mereset penanda permintaan pemangkasan memori pasca-unduhan/bersih-daftar.
    pub fn take_memory_trim_request(&mut self) -> bool {
        std::mem::take(&mut self.memory_trim_requested)
    }

    /// Melepas seluruh cache sementara & pool koneksi TLS menganggur saat tidak ada unduhan aktif.
    /// Mengembalikan `true` jika ada tekstur thumbnail yang dibuang sehingga renderer perlu 1 frame flush.
    pub fn compact_idle_caches(&mut self) -> bool {
        if self.has_active_work() {
            return false;
        }
        #[cfg(target_os = "android")]
        self.android_ui_state.trim_idle_buffers();
        release_idle_download_pools();
        release_idle_youtube_pools();
        release_idle_social_pools();
        self.hydration_channels.clear();
        self.hydration_channels.shrink_to_fit();
        self.postprocessors.clear();
        self.postprocessors.shrink_to_fit();
        self.prefetch_cache
            .retain(|_, (ts, _)| ts.elapsed() < PREFETCH_CACHE_TTL);
        if self.prefetch_cache.is_empty() {
            self.prefetch_cache.shrink_to_fit();
        }
        self.playlist_prefetch_cache
            .retain(|_, (ts, _)| ts.elapsed() < PREFETCH_CACHE_TTL);
        if self.playlist_prefetch_cache.is_empty() {
            self.playlist_prefetch_cache.shrink_to_fit();
        }
        if self.tasks.is_empty() && !self.download_options.open && !self.history_modal.open {
            self.thumbnails.retain_urls(&HashSet::new())
        } else {
            let mut keep = HashSet::new();
            for task in &self.tasks {
                if let Some(url) = task.thumbnail_url.as_deref() {
                    keep.insert(url.trim().to_string());
                }
            }
            if let Some(m) = self.download_options.media.as_ref() {
                if let Some(url) = m.thumbnail_url.as_deref() {
                    keep.insert(url.trim().to_string());
                }
            }
            self.thumbnails.retain_urls(&keep)
        }
    }

    pub fn is_dark_theme(&self) -> bool {
        self.theme_mode == ThemeMode::Dark
    }

    pub fn bg_canvas_rgb(&self) -> [u8; 3] {
        #[cfg(target_os = "android")]
        {
            crate::ui::android_ui::android_canvas_rgb(self.theme_mode)
        }
        #[cfg(not(target_os = "android"))]
        {
            let c = self.palette.bg_canvas;
            [c.r(), c.g(), c.b()]
        }
    }

    pub fn shutdown(&mut self) {
        self.begin_clean_shutdown();
        self.runtime.shutdown_gracefully(Duration::from_millis(250));
    }

    pub fn render_ui(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            self.begin_clean_shutdown();
            return;
        }
        if self.is_shutting_down {
            return;
        }
        self.drain_events();
        self.thumbnails.poll(ctx);
        self.poll_clipboard_if_enabled();

        if let Some((candidate_url, is_playlist, since)) = self.prefetch_debounce_candidate.clone()
        {
            if since.elapsed() >= PREFETCH_DEBOUNCE {
                self.prefetch_debounce_candidate = None;
                if is_playlist {
                    self.maybe_schedule_playlist_prefetch(&candidate_url);
                } else {
                    self.maybe_schedule_prefetch(&candidate_url);
                }
            } else {
                ctx.request_repaint_after(PREFETCH_DEBOUNCE.saturating_sub(since.elapsed()));
            }
        }

        self.handle_global_shortcuts();

        let palette = self.palette;

        let finished_count = self
            .tasks
            .iter()
            .filter(|t| is_terminal_status(t.status))
            .count();
        let missing_deps = self
            .dependencies
            .as_ref()
            .map(|d| d.missing.clone())
            .unwrap_or_default();
        #[cfg(not(target_os = "android"))]
        let has_attention =
            !missing_deps.is_empty() || self.yt_dlp_status.as_ref().is_some_and(|s| s.is_outdated);

        // 1-3. Render antarmuka utama (Android memakai stage khusus bergaya `See`, Desktop 100% tetap)
        #[allow(unused_mut)]
        let mut toolbar_action = ToolbarAction::None;
        #[allow(unused_mut)]
        let mut pill_action = StatusPillAction::None;
        #[allow(unused_mut)]
        let mut save_bar_action = SaveBarAction::None;
        #[allow(unused_mut)]
        let mut row_action = DownloadRowAction::None;

        #[cfg(target_os = "android")]
        {
            let prev_url = self.url_text.clone();
            let pre_live_detected = {
                let trimmed = self.url_text.trim();
                if trimmed.is_empty() || has_multiple_url_lines(trimmed) {
                    None
                } else {
                    detect_platform_url(trimmed).ok()
                }
            };
            let (prefetch_state, playlist_preview_count) = if let Some(ref parsed) =
                pre_live_detected
            {
                if parsed.platform == Platform::YouTube && parsed.kind_hint == MediaKind::Playlist {
                    if let Some((ts, resp)) =
                        self.playlist_prefetch_cache.get(&parsed.normalized_url)
                    {
                        if ts.elapsed() < PREFETCH_CACHE_TTL && resp.ok {
                            (
                                PrefetchBadgeState::Ready,
                                resp.playlist.as_ref().map(|p| p.available_count),
                            )
                        } else {
                            (PrefetchBadgeState::Idle, None)
                        }
                    } else if self
                        .playlist_prefetch_in_flight
                        .contains(&parsed.normalized_url)
                    {
                        (PrefetchBadgeState::Loading, None)
                    } else {
                        (PrefetchBadgeState::Idle, None)
                    }
                } else if self
                    .prefetch_cache
                    .get(&parsed.normalized_url)
                    .is_some_and(|(ts, _)| ts.elapsed() < PREFETCH_CACHE_TTL)
                {
                    (PrefetchBadgeState::Ready, None)
                } else if self.prefetch_in_flight.contains(&parsed.normalized_url) {
                    (PrefetchBadgeState::Loading, None)
                } else {
                    (PrefetchBadgeState::Idle, None)
                }
            } else {
                (PrefetchBadgeState::Idle, None)
            };

            let modal_blocking_orbit = self.download_options.open
                || self.history_modal.open
                || self.batch_modal.open
                || self.platforms_open
                || self.settings_modal.open
                || self.dependency_guide.open;

            let stage_out = crate::ui::android_ui::show_android_stage(
                ctx,
                &mut self.android_ui_state,
                crate::ui::android_ui::AndroidStageProps {
                    palette: &palette,
                    theme_mode: self.theme_mode,
                    safe_insets: self.safe_insets,
                    url_text: &mut self.url_text,
                    url_error: self.url_error.as_deref(),
                    is_inspecting: self.is_inspecting,
                    finished_count,
                    history_open: self.history_modal.open,
                    modal_blocking_orbit,
                    live_detected: pre_live_detected.as_ref(),
                    prefetch_state,
                    playlist_preview_count,
                    tasks: &self.tasks,
                    postprocessors: &self.postprocessors,
                    thumbnails: &mut self.thumbnails,
                    proxy_url: self.settings.proxy_url.as_deref(),
                    runtime: self.runtime.handle(),
                },
            );
            toolbar_action = stage_out.toolbar_action;
            row_action = stage_out.row_action;
            save_bar_action = stage_out.save_bar_action;

            if self.url_text != prev_url {
                if self.url_error.is_some() {
                    self.url_error = None;
                }
                let live_detected = {
                    let trimmed = self.url_text.trim();
                    if trimmed.is_empty() || has_multiple_url_lines(trimmed) {
                        None
                    } else {
                        detect_platform_url(trimmed).ok()
                    }
                };
                if let Some(ref parsed) = live_detected {
                    let is_yt_playlist = parsed.platform == Platform::YouTube
                        && parsed.kind_hint == MediaKind::Playlist;
                    let is_paste = self.url_text.len().saturating_sub(prev_url.len()) >= 12;
                    if is_paste {
                        self.prefetch_debounce_candidate = None;
                        if is_yt_playlist {
                            self.maybe_schedule_playlist_prefetch(&parsed.normalized_url);
                        } else if parsed.kind_hint != MediaKind::Playlist {
                            self.maybe_schedule_prefetch(&parsed.normalized_url);
                        }
                    } else if is_yt_playlist || parsed.kind_hint != MediaKind::Playlist {
                        self.prefetch_debounce_candidate = Some((
                            parsed.normalized_url.clone(),
                            is_yt_playlist,
                            Instant::now(),
                        ));
                        ctx.request_repaint_after(PREFETCH_DEBOUNCE);
                    } else {
                        self.prefetch_debounce_candidate = None;
                    }
                } else {
                    self.prefetch_debounce_candidate = None;
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        {
            let [safe_top, safe_bottom, safe_left, safe_right] = self.safe_insets;
            let pad_h = if ctx.content_rect().width() < 540.0 {
                10
            } else {
                16
            };
            let pad_left = pad_h + safe_left.round() as i8;
            let pad_right = pad_h + safe_right.round() as i8;
            let pad_top = 16_i8.saturating_add(safe_top.round().min(96.0) as i8);
            let pad_bottom = 14_i8.saturating_add(safe_bottom.round().min(96.0) as i8);

            egui::TopBottomPanel::top("simpan_top_panel")
                .frame(Frame::NONE.fill(palette.bg_canvas).inner_margin(Margin {
                    left: pad_left,
                    right: pad_right,
                    top: pad_top,
                    bottom: 6,
                }))
                .show_separator_line(false)
                .show(ctx, |ui| {
                    // Jarak vertikal toolbar -> pil status tepat 8 px (MainPage.xbf Margin.Bottom=8)
                    ui.spacing_mut().item_spacing.y = 7.0;
                    let prev_url = self.url_text.clone();
                    toolbar_action = show_toolbar(
                        ui,
                        &palette,
                        ToolbarProps {
                            url_text: &mut self.url_text,
                            url_error: self.url_error.as_deref(),
                            is_inspecting: self.is_inspecting,
                            is_updating_ytdlp: self.is_updating_ytdlp,
                            finished_count,
                            history_open: self.history_modal.open,
                            has_attention_badge: has_attention,
                            focus_url_requested: &mut self.focus_url_requested,
                            history_button_rect: &mut self.history_button_rect,
                            toolbar_rect: &mut self.toolbar_rect,
                        },
                    );
                    if self.url_text != prev_url && self.url_error.is_some() {
                        self.url_error = None;
                    }

                    let live_detected = {
                        let trimmed = self.url_text.trim();
                        if trimmed.is_empty() || has_multiple_url_lines(trimmed) {
                            None
                        } else {
                            detect_platform_url(trimmed).ok()
                        }
                    };

                    // Picu speculative background prefetch otomatis begitu tautan valid ditempel/diketik
                    // (mendukung video tunggal maupun playlist /show/VL... & /playlist?list=...)!
                    if self.url_text != prev_url {
                        if let Some(ref parsed) = live_detected {
                            let is_yt_playlist = parsed.platform == Platform::YouTube
                                && parsed.kind_hint == MediaKind::Playlist;
                            let is_paste = self.url_text.len().saturating_sub(prev_url.len()) >= 12;
                            if is_paste {
                                self.prefetch_debounce_candidate = None;
                                if is_yt_playlist {
                                    self.maybe_schedule_playlist_prefetch(&parsed.normalized_url);
                                } else if parsed.kind_hint != MediaKind::Playlist {
                                    self.maybe_schedule_prefetch(&parsed.normalized_url);
                                }
                            } else if is_yt_playlist || parsed.kind_hint != MediaKind::Playlist {
                                self.prefetch_debounce_candidate = Some((
                                    parsed.normalized_url.clone(),
                                    is_yt_playlist,
                                    Instant::now(),
                                ));
                                ctx.request_repaint_after(PREFETCH_DEBOUNCE);
                            } else {
                                self.prefetch_debounce_candidate = None;
                            }
                        } else {
                            self.prefetch_debounce_candidate = None;
                        }
                    }

                    let (prefetch_state, playlist_preview_count) =
                        if let Some(ref parsed) = live_detected {
                            if parsed.platform == Platform::YouTube
                                && parsed.kind_hint == MediaKind::Playlist
                            {
                                if let Some((ts, resp)) =
                                    self.playlist_prefetch_cache.get(&parsed.normalized_url)
                                {
                                    if ts.elapsed() < PREFETCH_CACHE_TTL && resp.ok {
                                        (
                                            PrefetchBadgeState::Ready,
                                            resp.playlist.as_ref().map(|p| p.available_count),
                                        )
                                    } else {
                                        (PrefetchBadgeState::Idle, None)
                                    }
                                } else if self
                                    .playlist_prefetch_in_flight
                                    .contains(&parsed.normalized_url)
                                {
                                    (PrefetchBadgeState::Loading, None)
                                } else {
                                    (PrefetchBadgeState::Idle, None)
                                }
                            } else if self
                                .prefetch_cache
                                .get(&parsed.normalized_url)
                                .is_some_and(|(ts, _)| ts.elapsed() < PREFETCH_CACHE_TTL)
                            {
                                (PrefetchBadgeState::Ready, None)
                            } else if self.prefetch_in_flight.contains(&parsed.normalized_url) {
                                (PrefetchBadgeState::Loading, None)
                            } else {
                                (PrefetchBadgeState::Idle, None)
                            }
                        } else {
                            (PrefetchBadgeState::Idle, None)
                        };

                    pill_action = show_status_pills(
                        ui,
                        &palette,
                        StatusPillsProps {
                            live_detected: live_detected.as_ref(),
                            prefetch_state,
                            playlist_preview_count,
                            rate_limit: self.settings.download_rate_limit.as_deref(),
                            missing_deps: &missing_deps,
                            auto_install_status: self.auto_install_status.as_ref(),
                            yt_dlp_status: self.yt_dlp_status.as_ref(),
                            is_updating_ytdlp: self.is_updating_ytdlp,
                            clipboard_suggestion: self.clipboard_suggestion.as_ref(),
                        },
                    );
                });

            // 2. Panel bawah: Bilah "Simpan ke"
            egui::TopBottomPanel::bottom("simpan_bottom_panel")
                .frame(Frame::NONE.fill(palette.bg_canvas).inner_margin(Margin {
                    left: pad_left,
                    right: pad_right,
                    top: 6,
                    bottom: pad_bottom,
                }))
                .show_separator_line(false)
                .show(ctx, |ui| {
                    save_bar_action = show_save_bar(ui, &palette, &self.download_dir);
                });

            // 3. Panel tengah: Empty State atau Daftar Kartu Unduhan
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(palette.bg_canvas).inner_margin(Margin {
                    left: pad_left,
                    right: pad_right,
                    top: 4,
                    bottom: 4,
                }))
                .show(ctx, |ui| {
                    row_action = show_download_stage(
                        ui,
                        &palette,
                        &self.tasks,
                        &self.postprocessors,
                        &mut self.thumbnails,
                        self.settings.proxy_url.as_deref(),
                        self.runtime.handle(),
                    );
                });
        }

        // Proses aksi Toolbar
        match toolbar_action {
            ToolbarAction::None => {}
            ToolbarAction::InspectUrl => {
                let url = self.url_text.clone();
                self.inspect_url_and_open_options(url);
            }
            ToolbarAction::PasteClipboard => {
                #[cfg(target_os = "android")]
                {
                    self.last_android_clip_ts =
                        crate::core::android_bridge::android_clipboard_timestamp();
                }
                if let Some(clip) = self.read_clipboard_text() {
                    let trimmed = clip.trim().to_string();
                    if trimmed.is_empty() {
                        self.toasts.push(
                            ToastTone::Info,
                            "Clipboard kosong",
                            Some(
                                "Salin tautan video terlebih dahulu lalu ketuk Tempel.".to_string(),
                            ),
                            None,
                        );
                    } else if has_multiple_url_lines(&trimmed) {
                        self.batch_modal.open_with_text(trimmed);
                    } else {
                        let extracted =
                            crate::core::android_bridge::extract_first_http_url(&trimmed)
                                .unwrap_or(trimmed);
                        self.url_text = extracted.clone();
                        self.url_error = None;
                        self.inspect_url_and_open_options(extracted);
                    }
                } else {
                    self.toasts.push(
                        ToastTone::Info,
                        "Clipboard kosong",
                        Some("Salin tautan video terlebih dahulu lalu ketuk Tempel.".to_string()),
                        None,
                    );
                }
            }
            ToolbarAction::OpenBatchWithText(text) => {
                self.batch_modal.open_with_text(text);
            }
            ToolbarAction::ClearUrl => {
                self.url_text.clear();
                self.url_error = None;
                self.focus_url_requested = true;
            }
            ToolbarAction::ToggleHistory => {
                if self.history_modal.open {
                    self.history_modal.close();
                } else {
                    self.history_modal.open();
                }
            }
            ToolbarAction::ClearFinished => {
                let (removed, _) = self.queue.clear_finished_tasks(self.make_queue_sink());
                if removed > 0 {
                    self.memory_trim_requested = true;
                    self.toasts.push(
                        ToastTone::Info,
                        "Daftar dibersihkan",
                        Some(format!("{removed} tugas selesai dihapus dari tampilan.")),
                        None,
                    );
                }
            }
            ToolbarAction::OpenBatch => {
                self.batch_modal.open_with_text(String::new());
            }
            ToolbarAction::OpenSettings { expand_advanced } => {
                self.settings_modal
                    .open_with(&self.settings, expand_advanced);
            }
            ToolbarAction::UpdateYtDlp => {
                self.spawn_ytdlp_update();
            }
            ToolbarAction::DismissError => {
                self.url_error = None;
            }
        }

        // Proses aksi Pil Status
        match pill_action {
            StatusPillAction::None => {}
            StatusPillAction::OpenPlatforms => self.platforms_open = true,
            StatusPillAction::RemoveSpeedLimit => {
                let mut next = self.settings.clone();
                next.download_rate_limit = None;
                self.save_settings(next);
            }
            StatusPillAction::OpenInstallGuide => self.dependency_guide.open(),
            StatusPillAction::AutoInstallDeps => {
                if !missing_deps.is_empty() {
                    self.spawn_auto_install_dependencies(missing_deps.clone());
                }
            }
            StatusPillAction::UpdateYtDlp => self.spawn_ytdlp_update(),
            StatusPillAction::AcceptClipboard(url) => {
                self.clipboard_dismissed_url = Some(url.clone());
                self.clipboard_suggestion = None;
                self.url_text = url.clone();
                self.inspect_url_and_open_options(url);
            }
            StatusPillAction::DismissClipboard => {
                if let Some(clip) = self.clipboard_suggestion.take() {
                    self.clipboard_dismissed_url = Some(clip.normalized_url);
                }
            }
        }

        // Proses aksi Baris Unduhan
        match row_action {
            DownloadRowAction::None => {}
            DownloadRowAction::Cancel(task_id) => {
                if let Err(err) = self.queue.cancel_task(&task_id, self.make_queue_sink()) {
                    self.toasts.push(
                        ToastTone::Error,
                        "Gagal membatalkan",
                        Some(err.user_message()),
                        None,
                    );
                }
            }
            DownloadRowAction::Retry(task_id) => {
                let _enter = self.runtime.enter();
                if let Err(err) = self.queue.retry_task(&task_id, self.make_queue_sink()) {
                    self.toasts.push(
                        ToastTone::Error,
                        "Gagal mencoba ulang",
                        Some(err.user_message()),
                        None,
                    );
                }
            }
            DownloadRowAction::ExtractAgain(url) => {
                self.inspect_url_and_open_options(url);
            }
            DownloadRowAction::Remove(task_id) => {
                match self.queue.remove_task(&task_id, self.make_queue_sink()) {
                    Ok(_) => {
                        self.memory_trim_requested = true;
                    }
                    Err(err) => {
                        self.toasts.push(
                            ToastTone::Error,
                            "Gagal menghapus",
                            Some(err.user_message()),
                            None,
                        );
                    }
                }
            }
            DownloadRowAction::OpenFile(path) => {
                if let Err(msg) = open_downloaded_file(&path) {
                    self.toasts
                        .push(ToastTone::Error, "Gagal membuka berkas", Some(msg), None);
                }
            }
            DownloadRowAction::RevealInFolder {
                output_path,
                fallback_dir,
            } => {
                if let Err(msg) = reveal_in_folder(output_path.as_deref(), Some(&fallback_dir)) {
                    self.toasts
                        .push(ToastTone::Error, "Gagal membuka folder", Some(msg), None);
                }
            }
        }

        // Proses aksi Save Bar bawah
        match save_bar_action {
            SaveBarAction::None => {}
            SaveBarAction::OpenFolder => {
                if let Err(msg) = reveal_in_folder(None, Some(&self.download_dir)) {
                    self.toasts
                        .push(ToastTone::Error, "Gagal membuka folder", Some(msg), None);
                }
            }
            SaveBarAction::ChangeFolder => {
                self.pick_download_folder_async();
            }
        }

        // 4. Render semua Modal aktif
        match show_download_options_modal(
            ctx,
            &palette,
            &mut self.download_options,
            &mut self.thumbnails,
            self.settings.proxy_url.as_deref(),
            self.runtime.handle(),
        ) {
            DownloadOptionsAction::None => {}
            DownloadOptionsAction::Close => {
                self.download_options.close();
                self.memory_trim_requested = true;
            }
            DownloadOptionsAction::WatchInBrowser(url) => {
                #[cfg(target_os = "android")]
                let open_res =
                    crate::core::android_bridge::android_open_uri(&url, None).map(|_| ());
                #[cfg(not(target_os = "android"))]
                let open_res = opener::open_browser(&url).map_err(|e| e.to_string());
                if let Err(err) = open_res {
                    self.toasts
                        .push(ToastTone::Error, "Gagal membuka browser", Some(err), None);
                }
            }
            DownloadOptionsAction::LoadFullPlaylist => self.load_playlist_from_modal(),
            DownloadOptionsAction::SelectSingle(choice) => self.enqueue_single_choice(*choice),
            DownloadOptionsAction::SelectCarousel { items, preset } => {
                self.enqueue_carousel_items(items, preset);
            }
            DownloadOptionsAction::SelectPlaylist {
                entries,
                preset,
                concurrency,
            } => {
                self.enqueue_playlist_entries(entries, preset, concurrency);
            }
        }

        if self.history_modal.open {
            let query_result = self.history_store.query(None);
            match show_history_modal(
                ctx,
                &palette,
                &mut self.history_modal,
                &query_result,
                self.toolbar_rect,
                self.history_button_rect,
                &mut self.thumbnails,
                self.settings.proxy_url.as_deref(),
                self.runtime.handle(),
            ) {
                HistoryAction::None => {}
                HistoryAction::Close => {
                    self.history_modal.close();
                    self.memory_trim_requested = true;
                }
                HistoryAction::SelectUrl(url) => {
                    self.history_modal.close();
                    self.inspect_url_and_open_options(url);
                }
                HistoryAction::DeleteEntry(id) => {
                    let _ = self.history_store.delete(&id);
                }
                HistoryAction::ClearAll => {
                    let _ = self.history_store.clear();
                    self.toasts
                        .push(ToastTone::Info, "Riwayat dibersihkan", None, None);
                }
            }
        }

        match show_batch_modal(ctx, &palette, &mut self.batch_modal) {
            BatchAction::None => {}
            BatchAction::Close => self.batch_modal.close(),
            BatchAction::Submit { raw_text, preset } => {
                self.enqueue_batch_text(raw_text, preset);
            }
        }

        match show_platforms_modal(ctx, &palette, self.platforms_open) {
            PlatformsAction::None => {}
            PlatformsAction::Close => self.platforms_open = false,
            PlatformsAction::TryExample(url) => {
                self.platforms_open = false;
                self.url_text = url.clone();
                self.inspect_url_and_open_options(url);
            }
        }

        match show_settings_modal(
            ctx,
            &palette,
            &mut self.settings_modal,
            self.dependencies.as_ref(),
            self.yt_dlp_status.as_ref(),
            self.is_updating_ytdlp,
        ) {
            SettingsAction::None => {}
            SettingsAction::Close => self.settings_modal.close(),
            SettingsAction::Save(next) => self.save_settings(next),
            SettingsAction::ResetDefaults => self.reset_settings(),
            SettingsAction::UpdateYtDlp => self.spawn_ytdlp_update(),
            SettingsAction::OpenInstallGuide => {
                self.settings_modal.close();
                self.dependency_guide.open();
            }
            SettingsAction::PickCookiesFile => self.pick_cookies_file_async(),
            #[cfg(target_os = "android")]
            SettingsAction::OpenFolder => {
                self.settings_modal.close();
                if let Err(msg) = reveal_in_folder(None, Some(&self.download_dir)) {
                    self.toasts
                        .push(ToastTone::Error, "Gagal membuka folder", Some(msg), None);
                }
            }
            #[cfg(target_os = "android")]
            SettingsAction::OpenPlatforms => {
                self.settings_modal.close();
                self.platforms_open = true;
            }
            SettingsAction::CopyDiagnostics(draft) => {
                let report = build_diagnostics_report(
                    &draft,
                    self.dependencies.as_ref(),
                    self.yt_dlp_status.as_ref(),
                    self.theme_mode.label_id(),
                );
                if self.copy_to_clipboard(&report) {
                    self.toasts.push(
                        ToastTone::Success,
                        "Diagnostik disalin",
                        Some("Kredensial proxy otomatis disamarkan demi privasi.".to_string()),
                        None,
                    );
                }
            }
        }

        match show_dependency_guide_modal(
            ctx,
            &palette,
            &mut self.dependency_guide,
            &missing_deps,
            self.auto_install_status.as_ref(),
        ) {
            DependencyGuideAction::None => {}
            DependencyGuideAction::Close => self.dependency_guide.close(),
            DependencyGuideAction::AutoInstall => {
                if !missing_deps.is_empty() {
                    self.spawn_auto_install_dependencies(missing_deps.clone());
                }
            }
            DependencyGuideAction::CopyCommand { id, command } => {
                if self.copy_to_clipboard(command) {
                    self.dependency_guide.mark_copied(id);
                }
            }
            DependencyGuideAction::Recheck => {
                self.spawn_dependency_check();
                self.toasts
                    .push(ToastTone::Info, "Memeriksa ulang dependensi...", None, None);
            }
        }

        // 5. Render Toast melayang di lapisan paling atas
        if let Some(toast_action) = self.toasts.show(ctx, &palette) {
            match toast_action {
                ToastActionKind::RevealPath { path, fallback_dir } => {
                    if let Err(msg) = reveal_in_folder(path.as_deref(), Some(&fallback_dir)) {
                        self.toasts
                            .push(ToastTone::Error, "Gagal membuka folder", Some(msg), None);
                    }
                }
            }
        }
    }
}

#[cfg(all(not(windows), not(target_os = "android")))]
impl eframe::App for SimpanApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.render_ui(ctx);
        if self.take_memory_trim_request() && !self.has_active_work() {
            let _ = self.compact_idle_caches();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}
