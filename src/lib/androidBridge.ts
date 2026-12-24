/**
 * Bridge between the Simpan React frontend and the native Android Kotlin host
 * (`SimpanAndroidBridge` backed by `io.github.junkfood02.youtubedl-android`).
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  detectBatchPlatformsInBrowser,
  detectPlatformInBrowser,
} from "./platformFallback";
import { recalculateQueueSnapshot } from "./previewFixtures";
import {
  DEFAULT_APP_SETTINGS,
  readPreviewAppSettings,
  writePreviewAppSettings,
} from "./settings";
import {
  PLATFORM_LIST,
  type AppSettings,
  type CarouselMediaItem,
  type ClearFinishedTasksResponse,
  type DependencyHealthReport,
  type DownloadDirValidation,
  type DownloadProgress,
  type DownloadQualityPreset,
  type DownloadStatus,
  type DownloadStatusEvent,
  type DownloadTask,
  type EnqueueBatchPayload,
  type EnqueueBatchResponse,
  type EnqueueDownloadResponse,
  type FetchMediaInfoResponse,
  type FetchPlaylistInfoResponse,
  type FormatOption,
  type HistoryActionResponse,
  type HistoryEntry,
  type HistoryFilter,
  type HistoryQueryResult,
  type MediaInfo,
  type OpenActionResponse,
  type ParsedPlatformUrl,
  type Platform,
  type PlaylistEntry,
  type PlaylistInfo,
  type QualityPresetOption,
  type QueueActionResponse,
  type QueueSnapshot,
  type SettingsResponse,
  type StartDownloadPayload,
  type StartDownloadResponse,
  type SubtitleTrack,
  type YtDlpUpdateActionResult,
  type YtDlpUpdateStatus,
} from "../types";

export interface NativeAndroidBridge {
  getDefaultDownloadDir(): string;
  getYtDlpVersion(): string;
  getCookiesStatus?(): string;
  saveCookiesText?(content: string): boolean;
  fetchMediaInfo(requestId: string, url: string, proxyUrl: string): void;
  fetchPlaylistInfo(requestId: string, url: string, proxyUrl: string): void;
  startDownload(taskId: string, payloadJson: string): void;
  cancelDownload(taskId: string): boolean;
  updateYtDlp(requestId: string): void;
  openFile(path: string): boolean;
  openFolder(path: string): boolean;
  consumePendingShareUrl(): string;
}

declare global {
  interface Window {
    __SIMPAN_ANDROID__?: NativeAndroidBridge;
    __simpanAndroidCallback?: (
      requestId: string,
      ok: boolean,
      payload: string,
    ) => void;
    __simpanAndroidEvent?: (eventName: string, payloadJson: string) => void;
  }
}

const ANDROID_HISTORY_STORAGE_KEY = "simpan-android-history-v1";
const MAX_HISTORY_ENTRIES = 500;

interface PendingRpc {
  resolve: (value: string) => void;
  reject: (reason: Error) => void;
}

const pendingRpcs = new Map<string, PendingRpc>();
let rpcSeq = 0;

const progressListeners = new Set<(progress: DownloadProgress) => void>();
const statusListeners = new Set<(event: DownloadStatusEvent) => void>();
const queueListeners = new Set<(snapshot: QueueSnapshot) => void>();
const shareUrlListeners = new Set<(url: string) => void>();

let androidTasks: DownloadTask[] = [];
let androidConcurrency = 2;
const taskPayloads = new Map<string, StartDownloadPayload>();

/** Returns `true` when running inside the Simpan Android APK WebView host. */
export function isAndroidBridge(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.__SIMPAN_ANDROID__ === "object" &&
    window.__SIMPAN_ANDROID__ !== null
  );
}

function getNativeBridge(): NativeAndroidBridge {
  const bridge = window.__SIMPAN_ANDROID__;
  if (!bridge) {
    throw new Error("Android bridge is not available.");
  }
  return bridge;
}

function readAndroidHistory(): HistoryEntry[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(ANDROID_HISTORY_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as HistoryEntry[]) : [];
  } catch {
    return [];
  }
}

function writeAndroidHistory(entries: HistoryEntry[]): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      ANDROID_HISTORY_STORAGE_KEY,
      JSON.stringify(entries.slice(0, MAX_HISTORY_ENTRIES)),
    );
  } catch {
    // Ignore storage quota errors.
  }
}

function recordCompletedAndroidHistory(task: DownloadTask): void {
  const existing = readAndroidHistory().filter((e) => e.id !== task.id);
  const entry: HistoryEntry = {
    id: task.id,
    url: task.request.url,
    platform: task.request.platform,
    title: task.title?.trim() || task.request.url,
    uploader: null,
    thumbnailUrl: task.thumbnailUrl,
    preset: task.request.preset,
    outputDir: task.request.outputDir,
    outputPath: task.outputPath,
    filesizeBytes:
      task.progress?.totalBytes ?? task.progress?.downloadedBytes ?? null,
    downloadedAtEpochMs: Date.now(),
  };
  writeAndroidHistory([entry, ...existing]);
}

