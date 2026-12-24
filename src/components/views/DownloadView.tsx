import { useCallback, useEffect, useRef, useState } from "react";
import { useDownloadEvents, useToast } from "../../hooks";
import {
  cancelDownloadTask,
  clearFinishedTasks,
  enqueueBatchDownloads,
  fetchMediaInfo,
  fetchPlaylistInfo,
  getAppSettings,
  getDefaultDownloadDir,
  isTauriRuntime,
  openDownloadedFile,
  pickDownloadDirectory,
  pingBackend,
  removeDownloadTask,
  retryDownloadTask,
  revealInFolder,
  startDownload,
  validateDownloadDir,
} from "../../lib/tauri";
import {
  PLATFORM_LIST,
  type CarouselMediaItem,
  type DownloadProgress,
  type DownloadStatus,
  type DownloadStatusEvent,
  type MediaFetchErrorPayload,
  type MediaInfo,
  type ParsedPlatformUrl,
  type Platform,
  type PlaylistInfo,
  type QualityPresetOption,
} from "../../types";
import {
  ActiveDownloadCard,
  type ActiveDownloadItem,
} from "../ActiveDownloadCard";
import {
  BatchUrlInput,
  type BatchEnqueueSubmission,
} from "../BatchUrlInput";
import { FormatSelector, type FormatSelection } from "../FormatSelector";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  CloseIcon,
  FolderIcon,
  HelpCircleIcon,
  LinkIcon,
  ListPlusIcon,
} from "../Icons";
import { InspectErrorAlert } from "../InspectErrorAlert";
import { MediaPreviewCard } from "../MediaPreviewCard";
import { MediaPreviewSkeleton } from "../MediaPreviewSkeleton";
import {
  MultiMediaPicker,
  type MultiMediaDownloadSubmission,
} from "../MultiMediaPicker";
import {
  PlaylistPicker,
  type PlaylistDownloadSubmission,
} from "../PlaylistPicker";
import { SmartUrlInput } from "../SmartUrlInput";

type IpcTone = "idle" | "success" | "warning";
type UrlInputMode = "single" | "batch";

const BROWSER_PREVIEW_DIR = "~/Downloads/Simpan";

interface BufferedDownloadEvents {
  progress?: DownloadProgress;
  statusEvent?: DownloadStatusEvent;
}

interface DownloadRetrySpec {
  media: MediaInfo;
  selection: FormatSelection;
  targetDir: string;
}

function isTerminalStatus(status: DownloadStatus): boolean {
  return status === "completed" || status === "failed" || status === "cancelled";
}

