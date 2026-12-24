import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  androidCancelDownloadTask,
  androidCheckDependencies,
  androidCheckYtDlpUpdateStatus,
  androidClearDownloadHistory,
  androidClearFinishedTasks,
  androidDeleteHistoryEntry,
  androidEnqueueBatchDownloads,
  androidEnqueueDownload,
  androidFetchMediaInfo,
  androidFetchPlaylistInfo,
  androidGetAppSettings,
  androidGetDefaultDownloadDir,
  androidGetDownloadHistory,
  androidGetDownloadQueue,
  androidGetDownloadTask,
  androidListenDownloadProgress,
  androidListenDownloadStatus,
  androidListenQueueUpdated,
  androidOpenDownloadedFile,
  androidRemoveDownloadTask,
  androidResetAppSettings,
  androidRetryDownloadTask,
  androidRevealInFolder,
  androidRunYtDlpUpdate,
  androidSetQueueConcurrency,
  androidStartDownload,
  androidUpdateAppSettings,
  androidValidateDownloadDir,
  isAndroidBridge,
} from "./androidBridge";
import {
  detectBatchPlatformsInBrowser,
  detectPlatformInBrowser,
} from "./platformFallback";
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

export { isAndroidBridge, listenAndroidShareUrl } from "./androidBridge";

/**
 * Checks whether the app is running inside a native runtime (Tauri desktop or
 * Android APK host) rather than a plain browser Vite preview.
 */
export function isTauriRuntime(): boolean {
  return (
    (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) ||
    isAndroidBridge()
  );
}

/** Verifies basic IPC connectivity between the React frontend and Rust backend. */
export async function pingBackend(): Promise<PingResponse> {
  return invoke<PingResponse>("ping");
}

/** Checks installation status and version info for `yt-dlp` and `ffmpeg`. */
export async function checkDependencies(): Promise<DependencyHealthReport> {
  if (isAndroidBridge()) return androidCheckDependencies();
  return invoke<DependencyHealthReport>("check_dependencies");
}

/** Checks `yt-dlp` CalVer freshness and returns the recommended update command. */
export async function checkYtDlpUpdateStatus(): Promise<YtDlpUpdateStatus> {
  if (isAndroidBridge()) return androidCheckYtDlpUpdateStatus();
  return invoke<YtDlpUpdateStatus>("check_ytdlp_update_status");
}

/** Runs `yt-dlp -U` asynchronously in the native backend. */
export async function runYtDlpUpdate(): Promise<YtDlpUpdateActionResult> {
  if (isAndroidBridge()) return androidRunYtDlpUpdate();
  return invoke<YtDlpUpdateActionResult>("run_ytdlp_update");
}

/** Detects and normalizes a public URL across the 7 supported platforms. */
export async function detectPlatform(
  url: string,
): Promise<PlatformDetectionResponse> {
  if (isAndroidBridge()) return detectPlatformInBrowser(url);
  return invoke<PlatformDetectionResponse>("detect_platform", { url });
}

/** Parses, normalizes, and deduplicates a multi-line batch of URLs. */
export async function detectBatchPlatforms(
  rawText: string,
): Promise<BatchUrlParseReport> {
  if (isAndroidBridge()) return detectBatchPlatformsInBrowser(rawText);
  return invoke<BatchUrlParseReport>("detect_batch_platforms", { rawText });
}

/** Fetches public media metadata, formats, subtitles, and quality presets via `yt-dlp`. */
export async function fetchMediaInfo(
  url: string,
): Promise<FetchMediaInfoResponse> {
  if (isAndroidBridge()) return androidFetchMediaInfo(url);
  return invoke<FetchMediaInfoResponse>("fetch_media_info", { url });
}

/** Fetches video entries from a public YouTube playlist via `yt-dlp --flat-playlist`. */
export async function fetchPlaylistInfo(
  url: string,
): Promise<FetchPlaylistInfoResponse> {
  if (isAndroidBridge()) return androidFetchPlaylistInfo(url);
  return invoke<FetchPlaylistInfoResponse>("fetch_playlist_info", { url });
}

/** Starts a download via the native queue manager and immediately returns its `taskId`. */
export async function startDownload(
  payload: StartDownloadPayload,
): Promise<StartDownloadResponse> {
  if (isAndroidBridge()) return androidStartDownload(payload);
  return invoke<StartDownloadResponse>("start_download", { payload });
}