function emitQueueSnapshot(): void {
  const snapshot = recalculateQueueSnapshot(androidTasks, androidConcurrency);
  for (const listener of queueListeners) {
    listener(snapshot);
  }
}

function ensureGlobalAndroidHandlers(): void {
  if (typeof window === "undefined") return;

  if (!window.__simpanAndroidCallback) {
    window.__simpanAndroidCallback = (
      requestId: string,
      ok: boolean,
      payload: string,
    ) => {
      const pending = pendingRpcs.get(requestId);
      if (!pending) return;
      pendingRpcs.delete(requestId);
      if (ok) {
        pending.resolve(payload);
      } else {
        pending.reject(new Error(payload || "Android engine request failed."));
      }
    };
  }

  if (!window.__simpanAndroidEvent) {
    window.__simpanAndroidEvent = (eventName: string, payloadJson: string) => {
      if (eventName === "simpan://share-url") {
        const trimmed = payloadJson.trim();
        if (trimmed) {
          for (const listener of shareUrlListeners) {
            listener(trimmed);
          }
        }
        return;
      }

      let data: Record<string, unknown>;
      try {
        data = JSON.parse(payloadJson) as Record<string, unknown>;
      } catch {
        return;
      }

      if (eventName === "download://progress") {
        const progress: DownloadProgress = {
          taskId: String(data.taskId ?? ""),
          percent: Number(data.percent ?? 0),
          downloadedBytes: Number(data.downloadedBytes ?? 0),
          totalBytes:
            typeof data.totalBytes === "number" ? data.totalBytes : null,
          speedBytesPerSec:
            typeof data.speedBytesPerSec === "number"
              ? data.speedBytesPerSec
              : null,
          etaSeconds:
            typeof data.etaSeconds === "number" ? data.etaSeconds : null,
        };
        androidTasks = androidTasks.map((task) =>
          task.id === progress.taskId
            ? { ...task, progress, updatedAtEpochMs: Date.now() }
            : task,
        );
        for (const listener of progressListeners) {
          listener(progress);
        }
        return;
      }

      if (eventName === "download://status") {
        const statusEvent: DownloadStatusEvent = {
          taskId: String(data.taskId ?? ""),
          status: (data.status as DownloadStatus) ?? "failed",
          outputPath:
            typeof data.outputPath === "string" && data.outputPath.length > 0
              ? data.outputPath
              : null,
          errorMessage:
            typeof data.errorMessage === "string" && data.errorMessage.length > 0
              ? data.errorMessage
              : null,
          postprocessor:
            typeof data.postprocessor === "string" ? data.postprocessor : null,
        };

        let completedTask: DownloadTask | null = null;
        androidTasks = androidTasks.map((task) => {
          if (task.id !== statusEvent.taskId) return task;
          const updated: DownloadTask = {
            ...task,
            status: statusEvent.status,
            outputPath: statusEvent.outputPath ?? task.outputPath,
            errorMessage:
              statusEvent.status === "failed"
                ? (statusEvent.errorMessage ?? task.errorMessage)
                : statusEvent.status === "completed" ||
                    statusEvent.status === "cancelled"
                  ? null
                  : task.errorMessage,
            updatedAtEpochMs: Date.now(),
          };
          if (statusEvent.status === "completed") {
            completedTask = updated;
          }
          return updated;
        });

        if (completedTask) {
          recordCompletedAndroidHistory(completedTask);
        }

        for (const listener of statusListeners) {
          listener(statusEvent);
        }
        emitQueueSnapshot();
      }
    };
  }
}

function invokeAndroidRpc(
  starter: (requestId: string) => void,
): Promise<string> {
  ensureGlobalAndroidHandlers();
  const requestId = `req-${Date.now()}-${++rpcSeq}`;
  return new Promise<string>((resolve, reject) => {
    pendingRpcs.set(requestId, { resolve, reject });
    try {
      starter(requestId);
    } catch (err) {
      pendingRpcs.delete(requestId);
      reject(err instanceof Error ? err : new Error(String(err)));
    }
  });
}

// ============================================================================
// yt-dlp JSON Normalizers (shared between Android bridge & unit tests)
// ============================================================================

interface RawYtDlpJson {
  id?: string;
  title?: string;
  description?: string;
  uploader?: string;
  channel?: string;
  creator?: string;
  duration?: number;
  thumbnail?: string;
  thumbnails?: Array<{ url?: string; width?: number; height?: number }>;
  webpage_url?: string;
  url?: string;
  ext?: string;
  height?: number;
  width?: number;
  formats?: Array<{
    format_id?: string;
    ext?: string;
    width?: number;
    height?: number;
    fps?: number;
    vcodec?: string;
    acodec?: string;
    filesize?: number;
    filesize_approx?: number;
    tbr?: number;
    abr?: number;
    format_note?: string;
  }>;
  subtitles?: Record<string, Array<{ name?: string; ext?: string }>>;
  automatic_captions?: Record<string, Array<{ name?: string; ext?: string }>>;
  entries?: Array<RawYtDlpJson | null>;
}

