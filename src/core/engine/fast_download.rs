//! Mesin unduhan paralel multi-koneksi murni Rust (`tokio` + `ureq` HTTP/1.1 Keep-Alive Range).
//!
//! Memanfaatkan langsung URL stream HTTPS bertanda tangan yang sudah diekstrak `yt-dlp`
//! saat inspeksi metadata sehingga:
//! - Tidak perlu mem-boot ulang proses `yt-dlp` (~1,3–5 detik latency awal hilang total).
//! - Mengunduh berkas besar dengan hingga 8 worker paralel berbasis antrean chunk dinamis
//!   (work-stealing) langsung ke offset berkas tanpa penggabungan ulang di disk.
//! - Untuk video DASH (`1080p`/`720p`/`480p`...), mengunduh stream Video dan Audio secara
//!   **bersamaan (simultan)** lalu menggabungkannya instan via `ffmpeg -c copy -movflags +faststart`.
//! - Bila terjadi kondisi tak terduga (URL kedaluwarsa 403/410, server tidak mendukung Range, dll.),
//!   mengembalikan `FastDownloadError::FallbackToYtDlp` agar runner otomatis beralih ke `yt-dlp`.

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::process::Command;
use tokio::sync::Notify;

use crate::core::engine::audio::AudioQuality;
use crate::core::engine::download::sanitize_filename_stem;
use crate::core::engine::runner::{
    CancelToken, DownloadEventSink, DownloadExecutionOutcome, DownloadStatusEvent,
};
use crate::core::filesystem::finalize_unique_temp_file;
use crate::core::http::build_high_throughput_agent;
use crate::core::models::{DownloadProgress, DownloadQualityPreset, DownloadStatus, FormatOption};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Ukuran buffer baca awal (32 KiB) agar byte pertama langsung memicu progress UI dalam < 20 ms.
const INITIAL_READ_BUF_BYTES: usize = 32 * 1024;

/// Ukuran buffer baca sustained (64 KiB) untuk throughput tinggi sekaligus hemat RAM pada 16 worker.
const READ_BUF_BYTES: usize = 64 * 1024;

/// Batas maksimum worker koneksi paralel per stream HTTP.
const MAX_WORKERS_PER_STREAM: usize = 16;

/// Batas maksimum worker koneksi paralel untuk stream audio saat DualStreamRemux agar tidak
/// berebut jendela TCP dengan 16 worker stream video utama.
const MAX_AUDIO_WORKERS_IN_REMUX: usize = 4;

/// Ukuran chunk sustained untuk berkas menengah (2 MiB) & berkas besar >= 64 MiB (4 MiB,
/// memangkas overhead round-trip HTTP 2× lipat sambil tetap di bawah ambang throttle CDN YouTube).
const SUSTAINED_CHUNK_BYTES: u64 = 2 * 1024 * 1024;
const LARGE_FILE_CHUNK_BYTES: u64 = 4 * 1024 * 1024;

/// Batas retry tangguh per chunk (5× dengan backoff ringan) agar satu gangguan paket Wi-Fi/ISP
/// sesaat pada 1 dari 16 worker tidak menggugurkan seluruh unduhan paralel ke `yt-dlp`.
const MAX_CHUNK_RETRIES: usize = 5;

/// Jumlah soket Keep-Alive yang dipanaskan lebih dulu ke host CDN saat modal kualitas terbuka.
const CDN_PREWARM_SOCKETS: usize = 4;

/// Penghitung global jumlah unduhan paralel Rust yang sedang aktif bersamaan agar total soket
/// lintas antrean selalu terkendali (~16–28 soket total) dan tidak memicu kongesti TCP/bufferbloat
/// ketika pengguna menjalankan 2–6 unduhan sekaligus pada jalur internet 30–100 Mbps.
static ACTIVE_FAST_DOWNLOADS: AtomicUsize = AtomicUsize::new(0);

struct ActiveDownloadGuard;

impl ActiveDownloadGuard {
    fn enter() -> (Self, usize) {
        let active = ACTIVE_FAST_DOWNLOADS.fetch_add(1, Ordering::AcqRel) + 1;
        (Self, active)
    }
}

impl Drop for ActiveDownloadGuard {
    fn drop(&mut self) {
        ACTIVE_FAST_DOWNLOADS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Menghitung batas worker optimal per stream video & audio secara adaptif mengikuti jumlah
/// unduhan yang aktif bersamaan (mencegah 80–120 soket saling bertabrakan di jalur ISP).
pub(crate) fn adaptive_worker_caps(active_downloads: usize) -> (usize, usize) {
    match active_downloads {
        0 | 1 => (MAX_WORKERS_PER_STREAM, MAX_AUDIO_WORKERS_IN_REMUX), // 16 video + 4 audio
        2 => (8, 2),                                                   // 2 × 10 = 20 soket
        3 | 4 => (6, 2),                                               // 4 × 8  = 32 soket maks
        _ => (4, 1),                                                   // 6 × 5  = 30 soket maks
    }
}

/// Pool koneksi HTTP/1.1 Keep-Alive yang dapat dilepas seketika saat semua unduhan selesai
/// agar puluhan sesi TLS Schannel tidak mengendap memakan RAM ketika aplikasi diam.
static SHARED_DOWNLOAD_AGENT: Mutex<Option<ureq::Agent>> = Mutex::new(None);

fn shared_download_agent(proxy_url: Option<&str>) -> ureq::Agent {
    match proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(proxy) => build_high_throughput_agent(Some(proxy)),
        None => {
            let mut guard = SHARED_DOWNLOAD_AGENT
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard
                .get_or_insert_with(|| build_high_throughput_agent(None))
                .clone()
        }
    }
}

/// Menutup dan melepas seluruh pool koneksi TLS unduhan yang sedang menganggur ketika tidak ada
/// unduhan aktif, sehingga RAM langsung kembali ke level minimal (~4–6 MB).
pub fn release_idle_download_pools() {
    if ACTIVE_FAST_DOWNLOADS.load(Ordering::Acquire) == 0 {
        if let Ok(mut guard) = SHARED_DOWNLOAD_AGENT.lock() {
            *guard = None;
        }
    }
}

/// Memanaskan 4 soket DNS + TCP + TLS Keep-Alive ke host CDN media (mis. `rr*.googlevideo.com`)
/// di latar belakang begitu modal kualitas terbuka, sehingga klik `SIMPAN` langsung menarik byte
/// pertama dalam ~15–30 ms tanpa jeda awal!
pub fn prewarm_cdn_connections(url: &str, headers: &[(String, String)], proxy_url: Option<&str>) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }
    let agent = shared_download_agent(proxy_url);
    let url_arc = Arc::new(trimmed.to_string());
    let headers_arc = Arc::new(headers.to_vec());

    let mut threads = Vec::with_capacity(CDN_PREWARM_SOCKETS);
    for _ in 0..CDN_PREWARM_SOCKETS {
        let a = agent.clone();
        let u = Arc::clone(&url_arc);
        let h = Arc::clone(&headers_arc);
        threads.push(std::thread::spawn(move || {
            let mut req = a
                .get(u.as_str())
                .header("Range", "bytes=0-0")
                .header("Accept-Encoding", "identity");
            for (k, v) in h.iter() {
                if !k.eq_ignore_ascii_case("range") && !k.eq_ignore_ascii_case("accept-encoding") {
                    req = req.header(k, v);
                }
            }
            if let Ok(resp) = req.call() {
                // Habiskan 1 byte respons agar soket dikembalikan bersih ke pool Keep-Alive
                let mut sink = [0u8; 16];
                let _ = resp.into_body().into_reader().read(&mut sink);
            }
        }));
    }
    for t in threads {
        let _ = t.join();
    }
}

