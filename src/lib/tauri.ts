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
 * Checks whether the app is running inside the Tauri desktop runtime
 * rather than a plain browser Vite preview.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Verifies basic IPC connectivity between the React frontend and Rust backend. */
export async function pingBackend(): Promise<PingResponse> {
  return invoke<PingResponse>("ping");
}

/** Checks installation status and version info for `yt-dlp` and `ffmpeg`. */
export async function checkDependencies(): Promise<DependencyHealthReport> {
  return invoke<DependencyHealthReport>("check_dependencies");
}

/** Checks `yt-dlp` CalVer freshness and returns the recommended update command. */
export async function checkYtDlpUpdateStatus(): Promise<YtDlpUpdateStatus> {
  return invoke<YtDlpUpdateStatus>("check_ytdlp_update_status");
}

/** Runs `yt-dlp -U` asynchronously in the Rust backend with a bounded timeout. */
export async function runYtDlpUpdate(): Promise<YtDlpUpdateActionResult> {
  return invoke<YtDlpUpdateActionResult>("run_ytdlp_update");
}

/** Detects and normalizes a public URL across the 7 supported platforms. */
export async function detectPlatform(
  url: string,
): Promise<PlatformDetectionResponse> {
  return invoke<PlatformDetectionResponse>("detect_platform", { url });
}

/** Parses, normalizes, and deduplicates a multi-line batch of URLs. */
export async function detectBatchPlatforms(
  rawText: string,
): Promise<BatchUrlParseReport> {
  return invoke<BatchUrlParseReport>("detect_batch_platforms", { rawText });
}

/** Fetches public media metadata, formats, subtitles, and quality presets via `yt-dlp --dump-json`. */
export async function fetchMediaInfo(
  url: string,
): Promise<FetchMediaInfoResponse> {
  return invoke<FetchMediaInfoResponse>("fetch_media_info", { url });
}

/** Fetches video entries from a public YouTube playlist via `yt-dlp --flat-playlist`. */
export async function fetchPlaylistInfo(
  url: string,
): Promise<FetchPlaylistInfoResponse> {
  return invoke<FetchPlaylistInfoResponse>("fetch_playlist_info", { url });
}

/** Starts a download via the Rust queue manager and immediately returns its `taskId`. */
export async function startDownload(
  payload: StartDownloadPayload,
): Promise<StartDownloadResponse> {
  return invoke<StartDownloadResponse>("start_download", { payload });
}

/** Subscribes to live download progress events emitted by the Rust backend. */
export async function listenDownloadProgress(
  handler: (progress: DownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<DownloadProgress>(DOWNLOAD_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Subscribes to download lifecycle transitions (`downloading`, `muxing`, `completed`, `failed`, `cancelled`). */
export async function listenDownloadStatus(
  handler: (statusEvent: DownloadStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<DownloadStatusEvent>(DOWNLOAD_STATUS_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Enqueues a single download task onto the Semaphore-bounded Rust queue. */
export async function enqueueDownload(
  payload: StartDownloadPayload,
): Promise<EnqueueDownloadResponse> {
  return invoke<EnqueueDownloadResponse>("enqueue_download", { payload });
}

/** Enqueues multiple URLs (multi-line batch) onto the async Rust download queue. */
export async function enqueueBatchDownloads(
  payload: EnqueueBatchPayload,
): Promise<EnqueueBatchResponse> {
  return invoke<EnqueueBatchResponse>("enqueue_batch_downloads", { payload });
}

/** Fetches the latest queue snapshot and concurrency settings. */
export async function getDownloadQueue(): Promise<QueueSnapshot> {
  return invoke<QueueSnapshot>("get_download_queue");
}

/** Fetches details for a single download task by `taskId`. */
export async function getDownloadTask(
  taskId: string,
): Promise<DownloadTask | null> {
  return invoke<DownloadTask | null>("get_download_task", { taskId });
}

/** Updates the maximum concurrent download limit (`1..=6`) in the Rust queue manager. */
export async function setQueueConcurrency(
  maxConcurrency: number,
): Promise<QueueSnapshot> {
  return invoke<QueueSnapshot>("set_queue_concurrency", { maxConcurrency });
}

/** Cancels a queued or active download task and terminates its `yt-dlp` process cleanly. */
export async function cancelDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("cancel_download_task", { taskId });
}

/** Retries a failed or cancelled download task using its original request options. */
export async function retryDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("retry_download_task", { taskId });
}

/** Removes a finished (completed/failed/cancelled) task from the in-memory queue. */
export async function removeDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  return invoke<QueueActionResponse>("remove_download_task", { taskId });
}

/** Clears all finished tasks from the in-memory queue without deleting downloaded files. */
export async function clearFinishedTasks(): Promise<ClearFinishedTasksResponse> {
  return invoke<ClearFinishedTasksResponse>("clear_finished_tasks");
}

/** Subscribes to queue snapshot updates (`download://queue-updated`). */
export async function listenQueueUpdated(
  handler: (snapshot: QueueSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<QueueSnapshot>(DOWNLOAD_QUEUE_UPDATED_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Returns the OS default downloads directory path from the Rust backend. */
export async function getDefaultDownloadDir(): Promise<string> {
  return invoke<string>("get_default_download_dir");
}

/** Validates that a target download directory exists and is writable. */
export async function validateDownloadDir(
  path: string,
): Promise<DownloadDirValidation> {
  return invoke<DownloadDirValidation>("validate_download_dir", { path });
}

/** Opens a downloaded file in the OS default media player via `tauri-plugin-opener`. */
export async function openDownloadedFile(
  path: string,
): Promise<OpenActionResponse> {
  return invoke<OpenActionResponse>("open_downloaded_file", { path });
}

/** Reveals a downloaded file in the OS file manager (or opens its parent folder). */
export async function revealInFolder(
  path?: string | null,
  fallbackDir?: string | null,
): Promise<OpenActionResponse> {
  return invoke<OpenActionResponse>("reveal_in_folder", {
    path: path ?? null,
    fallbackDir: fallbackDir ?? null,
  });
}

/** Loads persisted application settings from local `settings.json`. */
export async function getAppSettings(): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("get_app_settings");
}

/** Validates and atomically persists application settings to local `settings.json`. */
export async function updateAppSettings(
  settings: AppSettings,
): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("update_app_settings", { settings });
}

/** Resets all application settings to their defaults. */
export async function resetAppSettings(): Promise<SettingsResponse> {
  return invoke<SettingsResponse>("reset_app_settings");
}

/** Queries local download history with optional text search, platform filter, and limit. */
export async function getDownloadHistory(
  filter?: HistoryFilter,
): Promise<HistoryQueryResult> {
  return invoke<HistoryQueryResult>("get_download_history", {
    filter: filter ?? null,
  });
}

/** Deletes a single entry from local download history by `entryId`. */
export async function deleteHistoryEntry(
  entryId: string,
): Promise<HistoryActionResponse> {
  return invoke<HistoryActionResponse>("delete_history_entry", { entryId });
}

/** Clears all entries from local `history.json` (downloaded media files remain untouched). */
export async function clearDownloadHistory(): Promise<HistoryActionResponse> {
  return invoke<HistoryActionResponse>("clear_download_history");
}

/**
 * Opens the native folder picker via `tauri-plugin-dialog`.
 * Returns `null` if cancelled or when running outside Tauri.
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