function estimateBestSize(
  formats: FormatOption[],
  maxHeight: number | null,
): number | null {
  const videoCandidates = formats.filter((f) => {
    if (!f.hasVideo || f.isAudioOnly) return false;
    if (maxHeight == null) return true;
    const match = f.resolution?.match(/^(\d+)p$/);
    return match ? Number(match[1]) <= maxHeight : true;
  });
  const bestVideo = videoCandidates[0];
  const bestAudio = formats.find((f) => f.isAudioOnly && f.filesizeBytes);
  if (!bestVideo?.filesizeBytes) return null;
  if (bestVideo.hasAudio || !bestAudio?.filesizeBytes) {
    return bestVideo.filesizeBytes;
  }
  return bestVideo.filesizeBytes + bestAudio.filesizeBytes;
}

const NON_MEDIA_EXTS = new Set([
  "mhtml",
  "jpg",
  "jpeg",
  "png",
  "webp",
  "vtt",
  "srt",
  "json",
  "ttml",
]);
const VIDEO_EXTS = new Set(["mp4", "webm", "mkv", "mov", "flv", "3gp", "gif", "m3u8"]);
const AUDIO_EXTS = new Set(["m4a", "mp3", "opus", "ogg", "aac", "wav", "flac"]);

function pickBestThumbnail(item?: RawYtDlpJson | null): string | null {
  if (!item) return null;
  if (item.thumbnail?.trim()) return item.thumbnail.trim();
  const list = item.thumbnails ?? [];
  let bestUrl: string | null = null;
  let bestWidth = -1;
  for (const thumb of list) {
    const u = thumb?.url?.trim();
    if (!u) continue;
    const w = typeof thumb.width === "number" ? thumb.width : 0;
    if (w >= bestWidth) {
      bestWidth = w;
      bestUrl = u;
    }
  }
  return bestUrl;
}

