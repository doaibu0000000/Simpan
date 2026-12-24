import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  BatchUrlParseReport,
  ClearFinishedTasksResponse,
  DependencyHealthReport,
  DownloadDirValidation,
  DownloadProgress,
  DownloadStatusEvent,
  DownloadTask,
  EnqueueBatchPayload,
  EnqueueBatchResponse,
  EnqueueDownloadResponse,
  FetchMediaInfoResponse,
  FetchPlaylistInfoResponse,
  HistoryActionResponse,
  HistoryFilter,
  HistoryQueryResult,
  OpenActionResponse,
  PingResponse,
  PlatformDetectionResponse,
  QueueActionResponse,
  QueueSnapshot,
  SettingsResponse,
  StartDownloadPayload,
  StartDownloadResponse,
  YtDlpUpdateActionResult,
  YtDlpUpdateStatus,
} from "../types";

export const DOWNLOAD_PROGRESS_EVENT = "download://progress";
export const DOWNLOAD_STATUS_EVENT = "download://status";
export const DOWNLOAD_QUEUE_UPDATED_EVENT = "download://queue-updated";

/**
 * Mengecek apakah kode sedang berjalan di dalam runtime desktop Tauri
 * (bukan sekadar preview Vite di browser biasa).
 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Menguji konektivitas dasar antara frontend React dan backend Rust.
 */
export async function pingBackend(): Promise<PingResponse> {
  return invoke<PingResponse>("ping");
}

/**
 * Memeriksa status ketersediaan dan versi binary eksternal (`yt-dlp` & `ffmpeg`).
 */
export async function checkDependencies(): Promise<DependencyHealthReport> {
  return invoke<DependencyHealthReport>("check_dependencies");
}

/**
 * Memeriksa status kesegaran versi `yt-dlp` (CalVer) dan rekomendasi perintah pembaruan.
 */
export async function checkYtDlpUpdateStatus(): Promise<YtDlpUpdateStatus> {
  return invoke<YtDlpUpdateStatus>("check_ytdlp_update_status");
}

/**
 * Menjalankan helper pembaruan `yt-dlp -U` secara async dengan timeout aman di backend Rust.
 */
export async function runYtDlpUpdate(): Promise<YtDlpUpdateActionResult> {
  return invoke<YtDlpUpdateActionResult>("run_ytdlp_update");
}

/**
 * Mendeteksi dan menormalisasi URL publik dari 7 platform yang didukung Simpan.
 */
export async function detectPlatform(
  url: string,
): Promise<PlatformDetectionResponse> {
  return invoke<PlatformDetectionResponse>("detect_platform", { url });
}

/**
 * Mem-parsing, menormalisasi, dan mendeduplikasi beberapa URL sekaligus (per baris).
 */
export async function detectBatchPlatforms(
  rawText: string,
): Promise<BatchUrlParseReport> {
  return invoke<BatchUrlParseReport>("detect_batch_platforms", { rawText });
}

/**
 * Mengambil metadata media publik, daftar format, subtitle, dan preset kualitas
 * melalui engine `yt-dlp --dump-json` di backend Rust.
 */
export async function fetchMediaInfo(
  url: string,
): Promise<FetchMediaInfoResponse> {
  return invoke<FetchMediaInfoResponse>("fetch_media_info", { url });
}

/**
 * Mengambil daftar item video dari playlist publik YouTube melalui `yt-dlp --flat-playlist`.
 */
export async function fetchPlaylistInfo(
  url: string,
): Promise<FetchPlaylistInfoResponse> {
  return invoke<FetchPlaylistInfoResponse>("fetch_playlist_info", { url });
}

/**
 * Memulai unduhan di backend Rust dan menerima `taskId` segera sementara progress
 * dialirkan lewat event `download://progress` & `download://status`.
 */
export async function startDownload(
  payload: StartDownloadPayload,
): Promise<StartDownloadResponse> {
  return invoke<StartDownloadResponse>("start_download", { payload });
}

/**
 * Berlangganan event progress unduhan real-time dari Tauri Emitter.
 */