/// Di Windows NTFS, menandai berkas `.part` sebagai *sparse* (`FSCTL_SET_SPARSE`) menghilangkan
/// jeda *synchronous zero-fill* kernel saat worker paralel menulis chunk acak di offset puluhan/ratusan MB.
#[cfg(windows)]
fn mark_file_sparse(file: &File) {
    use std::os::windows::io::AsRawHandle;

    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;

    #[link(name = "kernel32")]
    extern "system" {
        fn DeviceIoControl(
            h_device: *mut core::ffi::c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *mut core::ffi::c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut core::ffi::c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }

    let mut bytes_returned: u32 = 0;
    // SAFETY: `file.as_raw_handle()` valid selama `file` hidup; `FSCTL_SET_SPARSE` tanpa buffer input
    // adalah IOCTL standar NTFS Win32 (gagal diam-diam tanpa efek pada filesystem non-NTFS).
    unsafe {
        let _ = DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
        );
    }
}

#[cfg(not(windows))]
fn mark_file_sparse(_file: &File) {}

/// Sumber stream HTTPS langsung hasil ekstraksi `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectStreamSource {
    pub url: String,
    pub http_headers: Vec<(String, String)>,
    pub filesize_bytes: Option<u64>,
    pub extension: String,
}

/// Mode eksekusi mesin unduhan cepat murni Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FastDownloadMode {
    /// Satu berkas langsung (MP4 muxed, M4A asli, TikTok/IG/X/FB MP4) — rename atomik tanpa FFmpeg.
    SingleStream {
        stream: DirectStreamSource,
        output_ext: String,
    },
    /// Video + Audio diunduh bersamaan secara paralel lalu di-remux lossless (`-c copy`) via FFmpeg.
    DualStreamRemux {
        video: DirectStreamSource,
        audio: DirectStreamSource,
        output_ext: String,
    },
    /// Stream audio diunduh paralel lalu dikonversi langsung ke MP3/M4A via FFmpeg.
    AudioTranscode {
        audio: DirectStreamSource,
        output_ext: String,
        quality_arg: String,
        title: Option<String>,
        artist: Option<String>,
    },
}

/// Rencana unduhan langsung yang dipasang pada `DownloadCommandOptions` bila URL stream tersedia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastDownloadPlan {
    pub mode: FastDownloadMode,
    pub filename_stem: String,
}

/// Status hidrasi URL stream bertanda tangan penuh di latar belakang (`yt-dlp`).
#[derive(Debug, Clone)]
pub enum HydrationState {
    InFlight,
    Ready(Vec<FormatOption>),
    Failed,
}

/// Pegangan asinkron ke proses hidrasi URL stream latar belakang sehingga `runner` dapat
/// langsung menempel pada ekstraksi yang sudah berjalan tanpa mem-boot ulang `yt-dlp` dari nol.
#[derive(Debug, Clone)]
pub struct PendingHydration {
    pub rx: tokio::sync::watch::Receiver<HydrationState>,
    pub preset: DownloadQualityPreset,
    pub title: String,
    pub media_id: String,
    pub uploader: Option<String>,
    pub audio_quality: AudioQuality,
}

impl PartialEq for PendingHydration {
    fn eq(&self, other: &Self) -> bool {
        self.preset == other.preset
            && self.title == other.title
            && self.media_id == other.media_id
            && self.uploader == other.uploader
            && self.audio_quality == other.audio_quality
    }
}

impl Eq for PendingHydration {}

/// Kategori hasil gagal mesin unduhan cepat: dibatalkan oleh pengguna atau aman fallback ke `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FastDownloadError {
    Cancelled,
    FallbackToYtDlp(String),
}

/// Mem-parsing string batas kecepatan `yt-dlp` (mis. `"2M"`, `"500K"`, `"1.5M"`) menjadi byte/detik.
pub fn parse_rate_limit_bytes_per_sec(raw: Option<&str>) -> Option<u64> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }

    let upper = trimmed.to_ascii_uppercase();
    let (num_str, mult): (&str, f64) = if let Some(n) = upper.strip_suffix('G') {
        (n, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(n) = upper.strip_suffix('M') {
        (n, 1024.0 * 1024.0)
    } else if let Some(n) = upper.strip_suffix('K') {
        (n, 1024.0)
    } else if let Some(n) = upper.strip_suffix('B') {
        (n, 1.0)
    } else {
        (upper.as_str(), 1.0)
    };

    let val: f64 = num_str.trim().parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    Some((val * mult).round() as u64)
}

/// Pembatas laju byte bersama lintas worker paralel (token bucket ringan tanpa busy-wait).
struct SharedRateLimiter {
    bytes_per_sec: u64,
    next_slot: Mutex<Instant>,
}

impl SharedRateLimiter {
    fn new(bytes_per_sec: u64) -> Self {
        Self {
            bytes_per_sec: bytes_per_sec.max(1024),
            next_slot: Mutex::new(Instant::now()),
        }
    }

    fn acquire(&self, bytes: usize, cancel: &AtomicBool) {
        if bytes == 0 || cancel.load(Ordering::Relaxed) {
            return;
        }
        let duration_ns = ((bytes as u128) * 1_000_000_000u128) / (self.bytes_per_sec as u128);
        let wait_until = {
            let mut guard = self.next_slot.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let base = if *guard > now { *guard } else { now };
            let next = base + Duration::from_nanos(duration_ns as u64);
            *guard = next;
            base
        };

        let now = Instant::now();
        if wait_until > now {
            let mut remaining = wait_until - now;
            while remaining > Duration::ZERO && !cancel.load(Ordering::Relaxed) {
                let slice = remaining.min(Duration::from_millis(25));
                std::thread::sleep(slice);
                remaining = remaining.saturating_sub(slice);
            }
        }
    }
}

/// Penjaga pembersihan otomatis berkas sementara `.part` bila tugas dibatalkan atau gagal.
struct TempFileGuard {
    paths: Vec<PathBuf>,
    disarmed: bool,
}

impl TempFileGuard {
    fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            paths,
            disarmed: false,
        }
    }

    fn disarm(&mut self) {
        self.disarmed = true;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.disarmed {
            for p in &self.paths {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Menyusun rencana worker & daftar chunk progresif (ramp-up):
/// - 2 chunk pertama berukuran kecil (`256 KiB`) agar byte pertama langsung tiba dalam ~15–30 ms
///   dan bar progres seketika bergerak tanpa jeda awal.
/// - 4 chunk berikutnya `1 MiB`, sisanya `2 MiB` dibagi merata lintas hingga 16 worker paralel
///   berbasis work-stealing di atas koneksi Keep-Alive persisten.
fn build_progressive_chunks(total_bytes: u64) -> (usize, Vec<(u64, u64)>) {
    if total_bytes < 512 * 1024 {
        return (1, vec![(0, total_bytes.saturating_sub(1))]);
    }

    let workers = if total_bytes >= 32 * 1024 * 1024 {
        MAX_WORKERS_PER_STREAM
    } else if total_bytes >= 8 * 1024 * 1024 {
        12
    } else if total_bytes >= 2 * 1024 * 1024 {
        8
    } else {
        4
    };

    let mut chunks = Vec::new();
    let mut cursor = 0u64;

    if total_bytes >= 2 * 1024 * 1024 {
        let ramp_sizes: [u64; 6] = [
            256 * 1024,
            256 * 1024,
            1024 * 1024,
            1024 * 1024,
            1024 * 1024,
            1024 * 1024,
        ];
        for sz in ramp_sizes {
            if cursor >= total_bytes {
                break;
            }
            let end = (cursor + sz - 1).min(total_bytes - 1);
            chunks.push((cursor, end));
            cursor = end + 1;
        }
        let sustained_chunk = if total_bytes >= 64 * 1024 * 1024 {
            LARGE_FILE_CHUNK_BYTES
        } else {
            SUSTAINED_CHUNK_BYTES
        };
        while cursor < total_bytes {
            let end = (cursor + sustained_chunk - 1).min(total_bytes - 1);
            chunks.push((cursor, end));
            cursor = end + 1;
        }
    } else {
        let step = total_bytes.div_ceil(workers as u64).max(192 * 1024);
        while cursor < total_bytes {
            let end = (cursor + step - 1).min(total_bytes - 1);
            chunks.push((cursor, end));
            cursor = end + 1;
        }
    }

    let effective_workers = workers.min(chunks.len()).max(1);
    (effective_workers, chunks)
}

/// Menulis seluruh buffer ke offset berkas secara aman tanpa memindahkan cursor (lock-free lintas OS).
fn write_all_at(file: &File, mut offset: u64, mut buf: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::FileExt;
    #[cfg(windows)]
    use std::os::windows::fs::FileExt;

    while !buf.is_empty() {
        #[cfg(windows)]
        let written = file.seek_write(buf, offset)?;
        #[cfg(unix)]
        let written = file.write_at(buf, offset)?;

        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write bytes to disk",
            ));
        }
        offset = offset.saturating_add(written as u64);
        buf = &buf[written..];
    }
    Ok(())
}