/** Parses raw `yt-dlp --dump-single-json` (or NDJSON) output into Simpan's `FetchMediaInfoResponse`. */
export function parseYtDlpMetadataJson(
  rawJson: string,
  parsedUrl: ParsedPlatformUrl,
): FetchMediaInfoResponse {
  const trimmed = rawJson.trim();
  const jsonLines = trimmed
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith("{"));

  if (jsonLines.length === 0) {
    return {
      ok: false,
      media: null,
      presets: [],
      carouselItems: [],
      parsedUrl,
      error: {
        code: "invalid_metadata_json",
        message: "Metadata from yt-dlp could not be parsed.",
        isRetryable: true,
      },
    };
  }

  let root: RawYtDlpJson;
  try {
    if (jsonLines.length === 1) {
      root = JSON.parse(jsonLines[0]) as RawYtDlpJson;
    } else {
      const parsedEntries = jsonLines.map((line) => JSON.parse(line) as RawYtDlpJson);
      const first = parsedEntries[0] ?? {};
      root = { ...first, entries: parsedEntries };
    }
  } catch (err) {
    return {
      ok: false,
      media: null,
      presets: [],
      carouselItems: [],
      parsedUrl,
      error: {
        code: "invalid_metadata_json",
        message:
          err instanceof Error ? err.message : "Invalid JSON from yt-dlp.",
        isRetryable: true,
      },
    };
  }

  const validEntries = (root.entries ?? []).filter(
    (entry): entry is RawYtDlpJson => Boolean(entry),
  );
  const carouselItems: CarouselMediaItem[] =
    validEntries.length > 1
      ? validEntries.map((entry, idx) => ({
          index: idx + 1,
          id: entry.id ?? `${parsedUrl.contentId ?? "item"}-${idx + 1}`,
          title: entry.title?.trim() || `Item #${idx + 1}`,
          url: entry.webpage_url || entry.url || parsedUrl.normalizedUrl,
          kind: "video",
          durationSeconds:
            typeof entry.duration === "number" && Number.isFinite(entry.duration)
              ? Math.round(entry.duration)
              : null,
          thumbnailUrl: pickBestThumbnail(entry) ?? pickBestThumbnail(root),
          resolution:
            typeof entry.height === "number" && entry.height > 0
              ? `${entry.height}p`
              : null,
          extension: entry.ext ?? "mp4",
        }))
      : [];

  const primary = validEntries[0] ?? root;
  const rawFormats = primary.formats ?? root.formats ?? [];

  const formats: FormatOption[] = rawFormats
    .filter((f) => {
      if (!f.format_id) return false;
      const extLower = (f.ext ?? "").toLowerCase();
      if (NON_MEDIA_EXTS.has(extLower)) return false;
      if (f.format_note?.toLowerCase().includes("storyboard")) return false;
      return true;
    })
    .map((f) => {
      const extLower = (f.ext ?? "").toLowerCase();
      const vcodecLower = f.vcodec?.toLowerCase();
      const acodecLower = f.acodec?.toLowerCase();
      const hasDims =
        (typeof f.height === "number" && f.height > 0) ||
        (typeof f.width === "number" && f.width > 0);
      const hasVideo =
        vcodecLower === "none"
          ? false
          : Boolean(
              (vcodecLower && vcodecLower !== "unknown") ||
                hasDims ||
                VIDEO_EXTS.has(extLower),
            );
      const hasAudio =
        acodecLower === "none"
          ? false
          : Boolean(
              (acodecLower && acodecLower !== "unknown") ||
                AUDIO_EXTS.has(extLower) ||
                (!vcodecLower && VIDEO_EXTS.has(extLower) && extLower !== "gif"),
            );
      const isAudioOnly = !hasVideo && hasAudio;
      const dim =
        typeof f.height === "number" && f.height > 0
          ? Math.min(f.height, f.width && f.width > 0 ? f.width : f.height)
          : null;
      const resolution = dim ? `${dim}p` : null;
      const ext = extLower || (isAudioOnly ? "m4a" : "mp4");
      const size = f.filesize ?? f.filesize_approx ?? null;
      return {
        formatId: f.format_id!,
        label: isAudioOnly
          ? `Audio ${ext.toUpperCase()}${f.abr ? ` (${Math.round(f.abr)}kbps)` : ""}`
          : `${resolution ?? "Video"} ${ext.toUpperCase()}${f.fps && f.fps >= 50 ? ` (${Math.round(f.fps)}fps)` : ""}`,
        extension: ext,
        resolution,
        fps: typeof f.fps === "number" ? f.fps : null,
        filesizeBytes: typeof size === "number" && size > 0 ? size : null,
        hasVideo,
        hasAudio,
        isAudioOnly,
      };
    })
    .sort((a, b) => {
      const hA = Number(a.resolution?.replace("p", "") ?? 0);
      const hB = Number(b.resolution?.replace("p", "") ?? 0);
      return hB - hA;
    });

  const subtitles: SubtitleTrack[] = [];
  const seenLangs = new Set<string>();
  const addSubs = (
    source: RawYtDlpJson["subtitles"],
    isAutoGenerated: boolean,
  ) => {
    if (!source) return;
    for (const [lang, tracks] of Object.entries(source)) {
      if (lang === "live_chat" || seenLangs.has(lang)) continue;
      seenLangs.add(lang);
      const label = tracks?.[0]?.name || lang.toUpperCase();
      subtitles.push({ lang, label, isAutoGenerated });
    }
  };
  addSubs(primary.subtitles ?? root.subtitles, false);
  addSubs(primary.automatic_captions ?? root.automatic_captions, true);

  const audioSize =
    formats.find((f) => f.isAudioOnly && f.filesizeBytes)?.filesizeBytes ?? null;
  const maxHeight = formats.reduce((acc, f) => {
    const h = Number(f.resolution?.replace("p", "") ?? 0);
    return Math.max(acc, h);
  }, 0);

  const presets: QualityPresetOption[] = [
    {
      preset: { type: "best" },
      label: maxHeight > 0 ? `Best Quality (${maxHeight}p)` : "Best Quality",
      description: "Highest available video & audio quality (MP4)",
      resolution: maxHeight > 0 ? `${maxHeight}p` : null,
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: estimateBestSize(formats, null),
      matchedFormatId: formats.find((f) => f.hasVideo)?.formatId ?? null,
    },
    ...(maxHeight >= 1080
      ? [
          {
            preset: { type: "p1080" } as DownloadQualityPreset,
            label: "1080p Full HD",
            description: "Crisp 1080p MP4 video with FFmpeg audio merge",
            resolution: "1080p",
            extension: "mp4",
            isAudioOnly: false,
            estimatedFilesizeBytes: estimateBestSize(formats, 1080),
            matchedFormatId: null,
          },
        ]
      : []),
    {
      preset: { type: "p720" },
      label: "720p HD",
      description: "Balanced 720p HD MP4 video",
      resolution: "720p",
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: estimateBestSize(formats, 720),
      matchedFormatId: null,
    },
    {
      preset: { type: "p480" },
      label: "480p SD",
      description: "Compact size for mobile data savings",
      resolution: "480p",
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: estimateBestSize(formats, 480),
      matchedFormatId: null,
    },
    {
      preset: { type: "audio_mp3" },
      label: "Audio MP3",
      description: "Extract audio only to MP3 via bundled FFmpeg",
      resolution: null,
      extension: "mp3",
      isAudioOnly: true,
      estimatedFilesizeBytes: audioSize,
      matchedFormatId: null,
    },
    {
      preset: { type: "audio_m4a" },
      label: "Audio M4A",
      description: "Extract audio only to M4A (AAC) via bundled FFmpeg",
      resolution: null,
      extension: "m4a",
      isAudioOnly: true,
      estimatedFilesizeBytes: audioSize,
      matchedFormatId: null,
    },
  ];

  const title =
    primary.title?.trim() ||
    root.title?.trim() ||
    primary.description?.trim().split(/\r?\n/)[0]?.slice(0, 96) ||
    `${PLATFORM_LIST.find((p) => p.id === parsedUrl.platform)?.name ?? parsedUrl.platform} media`;

  const media: MediaInfo = {
    id: primary.id ?? parsedUrl.contentId ?? String(Date.now()),
    url: parsedUrl.normalizedUrl,
    platform: parsedUrl.platform,
    kind: carouselItems.length > 1 ? "carousel" : parsedUrl.kindHint,
    title,
    uploader:
      primary.uploader ??
      primary.channel ??
      primary.creator ??
      root.uploader ??
      null,
    durationSeconds:
      typeof primary.duration === "number" && Number.isFinite(primary.duration)
        ? Math.round(primary.duration)
        : null,
    thumbnailUrl: pickBestThumbnail(primary) ?? pickBestThumbnail(root),
    formats,
    subtitles,
  };

  return {
    ok: true,
    media,
    presets,
    carouselItems,
    parsedUrl,
    error: null,
  };
}

