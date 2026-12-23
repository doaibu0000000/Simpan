import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  DependencyHealthReport,
  DownloadDirValidation,
  DownloadProgress,
  DownloadStatusEvent,
  FetchMediaInfoResponse,
  PingResponse,
  PlatformDetectionResponse,
  StartDownloadPayload,
  StartDownloadResponse,
} from "../types";

export const DOWNLOAD_PROGRESS_EVENT = "download://progress";
export const DOWNLOAD_STATUS_EVENT = "download://status";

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
 * Mendeteksi dan menormalisasi URL publik dari 7 platform yang didukung Simpan.
 */
export async function detectPlatform(
  url: string,
): Promise<PlatformDetectionResponse> {
  return invoke<PlatformDetectionResponse>("detect_platform", { url });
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
