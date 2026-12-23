import { invoke } from "@tauri-apps/api/core";
import type {
  DependencyHealthReport,
  FetchMediaInfoResponse,
  PingResponse,
  PlatformDetectionResponse,
} from "../types";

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