/** Parses raw `yt-dlp --flat-playlist --dump-single-json` output into `FetchPlaylistInfoResponse`. */
export function parseYtDlpPlaylistJson(
  rawJson: string,
  parsedUrl: ParsedPlatformUrl,
): FetchPlaylistInfoResponse {
  try {
    const root = JSON.parse(rawJson.trim()) as RawYtDlpJson;
    const rawEntries = root.entries ?? [];
    const entries: PlaylistEntry[] = rawEntries
      .filter((item): item is RawYtDlpJson => Boolean(item))
      .map((item, idx) => {
        const title = item.title?.trim() || `Video #${idx + 1}`;
        const unavailable =
          title === "[Private video]" || title === "[Deleted video]";
        const id = item.id ?? `entry-${idx + 1}`;
        const url =
          item.webpage_url ||
          (item.url?.startsWith("http")
            ? item.url
            : `https://www.youtube.com/watch?v=${id}`);
        return {
          id,
          title,
          url: unavailable ? "" : url,
          uploader: item.uploader ?? item.channel ?? root.uploader ?? null,
          durationSeconds:
            typeof item.duration === "number" && Number.isFinite(item.duration)
              ? Math.round(item.duration)
              : null,
          thumbnailUrl: item.thumbnail ?? null,
          index: idx + 1,
          isAvailable: !unavailable,
        };
      });

    const playlist: PlaylistInfo = {
      id: root.id ?? parsedUrl.playlistId ?? "playlist",
      title: root.title?.trim() || "YouTube Playlist",
      url: parsedUrl.normalizedUrl,
      uploader: root.uploader ?? root.channel ?? null,
      totalCount: entries.length,
      availableCount: entries.filter((e) => e.isAvailable).length,
      entries,
    };

    return { ok: true, playlist, parsedUrl, error: null };
  } catch (err) {
    return {
      ok: false,
      playlist: null,
      parsedUrl,
      error: {
        code: "invalid_metadata_json",
        message:
          err instanceof Error ? err.message : "Failed to parse playlist JSON.",
        isRetryable: true,
      },
    };
  }
}

// ============================================================================
// Android Bridge Command Implementations
// ============================================================================

export function androidGetCookiesConfigured(): boolean {
  if (!isAndroidBridge()) return false;
  try {
    return Boolean(getNativeBridge().getCookiesStatus?.());
  } catch {
    return false;
  }
}

export function androidSaveCookiesText(content: string): boolean {
  if (!isAndroidBridge()) return false;
  try {
    return Boolean(getNativeBridge().saveCookiesText?.(content));
  } catch {
    return false;
  }
}

export async function androidCheckDependencies(): Promise<DependencyHealthReport> {
  const version = getNativeBridge().getYtDlpVersion() || "bundled";
  return {
    allReady: true,
    platformOs: "android",
    missing: [],
    dependencies: [
      { name: "yt-dlp", installed: true, version, path: "bundled (Android)" },
      {
        name: "ffmpeg",
        installed: true,
        version: "bundled",
        path: "bundled (Android)",
      },
    ],
  };
}