/// Menjalankan satu rencana unduhan cepat murni Rust dengan progress real-time dan pembatalan instan.
#[allow(clippy::too_many_arguments)]
pub async fn run_fast_download(
    task_id: &str,
    plan: &FastDownloadPlan,
    output_dir: &str,
    ffmpeg_location: Option<&Path>,
    proxy_url: Option<&str>,
    rate_limit: Option<&str>,
    sink: &dyn DownloadEventSink,
    cancel_token: Option<CancelToken>,
) -> Result<DownloadExecutionOutcome, FastDownloadError> {
    if cancel_token.as_ref().is_some_and(CancelToken::is_cancelled) {
        return Err(FastDownloadError::Cancelled);
    }

    #[cfg(target_os = "android")]
    let work_dir_buf = crate::core::android_bridge::android_staging_dir();
    #[cfg(not(target_os = "android"))]
    let work_dir_buf = {
        let p = PathBuf::from(output_dir.trim());
        if output_dir.trim().is_empty() || !p.is_dir() {
            return Err(FastDownloadError::FallbackToYtDlp(
                "Folder tujuan belum siap.".to_string(),
            ));
        }
        p
    };
    let out_dir_path = work_dir_buf.as_path();

    // Validasi kebutuhan FFmpeg sebelum mulai mengunduh (di Android memakai `libmediandk.so` bawaan OS)
    #[cfg(target_os = "android")]
    let _ = ffmpeg_location;
    #[cfg(not(target_os = "android"))]
    let ffmpeg_exe = match &plan.mode {
        FastDownloadMode::SingleStream { .. } => None,
        FastDownloadMode::DualStreamRemux { .. } | FastDownloadMode::AudioTranscode { .. } => {
            let Some(ff) = ffmpeg_location else {
                return Err(FastDownloadError::FallbackToYtDlp(
                    "FFmpeg tidak ditemukan untuk remux/transcode langsung.".to_string(),
                ));
            };
            Some(resolve_ffmpeg_executable(ff))
        }
    };

    let output_ext = match &plan.mode {
        FastDownloadMode::SingleStream { output_ext, .. }
        | FastDownloadMode::DualStreamRemux { output_ext, .. }
        | FastDownloadMode::AudioTranscode { output_ext, .. } => output_ext.as_str(),
    };

    let clean_stem = sanitize_filename_stem(&plan.filename_stem);

    let safe_task_tag: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();

    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let total_bytes_shared = Arc::new(AtomicU64::new(match &plan.mode {
        FastDownloadMode::SingleStream { stream, .. } => stream.filesize_bytes.unwrap_or(0),
        FastDownloadMode::DualStreamRemux { video, audio, .. } => video
            .filesize_bytes
            .unwrap_or(0)
            .saturating_add(audio.filesize_bytes.unwrap_or(0)),
        FastDownloadMode::AudioTranscode { audio, .. } => audio.filesize_bytes.unwrap_or(0),
    }));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let rate_limiter =
        parse_rate_limit_bytes_per_sec(rate_limit).map(|bps| Arc::new(SharedRateLimiter::new(bps)));

    // Jembatan CancelToken -> AtomicBool agar worker blocking langsung berhenti dalam < 10 ms
    let cancel_watcher = cancel_token.clone().map(|mut token| {
        let flag = Arc::clone(&cancel_flag);
        tokio::spawn(async move {
            token.cancelled().await;
            flag.store(true, Ordering::Relaxed);
        })
    });

    // Pemancar progress real-time super responsif: bangun seketika saat byte pertama tiba
    // (0 ms delay) lalu mengalir mulus 33 FPS (setiap 30 ms).
    let progress_done = Arc::new(AtomicBool::new(false));
    let first_byte_notified = Arc::new(AtomicBool::new(false));
    let first_byte_wake = Arc::new(Notify::new());
    let progress_task = {
        let dl_counter = Arc::clone(&downloaded_bytes);
        let tot_counter = Arc::clone(&total_bytes_shared);
        let done_flag = Arc::clone(&progress_done);
        let cancel_f = Arc::clone(&cancel_flag);
        let wake = Arc::clone(&first_byte_wake);
        let tid = task_id.to_string();
        let (ptx, prx) = tokio::sync::mpsc::unbounded_channel::<DownloadProgress>();
        let ticker = tokio::spawn(async move {
            let started = Instant::now();
            let mut last_sample_time = started;
            let mut last_sample_bytes = 0u64;
            let mut smoothed_speed: f64 = 0.0;
            let mut waited_first_byte = false;

            while !done_flag.load(Ordering::Relaxed) && !cancel_f.load(Ordering::Relaxed) {
                if !waited_first_byte {
                    waited_first_byte = true;
                    tokio::select! {
                        _ = wake.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(30)) => {}
                    }
                } else {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                if done_flag.load(Ordering::Relaxed) || cancel_f.load(Ordering::Relaxed) {
                    break;
                }
                let now = Instant::now();
                let dl = dl_counter.load(Ordering::Relaxed);
                let tot = tot_counter.load(Ordering::Relaxed);

                let dt = now.duration_since(last_sample_time).as_secs_f64();
                if dt >= 0.12 {
                    let delta_b = dl.saturating_sub(last_sample_bytes);
                    let inst_speed = delta_b as f64 / dt;
                    smoothed_speed = if smoothed_speed <= 0.0 {
                        inst_speed
                    } else {
                        smoothed_speed * 0.55 + inst_speed * 0.45
                    };
                    last_sample_time = now;
                    last_sample_bytes = dl;
                }

                let elapsed = now.duration_since(started).as_secs_f64().max(0.05);
                let effective_speed = if smoothed_speed > 0.0 {
                    smoothed_speed
                } else {
                    dl as f64 / elapsed
                };
                let speed_bps = (effective_speed > 1.0).then_some(effective_speed.round() as u64);

                let (percent, total_opt, eta_opt) = if tot > 0 {
                    let pct = ((dl as f64 / tot as f64) * 100.0).clamp(0.0, 99.9);
                    let remaining = tot.saturating_sub(dl);
                    let eta = speed_bps.filter(|&s| s > 0).map(|s| remaining.div_ceil(s));
                    (pct, Some(tot), eta)
                } else {
                    (0.0, None, None)
                };

                let _ = ptx.send(DownloadProgress {
                    task_id: tid.clone(),
                    percent,
                    downloaded_bytes: dl,
                    total_bytes: total_opt,
                    speed_bytes_per_sec: speed_bps,
                    eta_seconds: eta_opt,
                });
            }
        });
        (ticker, prx)
    };
    let (progress_ticker, mut progress_rx) = progress_task;

    let (_active_guard, active_count) = ActiveDownloadGuard::enter();
    let (video_worker_cap, audio_worker_cap) = adaptive_worker_caps(active_count);
    let proxy_owned = proxy_url.map(ToString::to_string);

    let download_result: Result<(String, u64), FastDownloadError> = match &plan.mode {
        FastDownloadMode::SingleStream { stream, .. } => {
            let part_path = out_dir_path.join(format!(".simpan-{safe_task_tag}.part"));
            let mut guard = TempFileGuard::new(vec![part_path.clone()]);

            let dl_fut = download_stream_parallel(
                stream.clone(),
                part_path.clone(),
                proxy_owned.clone(),
                video_worker_cap,
                Arc::clone(&downloaded_bytes),
                Arc::clone(&total_bytes_shared),
                true,
                Arc::clone(&cancel_flag),
                rate_limiter.clone(),
                Arc::clone(&first_byte_notified),
                Arc::clone(&first_byte_wake),
            );

            let res = drive_with_progress(dl_fut, &mut progress_rx, sink).await;
            progress_done.store(true, Ordering::Relaxed);
            first_byte_wake.notify_waiters();
            let _ = progress_ticker.await;

            match res {
                Ok(()) => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        Err(FastDownloadError::Cancelled)
                    } else {
                        let file_size = fs::metadata(&part_path)
                            .map(|m| m.len())
                            .unwrap_or_else(|_| downloaded_bytes.load(Ordering::Relaxed));
                        let final_target = finalize_downloaded_artifact(
                            &part_path,
                            out_dir_path,
                            &clean_stem,
                            output_ext,
                        )?;
                        guard.disarm();
                        Ok((final_target, file_size))
                    }
                }
                Err(e) => Err(e),
            }
        }
        FastDownloadMode::DualStreamRemux { video, audio, .. } => {
            let video_part = out_dir_path.join(format!(
                ".simpan-{safe_task_tag}-v.{}",
                video.extension.as_str()
            ));
            let audio_part = out_dir_path.join(format!(
                ".simpan-{safe_task_tag}-a.{}",
                audio.extension.as_str()
            ));
            let remux_tmp = out_dir_path.join(format!(".simpan-{safe_task_tag}-out.{output_ext}"));
            let mut guard = TempFileGuard::new(vec![
                video_part.clone(),
                audio_part.clone(),
                remux_tmp.clone(),
            ]);

            let v_fut = download_stream_parallel(
                video.clone(),
                video_part.clone(),
                proxy_owned.clone(),
                video_worker_cap,
                Arc::clone(&downloaded_bytes),
                Arc::clone(&total_bytes_shared),
                false,
                Arc::clone(&cancel_flag),
                rate_limiter.clone(),
                Arc::clone(&first_byte_notified),
                Arc::clone(&first_byte_wake),
            );
            let a_fut = download_stream_parallel(
                audio.clone(),
                audio_part.clone(),
                proxy_owned.clone(),
                audio_worker_cap,
                Arc::clone(&downloaded_bytes),
                Arc::clone(&total_bytes_shared),
                false,
                Arc::clone(&cancel_flag),
                rate_limiter.clone(),
                Arc::clone(&first_byte_notified),
                Arc::clone(&first_byte_wake),
            );

            // Unduh Video & Audio BERSAMAAN secara simultan!
            let both_fut = async move {
                tokio::try_join!(v_fut, a_fut)?;
                Ok::<(), FastDownloadError>(())
            };

            let res = drive_with_progress(both_fut, &mut progress_rx, sink).await;
            progress_done.store(true, Ordering::Relaxed);
            first_byte_wake.notify_waiters();
            let _ = progress_ticker.await;

            match res {
                Ok(()) => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        Err(FastDownloadError::Cancelled)
                    } else {
                        let dl_final = downloaded_bytes.load(Ordering::Relaxed);
                        sink.on_progress(DownloadProgress {
                            task_id: task_id.to_string(),
                            percent: 100.0,
                            downloaded_bytes: dl_final,
                            total_bytes: Some(dl_final),
                            speed_bytes_per_sec: None,
                            eta_seconds: Some(0),
                        });
                        #[cfg(target_os = "android")]
                        {
                            sink.on_status(DownloadStatusEvent {
                                task_id: task_id.to_string(),
                                status: DownloadStatus::Muxing,
                                output_path: None,
                                error_message: None,
                                postprocessor: Some("Android MediaMuxer".to_string()),
                            });
                            let vp = video_part.clone();
                            let ap = audio_part.clone();
                            let op = remux_tmp.clone();
                            let cf = Arc::clone(&cancel_flag);
                            let mux_res = tokio::task::spawn_blocking(move || {
                                crate::core::engine::android_muxer::remux_mp4_native(
                                    &vp, &ap, &op, &cf,
                                )
                            })
                            .await
                            .map_err(|e| {
                                FastDownloadError::FallbackToYtDlp(format!(
                                    "Worker MediaMuxer gagal: {e}"
                                ))
                            })?;
                            if let Err(msg) = mux_res {
                                if cancel_flag.load(Ordering::Relaxed) {
                                    return Err(FastDownloadError::Cancelled);
                                }
                                return Err(FastDownloadError::FallbackToYtDlp(msg));
                            }
                        }
                        #[cfg(not(target_os = "android"))]
                        {
                            sink.on_status(DownloadStatusEvent {
                                task_id: task_id.to_string(),
                                status: DownloadStatus::Muxing,
                                output_path: None,
                                error_message: None,
                                postprocessor: Some("FFmpeg Fast Remux".to_string()),
                            });

                            let ff = ffmpeg_exe.as_ref().unwrap();
                            run_ffmpeg_remux(
                                ff,
                                &video_part,
                                &audio_part,
                                &remux_tmp,
                                cancel_token.clone(),
                            )
                            .await?;
                        }

                        let _ = fs::remove_file(&video_part);
                        let _ = fs::remove_file(&audio_part);
                        let file_size = fs::metadata(&remux_tmp)
                            .map(|m| m.len())
                            .unwrap_or_else(|_| downloaded_bytes.load(Ordering::Relaxed));
                        let final_target = finalize_downloaded_artifact(
                            &remux_tmp,
                            out_dir_path,
                            &clean_stem,
                            output_ext,
                        )?;
                        guard.disarm();
                        Ok((final_target, file_size))
                    }
                }
                Err(e) => Err(e),
            }
        }
        FastDownloadMode::AudioTranscode {
            audio,
            output_ext,
            quality_arg,
            title,
            artist,
        } => {
            let audio_part = out_dir_path.join(format!(
                ".simpan-{safe_task_tag}-a.{}",
                audio.extension.as_str()
            ));
            let audio_out_tmp =
                out_dir_path.join(format!(".simpan-{safe_task_tag}-out.{output_ext}"));
            let mut guard = TempFileGuard::new(vec![audio_part.clone(), audio_out_tmp.clone()]);

            let a_fut = download_stream_parallel(
                audio.clone(),
                audio_part.clone(),
                proxy_owned.clone(),
                video_worker_cap,
                Arc::clone(&downloaded_bytes),
                Arc::clone(&total_bytes_shared),
                true,
                Arc::clone(&cancel_flag),
                rate_limiter.clone(),
                Arc::clone(&first_byte_notified),
                Arc::clone(&first_byte_wake),
            );

            let res = drive_with_progress(a_fut, &mut progress_rx, sink).await;
            progress_done.store(true, Ordering::Relaxed);
            first_byte_wake.notify_waiters();
            let _ = progress_ticker.await;

            match res {
                Ok(()) => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        Err(FastDownloadError::Cancelled)
                    } else {
                        let dl_final = downloaded_bytes.load(Ordering::Relaxed);
                        sink.on_progress(DownloadProgress {
                            task_id: task_id.to_string(),
                            percent: 100.0,
                            downloaded_bytes: dl_final,
                            total_bytes: Some(dl_final),
                            speed_bytes_per_sec: None,
                            eta_seconds: Some(0),
                        });
                        #[cfg(target_os = "android")]
                        {
                            let _ = (output_ext, quality_arg, title, artist, &audio_out_tmp);
                            let native_ext = if audio.extension.trim().is_empty() {
                                "m4a"
                            } else {
                                audio.extension.as_str()
                            };
                            let file_size = fs::metadata(&audio_part)
                                .map(|m| m.len())
                                .unwrap_or_else(|_| downloaded_bytes.load(Ordering::Relaxed));
                            let final_target = finalize_downloaded_artifact(
                                &audio_part,
                                out_dir_path,
                                &clean_stem,
                                native_ext,
                            )?;
                            guard.disarm();
                            Ok((final_target, file_size))
                        }
                        #[cfg(not(target_os = "android"))]
                        {
                            sink.on_status(DownloadStatusEvent {
                                task_id: task_id.to_string(),
                                status: DownloadStatus::Muxing,
                                output_path: None,
                                error_message: None,
                                postprocessor: Some("FFmpeg Audio".to_string()),
                            });

                            let ff = ffmpeg_exe.as_ref().unwrap();
                            run_ffmpeg_audio_transcode(
                                ff,
                                &audio_part,
                                &audio_out_tmp,
                                output_ext,
                                quality_arg,
                                title.as_deref(),
                                artist.as_deref(),
                                cancel_token.clone(),
                            )
                            .await?;

                            let _ = fs::remove_file(&audio_part);
                            let file_size = fs::metadata(&audio_out_tmp)
                                .map(|m| m.len())
                                .unwrap_or_else(|_| downloaded_bytes.load(Ordering::Relaxed));
                            let final_target = finalize_downloaded_artifact(
                                &audio_out_tmp,
                                out_dir_path,
                                &clean_stem,
                                output_ext,
                            )?;
                            guard.disarm();
                            Ok((final_target, file_size))
                        }
                    }
                }
                Err(e) => Err(e),
            }
        }
    };

    if let Some(watcher) = cancel_watcher {
        watcher.abort();
    }

    match download_result {
        Ok((out_str, final_size)) => {
            sink.on_progress(DownloadProgress {
                task_id: task_id.to_string(),
                percent: 100.0,
                downloaded_bytes: final_size,
                total_bytes: Some(final_size),
                speed_bytes_per_sec: None,
                eta_seconds: Some(0),
            });
            sink.on_status(DownloadStatusEvent {
                task_id: task_id.to_string(),
                status: DownloadStatus::Completed,
                output_path: Some(out_str.clone()),
                error_message: None,
                postprocessor: None,
            });
            Ok(DownloadExecutionOutcome {
                task_id: task_id.to_string(),
                status: DownloadStatus::Completed,
                output_path: Some(out_str),
                error_message: None,
            })
        }
        Err(e) => Err(e),
    }
}