function sanitizePreviewFilename(rawTitle: string, fallback: string): string {
  const cleaned = rawTitle
    .replace(/[<>:"/\\|?*]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 64);
  return cleaned || fallback;
}

function applyStatusEventToItem(
  item: ActiveDownloadItem,
  event: DownloadStatusEvent,
): ActiveDownloadItem {
  if (event.status === "queued") {
    return {
      ...item,
      status: "queued",
      progress: null,
      outputPath: null,
      postprocessor: null,
      errorMessage: null,
    };
  }

  const nextProgress: DownloadProgress | null =
    event.status === "completed"
      ? {
          taskId: event.taskId,
          percent: 100,
          downloadedBytes:
            item.progress?.totalBytes ?? item.progress?.downloadedBytes ?? 0,
          totalBytes:
            item.progress?.totalBytes ?? item.progress?.downloadedBytes ?? null,
          speedBytesPerSec: null,
          etaSeconds: 0,
        }
      : event.status === "muxing" && item.progress
        ? {
            ...item.progress,
            percent: Math.max(item.progress.percent, 100),
            speedBytesPerSec: null,
            etaSeconds: 0,
          }
        : event.status === "cancelled" && item.progress
          ? {
              ...item.progress,
              speedBytesPerSec: null,
              etaSeconds: null,
            }
          : item.progress;

  return {
    ...item,
    status: event.status,
    outputPath: event.outputPath ?? item.outputPath,
    postprocessor: event.postprocessor ?? item.postprocessor,
    errorMessage:
      event.status === "failed"
        ? (event.errorMessage ?? item.errorMessage)
        : event.status === "cancelled" || event.status === "completed"
          ? null
          : event.errorMessage,
    progress: nextProgress,
  };
}

function formatSelectionCardLabel(selection: FormatSelection): string {
  if (selection.subtitleMode === "none" || !selection.subtitleLang) {
    return selection.label;
  }
  const modeTag = selection.subtitleMode === "srt_file" ? ".SRT" : "Embed";
  return `${selection.label} • CC ${selection.subtitleLang} (${modeTag})`;
}

function buildBrowserPreviewSample(parsed: ParsedPlatformUrl): {
  media: MediaInfo;
  presets: QualityPresetOption[];
  carouselItems: CarouselMediaItem[];
} {
  const platformName =
    PLATFORM_LIST.find((item) => item.id === parsed.platform)?.name ??
    parsed.platform;
  const contentId = parsed.contentId ?? "preview-001";

  const media: MediaInfo = {
    id: contentId,
    url: parsed.normalizedUrl,
    platform: parsed.platform,
    kind: parsed.kindHint,
    title: `Contoh Pratinjau Publik ${platformName} (${contentId})`,
    uploader: `Kreator ${platformName}`,
    durationSeconds: 184,
    thumbnailUrl: null,
    formats: [
      {
        formatId: "137",
        label: "1080p MP4 (60fps)",
        extension: "mp4",
        resolution: "1080p",
        fps: 60,
        filesizeBytes: 24_800_000,
        hasVideo: true,
        hasAudio: false,
        isAudioOnly: false,
      },
      {
        formatId: "22",
        label: "720p MP4",
        extension: "mp4",
        resolution: "720p",
        fps: 30,
        filesizeBytes: 14_200_000,
        hasVideo: true,
        hasAudio: true,
        isAudioOnly: false,
      },
      {
        formatId: "140",
        label: "Audio M4A (128kbps)",
        extension: "m4a",
        resolution: null,
        fps: null,
        filesizeBytes: 3_100_000,
        hasVideo: false,
        hasAudio: true,
        isAudioOnly: true,
      },
    ],
    subtitles: [
      { lang: "id", label: "Indonesian", isAutoGenerated: false },
      { lang: "en", label: "English", isAutoGenerated: false },
      { lang: "ja", label: "Japanese", isAutoGenerated: true },
    ],
  };

  const isTikTok = parsed.platform === "tiktok";
  const isPinterest = parsed.platform === "pinterest";
  const isX = parsed.platform === "x";
  const isFacebook = parsed.platform === "facebook";
  const presets: QualityPresetOption[] = [
    {
      preset: { type: "best" },
      label: isTikTok ? "Terbaik Vertikal (1080p)" : "Kualitas Terbaik (1080p)",
      description: isTikTok
        ? "Video vertikal TikTok kualitas tertinggi (MP4 H.264)"
        : isPinterest
          ? "Video Pin publik kualitas tertinggi (MP4 H.264)"
          : isX
            ? "Video publik X (Twitter) kualitas tertinggi (MP4)"
            : isFacebook
              ? "Video / Reel publik Facebook kualitas tertinggi (MP4)"
              : "Otomatis memilih video & audio kualitas tertinggi",
      resolution: "1080p",
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: isTikTok ? 9_400_000 : 27_900_000,
      matchedFormatId: "137",
    },
    {
      preset: { type: "p720" },
      label: isTikTok ? "720p Vertikal" : "720p HD",
      description: isTikTok
        ? "Video vertikal 9:16 (720x1280) hemat kuota (MP4)"
        : "Video 720p HD (MP4)",
      resolution: "720p",
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: isTikTok ? 5_200_000 : 14_200_000,
      matchedFormatId: "22",
    },
    {
      preset: { type: "audio_mp3" },
      label: isTikTok ? "Sound TikTok MP3" : "Audio MP3",
      description: isTikTok
        ? "Ekstrak sound publik TikTok ke MP3 dengan metadata & penamaan rapi"
        : "Ekstrak audio saja ke format MP3 via FFmpeg",
      resolution: null,
      extension: "mp3",
      isAudioOnly: true,
      estimatedFilesizeBytes: 3_100_000,
      matchedFormatId: "140",
    },
    {
      preset: { type: "audio_m4a" },
      label: isTikTok ? "Sound TikTok M4A" : "Audio M4A",
      description: isTikTok
        ? "Ekstrak sound publik TikTok ke M4A (AAC) dengan metadata & cover"
        : "Ekstrak audio saja ke format M4A (AAC)",
      resolution: null,
      extension: "m4a",
      isAudioOnly: true,
      estimatedFilesizeBytes: 3_100_000,
      matchedFormatId: "140",
    },
  ];

  const carouselItems: CarouselMediaItem[] =
    parsed.platform === "instagram" && parsed.kindHint === "carousel"
      ? [
          {
            index: 1,
            id: `${contentId}-clip-1`,
            title: "Klip Pembuka — Panorama Pagi",
            url: parsed.normalizedUrl,
            kind: "video",
            durationSeconds: 16,
            thumbnailUrl: null,
            resolution: "1080p",
            extension: "mp4",
          },
          {
            index: 2,
            id: `${contentId}-clip-2`,
            title: "Klip Kedua — Highlight Perjalanan",
            url: parsed.normalizedUrl,
            kind: "video",
            durationSeconds: 24,
            thumbnailUrl: null,
            resolution: "1080p",
            extension: "mp4",
          },
          {
            index: 3,
            id: `${contentId}-clip-3`,
            title: "Klip Penutup — Sunset & Behind the Scenes",
            url: parsed.normalizedUrl,
            kind: "video",
            durationSeconds: 12,
            thumbnailUrl: null,
            resolution: "720p",
            extension: "mp4",
          },
        ]
      : parsed.platform === "threads"
        ? [
            {
              index: 1,
              id: `${contentId}-th-1`,
              title: "Threads Klip #1 — Demo Fitur Utama",
              url: parsed.normalizedUrl,
              kind: "video",
              durationSeconds: 19,
              thumbnailUrl: null,
              resolution: "1080p",
              extension: "mp4",
            },
            {
              index: 2,
              id: `${contentId}-th-2`,
              title: "Threads Klip #2 — Perbandingan Hasil Akhir",
              url: parsed.normalizedUrl,
              kind: "video",
              durationSeconds: 14,
              thumbnailUrl: null,
              resolution: "720p",
              extension: "mp4",
            },
          ]
        : [];

  if (carouselItems.length > 1) {
    media.kind = "carousel";
  }

  return { media, presets, carouselItems };
}

function buildBrowserPreviewPlaylist(parsed: ParsedPlatformUrl): PlaylistInfo {
  const listId = parsed.playlistId ?? parsed.contentId ?? "PLSimpanPreview01";
  const playlistUrl = `https://www.youtube.com/playlist?list=${listId}`;

  return {
    id: listId,
    title: `Contoh Playlist Publik YouTube (${listId})`,
    url: playlistUrl,
    uploader: "Simpan Academy",
    totalCount: 5,
    availableCount: 4,
    entries: [
      {
        id: "dQw4w9WgXcQ",
        title: "Bagian 1 — Pengenalan Tauri v2 & Rust",
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        uploader: "Simpan Academy",
        durationSeconds: 312,
        thumbnailUrl: null,
        index: 1,
        isAvailable: true,
      },
      {
        id: "jNQXAC9IVRw",
        title: "Bagian 2 — Manajemen Antrean Async Tokio Semaphore",
        url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        uploader: "Simpan Academy",
        durationSeconds: 485,
        thumbnailUrl: null,
        index: 2,
        isAvailable: true,
      },
      {
        id: "unavailable-3",
        title: "[Private video]",
        url: "",
        uploader: null,
        durationSeconds: null,
        thumbnailUrl: null,
        index: 3,
        isAvailable: false,
      },
      {
        id: "aqz-KE-bpKQ",
        title: "Bagian 4 — Ekstraksi Audio MP3/M4A & Subtitle SRT",
        url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
        uploader: "Simpan Academy",
        durationSeconds: 268,
        thumbnailUrl: null,
        index: 4,
        isAvailable: true,
      },
      {
        id: "jfKfPfyJRdk",
        title: "Bagian 5 — Optimasi Pengemasan Aplikasi Desktop",
        url: "https://www.youtube.com/watch?v=jfKfPfyJRdk",
        uploader: "Simpan Academy",
        durationSeconds: 540,
        thumbnailUrl: null,
        index: 5,
        isAvailable: true,
      },
    ],
  };
}

export interface DownloadViewProps {
  /** Membuka modal matriks 7 platform, contoh URL, dan tips penggunaan. */
  onOpenPlatformGuide?: () => void;
  /** Permintaan eksternal untuk memasukkan contoh URL ke input tautan tunggal. */
  exampleUrlRequest?: { url: string; seq: number } | null;
  /** Permintaan eksternal untuk menempel teks multi-baris langsung ke mode Batch. */
  batchPasteRequest?: { rawText: string; seq: number } | null;
  /** Penanda urutan untuk memfokuskan input URL aktif melalui pintasan keyboard. */
  focusInputSeq?: number;
  /** Folder unduhan default dari pengaturan lokal (`settings.json`). */
  preferredDownloadDir?: string | null;
}

export function DownloadView({
  onOpenPlatformGuide,
  exampleUrlRequest = null,
  batchPasteRequest = null,
  focusInputSeq = 0,
  preferredDownloadDir = null,
}: DownloadViewProps = {}) {
  const isDesktopRuntime = isTauriRuntime();
  const { pushToast } = useToast();

  const [ipcStatus, setIpcStatus] = useState<string>("Belum diuji");
  const [ipcTone, setIpcTone] = useState<IpcTone>("idle");
  const [loading, setLoading] = useState(false);

  const [inputMode, setInputMode] = useState<UrlInputMode>("single");
  const [batchRawText, setBatchRawText] = useState<string>("");
  const [batchDetectedPlatforms, setBatchDetectedPlatforms] = useState<
    Platform[]
  >([]);
  const [isSubmittingBatch, setIsSubmittingBatch] = useState<boolean>(false);
  const [batchNotice, setBatchNotice] = useState<string | null>(null);

  const [detectedPlatform, setDetectedPlatform] = useState<Platform | null>(
    null,
  );
  const [detectedParsedUrl, setDetectedParsedUrl] =
    useState<ParsedPlatformUrl | null>(null);
  const [lastInspectedUrl, setLastInspectedUrl] =
    useState<ParsedPlatformUrl | null>(null);
  const [lastInspectMode, setLastInspectMode] = useState<"media" | "playlist">(
    "media",
  );
  const [isInspecting, setIsInspecting] = useState(false);
  const [inspectedMedia, setInspectedMedia] = useState<MediaInfo | null>(null);
  const [qualityPresets, setQualityPresets] = useState<QualityPresetOption[]>(
    [],
  );
  const [inspectedCarouselItems, setInspectedCarouselItems] = useState<
    CarouselMediaItem[]
  >([]);
  const [isSubmittingCarousel, setIsSubmittingCarousel] = useState(false);
  const [isSimulatedPreview, setIsSimulatedPreview] = useState(false);
  const [inspectedPlaylist, setInspectedPlaylist] =
    useState<PlaylistInfo | null>(null);
  const [isPlaylistSimulated, setIsPlaylistSimulated] = useState(false);
  const [isSubmittingPlaylist, setIsSubmittingPlaylist] = useState(false);
  const [inspectError, setInspectError] =
    useState<MediaFetchErrorPayload | null>(null);

  const [outputDir, setOutputDir] = useState<string>(
    isDesktopRuntime ? "" : BROWSER_PREVIEW_DIR,
  );
  const [isLoadingDir, setIsLoadingDir] = useState<boolean>(isDesktopRuntime);
  const [isPickingDir, setIsPickingDir] = useState<boolean>(false);
  const [dirError, setDirError] = useState<string | null>(null);
  const [dirHint, setDirHint] = useState<string | null>(null);

  const [isStartingDownload, setIsStartingDownload] = useState<boolean>(false);
  const [activeDownloads, setActiveDownloads] = useState<ActiveDownloadItem[]>(
    [],
  );
  const [pendingActionMap, setPendingActionMap] = useState<
    Record<string, boolean>
  >({});
  const [queueActionError, setQueueActionError] = useState<string | null>(null);
  const [queueActionInfo, setQueueActionInfo] = useState<string | null>(null);

  const inspectSeqRef = useRef(0);
  const simSeqRef = useRef(0);
  const simTimersRef = useRef<Map<string, number>>(new Map());
  const simSpecsRef = useRef<Map<string, DownloadRetrySpec>>(new Map());
  const localRetrySpecsRef = useRef<Map<string, DownloadRetrySpec>>(new Map());
  const earlyEventsRef = useRef<Map<string, BufferedDownloadEvents>>(new Map());
  const hasManualDirRef = useRef<boolean>(false);
  const lastBatchPasteSeqRef = useRef<number | null>(null);
  const lastFocusSeqRef = useRef<number>(focusInputSeq);

  useEffect(() => {
    if (hasManualDirRef.current) {
      return;
    }

    const trimmedPreferred = preferredDownloadDir?.trim() || null;

    if (!isDesktopRuntime) {
      setOutputDir(trimmedPreferred ?? BROWSER_PREVIEW_DIR);
      setIsLoadingDir(false);
      return;
    }

    if (trimmedPreferred) {
      setOutputDir(trimmedPreferred);
      setDirError(null);
      setIsLoadingDir(false);
      return;
    }

    let cancelled = false;
    async function loadDefaultDir() {
      try {
        const settingsResp = await getAppSettings().catch(() => null);
        const savedDir =
          settingsResp?.settings.defaultDownloadDir?.trim() || null;
        if (savedDir) {
          if (!cancelled && !hasManualDirRef.current) {
            setOutputDir(savedDir);
            setDirError(null);
          }
          return;
        }

        const defaultDir = await getDefaultDownloadDir();
        if (!cancelled && !hasManualDirRef.current) {
          setOutputDir(defaultDir);
          setDirError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setDirError(
            err instanceof Error
              ? err.message
              : "Gagal membaca folder unduhan default sistem.",
          );
        }
      } finally {
        if (!cancelled) {
          setIsLoadingDir(false);
        }
      }
    }

    void loadDefaultDir();

    return () => {
      cancelled = true;
    };
  }, [isDesktopRuntime, preferredDownloadDir]);

  useEffect(() => {
    if (!exampleUrlRequest) return;
    setInputMode("single");
    setBatchNotice(null);
  }, [exampleUrlRequest]);

  useEffect(() => {
    if (!batchPasteRequest) return;
    if (batchPasteRequest.seq === lastBatchPasteSeqRef.current) return;
    lastBatchPasteSeqRef.current = batchPasteRequest.seq;
    setBatchRawText(batchPasteRequest.rawText);
    setInputMode("batch");
    inspectSeqRef.current += 1;
    setIsInspecting(false);
    setInspectedMedia(null);
    setQualityPresets([]);
    setInspectedCarouselItems([]);
    setInspectedPlaylist(null);
    setIsPlaylistSimulated(false);
    setInspectError(null);
    setDetectedPlatform(null);
    setDetectedParsedUrl(null);
    setBatchNotice(
      "Terdeteksi beberapa tautan sekaligus dari clipboard — otomatis dialihkan ke mode Batch (Multi-URL).",
    );
    window.setTimeout(() => {
      document.querySelector<HTMLTextAreaElement>(".batch-url-textarea")?.focus();
    }, 0);
  }, [batchPasteRequest]);

  useEffect(() => {
    if (focusInputSeq <= 0 || focusInputSeq === lastFocusSeqRef.current) {
      return;
    }
    lastFocusSeqRef.current = focusInputSeq;
    if (inputMode === "batch") {
      document.querySelector<HTMLTextAreaElement>(".batch-url-textarea")?.focus();
    }
  }, [focusInputSeq, inputMode]);

  useEffect(() => {
    const timers = simTimersRef.current;
    return () => {
      for (const timerId of timers.values()) {
        window.clearInterval(timerId);
      }
      timers.clear();
    };
  }, []);

  const handleDownloadProgress = useCallback((progress: DownloadProgress) => {
    setActiveDownloads((prev) => {
      const idx = prev.findIndex((item) => item.taskId === progress.taskId);
      if (idx === -1) {
        const buffered = earlyEventsRef.current.get(progress.taskId) ?? {};
        earlyEventsRef.current.set(progress.taskId, {
          ...buffered,
          progress,
        });
        return prev;
      }

      const next = [...prev];
      const current = next[idx];
      if (isTerminalStatus(current.status)) {
        return prev;
      }
      next[idx] = {
        ...current,
        status: current.status === "queued" ? "downloading" : current.status,
        progress,
      };
      return next;
    });
  }, []);

  const handleDownloadStatus = useCallback((event: DownloadStatusEvent) => {
    setActiveDownloads((prev) => {
      const idx = prev.findIndex((item) => item.taskId === event.taskId);
      if (idx === -1) {
        const buffered = earlyEventsRef.current.get(event.taskId) ?? {};
        earlyEventsRef.current.set(event.taskId, {
          ...buffered,
          statusEvent: event,
        });
        return prev;
      }

      const next = [...prev];
      next[idx] = applyStatusEventToItem(next[idx], event);
      return next;
    });
  }, []);

  useDownloadEvents({
    onProgress: handleDownloadProgress,
    onStatus: handleDownloadStatus,
    enabled: isDesktopRuntime,
  });

  const handleDetectedPlatformChange = useCallback(
    (platform: Platform | null) => {
      setDetectedPlatform(platform);
      if (!platform) {
        inspectSeqRef.current += 1;
        setDetectedParsedUrl(null);
        setLastInspectedUrl(null);
        setIsInspecting(false);
        setInspectedMedia(null);
        setQualityPresets([]);
        setInspectedCarouselItems([]);
        setIsSimulatedPreview(false);
        setInspectedPlaylist(null);
        setIsPlaylistSimulated(false);
        setInspectError(null);
      }
    },
    [],
  );

  const handleInspectPlaylist = useCallback(async (parsed: ParsedPlatformUrl) => {
    const requestSeq = ++inspectSeqRef.current;
    setLastInspectedUrl(parsed);
    setLastInspectMode("playlist");
    setIsInspecting(true);
    setInspectError(null);
    setInspectedMedia(null);
    setQualityPresets([]);
    setInspectedCarouselItems([]);
    setIsSimulatedPreview(false);
    setInspectedPlaylist(null);

    if (!isTauriRuntime()) {
      const samplePlaylist = buildBrowserPreviewPlaylist(parsed);
      if (requestSeq !== inspectSeqRef.current) return;
      setInspectedPlaylist(samplePlaylist);
      setIsPlaylistSimulated(true);
      setIsInspecting(false);
      return;
    }

    try {
      const response = await fetchPlaylistInfo(parsed.normalizedUrl);
      if (requestSeq !== inspectSeqRef.current) return;

      if (response.ok && response.playlist) {
        setInspectedPlaylist(response.playlist);
        setIsPlaylistSimulated(false);
        setInspectError(null);
      } else {
        setInspectedPlaylist(null);
        setIsPlaylistSimulated(false);
        setInspectError(
          response.error ?? {
            code: "process_failed",
            message: "Gagal memuat daftar video dari playlist YouTube.",
            isRetryable: true,
          },
        );
      }
    } catch (err) {
      if (requestSeq !== inspectSeqRef.current) return;
      setInspectedPlaylist(null);
      setIsPlaylistSimulated(false);
      setInspectError({
        code: "process_failed",
        message:
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat mengambil daftar playlist YouTube.",
        isRetryable: true,
      });
    } finally {
      if (requestSeq === inspectSeqRef.current) {
        setIsInspecting(false);
      }
    }
  }, []);

  const handleInspectMedia = useCallback(
    async (parsed: ParsedPlatformUrl) => {
      if (parsed.platform === "youtube" && parsed.kindHint === "playlist") {
        await handleInspectPlaylist(parsed);
        return;
      }

      const requestSeq = ++inspectSeqRef.current;
      setLastInspectedUrl(parsed);
      setLastInspectMode("media");
      setIsInspecting(true);
      setInspectError(null);
      setInspectedPlaylist(null);
      setIsPlaylistSimulated(false);

      if (!isTauriRuntime()) {
        const sample = buildBrowserPreviewSample(parsed);
        if (requestSeq !== inspectSeqRef.current) return;
        setInspectedMedia(sample.media);
        setQualityPresets(sample.presets);
        setInspectedCarouselItems(sample.carouselItems);
        setIsSimulatedPreview(true);
        setIsInspecting(false);
        return;
      }

      try {
        const response = await fetchMediaInfo(parsed.normalizedUrl);
        if (requestSeq !== inspectSeqRef.current) return;

        if (response.ok && response.media) {
          setInspectedMedia(response.media);
          setQualityPresets(response.presets);
          setInspectedCarouselItems(response.carouselItems ?? []);
          setIsSimulatedPreview(false);
          setInspectError(null);
        } else {
          setInspectedMedia(null);
          setQualityPresets([]);
          setInspectedCarouselItems([]);
          setIsSimulatedPreview(false);
          setInspectError(
            response.error ?? {
              code: "process_failed",
              message: "Gagal mengambil metadata media dari yt-dlp.",
              isRetryable: true,
            },
          );
        }
      } catch (err) {
        if (requestSeq !== inspectSeqRef.current) return;
        setInspectedMedia(null);
        setQualityPresets([]);
        setInspectedCarouselItems([]);
        setIsSimulatedPreview(false);
        setInspectError({
          code: "process_failed",
          message:
            err instanceof Error
              ? err.message
              : "Terjadi kesalahan saat menghubungi backend inspeksi media.",
          isRetryable: true,
        });
      } finally {
        if (requestSeq === inspectSeqRef.current) {
          setIsInspecting(false);
        }
      }
    },
    [handleInspectPlaylist],
  );

  const handleRetryInspect = useCallback(() => {
    if (!lastInspectedUrl || isInspecting) return;
    if (lastInspectMode === "playlist") {
      void handleInspectPlaylist(lastInspectedUrl);
    } else {
      void handleInspectMedia(lastInspectedUrl);
    }
  }, [
    lastInspectedUrl,
    lastInspectMode,
    isInspecting,
    handleInspectMedia,
    handleInspectPlaylist,
  ]);

  const handleDismissError = useCallback(() => {
    setInspectError(null);
  }, []);

  const handlePickDownloadDir = useCallback(async () => {
    setDirError(null);
    setDirHint(null);

    if (!isTauriRuntime()) {
      setDirHint(
        "Pemilih folder sistem aktif saat dijalankan di aplikasi desktop Tauri (`npm run tauri dev`). Mode preview memakai folder simulasi.",
      );
      return;
    }

    setIsPickingDir(true);
    try {
      const selected = await pickDownloadDirectory(outputDir || undefined);
      if (!selected) {
        return;
      }

      const validation = await validateDownloadDir(selected);
      if (validation.valid && validation.writable) {
        hasManualDirRef.current = true;
        setOutputDir(validation.normalizedPath ?? selected);
        setDirError(null);
      } else {
        setDirError(
          validation.message ??
            "Folder tujuan tidak valid atau tidak memiliki izin tulis.",
        );
      }
    } catch (err) {
      setDirError(
        err instanceof Error
          ? err.message
          : "Gagal membuka dialog pemilih folder sistem.",
      );
    } finally {
      setIsPickingDir(false);
    }
  }, [outputDir]);

  const runBrowserPreviewSimulation = useCallback(
    (
      taskId: string,
      media: MediaInfo,
      selection: FormatSelection,
      targetDir: string,
    ) => {
      const existingTimer = simTimersRef.current.get(taskId);
      if (existingTimer != null) {
        window.clearInterval(existingTimer);
        simTimersRef.current.delete(taskId);
      }

      const totalBytes =
        selection.estimatedFilesizeBytes ??
        (selection.mode === "audio" ? 3_400_000 : 18_600_000);
      const postprocessor =
        selection.mode === "audio" ? "ExtractAudio" : "Merger";
      const safeName = sanitizePreviewFilename(media.title, media.id);
      const normalizedDir = targetDir.replace(/[\\/]+$/, "");
      const simulatedOutputPath = `${normalizedDir}/${safeName}.${selection.extension}`;

      let step = 0;
      const downloadSteps = 10;
      const muxSteps = 2;

      const timerId = window.setInterval(() => {
        step += 1;

        if (step <= downloadSteps) {
          const percent = Math.min(100, (step / downloadSteps) * 100);
          const downloadedBytes = Math.round((totalBytes * percent) / 100);
          const speedBytesPerSec =
            selection.mode === "audio"
              ? 1_150_000 + (step % 3) * 180_000
              : 3_250_000 + (step % 4) * 420_000;
          const remainingBytes = Math.max(0, totalBytes - downloadedBytes);
          const etaSeconds =
            remainingBytes === 0
              ? 0
              : Math.max(1, Math.ceil(remainingBytes / speedBytesPerSec));

          setActiveDownloads((prev) =>
            prev.map((item) =>
              item.taskId === taskId && !isTerminalStatus(item.status)
                ? {
                    ...item,
                    status: "downloading",
                    progress: {
                      taskId,
                      percent,
                      downloadedBytes,
                      totalBytes,
                      speedBytesPerSec,
                      etaSeconds,
                    },
                  }
                : item,
            ),
          );
          return;
        }

        if (step <= downloadSteps + muxSteps) {
          setActiveDownloads((prev) =>
            prev.map((item) =>
              item.taskId === taskId && !isTerminalStatus(item.status)
                ? {
                    ...item,
                    status: "muxing",
                    postprocessor,
                    progress: {
                      taskId,
                      percent: 100,
                      downloadedBytes: totalBytes,
                      totalBytes,
                      speedBytesPerSec: null,
                      etaSeconds: 0,
                    },
                  }
                : item,
            ),
          );
          return;
        }

        window.clearInterval(timerId);
        simTimersRef.current.delete(taskId);

        setActiveDownloads((prev) =>
          prev.map((item) =>
            item.taskId === taskId && !isTerminalStatus(item.status)
              ? {
                  ...item,
                  status: "completed",
                  postprocessor,
                  outputPath: simulatedOutputPath,
                  progress: {
                    taskId,
                    percent: 100,
                    downloadedBytes: totalBytes,
                    totalBytes,
                    speedBytesPerSec: null,
                    etaSeconds: 0,
                  },
                }
              : item,
          ),
        );

        pushToast({
          tone: "success",
          title: "Unduhan Selesai (Preview)",
          message: media.title,
          dedupeKey: `dl-status:${taskId}:completed`,
          durationMs: 6000,
          actions: [
            {
              label: "Buka File",
              onClick: () => {
                pushToast({
                  tone: "info",
                  title: "Mode Preview Browser",
                  message: `Buka File aktif di aplikasi desktop Tauri. Target simulasi: ${simulatedOutputPath}`,
                });
              },
            },
            {
              label: "Lihat Folder",
              onClick: () => {
                pushToast({
                  tone: "info",
                  title: "Mode Preview Browser",
                  message: `Tampilkan di Folder aktif di aplikasi desktop Tauri. Target simulasi: ${targetDir}`,
                });
              },
            },
          ],
        });
      }, 320);

      simTimersRef.current.set(taskId, timerId);
    },
    [pushToast],
  );

  const startBrowserPreviewDownload = useCallback(
    (media: MediaInfo, selection: FormatSelection, targetDir: string) => {
      const taskId = `preview-${Date.now()}-${++simSeqRef.current}`;
      const totalBytes =
        selection.estimatedFilesizeBytes ??
        (selection.mode === "audio" ? 3_400_000 : 18_600_000);

      simSpecsRef.current.set(taskId, { media, selection, targetDir });

      const initialItem: ActiveDownloadItem = {
        taskId,
        title: media.title,
        platform: media.platform,
        presetLabel: formatSelectionCardLabel(selection),
        extension: selection.extension,
        outputDir: targetDir,
        outputPath: null,
        status: "queued",
        progress: {
          taskId,
          percent: 0,
          downloadedBytes: 0,
          totalBytes,
          speedBytesPerSec: null,
          etaSeconds: null,
        },
        postprocessor: null,
        errorMessage: null,
        isSimulatedPreview: true,
      };

      setActiveDownloads((prev) => [initialItem, ...prev]);
      runBrowserPreviewSimulation(taskId, media, selection, targetDir);
    },
    [runBrowserPreviewSimulation],
  );

  const launchDesktopDownload = useCallback(
    async (
      media: MediaInfo,
      selection: FormatSelection,
      requestedDir: string,
    ) => {
      setIsStartingDownload(true);
      try {
        let targetDir = requestedDir.trim();
        if (!targetDir) {
          targetDir = (await getDefaultDownloadDir()).trim();
          setOutputDir(targetDir);
        }

        if (!targetDir) {
          setDirError("Pilih folder tujuan unduhan terlebih dahulu.");
          return;
        }

        const validation = await validateDownloadDir(targetDir);
        if (!validation.valid || !validation.writable) {
          setDirError(
            validation.message ??
              "Folder tujuan tidak valid atau tidak dapat ditulisi.",
          );
          return;
        }

        const resolvedDir = validation.normalizedPath ?? targetDir;
        if (resolvedDir !== outputDir) {
          setOutputDir(resolvedDir);
        }

        const response = await startDownload({
          url: media.url,
          outputDir: resolvedDir,
          preset: selection.preset,
          platform: media.platform,
          title: media.title,
          thumbnailUrl: media.thumbnailUrl,
          customFilenameStem: media.title,
          embedSubtitles: selection.subtitleMode === "embed",
          subtitleMode: selection.subtitleMode,
          subtitleLang: selection.subtitleLang,
          includeAutoSubtitles: selection.includeAutoSubtitles,
        });

        if (response.ok && response.taskId) {
          const taskId = response.taskId;
          const buffered = earlyEventsRef.current.get(taskId);
          earlyEventsRef.current.delete(taskId);

          let createdItem: ActiveDownloadItem = {
            taskId,
            title: media.title,
            platform: media.platform,
            presetLabel: formatSelectionCardLabel(selection),
            extension: selection.extension,
            outputDir: resolvedDir,
            outputPath: null,
            status: response.status,
            progress: buffered?.progress ?? null,
            postprocessor: null,
            errorMessage: null,
            isSimulatedPreview: false,
          };

          if (buffered?.progress && createdItem.status === "queued") {
            createdItem = { ...createdItem, status: "downloading" };
          }
          if (buffered?.statusEvent) {
            createdItem = applyStatusEventToItem(
              createdItem,
              buffered.statusEvent,
            );
          }

          setActiveDownloads((prev) => [
            createdItem,
            ...prev.filter((item) => item.taskId !== taskId),
          ]);
        } else {
          const failedId =
            response.taskId ?? `failed-${Date.now()}-${++simSeqRef.current}`;
          if (!response.taskId) {
            localRetrySpecsRef.current.set(failedId, {
              media,
              selection,
              targetDir: resolvedDir,
            });
          }
          const failedMessage =
            response.errorMessage ??
            "Gagal memulai proses unduhan dari backend.";
          const failedItem: ActiveDownloadItem = {
            taskId: failedId,
            title: media.title,
            platform: media.platform,
            presetLabel: selection.label,
            extension: selection.extension,
            outputDir: resolvedDir,
            outputPath: null,
            status: "failed",
            progress: null,
            postprocessor: null,
            errorMessage: failedMessage,
            isSimulatedPreview: false,
          };
          setActiveDownloads((prev) => [failedItem, ...prev]);

          if (!response.taskId) {
            pushToast({
              tone: "error",
              title: "Gagal Memulai Unduhan",
              message: `${media.title} — ${failedMessage}`,
              dedupeKey: `dl-status:${failedId}:failed`,
            });
          }
        }
      } catch (err) {
        const failedId = `failed-${Date.now()}-${++simSeqRef.current}`;
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan tak terduga saat memulai unduhan.";
        localRetrySpecsRef.current.set(failedId, {
          media,
          selection,
          targetDir: requestedDir,
        });
        const failedItem: ActiveDownloadItem = {
          taskId: failedId,
          title: media.title,
          platform: media.platform,
          presetLabel: selection.label,
          extension: selection.extension,
          outputDir: requestedDir || "-",
          outputPath: null,
          status: "failed",
          progress: null,
          postprocessor: null,
          errorMessage: errMessage,
          isSimulatedPreview: false,
        };
        setActiveDownloads((prev) => [failedItem, ...prev]);
        pushToast({
          tone: "error",
          title: "Gagal Memulai Unduhan",
          message: `${media.title} — ${errMessage}`,
          dedupeKey: `dl-status:${failedId}:failed`,
        });
      } finally {
        setIsStartingDownload(false);
      }
    },
    [outputDir, pushToast],
  );

  const handleStartDownload = useCallback(
    async (selection: FormatSelection) => {
      if (!inspectedMedia) return;

      setDirError(null);
      setDirHint(null);
      setQueueActionError(null);
      setBatchNotice(null);

      if (!isTauriRuntime()) {
        startBrowserPreviewDownload(
          inspectedMedia,
          selection,
          outputDir || BROWSER_PREVIEW_DIR,
        );
        return;
      }

      await launchDesktopDownload(inspectedMedia, selection, outputDir);
    },
    [
      inspectedMedia,
      launchDesktopDownload,
      outputDir,
      startBrowserPreviewDownload,
    ],
  );

  const handleMultiLinePaste = useCallback((rawText: string) => {
    setBatchRawText(rawText);
    setInputMode("batch");
    inspectSeqRef.current += 1;
    setIsInspecting(false);
    setInspectedMedia(null);
    setQualityPresets([]);
    setInspectedCarouselItems([]);
    setInspectedPlaylist(null);
    setIsPlaylistSimulated(false);
    setInspectError(null);
    setDetectedPlatform(null);
    setDetectedParsedUrl(null);
    setBatchNotice(
      "Terdeteksi beberapa tautan sekaligus — otomatis dialihkan ke mode Batch (Multi-URL).",
    );
  }, []);

  const handleStartPlaylistDownload = useCallback(
    async (submission: PlaylistDownloadSubmission) => {
      if (submission.entries.length === 0) return;

      setDirError(null);
      setDirHint(null);
      setQueueActionError(null);
      setBatchNotice(null);

      if (!isTauriRuntime()) {
        const previewDir = outputDir || BROWSER_PREVIEW_DIR;
        for (const entry of submission.entries) {
          const media: MediaInfo = {
            id: entry.id,
            url: entry.url,
            platform: "youtube",
            kind: "video",
            title: entry.title,
            uploader: entry.uploader,
            durationSeconds: entry.durationSeconds,
            thumbnailUrl: entry.thumbnailUrl,
            formats: [],
            subtitles: [],
          };
          const selection: FormatSelection = {
            mode: submission.mode,
            preset: submission.preset,
            label: submission.presetLabel,
            extension: submission.extension,
            estimatedFilesizeBytes:
              submission.mode === "audio" ? 3_400_000 : 18_600_000,
            subtitleMode: "none",
            subtitleLang: null,
            includeAutoSubtitles: false,
          };
          startBrowserPreviewDownload(media, selection, previewDir);
        }

        const summary = `${submission.entries.length} video dari playlist "${submission.playlistTitle}" dimasukkan ke simulasi antrean.`;
        setBatchNotice(summary);
        pushToast({
          tone: "success",
          title: "Playlist Masuk Antrean",
          message: summary,
          dedupeKey: "playlist-enqueued",
        });
        return;
      }

      setIsSubmittingPlaylist(true);
      try {
        let targetDir = outputDir.trim();
        if (!targetDir) {
          targetDir = (await getDefaultDownloadDir()).trim();
          setOutputDir(targetDir);
        }

        if (!targetDir) {
          setDirError("Pilih folder tujuan unduhan terlebih dahulu.");
          return;
        }

        const validation = await validateDownloadDir(targetDir);
        if (!validation.valid || !validation.writable) {
          setDirError(
            validation.message ??
              "Folder tujuan tidak valid atau tidak dapat ditulisi.",
          );
          return;
        }

        const resolvedDir = validation.normalizedPath ?? targetDir;
        if (resolvedDir !== outputDir) {
          setOutputDir(resolvedDir);
        }

        const titleByUrl = new Map(
          submission.entries.map((entry) => [entry.url, entry.title]),
        );

        const response = await enqueueBatchDownloads({
          urls: submission.entries.map((entry) => entry.url),
          outputDir: resolvedDir,
          preset: submission.preset,
        });

        if (response.enqueued.length > 0) {
          const newItems: ActiveDownloadItem[] = response.enqueued.map(
            (task) => {
              const buffered = earlyEventsRef.current.get(task.id);
              earlyEventsRef.current.delete(task.id);

              let created: ActiveDownloadItem = {
                taskId: task.id,
                title:
                  titleByUrl.get(task.request.url) ??
                  task.title ??
                  task.request.url,
                platform: task.request.platform,
                presetLabel: submission.presetLabel,
                extension: submission.extension,
                outputDir: task.request.outputDir,
                outputPath: task.outputPath,
                status: task.status,
                progress: buffered?.progress ?? task.progress,
                postprocessor: null,
                errorMessage: task.errorMessage,
                isSimulatedPreview: false,
              };

              if (buffered?.progress && created.status === "queued") {
                created = { ...created, status: "downloading" };
              }
              if (buffered?.statusEvent) {
                created = applyStatusEventToItem(created, buffered.statusEvent);
              }
              return created;
            },
          );

          const newIds = new Set(newItems.map((item) => item.taskId));
          setActiveDownloads((prev) => [
            ...newItems.reverse(),
            ...prev.filter((item) => !newIds.has(item.taskId)),
          ]);

          const extraNotes: string[] = [];
          if (response.skippedDuplicates > 0) {
            extraNotes.push(`${response.skippedDuplicates} duplikat dilewati`);
          }
          if (response.failures.length > 0) {
            extraNotes.push(`${response.failures.length} item gagal`);
          }
          const suffix =
            extraNotes.length > 0 ? ` (${extraNotes.join(", ")})` : "";
          const summary = `${response.enqueued.length} video dari playlist "${submission.playlistTitle}" dimasukkan ke antrean${suffix}.`;
          setBatchNotice(summary);
          pushToast({
            tone: "success",
            title: "Playlist Masuk Antrean",
            message: summary,
            dedupeKey: "playlist-enqueued",
          });
        } else {
          const errMessage =
            response.errorMessage ??
            "Gagal memasukkan video playlist ke antrean.";
          setQueueActionError(errMessage);
          pushToast({
            tone: "error",
            title: "Playlist Gagal Diantrekan",
            message: errMessage,
          });
        }
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat memasukkan video playlist ke antrean.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Playlist Gagal Diantrekan",
          message: errMessage,
        });
      } finally {
        setIsSubmittingPlaylist(false);
      }
    },
    [outputDir, pushToast, startBrowserPreviewDownload],
  );

  const handleStartMultiMediaDownload = useCallback(
    async (submission: MultiMediaDownloadSubmission) => {
      if (submission.items.length === 0) return;

      setDirError(null);
      setDirHint(null);
      setQueueActionError(null);
      setBatchNotice(null);

      if (!isTauriRuntime()) {
        const previewDir = outputDir || BROWSER_PREVIEW_DIR;
        for (const item of submission.items) {
          const itemMedia: MediaInfo = {
            ...submission.media,
            id: item.id,
            title: `${submission.media.title} (#${item.index})`,
            url: item.url,
            kind: item.kind,
            durationSeconds: item.durationSeconds,
            thumbnailUrl: item.thumbnailUrl,
          };
          const selection: FormatSelection = {
            mode: submission.mode,
            preset: submission.preset,
            label: submission.presetLabel,
            extension: submission.extension,
            estimatedFilesizeBytes:
              submission.mode === "audio" ? 2_900_000 : 12_400_000,
            subtitleMode: "none",
            subtitleLang: null,
            includeAutoSubtitles: false,
          };
          startBrowserPreviewDownload(itemMedia, selection, previewDir);
        }

        const summary = `${submission.items.length} item multi-media (#${submission.playlistItemsSpec}) dimasukkan ke simulasi antrean.`;
        setBatchNotice(summary);
        pushToast({
          tone: "success",
          title: "Multi-Media Masuk Antrean",
          message: summary,
          dedupeKey: "carousel-enqueued",
        });
        return;
      }

      setIsSubmittingCarousel(true);
      try {
        let targetDir = outputDir.trim();
        if (!targetDir) {
          targetDir = (await getDefaultDownloadDir()).trim();
          setOutputDir(targetDir);
        }

        if (!targetDir) {
          setDirError("Pilih folder tujuan unduhan terlebih dahulu.");
          return;
        }

        const validation = await validateDownloadDir(targetDir);
        if (!validation.valid || !validation.writable) {
          setDirError(
            validation.message ??
              "Folder tujuan tidak valid atau tidak dapat ditulisi.",
          );
          return;
        }

        const resolvedDir = validation.normalizedPath ?? targetDir;
        if (resolvedDir !== outputDir) {
          setOutputDir(resolvedDir);
        }

        let enqueuedCount = 0;
        let failedCount = 0;
        const createdItems: ActiveDownloadItem[] = [];

        for (const item of submission.items) {
          const itemTitle = `${submission.media.title} (#${item.index})`;
          try {
            const response = await startDownload({
              url: submission.media.url,
              outputDir: resolvedDir,
              preset: submission.preset,
              platform: submission.media.platform,
              title: itemTitle,
              thumbnailUrl: item.thumbnailUrl ?? submission.media.thumbnailUrl,
              customFilenameStem: itemTitle,
              playlistItems: String(item.index),
            });

            if (response.ok && response.taskId) {
              enqueuedCount += 1;
              const taskId = response.taskId;
              const buffered = earlyEventsRef.current.get(taskId);
              earlyEventsRef.current.delete(taskId);

              let created: ActiveDownloadItem = {
                taskId,
                title: itemTitle,
                platform: submission.media.platform,
                presetLabel: submission.presetLabel,
                extension: submission.extension,
                outputDir: resolvedDir,
                outputPath: null,
                status: response.status,
                progress: buffered?.progress ?? null,
                postprocessor: null,
                errorMessage: null,
                isSimulatedPreview: false,
              };

              if (buffered?.progress && created.status === "queued") {
                created = { ...created, status: "downloading" };
              }
              if (buffered?.statusEvent) {
                created = applyStatusEventToItem(created, buffered.statusEvent);
              }
              createdItems.push(created);
            } else {
              failedCount += 1;
            }
          } catch {
            failedCount += 1;
          }
        }

        if (createdItems.length > 0) {
          const newIds = new Set(createdItems.map((item) => item.taskId));
          setActiveDownloads((prev) => [
            ...createdItems.reverse(),
            ...prev.filter((item) => !newIds.has(item.taskId)),
          ]);
        }

        if (enqueuedCount > 0) {
          const suffix =
            failedCount > 0 ? ` (${failedCount} item gagal dimulai)` : "";
          const summary = `${enqueuedCount} item multi-media (#${submission.playlistItemsSpec}) dimasukkan ke antrean${suffix}.`;
          setBatchNotice(summary);
          pushToast({
            tone: "success",
            title: "Multi-Media Masuk Antrean",
            message: summary,
            dedupeKey: "carousel-enqueued",
          });
        } else {
          const errMsg = "Gagal memasukkan klip multi-media ke antrean unduhan.";
          setQueueActionError(errMsg);
          pushToast({
            tone: "error",
            title: "Multi-Media Gagal Diantrekan",
            message: errMsg,
          });
        }
      } finally {
        setIsSubmittingCarousel(false);
      }
    },
    [outputDir, pushToast, startBrowserPreviewDownload],
  );

  const handleStartBatchDownload = useCallback(
    async (submission: BatchEnqueueSubmission) => {
      if (submission.validItems.length === 0) return;

      setDirError(null);
      setDirHint(null);
      setQueueActionError(null);
      setBatchNotice(null);

      if (!isTauriRuntime()) {
        const previewDir = outputDir || BROWSER_PREVIEW_DIR;
        for (const item of submission.validItems) {
          const sample = buildBrowserPreviewSample(item.parsed);
          const selection: FormatSelection = {
            mode: submission.mode,
            preset: submission.preset,
            label: submission.presetLabel,
            extension: submission.extension,
            estimatedFilesizeBytes:
              submission.mode === "audio" ? 3_400_000 : 18_600_000,
            subtitleMode: "none",
            subtitleLang: null,
            includeAutoSubtitles: false,
          };
          startBrowserPreviewDownload(sample.media, selection, previewDir);
        }

        const extraNotes: string[] = [];
        if (submission.duplicateCount > 0) {
          extraNotes.push(`${submission.duplicateCount} duplikat dilewati`);
        }
        if (submission.invalidItems.length > 0) {
          extraNotes.push(`${submission.invalidItems.length} baris tidak valid dilewati`);
        }
        const suffix = extraNotes.length > 0 ? ` (${extraNotes.join(", ")})` : "";
        const summary = `${submission.validItems.length} tautan dimasukkan ke simulasi antrean${suffix}.`;
        setBatchNotice(summary);
        pushToast({
          tone: "success",
          title: "Antrean Batch Ditambahkan",
          message: summary,
          dedupeKey: "batch-enqueued",
        });
        setBatchRawText("");
        setBatchDetectedPlatforms([]);
        return;
      }

      setIsSubmittingBatch(true);
      try {
        let targetDir = outputDir.trim();
        if (!targetDir) {
          targetDir = (await getDefaultDownloadDir()).trim();
          setOutputDir(targetDir);
        }

        if (!targetDir) {
          setDirError("Pilih folder tujuan unduhan terlebih dahulu.");
          return;
        }

        const validation = await validateDownloadDir(targetDir);
        if (!validation.valid || !validation.writable) {
          setDirError(
            validation.message ??
              "Folder tujuan tidak valid atau tidak dapat ditulisi.",
          );
          return;
        }

        const resolvedDir = validation.normalizedPath ?? targetDir;
        if (resolvedDir !== outputDir) {
          setOutputDir(resolvedDir);
        }

        const response = await enqueueBatchDownloads({
          urls: submission.validItems.map((item) => item.parsed.normalizedUrl),
          outputDir: resolvedDir,
          preset: submission.preset,
        });

        if (response.enqueued.length > 0) {
          const newItems: ActiveDownloadItem[] = response.enqueued.map((task) => {
            const buffered = earlyEventsRef.current.get(task.id);
            earlyEventsRef.current.delete(task.id);

            let created: ActiveDownloadItem = {
              taskId: task.id,
              title: task.title ?? task.request.url,
              platform: task.request.platform,
              presetLabel: submission.presetLabel,
              extension: submission.extension,
              outputDir: task.request.outputDir,
              outputPath: task.outputPath,
              status: task.status,
              progress: buffered?.progress ?? task.progress,
              postprocessor: null,
              errorMessage: task.errorMessage,
              isSimulatedPreview: false,
            };

            if (buffered?.progress && created.status === "queued") {
              created = { ...created, status: "downloading" };
            }
            if (buffered?.statusEvent) {
              created = applyStatusEventToItem(created, buffered.statusEvent);
            }
            return created;
          });

          const newIds = new Set(newItems.map((item) => item.taskId));
          setActiveDownloads((prev) => [
            ...newItems.reverse(),
            ...prev.filter((item) => !newIds.has(item.taskId)),
          ]);

          const extraNotes: string[] = [];
          const totalDuplicates =
            submission.duplicateCount + response.skippedDuplicates;
          if (totalDuplicates > 0) {
            extraNotes.push(`${totalDuplicates} duplikat dilewati`);
          }
          const totalFailed =
            submission.invalidItems.length + response.failures.length;
          if (totalFailed > 0) {
            extraNotes.push(`${totalFailed} baris dilewati`);
          }
          const suffix = extraNotes.length > 0 ? ` (${extraNotes.join(", ")})` : "";
          const summary = `${response.enqueued.length} tautan dimasukkan ke antrean unduhan${suffix}.`;
          setBatchNotice(summary);
          pushToast({
            tone: "success",
            title: "Antrean Batch Ditambahkan",
            message: summary,
            dedupeKey: "batch-enqueued",
          });
          setBatchRawText("");
          setBatchDetectedPlatforms([]);
        } else {
          const errMessage =
            response.errorMessage ??
            "Gagal memasukkan daftar tautan batch ke antrean.";
          setQueueActionError(errMessage);
          pushToast({
            tone: "error",
            title: "Batch Gagal Diantrekan",
            message: errMessage,
          });
        }
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan tak terduga saat memproses unduhan batch.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Batch Gagal Diantrekan",
          message: errMessage,
        });
      } finally {
        setIsSubmittingBatch(false);
      }
    },
    [outputDir, pushToast, startBrowserPreviewDownload],
  );

  const setTaskActionPending = useCallback(
    (taskId: string, pending: boolean) => {
      setPendingActionMap((prev) => {
        if (pending) {
          return { ...prev, [taskId]: true };
        }
        const { [taskId]: _removed, ...rest } = prev;
        return rest;
      });
    },
    [],
  );

  const handleCancelDownload = useCallback(
    async (taskId: string) => {
      setQueueActionError(null);

      if (!isDesktopRuntime || taskId.startsWith("preview-")) {
        const timerId = simTimersRef.current.get(taskId);
        if (timerId != null) {
          window.clearInterval(timerId);
          simTimersRef.current.delete(taskId);
        }
        const previewSpec = simSpecsRef.current.get(taskId);
        setActiveDownloads((prev) =>
          prev.map((item) =>
            item.taskId === taskId
              ? {
                  ...item,
                  status: "cancelled",
                  errorMessage: null,
                  progress: item.progress
                    ? {
                        ...item.progress,
                        speedBytesPerSec: null,
                        etaSeconds: null,
                      }
                    : null,
                }
              : item,
          ),
        );
        pushToast({
          tone: "warning",
          title: "Unduhan Dibatalkan",
          message: previewSpec?.media.title ?? "Simulasi unduhan dihentikan.",
          dedupeKey: `dl-status:${taskId}:cancelled`,
        });
        return;
      }

      setTaskActionPending(taskId, true);
      try {
        const response = await cancelDownloadTask(taskId);
        if (response.ok) {
          setActiveDownloads((prev) =>
            prev.map((item) =>
              item.taskId === taskId
                ? {
                    ...item,
                    status: "cancelled",
                    errorMessage: null,
                    progress: item.progress
                      ? {
                          ...item.progress,
                          speedBytesPerSec: null,
                          etaSeconds: null,
                        }
                      : null,
                  }
                : item,
            ),
          );
        } else {
          const errMessage =
            response.errorMessage ?? "Gagal membatalkan tugas unduhan.";
          setQueueActionError(errMessage);
          pushToast({
            tone: "error",
            title: "Gagal Membatalkan",
            message: errMessage,
          });
        }
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat membatalkan unduhan.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membatalkan",
          message: errMessage,
        });
      } finally {
        setTaskActionPending(taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskActionPending],
  );

  const handleRetryDownload = useCallback(
    async (taskId: string) => {
      setQueueActionError(null);

      if (!isDesktopRuntime || taskId.startsWith("preview-")) {
        const spec = simSpecsRef.current.get(taskId);
        if (!spec) {
          setQueueActionError(
            "Konfigurasi simulasi tidak ditemukan untuk mengulang unduhan ini.",
          );
          return;
        }
        const totalBytes =
          spec.selection.estimatedFilesizeBytes ??
          (spec.selection.mode === "audio" ? 3_400_000 : 18_600_000);

        setActiveDownloads((prev) =>
          prev.map((item) =>
            item.taskId === taskId
              ? {
                  ...item,
                  status: "queued",
                  outputPath: null,
                  postprocessor: null,
                  errorMessage: null,
                  progress: {
                    taskId,
                    percent: 0,
                    downloadedBytes: 0,
                    totalBytes,
                    speedBytesPerSec: null,
                    etaSeconds: null,
                  },
                }
              : item,
          ),
        );
        runBrowserPreviewSimulation(
          taskId,
          spec.media,
          spec.selection,
          spec.targetDir,
        );
        return;
      }

      const localSpec = localRetrySpecsRef.current.get(taskId);
      if (localSpec) {
        localRetrySpecsRef.current.delete(taskId);
        setActiveDownloads((prev) =>
          prev.filter((item) => item.taskId !== taskId),
        );
        await launchDesktopDownload(
          localSpec.media,
          localSpec.selection,
          localSpec.targetDir,
        );
        return;
      }

      setTaskActionPending(taskId, true);
      try {
        const response = await retryDownloadTask(taskId);
        if (response.ok) {
          setActiveDownloads((prev) =>
            prev.map((item) =>
              item.taskId === taskId && isTerminalStatus(item.status)
                ? {
                    ...item,
                    status: response.task?.status ?? "queued",
                    progress: null,
                    outputPath: null,
                    postprocessor: null,
                    errorMessage: null,
                  }
                : item,
            ),
          );
        } else {
          setQueueActionError(
            response.errorMessage ?? "Gagal mengulang tugas unduhan.",
          );
        }
      } catch (err) {
        setQueueActionError(
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat mengulang unduhan.",
        );
      } finally {
        setTaskActionPending(taskId, false);
      }
    },
    [
      isDesktopRuntime,
      launchDesktopDownload,
      runBrowserPreviewSimulation,
      setTaskActionPending,
    ],
  );

  const handleOpenFile = useCallback(
    async (item: ActiveDownloadItem) => {
      setQueueActionError(null);
      setQueueActionInfo(null);

      if (!item.outputPath) {
        const errMessage = "Path file hasil belum tersedia untuk dibuka.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "File Tidak Tersedia",
          message: errMessage,
        });
        return;
      }

      if (!isDesktopRuntime || item.isSimulatedPreview) {
        const previewMsg = `Aksi Buka File aktif di aplikasi desktop Tauri (\`npm run tauri dev\`). Target simulasi: ${item.outputPath}`;
        setQueueActionInfo(previewMsg);
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Buka File aktif di desktop Tauri. Target: ${item.outputPath}`,
        });
        return;
      }

      setTaskActionPending(item.taskId, true);
      try {
        const response = await openDownloadedFile(item.outputPath);
        if (response.ok) {
          pushToast({
            tone: "info",
            title: "Membuka File",
            message: item.title,
            durationMs: 2800,
          });
        } else {
          const errMessage =
            response.message ?? "Gagal membuka file hasil unduhan.";
          setQueueActionError(errMessage);
          pushToast({
            tone: "error",
            title: "Gagal Membuka File",
            message: errMessage,
          });
        }
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat membuka file hasil unduhan.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membuka File",
          message: errMessage,
        });
      } finally {
        setTaskActionPending(item.taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskActionPending],
  );

  const handleRevealInFolder = useCallback(
    async (item: ActiveDownloadItem) => {
      setQueueActionError(null);
      setQueueActionInfo(null);

      const targetLabel = item.outputPath ?? item.outputDir;
      if (!isDesktopRuntime || item.isSimulatedPreview) {
        setQueueActionInfo(
          `Aksi Tampilkan di Folder aktif di aplikasi desktop Tauri (\`npm run tauri dev\`). Target simulasi: ${targetLabel}`,
        );
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Tampilkan di Folder aktif di desktop Tauri. Target: ${targetLabel}`,
        });
        return;
      }

      setTaskActionPending(item.taskId, true);
      try {
        const response = await revealInFolder(item.outputPath, item.outputDir);
        if (response.ok) {
          pushToast({
            tone: "info",
            title: "Menampilkan di Folder",
            message: response.targetPath ?? targetLabel,
            durationMs: 2800,
          });
        } else {
          const errMessage =
            response.message ?? "Gagal menampilkan file di folder sistem.";
          setQueueActionError(errMessage);
          pushToast({
            tone: "error",
            title: "Gagal Membuka Folder",
            message: errMessage,
          });
        }
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat membuka folder tujuan.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membuka Folder",
          message: errMessage,
        });
      } finally {
        setTaskActionPending(item.taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskActionPending],
  );

  const handleDismissDownload = useCallback(
    async (taskId: string) => {
      setQueueActionError(null);
      const timerId = simTimersRef.current.get(taskId);
      if (timerId != null) {
        window.clearInterval(timerId);
        simTimersRef.current.delete(taskId);
      }
      simSpecsRef.current.delete(taskId);
      localRetrySpecsRef.current.delete(taskId);
      earlyEventsRef.current.delete(taskId);

      if (
        isDesktopRuntime &&
        !taskId.startsWith("preview-") &&
        !taskId.startsWith("failed-")
      ) {
        setTaskActionPending(taskId, true);
        try {
          const response = await removeDownloadTask(taskId);
          if (!response.ok && response.task) {
            setQueueActionError(
              response.errorMessage ??
                "Tugas tidak dapat dihapus saat masih aktif.",
            );
            return;
          }
        } catch (err) {
          setQueueActionError(
            err instanceof Error
              ? err.message
              : "Gagal menghapus tugas dari antrean.",
          );
          return;
        } finally {
          setTaskActionPending(taskId, false);
        }
      }

      setActiveDownloads((prev) =>
        prev.filter((item) => item.taskId !== taskId),
      );
    },
    [isDesktopRuntime, setTaskActionPending],
  );

  const handleClearFinished = useCallback(async () => {
    setQueueActionError(null);
    const localFinishedCount = activeDownloads.filter((item) =>
      isTerminalStatus(item.status),
    ).length;

    let clearedCount = localFinishedCount;
    if (isDesktopRuntime) {
      try {
        const resp = await clearFinishedTasks();
        clearedCount = Math.max(resp.removedCount, localFinishedCount);
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Gagal membersihkan tugas selesai dari antrean.";
        setQueueActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membersihkan Antrean",
          message: errMessage,
        });
        return;
      }
    }

    setActiveDownloads((prev) => {
      const remaining: ActiveDownloadItem[] = [];
      for (const item of prev) {
        if (isTerminalStatus(item.status)) {
          const timerId = simTimersRef.current.get(item.taskId);
          if (timerId != null) {
            window.clearInterval(timerId);
            simTimersRef.current.delete(item.taskId);
          }
          simSpecsRef.current.delete(item.taskId);
          localRetrySpecsRef.current.delete(item.taskId);
          earlyEventsRef.current.delete(item.taskId);
        } else {
          remaining.push(item);
        }
      }
      return remaining;
    });

    if (clearedCount > 0) {
      pushToast({
        tone: "info",
        title: "Antrean Dibersihkan",
        message: `${clearedCount} tugas selesai dihapus dari daftar.`,
        dedupeKey: "queue-cleared",
      });
    }
  }, [activeDownloads, isDesktopRuntime, pushToast]);

  async function handlePing() {
    setLoading(true);
    try {
      const response = await pingBackend();
      setIpcStatus(
        `${response.message} (${response.app} v${response.version} — ${response.supported_platforms.length} platform siap)`,
      );
      setIpcTone("success");
    } catch (err) {
      setIpcStatus(
        `Mode browser preview / IPC belum aktif: ${err instanceof Error ? err.message : String(err)}`,
      );
      setIpcTone("warning");
    } finally {
      setLoading(false);
    }
  }

  const finishedCount = activeDownloads.filter((item) =>
    isTerminalStatus(item.status),
  ).length;

  return (
    <div className="view-stack">
      <section className="card hero-card">
        <div className="hero-card-header">
          <div className="hero-card-top-row">
            <span className="eyebrow">Tauri v2 • Rust + React • yt-dlp + FFmpeg</span>

            <div
              className="url-mode-switch"
              role="tablist"
              aria-label="Mode input tautan"
            >
              <button
                type="button"
                role="tab"
                aria-selected={inputMode === "single"}
                className={`url-mode-tab${inputMode === "single" ? " is-active" : ""}`}
                onClick={() => {
                  setInputMode("single");
                  setBatchNotice(null);
                }}
              >
                <LinkIcon className="btn-icon-sm" />
                <span>Tautan Tunggal</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={inputMode === "batch"}
                className={`url-mode-tab${inputMode === "batch" ? " is-active" : ""}`}
                onClick={() => {
                  setInputMode("batch");
                  setBatchNotice(null);
                }}
              >
                <ListPlusIcon className="btn-icon-sm" />
                <span>Batch (Multi-URL)</span>
              </button>
            </div>
          </div>

          <h2>
            {inputMode === "single"
              ? "Mulai Unduhan Baru"
              : "Unduhan Batch Multi-URL"}
          </h2>
          <p className="muted">
            {inputMode === "single"
              ? "Tempel tautan video atau audio publik (non-DRM) dari salah satu dari 7 platform yang didukung. Tempel beberapa baris sekaligus untuk otomatis beralih ke mode Batch."
              : "Tempel beberapa tautan publik sekaligus (satu tautan per baris). Simpan otomatis memvalidasi, mendeduplikasi, dan memprosesnya melalui antrean paralel."}
          </p>
        </div>

        {inputMode === "single" ? (
          <>
            <SmartUrlInput
              isInspecting={isInspecting}
              externalUrlRequest={exampleUrlRequest}
              focusRequestSeq={focusInputSeq}
              onDetectedPlatformChange={handleDetectedPlatformChange}
              onDetectedParsedChange={setDetectedParsedUrl}
              onInspectMedia={handleInspectMedia}
              onMultiLinePaste={handleMultiLinePaste}
            />

            {detectedParsedUrl &&
            detectedParsedUrl.platform === "youtube" &&
            detectedParsedUrl.hasPlaylist &&
            detectedParsedUrl.kindHint !== "playlist" &&
            !inspectedPlaylist ? (
              <div className="playlist-quick-banner" role="status">
                <div className="playlist-quick-copy">
                  <ListPlusIcon className="playlist-quick-icon" />
                  <div>
                    <strong>Tautan ini bagian dari playlist YouTube</strong>
                    <p>
                      Anda bisa mengunduh video tunggal ini atau memuat seluruh
                      daftar video untuk memilih item tertentu.
                    </p>
                  </div>
                </div>

                <button
                  type="button"
                  className="secondary-btn inline-btn playlist-quick-btn"
                  onClick={() => void handleInspectPlaylist(detectedParsedUrl)}
                  disabled={isInspecting}
                >
                  <ListPlusIcon className="btn-icon-sm" />
                  <span>
                    {isInspecting && lastInspectMode === "playlist"
                      ? "Memuat Playlist..."
                      : "Muat Daftar Playlist"}
                  </span>
                </button>
              </div>
            ) : null}
          </>
        ) : (
          <BatchUrlInput
            value={batchRawText}
            onChange={(nextValue) => {
              setBatchRawText(nextValue);
              if (batchNotice) setBatchNotice(null);
            }}
            onSubmitBatch={(submission) => {
              void handleStartBatchDownload(submission);
            }}
            onDetectedPlatformsChange={setBatchDetectedPlatforms}
            isSubmitting={isSubmittingBatch}
            isDesktopRuntime={isDesktopRuntime}
          />
        )}

        {batchNotice ? (
          <div className="batch-notice-banner" role="status">
            <div className="batch-notice-copy">
              <CheckCircleIcon className="btn-icon-sm" />
              <span>{batchNotice}</span>
            </div>
            <button
              type="button"
              className="icon-btn active-dl-dismiss-btn"
              onClick={() => setBatchNotice(null)}
              aria-label="Tutup pemberitahuan batch"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          </div>
        ) : null}

        <div className="download-dir-bar" aria-label="Folder tujuan unduhan">
          <div className="download-dir-info">
            <div className="download-dir-label-row">
              <FolderIcon className="download-dir-icon" />
              <span className="download-dir-label">Folder Tujuan</span>
              {!isDesktopRuntime ? (
                <span className="result-chip is-warning-chip">Preview Browser</span>
              ) : null}
            </div>
            <p
              className="download-dir-path"
              title={outputDir || "Memuat folder unduhan default..."}
            >
              {isLoadingDir
                ? "Memuat folder unduhan default..."
                : outputDir || "Belum ada folder dipilih"}
            </p>
          </div>

          <button
            type="button"
            className="secondary-btn inline-btn download-dir-btn"
            onClick={() => void handlePickDownloadDir()}
            disabled={isPickingDir || isLoadingDir}
          >
            <FolderIcon className="btn-icon-sm" />
            <span>{isPickingDir ? "Memilih..." : "Pilih Folder"}</span>
          </button>
        </div>

        {dirError ? (
          <div className="download-dir-feedback is-error" role="alert">
            <AlertTriangleIcon className="btn-icon-sm" />
            <span>{dirError}</span>
          </div>
        ) : null}

        {dirHint ? (
          <p className="download-dir-feedback is-hint" role="status">
            {dirHint}
          </p>
        ) : null}
      </section>

      {inputMode === "single" && isInspecting ? (
        <MediaPreviewSkeleton
          platform={lastInspectedUrl?.platform ?? detectedPlatform}
        />
      ) : null}

      {inputMode === "single" && inspectError && !isInspecting ? (
        <InspectErrorAlert
          error={inspectError}
          url={lastInspectedUrl?.normalizedUrl}
          onRetry={lastInspectedUrl ? handleRetryInspect : undefined}
          onDismiss={handleDismissError}
          disabled={isInspecting}
        />
      ) : null}

      {inputMode === "single" && inspectedPlaylist && !isInspecting ? (
        <PlaylistPicker
          playlist={inspectedPlaylist}
          isSimulatedPreview={isPlaylistSimulated}
          isSubmitting={isSubmittingPlaylist}
          onSubmitSelection={(submission) => {
            void handleStartPlaylistDownload(submission);
          }}
          onClose={() => {
            setInspectedPlaylist(null);
            setIsPlaylistSimulated(false);
          }}
        />
      ) : null}

      {inputMode === "single" &&
      inspectedMedia &&
      inspectedCarouselItems.length > 1 &&
      !isInspecting ? (
        <MultiMediaPicker
          media={inspectedMedia}
          items={inspectedCarouselItems}
          isSimulatedPreview={isSimulatedPreview}
          isSubmitting={isSubmittingCarousel}
          onSubmitSelection={(submission) => {
            void handleStartMultiMediaDownload(submission);
          }}
          onClose={() => {
            setInspectedMedia(null);
            setQualityPresets([]);
            setInspectedCarouselItems([]);
            setIsSimulatedPreview(false);
          }}
        />
      ) : null}

      {inputMode === "single" &&
      inspectedMedia &&
      inspectedCarouselItems.length <= 1 &&
      !isInspecting ? (
        <MediaPreviewCard
          media={inspectedMedia}
          presets={qualityPresets}
          isSimulatedPreview={isSimulatedPreview}
          actionsSlot={
            <FormatSelector
              media={inspectedMedia}
              presets={qualityPresets}
              disabled={isStartingDownload}
              confirmLabel={
                isStartingDownload
                  ? "Memulai Unduhan..."
                  : isDesktopRuntime
                    ? "Mulai Unduhan"
                    : "Simulasikan Unduhan"
              }
              onConfirmSelection={(selection) => {
                void handleStartDownload(selection);
              }}
            />
          }
        />
      ) : null}

      {activeDownloads.length > 0 ? (
        <section
          className="active-downloads-section"
          aria-label="Daftar unduhan aktif"
        >
          <div className="active-downloads-header">
            <div className="active-downloads-heading">
              <h2>Unduhan Aktif</h2>
              <span className="count-chip">
                {activeDownloads.length} tugas
              </span>
            </div>

            {finishedCount > 0 ? (
              <button
                type="button"
                className="secondary-btn active-downloads-clear-btn"
                onClick={() => void handleClearFinished()}
              >
                Bersihkan Selesai ({finishedCount})
              </button>
            ) : null}
          </div>

          {queueActionError ? (
            <div className="active-downloads-error" role="alert">
              <div className="active-downloads-error-copy">
                <AlertTriangleIcon className="btn-icon-sm" />
                <span>{queueActionError}</span>
              </div>
              <button
                type="button"
                className="icon-btn active-dl-dismiss-btn"
                onClick={() => setQueueActionError(null)}
                aria-label="Tutup pesan kesalahan antrean"
              >
                <CloseIcon className="btn-icon-sm" />
              </button>
            </div>
          ) : null}

          {queueActionInfo ? (
            <div className="active-downloads-info" role="status">
              <div className="active-downloads-error-copy">
                <FolderIcon className="btn-icon-sm" />
                <span>{queueActionInfo}</span>
              </div>
              <button
                type="button"
                className="icon-btn active-dl-dismiss-btn"
                onClick={() => setQueueActionInfo(null)}
                aria-label="Tutup informasi buka file"
              >
                <CloseIcon className="btn-icon-sm" />
              </button>
            </div>
          ) : null}

          <div className="active-downloads-list">
            {activeDownloads.map((item) => (
              <ActiveDownloadCard
                key={item.taskId}
                item={item}
                isActionPending={Boolean(pendingActionMap[item.taskId])}
                onCancel={(id) => {
                  void handleCancelDownload(id);
                }}
                onRetry={(id) => {
                  void handleRetryDownload(id);
                }}
                onOpenFile={(target) => {
                  void handleOpenFile(target);
                }}
                onRevealInFolder={(target) => {
                  void handleRevealInFolder(target);
                }}
                onDismiss={(id) => {
                  void handleDismissDownload(id);
                }}
              />
            ))}
          </div>
        </section>
      ) : null}

      <section className="card">
        <div className="card-header-row">
          <div>
            <h2>7 Platform Publik Didukung</h2>
            <p className="muted">
              Simpan hanya memproses konten publik tanpa pembobolan DRM, paywall,
              atau anti-bot.
            </p>
          </div>
          <div className="platform-card-actions">
            <span className="count-chip">{PLATFORM_LIST.length} Platform</span>
            {onOpenPlatformGuide ? (
              <button
                type="button"
                className="secondary-btn inline-btn platform-guide-link-btn"
                onClick={onOpenPlatformGuide}
                aria-haspopup="dialog"
              >
                <HelpCircleIcon className="btn-icon-sm" />
                <span>Lihat Matriks &amp; Contoh URL</span>
              </button>
            ) : null}
          </div>
        </div>

        <div className="platform-grid">
          {PLATFORM_LIST.map((platform) => {
            const isHighlighted =
              inputMode === "single"
                ? detectedPlatform === platform.id
                : batchDetectedPlatforms.includes(platform.id);
            return (
              <span
                key={platform.id}
                className={`platform-pill${isHighlighted ? " is-highlighted" : ""}`}
              >
                <span
                  className="dot"
                  style={{ backgroundColor: platform.color }}
                  aria-hidden="true"
                />
                {platform.name}
              </span>
            );
          })}
        </div>
      </section>

      <section className="card">
        <div className="row-between">
          <div className="ipc-info">
            <div className="ipc-title-row">
              <h2>Status Koneksi Rust IPC</h2>
              <span className={`ipc-badge is-${ipcTone}`}>
                {ipcTone === "success"
                  ? "Terhubung"
                  : ipcTone === "warning"
                    ? "Preview"
                    : "Siap Diuji"}
              </span>
            </div>
            <p className="muted">{ipcStatus}</p>
          </div>

          <button
            type="button"
            className="primary-btn"
            onClick={handlePing}
            disabled={loading}
          >
            {loading ? "Memeriksa..." : "Uji Ping Backend"}
          </button>
        </div>
      </section>
    </div>
  );
}