export async function androidCheckYtDlpUpdateStatus(): Promise<YtDlpUpdateStatus> {
  const version = getNativeBridge().getYtDlpVersion() || null;
  return {
    installed: true,
    currentVersion: version,
    binaryPath: "bundled (Android)",
    ageDays: null,
    freshness: "current",
    isOutdated: false,
    needsAttention: false,
    installMethod: "standalone",
    platformOs: "android",
    canSelfUpdate: true,
    recommendedCommand: "In-app Update button",
    summaryMessage: "Bundled yt-dlp is ready on Android.",
  };
}

export async function androidRunYtDlpUpdate(): Promise<YtDlpUpdateActionResult> {
  try {
    const message = await invokeAndroidRpc((reqId) =>
      getNativeBridge().updateYtDlp(reqId),
    );
    return {
      ok: true,
      outcome: "updated",
      previousVersion: null,
      newVersion: getNativeBridge().getYtDlpVersion() || null,
      message: message || "yt-dlp updated successfully.",
      recommendedCommand: "In-app Update button",
      rawOutput: message,
    };
  } catch (err) {
    return {
      ok: false,
      outcome: "failed",
      previousVersion: null,
      newVersion: null,
      message: err instanceof Error ? err.message : "Failed to update yt-dlp.",
      recommendedCommand: "In-app Update button",
      rawOutput: null,
    };
  }
}

export async function androidFetchMediaInfo(
  url: string,
): Promise<FetchMediaInfoResponse> {
  const detected = detectPlatformInBrowser(url);
  if (!detected.supported || !detected.parsed) {
    return {
      ok: false,
      media: null,
      presets: [],
      carouselItems: [],
      parsedUrl: null,
      error: {
        code: "invalid_or_unsupported_url",
        message: detected.message ?? "Unsupported URL.",
        isRetryable: false,
      },
    };
  }

  const settings = readPreviewAppSettings();
  try {
    const rawJson = await invokeAndroidRpc((reqId) =>
      getNativeBridge().fetchMediaInfo(
        reqId,
        detected.parsed!.normalizedUrl,
        settings.proxyUrl ?? "",
      ),
    );
    return parseYtDlpMetadataJson(rawJson, detected.parsed);
  } catch (err) {
    return {
      ok: false,
      media: null,
      presets: [],
      carouselItems: [],
      parsedUrl: detected.parsed,
      error: {
        code: "process_failed",
        message: err instanceof Error ? err.message : "Failed to inspect URL.",
        isRetryable: true,
      },
    };
  }
}

export async function androidFetchPlaylistInfo(
  url: string,
): Promise<FetchPlaylistInfoResponse> {
  const detected = detectPlatformInBrowser(url);
  if (!detected.supported || !detected.parsed) {
    return {
      ok: false,
      playlist: null,
      parsedUrl: null,
      error: {
        code: "invalid_or_unsupported_url",
        message: detected.message ?? "Unsupported playlist URL.",
        isRetryable: false,
      },
    };
  }

  const settings = readPreviewAppSettings();
  try {
    const rawJson = await invokeAndroidRpc((reqId) =>
      getNativeBridge().fetchPlaylistInfo(
        reqId,
        detected.parsed!.normalizedUrl,
        settings.proxyUrl ?? "",
      ),
    );
    return parseYtDlpPlaylistJson(rawJson, detected.parsed);
  } catch (err) {
    return {
      ok: false,
      playlist: null,
      parsedUrl: detected.parsed,
      error: {
        code: "process_failed",
        message:
          err instanceof Error ? err.message : "Failed to inspect playlist.",
        isRetryable: true,
      },
    };
  }
}

export async function androidStartDownload(
  payload: StartDownloadPayload,
): Promise<StartDownloadResponse> {
  ensureGlobalAndroidHandlers();
  const detected = detectPlatformInBrowser(payload.url);
  const platform: Platform =
    payload.platform ?? detected.parsed?.platform ?? "youtube";
  const outputDir =
    payload.outputDir.trim() || getNativeBridge().getDefaultDownloadDir();
  const taskId = `and-${Date.now()}-${++rpcSeq}`;
  const now = Date.now();
  const settings = readPreviewAppSettings();

  const task: DownloadTask = {
    id: taskId,
    request: {
      url: detected.parsed?.normalizedUrl ?? payload.url,
      platform,
      outputDir,
      preset: payload.preset,
      embedSubtitles: Boolean(payload.embedSubtitles),
      subtitleLang: payload.subtitleLang ?? null,
    },
    title: payload.title ?? payload.url,
    thumbnailUrl: payload.thumbnailUrl ?? null,
    status: "queued",
    progress: null,
    outputPath: null,
    errorMessage: null,
    createdAtEpochMs: now,
    updatedAtEpochMs: now,
  };

  taskPayloads.set(taskId, { ...payload, outputDir, platform });
  androidTasks = [task, ...androidTasks];
  emitQueueSnapshot();

  getNativeBridge().startDownload(
    taskId,
    JSON.stringify({
      url: task.request.url,
      outputDir,
      presetType: payload.preset.type,
      formatId:
        payload.preset.type === "custom" ? payload.preset.formatId : null,
      audioQuality: payload.audioQuality ?? settings.defaultAudioQuality,
      subtitleMode: payload.subtitleMode ?? "none",
      subtitleLang: payload.subtitleLang ?? settings.defaultSubtitleLang,
      includeAutoSubtitles: Boolean(payload.includeAutoSubtitles),
      embedMetadata: payload.embedMetadata ?? settings.embedMetadata,
      embedThumbnail: payload.embedThumbnail ?? settings.embedThumbnail,
      playlistItems: payload.playlistItems ?? null,
      rateLimit: settings.downloadRateLimit ?? null,
      proxyUrl: settings.proxyUrl ?? null,
      filenameTemplate: settings.filenameTemplate,
    }),
  );

  return { ok: true, taskId, status: "queued", errorMessage: null };
}