fn finalize_downloaded_artifact(
    temp_path: &Path,
    out_dir_path: &Path,
    clean_stem: &str,
    ext: &str,
) -> Result<String, FastDownloadError> {
    #[cfg(target_os = "android")]
    {
        let _ = out_dir_path;
        crate::core::android_bridge::android_publish_to_downloads(temp_path, clean_stem, ext)
            .map_err(FastDownloadError::FallbackToYtDlp)
    }
    #[cfg(not(target_os = "android"))]
    {
        finalize_unique_temp_file(temp_path, out_dir_path, clean_stem, ext)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|err| {
                FastDownloadError::FallbackToYtDlp(format!(
                    "Gagal memindahkan hasil unduhan: {err}"
                ))
            })
    }
}

/// Menjalankan future unduhan sambil terus meneruskan event progress dari ticker ke `sink`.
async fn drive_with_progress<F, T>(
    fut: F,
    progress_rx: &mut tokio::sync::mpsc::UnboundedReceiver<DownloadProgress>,
    sink: &dyn DownloadEventSink,
) -> T
where
    F: std::future::Future<Output = T>,
{
    tokio::pin!(fut);
    loop {
        tokio::select! {
            biased;
            res = &mut fut => {
                while let Ok(p) = progress_rx.try_recv() {
                    sink.on_progress(p);
                }
                return res;
            }
            maybe_p = progress_rx.recv() => {
                if let Some(p) = maybe_p {
                    sink.on_progress(p);
                }
            }
        }
    }
}