export async function listenDownloadProgress(
  handler: (progress: DownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<DownloadProgress>(DOWNLOAD_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}

/**
 * Berlangganan event perubahan status unduhan (downloading, muxing, completed, failed).
 */
export async function listenDownloadStatus(
  handler: (statusEvent: DownloadStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<DownloadStatusEvent>(DOWNLOAD_STATUS_EVENT, (event) => {
    handler(event.payload);
  });
}

/**
 * Memasukkan tugas unduhan baru ke antrean async Rust yang dibatasi Semaphore.
 */
export async function enqueueDownload(
  payload: StartDownloadPayload,
): Promise<EnqueueDownloadResponse> {
  return invoke<EnqueueDownloadResponse>("enqueue_download", { payload });
}

/**
 * Memasukkan beberapa tautan sekaligus (batch multi-baris) ke antrean async Rust.
 */
export async function enqueueBatchDownloads(
  payload: EnqueueBatchPayload,
): Promise<EnqueueBatchResponse> {
  return invoke<EnqueueBatchResponse>("enqueue_batch_downloads", { payload });
}

/**
 * Mengambil snapshot terbaru seluruh daftar antrean unduhan dan batas paralelismenya.
 */
export async function getDownloadQueue(): Promise<QueueSnapshot> {
  return invoke<QueueSnapshot>("get_download_queue");
}

/**
 * Mengambil detail satu tugas unduhan berdasarkan `taskId`.
 */
export async function getDownloadTask(
  taskId: string,
): Promise<DownloadTask | null> {
  return invoke<DownloadTask | null>("get_download_task", { taskId });
}

/**
 * Mengubah batas maksimum unduhan paralel (`1..=6`) di backend Rust.
 */
export async function setQueueConcurrency(
  maxConcurrency: number,
): Promise<QueueSnapshot> {
  return invoke<QueueSnapshot>("set_queue_concurrency", { maxConcurrency });
}

/**
 * Membatalkan tugas unduhan yang masih menunggu atau sedang berjalan di backend Rust.
 */
export async function cancelDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("cancel_download_task", { taskId });
}

/**
 * Mengulang tugas unduhan berstatus gagal atau dibatalkan memakai konfigurasi aslinya.
 */
export async function retryDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("retry_download_task", { taskId });
}

/**
 * Menghapus satu tugas berstatus terminal (selesai/gagal/dibatalkan) dari antrean Rust.
 */
export async function removeDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("remove_download_task", { taskId });
}

/**
 * Menghapus seluruh tugas berstatus terminal (selesai/gagal/dibatalkan) di antrean Rust.
 */
export async function clearFinishedTasks(): Promise<ClearFinishedTasksResponse> {
  return invoke<ClearFinishedTasksResponse>("clear_finished_tasks");
}

/**
 * Berlangganan event pembaruan snapshot antrean (`download://queue-updated`).
 */
export async function listenQueueUpdated(
  handler: (snapshot: QueueSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<QueueSnapshot>(DOWNLOAD_QUEUE_UPDATED_EVENT, (event) => {
    handler(event.payload);
  });
}

/**
 * Mengambil path folder unduhan default milik sistem dari backend Rust.
 */
export async function getDefaultDownloadDir(): Promise<string> {
  return invoke<string>("get_default_download_dir");
}

/**
 * Memvalidasi dan memastikan folder tujuan unduhan dapat ditulisi.
 */
export async function validateDownloadDir(
  path: string,
): Promise<DownloadDirValidation> {
  return invoke<DownloadDirValidation>("validate_download_dir", { path });
}

/**
 * Membuka file hasil unduhan memakai aplikasi pemutar bawaan OS melalui `tauri-plugin-opener`.
 */
export async function openDownloadedFile(
  path: string,
): Promise<OpenActionResponse> {
  return invoke<OpenActionResponse>("open_downloaded_file", { path });
}

/**
 * Menyorot file hasil unduhan di Explorer/Finder/file manager sistem (atau membuka folder tujuannya).
 */
export async function revealInFolder(
  path?: string | null,
  fallbackDir?: string | null,
): Promise<OpenActionResponse> {
  return invoke<OpenActionResponse>("reveal_in_folder", {
    path: path ?? null,
    fallbackDir: fallbackDir ?? null,
  });
}

/**
 * Mengambil pengaturan aplikasi Simpan dari penyimpanan lokal `settings.json`.
 */
export async function getAppSettings(): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("get_app_settings");
}

/**
 * Memvalidasi dan menyimpan pengaturan aplikasi Simpan ke `settings.json` lokal.
 */
export async function updateAppSettings(
  settings: AppSettings,
): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("update_app_settings", { settings });
}

/**
 * Mengembalikan seluruh pengaturan aplikasi Simpan ke nilai bawaan.
 */
export async function resetAppSettings(): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("reset_app_settings");
}

/**
 * Mengambil daftar riwayat unduhan lokal dengan filter pencarian teks,
 * filter 7 platform, dan batas jumlah entri opsional.
 */
export async function getDownloadHistory(
  filter?: HistoryFilter,
): Promise<HistoryQueryResult> {
  return invoke<HistoryQueryResult>("get_download_history", {
    filter: filter ?? null,
  });
}

/**
 * Menghapus satu entri riwayat unduhan lokal berdasarkan `entryId`.
 */
export async function deleteHistoryEntry(
  entryId: string,
): Promise<HistoryActionResponse> {
  return invoke<HistoryActionResponse>("delete_history_entry", { entryId });
}

/**
 * Menghapus seluruh entri riwayat unduhan lokal dari `history.json`.
 */
export async function clearDownloadHistory(): Promise<HistoryActionResponse> {
  return invoke<HistoryActionResponse>("clear_download_history");
}

/**
 * Membuka dialog pemilih folder sistem melalui `tauri-plugin-dialog`.
 * Mengembalikan `null` jika pengguna membatalkan atau sedang berada di luar runtime Tauri.
 */
export async function pickDownloadDirectory(
  defaultPath?: string,
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }

  const selected = await open({
    directory: true,
    multiple: false,
    defaultPath,
  });

  if (typeof selected === "string") {
    return selected;
  }

  if (Array.isArray(selected)) {
    return selected[0] ?? null;
  }

  return null;
}