export async function androidEnqueueDownload(
  payload: StartDownloadPayload,
): Promise<EnqueueDownloadResponse> {
  const res = await androidStartDownload(payload);
  const task = androidTasks.find((t) => t.id === res.taskId) ?? null;
  return {
    ok: res.ok,
    task,
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
    errorMessage: res.errorMessage,
  };
}

export async function androidEnqueueBatchDownloads(
  payload: EnqueueBatchPayload,
): Promise<EnqueueBatchResponse> {
  const report = detectBatchPlatformsInBrowser(payload.urls.join("\n"));
  const enqueued: DownloadTask[] = [];
  for (const item of report.valid) {
    const res = await androidStartDownload({
      url: item.parsed.normalizedUrl,
      outputDir: payload.outputDir,
      preset: payload.preset,
      platform: item.parsed.platform,
      audioQuality: payload.audioQuality,
      embedMetadata: payload.embedMetadata,
      embedThumbnail: payload.embedThumbnail,
    });
    const task = androidTasks.find((t) => t.id === res.taskId);
    if (task) enqueued.push(task);
  }
  return {
    ok: true,
    enqueued,
    skippedDuplicates: report.duplicateCount,
    failures: report.invalid.map((inv) => ({
      lineNumber: inv.lineNumber,
      url: inv.rawUrl,
      message: inv.message,
    })),
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
    errorMessage: null,
  };
}

export async function androidGetDownloadQueue(): Promise<QueueSnapshot> {
  return recalculateQueueSnapshot(androidTasks, androidConcurrency);
}

export async function androidGetDownloadTask(
  taskId: string,
): Promise<DownloadTask | null> {
  return androidTasks.find((t) => t.id === taskId) ?? null;
}

export async function androidSetQueueConcurrency(
  maxConcurrency: number,
): Promise<QueueSnapshot> {
  androidConcurrency = Math.min(6, Math.max(1, maxConcurrency));
  const snap = recalculateQueueSnapshot(androidTasks, androidConcurrency);
  emitQueueSnapshot();
  return snap;
}

export async function androidCancelDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  getNativeBridge().cancelDownload(taskId);
  androidTasks = androidTasks.map((t) =>
    t.id === taskId
      ? { ...t, status: "cancelled", updatedAtEpochMs: Date.now() }
      : t,
  );
  emitQueueSnapshot();
  return {
    ok: true,
    task: androidTasks.find((t) => t.id === taskId) ?? null,
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
    errorMessage: null,
  };
}

export async function androidRetryDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  const prevPayload = taskPayloads.get(taskId);
  if (!prevPayload) {
    return {
      ok: false,
      task: null,
      queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
      errorMessage: "Original download configuration not found.",
    };
  }
  androidTasks = androidTasks.filter((t) => t.id !== taskId);
  const res = await androidStartDownload(prevPayload);
  return {
    ok: res.ok,
    task: androidTasks.find((t) => t.id === res.taskId) ?? null,
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
    errorMessage: res.errorMessage,
  };
}

export async function androidRemoveDownloadTask(
  taskId: string,
): Promise<QueueActionResponse> {
  androidTasks = androidTasks.filter((t) => t.id !== taskId);
  taskPayloads.delete(taskId);
  emitQueueSnapshot();
  return {
    ok: true,
    task: null,
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
    errorMessage: null,
  };
}

export async function androidClearFinishedTasks(): Promise<ClearFinishedTasksResponse> {
  const before = androidTasks.length;
  androidTasks = androidTasks.filter(
    (t) =>
      t.status !== "completed" &&
      t.status !== "failed" &&
      t.status !== "cancelled",
  );
  const removedCount = before - androidTasks.length;
  emitQueueSnapshot();
  return {
    ok: true,
    removedCount,
    queue: recalculateQueueSnapshot(androidTasks, androidConcurrency),
  };
}

export async function androidGetDefaultDownloadDir(): Promise<string> {
  return getNativeBridge().getDefaultDownloadDir();
}