/// Mengunduh satu stream HTTP ke `dest_path` menggunakan hingga 16 worker Range paralel work-stealing
/// di atas berkas NTFS *sparse* (0 ms zero-fill stall) dan pool koneksi Keep-Alive bersama.
#[allow(clippy::too_many_arguments)]
async fn download_stream_parallel(
    source: DirectStreamSource,
    dest_path: PathBuf,
    proxy_url: Option<String>,
    worker_cap: usize,
    downloaded_bytes: Arc<AtomicU64>,
    total_bytes_shared: Arc<AtomicU64>,
    can_update_total: bool,
    cancel_flag: Arc<AtomicBool>,
    rate_limiter: Option<Arc<SharedRateLimiter>>,
    first_byte_notified: Arc<AtomicBool>,
    first_byte_wake: Arc<Notify>,
) -> Result<(), FastDownloadError> {
    if cancel_flag.load(Ordering::Relaxed) {
        return Err(FastDownloadError::Cancelled);
    }

    // Validasi URL HTTP/HTTPS
    let parsed = url::Url::parse(source.url.trim())
        .map_err(|_| FastDownloadError::FallbackToYtDlp("URL stream tidak valid.".to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(FastDownloadError::FallbackToYtDlp(
            "Hanya stream HTTP/HTTPS yang didukung mesin cepat.".to_string(),
        ));
    }

    let known_size = source.filesize_bytes.filter(|&s| s > 0);
    let (raw_workers, chunk_vec) = match known_size {
        Some(total) => build_progressive_chunks(total),
        None => (1, Vec::new()),
    };
    let worker_count = raw_workers.min(worker_cap.max(1));

    // Jika ukuran diketahui & layak paralel (>= 512 KiB): gunakan 4–16 worker HTTP Range work-stealing!
    if let Some(total) = known_size.filter(|_| worker_count > 1 && !chunk_vec.is_empty()) {
        // Pra-alokasi berkas target dengan mode SPARSE di Windows NTFS agar penulisan paralel
        // pada offset puluhan/ratusan MB tidak memicu synchronous zero-fill kernel stall!
        let prealloc = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&dest_path)
            .map_err(|e| {
                FastDownloadError::FallbackToYtDlp(format!("Gagal membuat berkas sementara: {e}"))
            })?;
        mark_file_sparse(&prealloc);
        prealloc.set_len(total).map_err(|e| {
            FastDownloadError::FallbackToYtDlp(format!("Gagal mengalokasikan berkas: {e}"))
        })?;
        drop(prealloc);

        let chunks = Arc::new(chunk_vec);
        let next_chunk = Arc::new(AtomicUsize::new(0));
        let aborted_error: Arc<Mutex<Option<FastDownloadError>>> = Arc::new(Mutex::new(None));
        let abort_flag = Arc::new(AtomicBool::new(false));
        let source_arc = Arc::new(source);
        let dest_arc = Arc::new(dest_path);

        // Gunakan pool koneksi Keep-Alive persisten bersama (sudah di-prewarm saat modal terbuka!)
        let shared_agent = shared_download_agent(proxy_url.as_deref());
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let chunks_ref = Arc::clone(&chunks);
            let next_ref = Arc::clone(&next_chunk);
            let src_ref = Arc::clone(&source_arc);
            let dest_ref = Arc::clone(&dest_arc);
            let dl_ref = Arc::clone(&downloaded_bytes);
            let cancel_ref = Arc::clone(&cancel_flag);
            let abort_ref = Arc::clone(&abort_flag);
            let err_ref = Arc::clone(&aborted_error);
            let agent = shared_agent.clone();
            let limiter_ref = rate_limiter.clone();
            let fb_flag = Arc::clone(&first_byte_notified);
            let fb_wake = Arc::clone(&first_byte_wake);

            handles.push(tokio::task::spawn_blocking(move || {
                let file = match OpenOptions::new().write(true).open(dest_ref.as_ref()) {
                    Ok(f) => f,
                    Err(e) => {
                        record_worker_error(
                            &err_ref,
                            &abort_ref,
                            FastDownloadError::FallbackToYtDlp(format!(
                                "Gagal membuka berkas tujuan: {e}"
                            )),
                        );
                        return;
                    }
                };
                let mut buf = vec![0u8; READ_BUF_BYTES];

                loop {
                    if cancel_ref.load(Ordering::Relaxed) || abort_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    let Some(&(start, end)) = chunks_ref.get(idx) else {
                        return;
                    };

                    if let Err(err) = download_single_chunk(
                        &agent,
                        &src_ref,
                        &file,
                        start,
                        end,
                        &mut buf,
                        &dl_ref,
                        &cancel_ref,
                        &abort_ref,
                        limiter_ref.as_deref(),
                        &fb_flag,
                        &fb_wake,
                    ) {
                        record_worker_error(&err_ref, &abort_ref, err);
                        return;
                    }
                }
            }));
        }

        for h in handles {
            let _ = h.await;
        }

        if cancel_flag.load(Ordering::Relaxed) {
            return Err(FastDownloadError::Cancelled);
        }
        if let Some(err) = aborted_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            return Err(err);
        }
        return Ok(());
    }

    // Stream kecil (< 512 KiB) atau ukuran belum diketahui: 1 koneksi HTTP streaming cepat
    let proxy_ref = proxy_url;
    let dl_ref = Arc::clone(&downloaded_bytes);
    let tot_ref = Arc::clone(&total_bytes_shared);
    let cancel_ref = Arc::clone(&cancel_flag);
    let limiter_ref = rate_limiter;
    let fb_flag = Arc::clone(&first_byte_notified);
    let fb_wake = Arc::clone(&first_byte_wake);

    tokio::task::spawn_blocking(move || {
        let agent = shared_download_agent(proxy_ref.as_deref());
        let mut req = agent.get(source.url.trim());
        for (k, v) in &source.http_headers {
            if !k.eq_ignore_ascii_case("range") && !k.eq_ignore_ascii_case("accept-encoding") {
                req = req.header(k, v);
            }
        }
        // Hindari kompresi gzip pada stream media biner
        req = req.header("Accept-Encoding", "identity");

        let response = req.call().map_err(|e| {
            FastDownloadError::FallbackToYtDlp(format!("Permintaan stream langsung gagal: {e}"))
        })?;

        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FastDownloadError::FallbackToYtDlp(format!(
                "Status HTTP tidak terduga: {status}"
            )));
        }

        if can_update_total && tot_ref.load(Ordering::Relaxed) == 0 {
            if let Some(cl) = response
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
            {
                tot_ref.store(cl, Ordering::Relaxed);
            }
        }

        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&dest_path)
            .map_err(|e| {
                FastDownloadError::FallbackToYtDlp(format!("Gagal membuat berkas: {e}"))
            })?;

        let mut reader = response.into_body().into_reader();
        let mut buf = vec![0u8; READ_BUF_BYTES];
        let mut offset = 0u64;

        loop {
            if cancel_ref.load(Ordering::Relaxed) {
                return Err(FastDownloadError::Cancelled);
            }
            let slice_len = if offset < 256 * 1024 {
                INITIAL_READ_BUF_BYTES
            } else {
                buf.len()
            };
            let n = reader.read(&mut buf[..slice_len]).map_err(|e| {
                FastDownloadError::FallbackToYtDlp(format!("Gagal membaca stream: {e}"))
            })?;
            if n == 0 {
                break;
            }
            if let Some(limiter) = &limiter_ref {
                limiter.acquire(n, &cancel_ref);
            }
            write_all_at(&file, offset, &buf[..n]).map_err(|e| {
                FastDownloadError::FallbackToYtDlp(format!("Gagal menulis ke disk: {e}"))
            })?;
            offset = offset.saturating_add(n as u64);
            dl_ref.fetch_add(n as u64, Ordering::Relaxed);
            if !fb_flag.swap(true, Ordering::Relaxed) {
                fb_wake.notify_waiters();
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| FastDownloadError::FallbackToYtDlp(format!("Worker terhenti: {e}")))?
}

