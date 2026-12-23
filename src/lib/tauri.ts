import { invoke } from "@tauri-apps/api/core";
import type { DependencyHealthReport, PingResponse } from "../types";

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