export async function androidValidateDownloadDir(
  path: string,
): Promise<DownloadDirValidation> {
  return {
    valid: Boolean(path.trim()),
    normalizedPath: path.trim() || getNativeBridge().getDefaultDownloadDir(),
    writable: true,
    message: null,
  };
}

export async function androidOpenDownloadedFile(
  path: string,
): Promise<OpenActionResponse> {
  const ok = getNativeBridge().openFile(path);
  return {
    ok,
    targetPath: path,
    message: ok ? null : "Unable to open media file on Android.",
  };
}

export async function androidRevealInFolder(
  path?: string | null,
  fallbackDir?: string | null,
): Promise<OpenActionResponse> {
  const target = fallbackDir || path || getNativeBridge().getDefaultDownloadDir();
  const ok = getNativeBridge().openFolder(target);
  return {
    ok,
    targetPath: target,
    message: ok ? null : "Unable to open Downloads folder.",
  };
}

export async function androidGetAppSettings(): Promise<SettingsResponse> {
  const settings = readPreviewAppSettings();
  return {
    ok: true,
    settings,
    configPath: "Android App Storage",
    errorMessage: null,
  };
}

export async function androidUpdateAppSettings(
  settings: AppSettings,
): Promise<SettingsResponse> {
  writePreviewAppSettings(settings);
  return {
    ok: true,
    settings,
    configPath: "Android App Storage",
    errorMessage: null,
  };
}

export async function androidResetAppSettings(): Promise<SettingsResponse> {
  writePreviewAppSettings(DEFAULT_APP_SETTINGS);
  return {
    ok: true,
    settings: DEFAULT_APP_SETTINGS,
    configPath: "Android App Storage",
    errorMessage: null,
  };
}

export async function androidGetDownloadHistory(
  filter?: HistoryFilter,
): Promise<HistoryQueryResult> {
  const all = readAndroidHistory();
  const counts: Record<Platform, number> = {
    tiktok: 0,
    youtube: 0,
    instagram: 0,
    facebook: 0,
    x: 0,
    pinterest: 0,
    threads: 0,
  };
  for (const item of all) {
    counts[item.platform] = (counts[item.platform] ?? 0) + 1;
  }
  const needle = filter?.query?.trim().toLowerCase() ?? "";
  const filtered = all.filter((entry) => {
    if (filter?.platform && entry.platform !== filter.platform) return false;
    if (!needle) return true;
    return (
      entry.title.toLowerCase().includes(needle) ||
      entry.url.toLowerCase().includes(needle) ||
      entry.platform.toLowerCase().includes(needle)
    );
  });
  return {
    entries: filter?.limit ? filtered.slice(0, filter.limit) : filtered,
    totalCount: all.length,
    filteredCount: filtered.length,
    platformCounts: counts,
  };
}

export async function androidDeleteHistoryEntry(
  entryId: string,
): Promise<HistoryActionResponse> {
  const next = readAndroidHistory().filter((e) => e.id !== entryId);
  writeAndroidHistory(next);
  return {
    ok: true,
    removedCount: 1,
    totalCount: next.length,
    historyPath: "Android App Storage",
    errorMessage: null,
  };
}

export async function androidClearDownloadHistory(): Promise<HistoryActionResponse> {
  const prevLen = readAndroidHistory().length;
  writeAndroidHistory([]);
  return {
    ok: true,
    removedCount: prevLen,
    totalCount: 0,
    historyPath: "Android App Storage",
    errorMessage: null,
  };
}

export async function androidListenDownloadProgress(
  handler: (progress: DownloadProgress) => void,
): Promise<UnlistenFn> {
  ensureGlobalAndroidHandlers();
  progressListeners.add(handler);
  return () => {
    progressListeners.delete(handler);
  };
}

export async function androidListenDownloadStatus(
  handler: (statusEvent: DownloadStatusEvent) => void,
): Promise<UnlistenFn> {
  ensureGlobalAndroidHandlers();
  statusListeners.add(handler);
  return () => {
    statusListeners.delete(handler);
  };
}

export async function androidListenQueueUpdated(
  handler: (snapshot: QueueSnapshot) => void,
): Promise<UnlistenFn> {
  ensureGlobalAndroidHandlers();
  queueListeners.add(handler);
  return () => {
    queueListeners.delete(handler);
  };
}

/** Subscribes to URLs shared into Simpan via Android's Share Sheet (`ACTION_SEND`). */
export function listenAndroidShareUrl(
  handler: (url: string) => void,
): () => void {
  if (!isAndroidBridge()) return () => {};
  ensureGlobalAndroidHandlers();
  shareUrlListeners.add(handler);

  const pending = getNativeBridge().consumePendingShareUrl()?.trim();
  if (pending) {
    window.setTimeout(() => handler(pending), 120);
  }

  return () => {
    shareUrlListeners.delete(handler);
  };
}