fn record_worker_error(
    slot: &Mutex<Option<FastDownloadError>>,
    abort_flag: &AtomicBool,
    err: FastDownloadError,
) {
    abort_flag.store(true, Ordering::Relaxed);
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(err);
    }
}

#[allow(clippy::too_many_arguments)]
fn download_single_chunk(
    agent: &ureq::Agent,
    source: &DirectStreamSource,
    file: &File,
    start: u64,
    end: u64,
    buf: &mut [u8],
    downloaded_bytes: &AtomicU64,
    cancel_flag: &AtomicBool,
    abort_flag: &AtomicBool,
    rate_limiter: Option<&SharedRateLimiter>,
    first_byte_notified: &AtomicBool,
    first_byte_wake: &Notify,
) -> Result<(), FastDownloadError> {
    let expected_len = end - start + 1;
    let base_url = source.url.trim();
    // Pada CDN YouTube (`googlevideo.com/videoplayback`), query `&range=start-end` menempuh
    // jalur DASH edge native YouTube (status 200 OK langsung tanpa overhead header Range).
    let use_yt_query_range =
        base_url.contains("googlevideo.com/videoplayback") && !base_url.contains("range=");

    for attempt in 0..=MAX_CHUNK_RETRIES {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(FastDownloadError::Cancelled);
        }
        if abort_flag.load(Ordering::Relaxed) {
            return Ok(());
        }

        let mut req = if use_yt_query_range {
            let sep = if base_url.contains('?') { '&' } else { '?' };
            let ranged_url = format!("{base_url}{sep}range={start}-{end}");
            agent.get(&ranged_url).header("Accept-Encoding", "identity")
        } else {
            agent
                .get(base_url)
                .header("Range", format!("bytes={start}-{end}"))
                .header("Accept-Encoding", "identity")
        };

        for (k, v) in &source.http_headers {
            if !k.eq_ignore_ascii_case("range") && !k.eq_ignore_ascii_case("accept-encoding") {
                req = req.header(k, v);
            }
        }

        let resp_res = req.call();
        let response = match resp_res {
            Ok(r) => r,
            Err(err) => {
                // Jangan tunggu retry jika CDN menolak keras (403/404/410) — langsung fallback!
                let err_txt = err.to_string();
                let is_hard_deny =
                    err_txt.contains("403") || err_txt.contains("404") || err_txt.contains("410");
                if !is_hard_deny
                    && attempt < MAX_CHUNK_RETRIES
                    && !cancel_flag.load(Ordering::Relaxed)
                {
                    let delay_ms = 150 * (attempt as u64 + 1).min(5) * 2;
                    std::thread::sleep(Duration::from_millis(delay_ms));
                    continue;
                }
                return Err(FastDownloadError::FallbackToYtDlp(format!(
                    "Chunk HTTP gagal ({start}-{end}): {err}"
                )));
            }
        };

        let status = response.status().as_u16();
        let status_ok = if use_yt_query_range {
            status == 200 || status == 206
        } else {
            status == 206
        };
        if !status_ok {
            if (status == 429 || status >= 500)
                && attempt < MAX_CHUNK_RETRIES
                && !cancel_flag.load(Ordering::Relaxed)
            {
                let delay_ms = 250 * (attempt as u64 + 1);
                std::thread::sleep(Duration::from_millis(delay_ms));
                continue;
            }
            return Err(FastDownloadError::FallbackToYtDlp(format!(
                "Server mengembalikan status HTTP {status} untuk chunk ({start}-{end})"
            )));
        }

        let mut reader = response.into_body().into_reader();
        let mut written_in_chunk = 0u64;
        let mut read_failed: Option<String> = None;

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(FastDownloadError::Cancelled);
            }
            if abort_flag.load(Ordering::Relaxed) {
                return Ok(());
            }
            let remaining = (expected_len - written_in_chunk) as usize;
            if remaining == 0 {
                break;
            }
            let max_slice = if !first_byte_notified.load(Ordering::Relaxed) {
                INITIAL_READ_BUF_BYTES
            } else {
                buf.len()
            };
            let to_read = remaining.min(max_slice);
            match reader.read(&mut buf[..to_read]) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(limiter) = rate_limiter {
                        limiter.acquire(n, cancel_flag);
                    }
                    write_all_at(file, start + written_in_chunk, &buf[..n]).map_err(|e| {
                        FastDownloadError::FallbackToYtDlp(format!(
                            "Gagal menulis chunk ke disk: {e}"
                        ))
                    })?;
                    written_in_chunk += n as u64;
                    downloaded_bytes.fetch_add(n as u64, Ordering::Relaxed);
                    if !first_byte_notified.swap(true, Ordering::Relaxed) {
                        first_byte_wake.notify_waiters();
                    }
                }
                Err(e) => {
                    read_failed = Some(e.to_string());
                    break;
                }
            }
        }

        if read_failed.is_none() && written_in_chunk == expected_len {
            return Ok(());
        }

        // Kurangi byte parsial sebelum mengulang chunk agar hitungan progress tetap akurat
        if written_in_chunk > 0 {
            downloaded_bytes.fetch_sub(written_in_chunk, Ordering::Relaxed);
        }

        if attempt < MAX_CHUNK_RETRIES && !cancel_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(120 * (attempt + 1) as u64));
            continue;
        }

        return Err(FastDownloadError::FallbackToYtDlp(
            read_failed.unwrap_or_else(|| {
                format!("Chunk tidak lengkap ({written_in_chunk}/{expected_len} byte)")
            }),
        ));
    }

    Err(FastDownloadError::FallbackToYtDlp(
        "Gagal mengunduh chunk setelah percobaan ulang.".to_string(),
    ))
}