/** Subscribes to live download progress events emitted by the native backend. */
export async function listenDownloadProgress(
  handler: (progress: DownloadProgress) => void,
): Promise<UnlistenFn> {
  if (isAndroidBridge()) return androidListenDownloadProgress(handler);
  return listen<DownloadProgress>(DOWNLOAD_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Subscribes to download lifecycle transitions (`downloading`, `muxing`, `completed`, `failed`, `cancelled`). */
export async function listenDownloadStatus(
  handler: (statusEvent: DownloadStatusEvent) => void,
): Promise<UnlistenFn> {
  if (isAndroidBridge()) return androidListenDownloadStatus(handler);
  return listen<DownloadStatusEvent>(DOWNLOAD_STATUS_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Enqueues a single download task onto the queue. */
export async function enqueueDownload(
  payload: StartDownloadPayload,
): Promise<EnqueueDownloadResponse> {
  if (isAndroidBridge()) return androidEnqueueDownload(payload);
  return invoke<EnqueueDownloadResponse>("enqueue_download", { payload });
}

/** Enqueues multiple URLs (multi-line batch) onto the download queue. */
export async function enqueueBatchDownloads(
  payload: EnqueueBatchPayload,
): Promise<EnqueueBatchResponse> {
  if (isAndroidBridge()) return androidEnqueueBatchDownloads(payload);
  return invoke<EnqueueBatchResponse>("enqueue_batch_downloads", { payload });
}

/** Fetches the latest queue snapshot and concurrency settings. */
export async function getDownloadQueue(): Promise<QueueSnapshot> {
  if (isAndroidBridge()) return androidGetDownloadQueue();
  return invoke<QueueSnapshot>("get_download_queue");
}

/** Fetches details for a single download task by `taskId`. */
export async function getDownloadTask(
  taskId: string,
): Promise<DownloadTask | null> {
  if (isAndroidBridge()) return androidGetDownloadTask(taskId);
  return invoke<DownloadTask | null>("get_download_task", { taskId });
}

/** Updates the maximum concurrent download limit (`1..=6`). */
export async function setQueueConcurrency(
  maxConcurrency: number,
): Promise<QueueSnapshot> {
  if (isAndroidBridge()) return androidSetQueueConcurrency(maxConcurrency);
  return invoke<QueueSnapshot>("set_queue_concurrency", { maxConcurrency });
}

/** Cancels a queued or active download task cleanly. */
export async function cancelDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  if (isAndroidBridge()) return androidCancelDownloadTask(taskId);
  return invoke<QueueActionResponse>("cancel_download_task", { taskId });
}

/** Retries a failed or cancelled download task using its original request options. */
export async function retryDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  if (isAndroidBridge()) return androidRetryDownloadTask(taskId);
  return invoke<QueueActionResponse>("retry_download_task", { taskId });
}

/** Removes a finished (completed/failed/cancelled) task from the queue. */
export async function removeDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  if (isAndroidBridge()) return androidRemoveDownloadTask(taskId);
  return invoke<QueueActionResponse>("remove_download_task", { taskId });
}

/** Clears all finished tasks from the queue without deleting downloaded files. */
export async function clearFinishedTasks(): Promise<ClearFinishedTasksResponse> {
  if (isAndroidBridge()) return androidClearFinishedTasks();
  return invoke<ClearFinishedTasksResponse>("clear_finished_tasks");
}

/** Subscribes to queue snapshot updates (`download://queue-updated`). */
export async function listenQueueUpdated(
  handler: (snapshot: QueueSnapshot) => void,
): Promise<UnlistenFn> {
  if (isAndroidBridge()) return androidListenQueueUpdated(handler);
  return listen<QueueSnapshot>(DOWNLOAD_QUEUE_UPDATED_EVENT, (event) => {
    handler(event.payload);
  });
}

/** Returns the OS default downloads directory path. */
export async function getDefaultDownloadDir(): Promise<string> {
  if (isAndroidBridge()) return androidGetDefaultDownloadDir();
  return invoke<string>("get_default_download_dir");
}

/** Validates that a target download directory exists and is writable. */
export async function validateDownloadDir(
  path: string,
): Promise<DownloadDirValidation> {
  if (isAndroidBridge()) return androidValidateDownloadDir(path);
  return invoke<DownloadDirValidation>("validate_download_dir", { path });
}

/** Opens a downloaded file in the OS default media player. */
export async function openDownloadedFile(
  path: string,
): Promise<OpenActionResponse> {
  if (isAndroidBridge()) return androidOpenDownloadedFile(path);
  return invoke<OpenActionResponse>("open_downloaded_file", { path });
}

/** Reveals a downloaded file in the OS file manager (or opens its parent folder). */
export async function revealInFolder(
  path?: string | null,
  fallbackDir?: string | null,
): Promise<OpenActionResponse> {
  if (isAndroidBridge()) return androidRevealInFolder(path, fallbackDir);
  return invoke<OpenActionResponse>("reveal_in_folder", {
    path: path ?? null,
    fallbackDir: fallbackDir ?? null,
  });
}

/** Loads persisted application settings. */
export async function getAppSettings(): Promise<SettingsResponse> {
  if (isAndroidBridge()) return androidGetAppSettings();
  return invoke<SettingsResponse>("get_app_settings");
}

/** Validates and atomically persists application settings. */
export async function updateAppSettings(
  settings: AppSettings,
): Promise<SettingsResponse> {
  if (isAndroidBridge()) return androidUpdateAppSettings(settings);
  return invoke<SettingsResponse>("update_app_settings", { settings });
}

/** Resets all application settings to their defaults. */
export async function resetAppSettings(): Promise<SettingsResponse> {
  if (isAndroidBridge()) return androidResetAppSettings();
  return invoke<SettingsResponse>("reset_app_settings");
}

/** Queries local download history with optional text search, platform filter, and limit. */
export async function getDownloadHistory(
  filter?: HistoryFilter,
): Promise<HistoryQueryResult> {
  if (isAndroidBridge()) return androidGetDownloadHistory(filter);
  return invoke<HistoryQueryResult>("get_download_history", {
    filter: filter ?? null,
  });
}

/** Deletes a single entry from local download history by `entryId`. */
export async function deleteHistoryEntry(
  entryId: string,
): Promise<HistoryActionResponse> {
  if (isAndroidBridge()) return androidDeleteHistoryEntry(entryId);
  return invoke<HistoryActionResponse>("delete_history_entry", { entryId });
}

/** Clears all entries from local history (downloaded media files remain untouched). */
export async function clearDownloadHistory(): Promise<HistoryActionResponse> {
  if (isAndroidBridge()) return androidClearDownloadHistory();
  return invoke<HistoryActionResponse>("clear_download_history");
}

/**
 * Opens the native folder picker via `tauri-plugin-dialog` on desktop.
 * Returns `null` if cancelled or when running on Android / plain browser preview.
 */
export async function pickDownloadDirectory(
  defaultPath?: string,
): Promise<string | null> {
  if (!isTauriRuntime() || isAndroidBridge()) {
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