fn resolve_ffmpeg_executable(location: &Path) -> PathBuf {
    if location.is_dir() {
        #[cfg(windows)]
        let candidate = location.join("ffmpeg.exe");
        #[cfg(not(windows))]
        let candidate = location.join("ffmpeg");
        if candidate.is_file() {
            return candidate;
        }
    }
    location.to_path_buf()
}

/// Menggabungkan berkas Video + Audio secara instan tanpa re-encoding (`-c copy -movflags +faststart`).
async fn run_ffmpeg_remux(
    ffmpeg: &Path,
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
    cancel_token: Option<CancelToken>,
) -> Result<(), FastDownloadError> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video_path)
        .arg("-i")
        .arg(audio_path)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c",
            "copy",
            "-movflags",
            "+faststart",
        ])
        .arg(output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    run_ffmpeg_child(cmd, cancel_token).await
}

/// Mengonversi stream audio yang sudah diunduh menjadi MP3 VBR / M4A langsung lewat FFmpeg.
#[allow(clippy::too_many_arguments)]
async fn run_ffmpeg_audio_transcode(
    ffmpeg: &Path,
    input_path: &Path,
    output_path: &Path,
    output_ext: &str,
    quality_arg: &str,
    title: Option<&str>,
    artist: Option<&str>,
    cancel_token: Option<CancelToken>,
) -> Result<(), FastDownloadError> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(input_path)
        .arg("-vn");

    if output_ext.eq_ignore_ascii_case("mp3") {
        cmd.args(["-c:a", "libmp3lame"]);
        if quality_arg == "0" {
            cmd.args(["-q:a", "0"]);
        } else {
            cmd.args(["-b:a", quality_arg]);
        }
    } else {
        cmd.args(["-c:a", "aac"]);
        if quality_arg == "0" {
            cmd.args(["-b:a", "192k"]);
        } else {
            cmd.args(["-b:a", quality_arg]);
        }
        cmd.args(["-movflags", "+faststart"]);
    }

    if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.args(["-metadata", &format!("title={t}")]);
    }
    if let Some(a) = artist.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.args(["-metadata", &format!("artist={a}")]);
    }

    cmd.arg(output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    run_ffmpeg_child(cmd, cancel_token).await
}

async fn run_ffmpeg_child(
    mut cmd: Command,
    mut cancel_token: Option<CancelToken>,
) -> Result<(), FastDownloadError> {
    let mut child = cmd.spawn().map_err(|e| {
        FastDownloadError::FallbackToYtDlp(format!("Gagal menjalankan FFmpeg: {e}"))
    })?;

    let status = match cancel_token.as_mut() {
        Some(token) => {
            tokio::select! {
                biased;
                _ = token.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(FastDownloadError::Cancelled);
                }
                res = child.wait() => res.map_err(|e| {
                    FastDownloadError::FallbackToYtDlp(format!("FFmpeg gagal menunggu selesai: {e}"))
                })?,
            }
        }
        None => child.wait().await.map_err(|e| {
            FastDownloadError::FallbackToYtDlp(format!("FFmpeg gagal menunggu selesai: {e}"))
        })?,
    };

    if status.success() {
        Ok(())
    } else {
        Err(FastDownloadError::FallbackToYtDlp(format!(
            "FFmpeg keluar dengan status {status}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    struct RecordingSink {
        progress: Mutex<Vec<DownloadProgress>>,
        statuses: Mutex<Vec<DownloadStatusEvent>>,
    }

    impl Default for RecordingSink {
        fn default() -> Self {
            Self {
                progress: Mutex::new(Vec::new()),
                statuses: Mutex::new(Vec::new()),
            }
        }
    }

    impl DownloadEventSink for RecordingSink {
        fn on_progress(&self, p: DownloadProgress) {
            self.progress.lock().unwrap().push(p);
        }

        fn on_status(&self, s: DownloadStatusEvent) {
            self.statuses.lock().unwrap().push(s);
        }
    }

    /// Server HTTP lokal kecil yang mendukung `Range: bytes=start-end` (`206 Partial Content`).
    fn spawn_range_server(payload: Arc<Vec<u8>>, reject_with_403: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        std::thread::spawn(move || {
            for stream_res in listener.incoming() {
                let Ok(mut stream) = stream_res else {
                    break;
                };
                let data = Arc::clone(&payload);
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut req_line = String::new();
                    if reader.read_line(&mut req_line).is_err() || req_line.is_empty() {
                        return;
                    }
                    let mut range_hdr: Option<String> = None;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                            break;
                        }
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("range") {
                                range_hdr = Some(v.trim().to_string());
                            }
                        }
                    }

                    if reject_with_403 {
                        let _ = stream.write_all(
                            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }

                    if let Some(r) =
                        range_hdr.and_then(|s| s.strip_prefix("bytes=").map(str::to_string))
                    {
                        if let Some((s_str, e_str)) = r.split_once('-') {
                            if let (Ok(s), Ok(e)) = (s_str.parse::<usize>(), e_str.parse::<usize>())
                            {
                                let end = e.min(data.len().saturating_sub(1));
                                let slice = &data[s..=end];
                                let header = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    data.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(header.as_bytes());
                                let _ = stream.write_all(slice);
                                return;
                            }
                        }
                    }

                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(&data);
                });
            }
        });
        format!("http://{addr}/video.mp4")
    }

    #[test]
    fn progressive_chunks_ramp_up_smoothly_and_cover_exact_range() {
        // File kecil (< 512 KiB) -> 1 worker tunggal
        let (w_small, c_small) = build_progressive_chunks(100_000);
        assert_eq!(w_small, 1);
        assert_eq!(c_small, vec![(0, 99_999)]);

        // File 182 MB -> 16 worker, 2x 256 KiB ramp-up, 4x 1 MiB, sisanya 2 MiB tanpa celah/tumpang-tindih
        let total = 182 * 1024 * 1024u64;
        let (workers, chunks) = build_progressive_chunks(total);
        assert_eq!(workers, MAX_WORKERS_PER_STREAM);
        assert_eq!(chunks[0], (0, 256 * 1024 - 1));
        assert_eq!(chunks[1], (256 * 1024, 512 * 1024 - 1));
        assert_eq!(chunks[2], (512 * 1024, 512 * 1024 + 1024 * 1024 - 1));
        let mut expected_start = 0u64;
        for &(s, e) in &chunks {
            assert_eq!(s, expected_start);
            assert!(e >= s);
            expected_start = e + 1;
        }
        assert_eq!(expected_start, total);
    }

    #[test]
    fn adaptive_worker_caps_prevent_socket_congestion_during_parallel_playlists() {
        assert_eq!(adaptive_worker_caps(1), (16, 4));
        assert_eq!(adaptive_worker_caps(2), (8, 2));
        assert_eq!(adaptive_worker_caps(4), (6, 2));
        assert_eq!(adaptive_worker_caps(6), (4, 1));
    }

    #[test]
    fn parses_rate_limits_accurately() {
        assert_eq!(parse_rate_limit_bytes_per_sec(None), None);
        assert_eq!(parse_rate_limit_bytes_per_sec(Some("  ")), None);
        assert_eq!(parse_rate_limit_bytes_per_sec(Some("500K")), Some(512_000));
        assert_eq!(parse_rate_limit_bytes_per_sec(Some("2M")), Some(2_097_152));
        assert_eq!(
            parse_rate_limit_bytes_per_sec(Some("1.5m")),
            Some(1_572_864)
        );
    }

    #[tokio::test]
    async fn parallel_range_single_stream_downloads_exact_bytes_and_emits_completed() {
        // 1.5 MiB payload deterministik (memicu 4 worker paralel × 256 KiB chunk)
        let size = 1_536 * 1024;
        let payload: Arc<Vec<u8>> =
            Arc::new((0..size).map(|i| ((i * 31 + 17) % 251) as u8).collect());
        let url = spawn_range_server(Arc::clone(&payload), false);

        let dir = std::env::temp_dir().join(format!(
            "simpan_fast_dl_test_{}_{}",
            std::process::id(),
            TEST_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();

        let plan = FastDownloadPlan {
            mode: FastDownloadMode::SingleStream {
                stream: DirectStreamSource {
                    url,
                    http_headers: vec![("User-Agent".to_string(), "SimpanTest/1.0".to_string())],
                    filesize_bytes: Some(payload.len() as u64),
                    extension: "mp4".to_string(),
                },
                output_ext: "mp4".to_string(),
            },
            filename_stem: "Video Paralel Test".to_string(),
        };

        let sink = RecordingSink::default();
        let outcome = run_fast_download(
            "fast-1",
            &plan,
            &dir.to_string_lossy(),
            None,
            None,
            None,
            &sink,
            None,
        )
        .await
        .expect("parallel download must succeed");

        assert_eq!(outcome.status, DownloadStatus::Completed);
        let out_path = PathBuf::from(outcome.output_path.expect("output path"));
        let disk_bytes = fs::read(&out_path).expect("read output file");
        assert_eq!(disk_bytes.len(), payload.len());
        assert_eq!(disk_bytes, *payload);

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn expired_403_stream_triggers_clean_fallback_and_removes_part_file() {
        let payload = Arc::new(vec![0u8; 700 * 1024]);
        let url = spawn_range_server(payload, true);

        let dir = std::env::temp_dir().join(format!(
            "simpan_fast_dl_403_{}_{}",
            std::process::id(),
            TEST_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();

        let plan = FastDownloadPlan {
            mode: FastDownloadMode::SingleStream {
                stream: DirectStreamSource {
                    url,
                    http_headers: Vec::new(),
                    filesize_bytes: Some(700 * 1024),
                    extension: "mp4".to_string(),
                },
                output_ext: "mp4".to_string(),
            },
            filename_stem: "Expired Stream".to_string(),
        };

        let sink = RecordingSink::default();
        let err = run_fast_download(
            "fast-403",
            &plan,
            &dir.to_string_lossy(),
            None,
            None,
            None,
            &sink,
            None,
        )
        .await
        .expect_err("403 must request yt-dlp fallback");

        assert!(matches!(err, FastDownloadError::FallbackToYtDlp(_)));
        // Pastikan tidak ada berkas .part tersisa di folder
        let leftover: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert!(leftover.is_empty(), "temp .part file must be cleaned up");

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[ignore = "benchmark jaringan langsung melawan YouTube & yt-dlp"]
    async fn live_benchmark_rust_fast_download_vs_ytdlp() {
        use crate::core::dependencies::{find_binary_in_path, FFMPEG_BINARY, YT_DLP_BINARY};
        use crate::core::engine::formats::build_structured_quality_catalog;
        use crate::core::service::fetch_media_info;
        use crate::core::storage::settings::AppSettings;

        let url = "https://youtube.com/shorts/QD19ZW4zTxE";
        let settings = AppSettings::default();
        let meta_resp = fetch_media_info(url, &settings).await;
        assert!(
            meta_resp.ok,
            "fetch_media_info gagal: {:?}",
            meta_resp.error
        );
        let media = meta_resp.media.expect("media");
        let catalog = build_structured_quality_catalog(&media);
        let top_video = catalog.videos.first().expect("video option");
        let plan = top_video
            .direct_plan
            .clone()
            .expect("harus memiliki FastDownloadPlan langsung");

        let dir = std::env::temp_dir().join(format!("simpan_live_bench_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let ff = find_binary_in_path(FFMPEG_BINARY);
        let ytdlp = find_binary_in_path(YT_DLP_BINARY).expect("yt-dlp");

        // Simulasikan pre-warm CDN saat modal kualitas terbuka
        if let FastDownloadMode::DualStreamRemux { ref video, .. } = plan.mode {
            let u = video.url.clone();
            let h = video.http_headers.clone();
            let _ =
                tokio::task::spawn_blocking(move || prewarm_cdn_connections(&u, &h, None)).await;
        }

        // 1. Ukur jalur BARU: Pure-Rust 16-Worker Parallel Range + NTFS Sparse + Pre-warmed Pool
        struct TimedSink {
            started: Instant,
            first_byte_ms: Mutex<Option<u128>>,
            ticks: AtomicUsize,
        }
        impl DownloadEventSink for TimedSink {
            fn on_progress(&self, p: DownloadProgress) {
                self.ticks.fetch_add(1, Ordering::Relaxed);
                if p.downloaded_bytes > 0 {
                    let mut g = self.first_byte_ms.lock().unwrap();
                    if g.is_none() {
                        *g = Some(self.started.elapsed().as_millis());
                    }
                }
            }
            fn on_status(&self, _s: DownloadStatusEvent) {}
        }

        let t0 = Instant::now();
        let sink = TimedSink {
            started: t0,
            first_byte_ms: Mutex::new(None),
            ticks: AtomicUsize::new(0),
        };
        let fast_res = run_fast_download(
            "bench-fast",
            &plan,
            &dir.to_string_lossy(),
            ff.as_deref(),
            None,
            None,
            &sink,
            None,
        )
        .await
        .expect("run_fast_download harus sukses langsung pada YouTube nyata");
        let fast_ms = t0.elapsed().as_millis();
        let ttfp_ms = sink.first_byte_ms.lock().unwrap().unwrap_or(fast_ms);
        let fast_path = PathBuf::from(fast_res.output_path.as_deref().unwrap());
        let fast_size = fs::metadata(&fast_path).unwrap().len();
        let progress_count = sink.ticks.load(Ordering::Relaxed);

        // 2. Ukur jalur LAMA: stock yt-dlp default (re-extract + download + merge)
        let old_dir = dir.join("old");
        fs::create_dir_all(&old_dir).unwrap();
        let t1 = Instant::now();
        let status = Command::new(&ytdlp)
            .args([
                "--no-playlist",
                "-f",
                "136+140/bv*[height<=720]+ba/b",
                "--merge-output-format",
                "mp4",
                "--paths",
                &old_dir.to_string_lossy(),
                "--",
                url,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap();
        let old_ms = t1.elapsed().as_millis();
        assert!(status.success(), "stock yt-dlp gagal");

        println!(
            "LIVE BENCHMARK ({} {}): TTFP = {} ms | RUST FAST ENGINE = {} ms ({:.2} MB/s, {} bytes, {} ticks) vs STOCK YT-DLP = {} ms (Speedup: {:.2}x)",
            top_video.resolution_label,
            top_video.container_label,
            ttfp_ms,
            fast_ms,
            (fast_size as f64 / 1_048_576.0) / (fast_ms.max(1) as f64 / 1000.0),
            fast_size,
            progress_count,
            old_ms,
            old_ms as f64 / fast_ms.max(1) as f64
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
