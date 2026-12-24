import {
  type ClipboardEvent,
  type FormEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  BatchModal,
  DependencyInstallModal,
  DownloadOptionsModal,
  DownloadRowCard,
  HistoryPopover,
  PlatformsModal,
  SettingsModal,
  ToastProvider,
  type SingleFormatChoice,
} from "./components";
import {
  AlertTriangleIcon,
  CloseIcon,
  DownloadTrayIcon,
  FolderOutlineIcon,
  FolderSolidIcon,
  GlobeIcon,
  HistoryIcon,
  ListPlusIcon,
  PencilIcon,
  RefreshIcon,
  SettingsIcon,
  TrashIcon,
} from "./components/Icons";
import {
  useClipboardWatcher,
  useDownloadEvents,
  useTheme,
  useToast,
  type ToastAction,
} from "./hooks";
import {
  detectBatchPlatformsInBrowser,
  detectPlatformInBrowser,
} from "./lib/platformFallback";
import {
  buildBrowserPreviewPlaylist,
  buildBrowserPreviewSample,
  buildInitialPreviewHistory,
} from "./lib/previewFixtures";
import {
  DEFAULT_APP_SETTINGS,
  readPreviewAppSettings,
  writePreviewAppSettings,
} from "./lib/settings";
import {
  cancelDownloadTask,
  checkDependencies,
  checkYtDlpUpdateStatus,
  clearDownloadHistory,
  clearFinishedTasks,
  deleteHistoryEntry,
  detectPlatform,
  enqueueBatchDownloads,
  fetchMediaInfo,
  fetchPlaylistInfo,
  getAppSettings,
  getDefaultDownloadDir,
  getDownloadHistory,
  getDownloadQueue,
  isAndroidBridge,
  isTauriRuntime,
  listenAndroidShareUrl,
  listenQueueUpdated,
  openDownloadedFile,
  pickDownloadDirectory,
  removeDownloadTask,
  resetAppSettings,
  retryDownloadTask,
  revealInFolder,
  runYtDlpUpdate,
  setQueueConcurrency,
  startDownload,
  updateAppSettings,
  validateDownloadDir,
} from "./lib/tauri";
import {
  PLATFORM_LIST,
  type AppSettings,
  type CarouselMediaItem,
  type DependencyHealthReport,
  type DownloadProgress,
  type DownloadQualityPreset,
  type DownloadStatus,
  type DownloadStatusEvent,
  type DownloadTask,
  type HistoryEntry,
  type MediaInfo,
  type ParsedPlatformUrl,
  type PlaylistEntry,
  type PlaylistInfo,
  type QualityPresetOption,
  type YtDlpUpdateStatus,
} from "./types";

const BROWSER_PREVIEW_DIR = "~/Downloads/Simpan";

function isTerminalStatus(status: DownloadStatus): boolean {
  return (
    status === "completed" || status === "failed" || status === "cancelled"
  );
}

function hasMultipleUrlLines(text: string): boolean {
  const lines = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  return lines.length >= 2;
}

function AppContent() {
  const isDesktopRuntime = isTauriRuntime();
  const isAndroid = isAndroidBridge();
  const { theme, applyThemePreference } = useTheme();
  const { pushToast } = useToast();

  // Primary URL bar & error teaching tip
  const [urlText, setUrlText] = useState("");
  const [urlError, setUrlError] = useState<string | null>(null);
  const [isInspecting, setIsInspecting] = useState(false);
  const urlInputRef = useRef<HTMLInputElement>(null);

  // Download options modal state (Videos/Audio, Carousel, or Playlist)
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [inspectedMedia, setInspectedMedia] = useState<MediaInfo | null>(null);
  const [inspectedPresets, setInspectedPresets] = useState<
    QualityPresetOption[]
  >([]);
  const [inspectedCarousel, setInspectedCarousel] = useState<
    CarouselMediaItem[]
  >([]);
  const [inspectedPlaylist, setInspectedPlaylist] =
    useState<PlaylistInfo | null>(null);
  const [inspectedParsedUrl, setInspectedParsedUrl] =
    useState<ParsedPlatformUrl | null>(null);
  const [isLoadingPlaylist, setIsLoadingPlaylist] = useState(false);

  // Active & past session downloads shown in the center list
  const [tasks, setTasks] = useState<DownloadTask[]>([]);
  const [postprocessors, setPostprocessors] = useState<Record<string, string>>(
    {},
  );
  const [pendingTaskMap, setPendingTaskMap] = useState<Record<string, boolean>>(
    {},
  );

  // Destination folder ("Save to" bottom bar)
  const [downloadDir, setDownloadDir] = useState<string>(
    isDesktopRuntime ? "" : BROWSER_PREVIEW_DIR,
  );

  // Popovers & secondary modals
  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyEntries, setHistoryEntries] = useState<HistoryEntry[]>(() =>
    isDesktopRuntime ? [] : buildInitialPreviewHistory(),
  );
  const [isLoadingHistory, setIsLoadingHistory] = useState(false);

  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsExpandAdvanced, setSettingsExpandAdvanced] = useState(false);
  const [batchOpen, setBatchOpen] = useState(false);
  const [batchInitialText, setBatchInitialText] = useState("");
  const [isSubmittingBatch, setIsSubmittingBatch] = useState(false);
  const [platformsOpen, setPlatformsOpen] = useState(false);
  const [installGuideOpen, setInstallGuideOpen] = useState(false);

  // Settings & dependencies
  const [settings, setSettings] = useState<AppSettings>(() =>
    isDesktopRuntime ? DEFAULT_APP_SETTINGS : readPreviewAppSettings(),
  );
  const [dependencies, setDependencies] =
    useState<DependencyHealthReport | null>(null);
  const [ytDlpStatus, setYtDlpStatus] = useState<YtDlpUpdateStatus | null>(
    null,
  );
  const [isUpdatingYtDlp, setIsUpdatingYtDlp] = useState(false);

  const lastNotifiedStatusRef = useRef<Map<string, DownloadStatus>>(new Map());
  const previewTimersRef = useRef<Map<string, number>>(new Map());

  // Live lightweight platform badge while typing in the URL input
  const liveDetected = useMemo(() => {
    const trimmed = urlText.trim();
    if (!trimmed) return null;
    const res = detectPlatformInBrowser(trimmed);
    return res.supported ? res.parsed : null;
  }, [urlText]);

  const livePlatformMeta = useMemo(() => {
    if (!liveDetected) return null;
    return PLATFORM_LIST.find((p) => p.id === liveDetected.platform) ?? null;
  }, [liveDetected]);

  // Opt-in clipboard link detector
  const {
    suggestion: clipboardSuggestion,
    dismissSuggestion: dismissClipboardSuggestion,
    acceptSuggestion: acceptClipboardSuggestion,
  } = useClipboardWatcher({
    enabled: settings.clipboardWatcherEnabled,
    ignoreUrl: urlText.trim() || null,
  });

  // Clean up simulated preview timers on unmount
  useEffect(() => {
    const timers = previewTimersRef.current;
    return () => {
      for (const id of timers.values()) {
        window.clearInterval(id);
      }
      timers.clear();
    };
  }, []);

  // Hydrate settings, default folder, dependencies, and queue on desktop startup
  const refreshDependencies = useCallback(async () => {
    if (!isDesktopRuntime) return;
    try {
      const [depReport, updateStatus] = await Promise.all([
        checkDependencies(),
        checkYtDlpUpdateStatus().catch(() => null),
      ]);
      setDependencies(depReport);
      if (updateStatus) setYtDlpStatus(updateStatus);
    } catch {
      // Non-fatal during startup.
    }
  }, [isDesktopRuntime]);

  useEffect(() => {
    if (!isDesktopRuntime) return;
    let disposed = false;
    let unlistenQueue: (() => void) | null = null;

    async function hydrateDesktop() {
      const [settingsRes, defaultDir, queueSnap] = await Promise.all([
        getAppSettings().catch(() => null),
        getDefaultDownloadDir().catch(() => ""),
        getDownloadQueue().catch(() => null),
      ]);

      if (disposed) return;

      if (settingsRes?.settings) {
        setSettings(settingsRes.settings);
        if (settingsRes.settings.theme) {
          applyThemePreference(settingsRes.settings.theme);
        }
        setDownloadDir(settingsRes.settings.defaultDownloadDir || defaultDir);
      } else if (defaultDir) {
        setDownloadDir(defaultDir);
      }

      if (queueSnap) {
        setTasks(queueSnap.tasks);
      }

      void refreshDependencies();

      try {
        const unlisten = await listenQueueUpdated((snapshot) => {
          if (!disposed) {
            setTasks(snapshot.tasks);
          }
        });
        if (disposed) unlisten();
        else unlistenQueue = unlisten;
      } catch {
        // Ignore if event bridge is unavailable.
      }
    }

    void hydrateDesktop();

    return () => {
      disposed = true;
      unlistenQueue?.();
    };
  }, [applyThemePreference, isDesktopRuntime, refreshDependencies]);

  // Live progress and status updates from Rust backend
  const handleLiveProgress = useCallback((progress: DownloadProgress) => {
    setTasks((prev) =>
      prev.map((task) =>
        task.id === progress.taskId ? { ...task, progress } : task,
      ),
    );
  }, []);

  const handleLiveStatus = useCallback(
    (event: DownloadStatusEvent) => {
      if (event.postprocessor) {
        setPostprocessors((prev) => ({
          ...prev,
          [event.taskId]: event.postprocessor!,
        }));
      }

      setTasks((prev) =>
        prev.map((task) => {
          if (task.id !== event.taskId) return task;
          return {
            ...task,
            status: event.status,
            outputPath: event.outputPath ?? task.outputPath,
            errorMessage:
              event.status === "failed"
                ? (event.errorMessage ?? task.errorMessage)
                : event.status === "completed" || event.status === "cancelled"
                  ? null
                  : task.errorMessage,
            progress:
              event.status === "completed"
                ? {
                    taskId: event.taskId,
                    percent: 100,
                    downloadedBytes:
                      task.progress?.totalBytes ??
                      task.progress?.downloadedBytes ??
                      0,
                    totalBytes:
                      task.progress?.totalBytes ??
                      task.progress?.downloadedBytes ??
                      null,
                    speedBytesPerSec: null,
                    etaSeconds: 0,
                  }
                : task.progress,
          };
        }),
      );

      if (
        event.status === "queued" ||
        event.status === "inspecting" ||
        event.status === "downloading"
      ) {
        lastNotifiedStatusRef.current.delete(event.taskId);
        return;
      }

      if (
        event.status !== "completed" &&
        event.status !== "failed" &&
        event.status !== "cancelled"
      ) {
        return;
      }

      if (lastNotifiedStatusRef.current.get(event.taskId) === event.status) {
        return;
      }
      lastNotifiedStatusRef.current.set(event.taskId, event.status);

      if (event.status === "completed") {
        const actions: ToastAction[] = [];
        if (event.outputPath) {
          actions.push({
            label: "Show in folder",
            onClick: async () => {
              await revealInFolder(event.outputPath, downloadDir);
            },
          });
        }
        pushToast({
          tone: "success",
          title: "Download finished",
          message: event.outputPath?.split(/[\\/]/).pop() ?? "Saved to folder",
          dedupeKey: `done:${event.taskId}`,
          actions,
        });
      } else if (event.status === "failed") {
        pushToast({
          tone: "error",
          title: "Download failed",
          message: event.errorMessage ?? "Unable to download this media.",
          dedupeKey: `fail:${event.taskId}`,
        });
      }
    },
    [downloadDir, pushToast],
  );

  useDownloadEvents({
    onProgress: handleLiveProgress,
    onStatus: handleLiveStatus,
    enabled: isDesktopRuntime,
  });

  // Load history whenever the History popover opens
  const loadHistory = useCallback(async () => {
    if (!isDesktopRuntime) return;
    setIsLoadingHistory(true);
    try {
      const res = await getDownloadHistory();
      setHistoryEntries(res.entries);
    } catch {
      // Ignore transient storage errors.
    } finally {
      setIsLoadingHistory(false);
    }
  }, [isDesktopRuntime]);

  const toggleHistoryPopover = useCallback(() => {
    setHistoryOpen((prev) => {
      const next = !prev;
      if (next) void loadHistory();
      return next;
    });
  }, [loadHistory]);

  // Helper to simulate progress cleanly when previewing in plain browser
  const startPreviewDownload = useCallback(
    (
      title: string,
      url: string,
      platform: ParsedPlatformUrl["platform"],
      preset: DownloadQualityPreset,
      thumbnailUrl: string | null = null,
    ) => {
      const taskId = `preview-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      const now = Date.now();
      const totalBytes =
        preset.type === "audio_mp3" || preset.type === "audio_m4a"
          ? 3_600_000
          : 22_400_000;
      const ext =
        preset.type === "audio_mp3"
          ? "mp3"
          : preset.type === "audio_m4a"
            ? "m4a"
            : "mp4";

      const newTask: DownloadTask = {
        id: taskId,
        request: {
          url,
          platform,
          outputDir: downloadDir || BROWSER_PREVIEW_DIR,
          preset,
          embedSubtitles: false,
          subtitleLang: null,
        },
        title,
        thumbnailUrl,
        status: "downloading",
        progress: {
          taskId,
          percent: 8,
          downloadedBytes: Math.round(totalBytes * 0.08),
          totalBytes,
          speedBytesPerSec: 3_200_000,
          etaSeconds: 6,
        },
        outputPath: null,
        errorMessage: null,
        createdAtEpochMs: now,
        updatedAtEpochMs: now,
      };

      setTasks((prev) => [newTask, ...prev]);

      let pct = 8;
      const timerId = window.setInterval(() => {
        pct = Math.min(100, pct + 23);
        if (pct >= 100) {
          window.clearInterval(timerId);
          previewTimersRef.current.delete(taskId);
          const outputPath = `${downloadDir || BROWSER_PREVIEW_DIR}/${title}.${ext}`;
          setTasks((prev) =>
            prev.map((item) =>
              item.id === taskId
                ? {
                    ...item,
                    status: "completed",
                    outputPath,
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
          setHistoryEntries((prev) => [
            {
              id: `hist-${taskId}`,
              url,
              platform,
              title,
              uploader: null,
              thumbnailUrl,
              preset,
              outputDir: downloadDir || BROWSER_PREVIEW_DIR,
              outputPath,
              filesizeBytes: totalBytes,
              downloadedAtEpochMs: Date.now(),
            },
            ...prev,
          ]);
        } else {
          setTasks((prev) =>
            prev.map((item) =>
              item.id === taskId
                ? {
                    ...item,
                    progress: {
                      taskId,
                      percent: pct,
                      downloadedBytes: Math.round((totalBytes * pct) / 100),
                      totalBytes,
                      speedBytesPerSec: 3_400_000,
                      etaSeconds: Math.max(1, Math.round((100 - pct) / 20)),
                    },
                  }
                : item,
            ),
          );
        }
      }, 380);
      previewTimersRef.current.set(taskId, timerId);
    },
    [downloadDir],
  );

  // Main "Download" button flow: inspect URL -> open DownloadOptionsModal
  const inspectUrlAndOpenOptions = useCallback(
    async (rawInput: string) => {
      const trimmed = rawInput.trim();
      if (!trimmed) {
        setUrlError("Paste a video link first.");
        urlInputRef.current?.focus();
        return;
      }

      if (hasMultipleUrlLines(trimmed)) {
        setBatchInitialText(trimmed);
        setBatchOpen(true);
        return;
      }

      setUrlError(null);
      setIsInspecting(true);

      try {
        const detection = isDesktopRuntime
          ? await detectPlatform(trimmed)
          : detectPlatformInBrowser(trimmed);

        if (!detection.supported || !detection.parsed) {
          setUrlError(
            detection.message ??
              "Unsupported link. Paste a public link from TikTok, YouTube, Instagram, Facebook, X, Pinterest, or Threads.",
          );
          return;
        }

        const parsed = detection.parsed;
        setInspectedParsedUrl(parsed);

        if (parsed.platform === "youtube" && parsed.kindHint === "playlist") {
          if (!isDesktopRuntime) {
            setInspectedMedia(null);
            setInspectedPresets([]);
            setInspectedCarousel([]);
            setInspectedPlaylist(buildBrowserPreviewPlaylist(parsed));
            setOptionsOpen(true);
            return;
          }

          const plRes = await fetchPlaylistInfo(parsed.normalizedUrl);
          if (!plRes.ok || !plRes.playlist) {
            setUrlError(
              plRes.error?.message ?? "Failed to inspect YouTube playlist.",
            );
            return;
          }
          setInspectedMedia(null);
          setInspectedPresets([]);
          setInspectedCarousel([]);
          setInspectedPlaylist(plRes.playlist);
          setOptionsOpen(true);
          return;
        }

        if (!isDesktopRuntime) {
          const sample = buildBrowserPreviewSample(parsed);
          setInspectedMedia(sample.media);
          setInspectedPresets(sample.presets);
          setInspectedCarousel(sample.carouselItems);
          setInspectedPlaylist(null);
          setOptionsOpen(true);
          return;
        }

        const infoRes = await fetchMediaInfo(parsed.normalizedUrl);
        if (!infoRes.ok || !infoRes.media) {
          setUrlError(
            infoRes.error?.message ??
              "Could not read media info. Make sure the link is public and non-DRM.",
          );
          return;
        }

        setInspectedMedia(infoRes.media);
        setInspectedPresets(infoRes.presets);
        setInspectedCarousel(infoRes.carouselItems ?? []);
        setInspectedPlaylist(null);
        setOptionsOpen(true);
      } catch (err) {
        setUrlError(
          err instanceof Error ? err.message : "Failed to inspect link.",
        );
      } finally {
        setIsInspecting(false);
      }
    },
    [isDesktopRuntime],
  );

  const handleLoadPlaylistFromModal = useCallback(async () => {
    if (!inspectedParsedUrl) return;
    setIsLoadingPlaylist(true);
    try {
      if (!isDesktopRuntime) {
        setInspectedPlaylist(buildBrowserPreviewPlaylist(inspectedParsedUrl));
        return;
      }
      const plRes = await fetchPlaylistInfo(inspectedParsedUrl.normalizedUrl);
      if (!plRes.ok || !plRes.playlist) {
        pushToast({
          tone: "error",
          title: "Playlist error",
          message: plRes.error?.message ?? "Unable to load playlist.",
        });
        return;
      }
      setInspectedPlaylist(plRes.playlist);
    } finally {
      setIsLoadingPlaylist(false);
    }
  }, [inspectedParsedUrl, isDesktopRuntime, pushToast]);

  // Execute a chosen single format immediately from DownloadOptionsModal
  const handleSelectSingleFormat = useCallback(
    async (choice: SingleFormatChoice) => {
      if (!inspectedMedia) return;
      const targetDir = downloadDir.trim() || BROWSER_PREVIEW_DIR;
      setOptionsOpen(false);
      setUrlText("");
      setUrlError(null);

      if (!isDesktopRuntime) {
        startPreviewDownload(
          inspectedMedia.title,
          inspectedMedia.url,
          inspectedMedia.platform,
          choice.preset,
          inspectedMedia.thumbnailUrl,
        );
        return;
      }

      try {
        const res = await startDownload({
          url: inspectedMedia.url,
          outputDir: targetDir,
          preset: choice.preset,
          platform: inspectedMedia.platform,
          title: inspectedMedia.title,
          thumbnailUrl: inspectedMedia.thumbnailUrl,
          audioQuality: settings.defaultAudioQuality,
          embedSubtitles: choice.subtitleMode === "embed",
          subtitleMode: choice.subtitleMode,
          subtitleLang: choice.subtitleLang,
          includeAutoSubtitles: choice.includeAutoSubtitles,
          embedMetadata: settings.embedMetadata,
          embedThumbnail: settings.embedThumbnail,
        });

        if (!res.ok) {
          pushToast({
            tone: "error",
            title: "Could not start download",
            message: res.errorMessage ?? "Unknown error.",
          });
        }
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Could not start download",
          message: err instanceof Error ? err.message : "Unknown error.",
        });
      }
    },
    [
      downloadDir,
      inspectedMedia,
      isDesktopRuntime,
      pushToast,
      settings.defaultAudioQuality,
      settings.embedMetadata,
      settings.embedThumbnail,
      startPreviewDownload,
    ],
  );

  const handleSelectCarouselItems = useCallback(
    async (items: CarouselMediaItem[], preset: DownloadQualityPreset) => {
      if (!inspectedMedia || items.length === 0) return;
      const targetDir = downloadDir.trim() || BROWSER_PREVIEW_DIR;
      const playlistItemsSpec = items
        .map((i) => i.index)
        .sort((a, b) => a - b)
        .join(",");
      setOptionsOpen(false);
      setUrlText("");
      setUrlError(null);

      if (!isDesktopRuntime) {
        for (const item of items) {
          startPreviewDownload(
            item.title,
            item.url,
            inspectedMedia.platform,
            preset,
            item.thumbnailUrl,
          );
        }
        return;
      }

      const res = await startDownload({
        url: inspectedMedia.url,
        outputDir: targetDir,
        preset,
        platform: inspectedMedia.platform,
        title: `${inspectedMedia.title} (${items.length} items)`,
        thumbnailUrl: inspectedMedia.thumbnailUrl,
        audioQuality: settings.defaultAudioQuality,
        embedMetadata: settings.embedMetadata,
        embedThumbnail: settings.embedThumbnail,
        playlistItems: playlistItemsSpec,
      });

      if (!res.ok) {
        pushToast({
          tone: "error",
          title: "Could not start carousel download",
          message: res.errorMessage ?? "Unknown error.",
        });
      }
    },
    [
      downloadDir,
      inspectedMedia,
      isDesktopRuntime,
      pushToast,
      settings.defaultAudioQuality,
      settings.embedMetadata,
      settings.embedThumbnail,
      startPreviewDownload,
    ],
  );

  const handleSelectPlaylistEntries = useCallback(
    async (entries: PlaylistEntry[], preset: DownloadQualityPreset) => {
      if (entries.length === 0) return;
      const targetDir = downloadDir.trim() || BROWSER_PREVIEW_DIR;
      setOptionsOpen(false);
      setUrlText("");
      setUrlError(null);

      if (!isDesktopRuntime) {
        for (const entry of entries) {
          startPreviewDownload(
            entry.title,
            entry.url,
            "youtube",
            preset,
            entry.thumbnailUrl,
          );
        }
        return;
      }

      const urls = entries.map((e) => e.url);
      const res = await enqueueBatchDownloads({
        urls,
        outputDir: targetDir,
        preset,
        audioQuality: settings.defaultAudioQuality,
        embedMetadata: settings.embedMetadata,
        embedThumbnail: settings.embedThumbnail,
      });

      if (res.enqueued.length > 0) {
        pushToast({
          tone: "info",
          title: "Playlist queued",
          message: `${res.enqueued.length} videos added to downloads.`,
        });
      }
    },
    [
      downloadDir,
      isDesktopRuntime,
      pushToast,
      settings.defaultAudioQuality,
      settings.embedMetadata,
      settings.embedThumbnail,
      startPreviewDownload,
    ],
  );

  // Batch modal submission
  const handleSubmitBatch = useCallback(
    async (rawText: string, preset: DownloadQualityPreset) => {
      const targetDir = downloadDir.trim() || BROWSER_PREVIEW_DIR;
      setIsSubmittingBatch(true);
      try {
        const parsed = detectBatchPlatformsInBrowser(rawText);
        if (!isDesktopRuntime) {
          for (const item of parsed.valid) {
            startPreviewDownload(
              `${item.parsed.platform} (${item.parsed.contentId ?? "clip"})`,
              item.parsed.normalizedUrl,
              item.parsed.platform,
              preset,
            );
          }
          setBatchOpen(false);
          setBatchInitialText("");
          return;
        }

        const res = await enqueueBatchDownloads({
          urls: parsed.valid.map((item) => item.parsed.normalizedUrl),
          outputDir: targetDir,
          preset,
          audioQuality: settings.defaultAudioQuality,
          embedMetadata: settings.embedMetadata,
          embedThumbnail: settings.embedThumbnail,
        });

        setBatchOpen(false);
        setBatchInitialText("");
        pushToast({
          tone: res.enqueued.length > 0 ? "success" : "warning",
          title: "Batch queued",
          message: `${res.enqueued.length} links added to downloads.`,
        });
      } finally {
        setIsSubmittingBatch(false);
      }
    },
    [
      downloadDir,
      isDesktopRuntime,
      pushToast,
      settings.defaultAudioQuality,
      settings.embedMetadata,
      settings.embedThumbnail,
      startPreviewDownload,
    ],
  );

  // Task actions
  const runTaskAction = useCallback(
    async (taskId: string, fn: () => Promise<void>) => {
      setPendingTaskMap((prev) => ({ ...prev, [taskId]: true }));
      try {
        await fn();
      } finally {
        setPendingTaskMap((prev) => {
          const next = { ...prev };
          delete next[taskId];
          return next;
        });
      }
    },
    [],
  );

  const handleCancelTask = useCallback(
    (taskId: string) => {
      void runTaskAction(taskId, async () => {
        if (!isDesktopRuntime) {
          const timer = previewTimersRef.current.get(taskId);
          if (timer != null) {
            window.clearInterval(timer);
            previewTimersRef.current.delete(taskId);
          }
          setTasks((prev) =>
            prev.map((t) =>
              t.id === taskId ? { ...t, status: "cancelled" } : t,
            ),
          );
          return;
        }
        await cancelDownloadTask(taskId);
      });
    },
    [isDesktopRuntime, runTaskAction],
  );

  const handleRetryTask = useCallback(
    (taskId: string) => {
      void runTaskAction(taskId, async () => {
        if (!isDesktopRuntime) {
          const target = tasks.find((t) => t.id === taskId);
          if (target) {
            setTasks((prev) => prev.filter((t) => t.id !== taskId));
            startPreviewDownload(
              target.title ?? target.request.url,
              target.request.url,
              target.request.platform,
              target.request.preset,
              target.thumbnailUrl,
            );
          }
          return;
        }
        await retryDownloadTask(taskId);
      });
    },
    [isDesktopRuntime, runTaskAction, startPreviewDownload, tasks],
  );

  const handleRemoveTask = useCallback(
    (taskId: string) => {
      void runTaskAction(taskId, async () => {
        if (!isDesktopRuntime) {
          setTasks((prev) => prev.filter((t) => t.id !== taskId));
          return;
        }
        await removeDownloadTask(taskId);
      });
    },
    [isDesktopRuntime, runTaskAction],
  );

  const handleClearFinished = useCallback(async () => {
    const finishedCount = tasks.filter((t) => isTerminalStatus(t.status)).length;
    if (finishedCount === 0) return;

    if (!isDesktopRuntime) {
      setTasks((prev) => prev.filter((t) => !isTerminalStatus(t.status)));
      pushToast({
        tone: "info",
        title: "Downloads cleared",
        message: `Removed ${finishedCount} finished item${finishedCount === 1 ? "" : "s"}.`,
      });
      return;
    }

    const res = await clearFinishedTasks();
    if (res.removedCount > 0) {
      pushToast({
        tone: "info",
        title: "Downloads cleared",
        message: `Removed ${res.removedCount} finished item${res.removedCount === 1 ? "" : "s"}.`,
      });
    }
  }, [isDesktopRuntime, pushToast, tasks]);

  const handleOpenFile = useCallback(
    async (task: DownloadTask) => {
      if (!task.outputPath) return;
      if (!isDesktopRuntime) {
        pushToast({
          tone: "info",
          title: "Browser preview",
          message: `Desktop runtime would open: ${task.outputPath}`,
        });
        return;
      }
      const res = await openDownloadedFile(task.outputPath);
      if (!res.ok) {
        pushToast({
          tone: "error",
          title: "Failed to open file",
          message: res.message ?? "File not found.",
        });
      }
    },
    [isDesktopRuntime, pushToast],
  );

  const handleRevealInFolder = useCallback(
    async (path?: string | null, fallbackDir?: string | null) => {
      const dir = fallbackDir || downloadDir;
      if (!isDesktopRuntime) {
        pushToast({
          tone: "info",
          title: "Browser preview",
          message: `Desktop runtime would reveal: ${path || dir}`,
        });
        return;
      }
      const res = await revealInFolder(path, dir);
      if (!res.ok) {
        pushToast({
          tone: "error",
          title: "Could not open folder",
          message: res.message ?? "Folder is unavailable.",
        });
      }
    },
    [downloadDir, isDesktopRuntime, pushToast],
  );

  // Bottom "Save to" folder picker
  const handleChangeDownloadDir = useCallback(async () => {
    if (isAndroid) {
      pushToast({
        tone: "info",
        title: "Android Downloads folder",
        message: `Files are saved directly to ${downloadDir || "Downloads/Simpan"} so they appear in your Gallery.`,
      });
      return;
    }
    if (!isDesktopRuntime) {
      pushToast({
        tone: "info",
        title: "Browser preview",
        message: "Native folder picker is available in the desktop app.",
      });
      return;
    }

    const selected = await pickDownloadDirectory(downloadDir || undefined);
    if (!selected) return;

    const validation = await validateDownloadDir(selected);
    if (!validation.valid) {
      pushToast({
        tone: "error",
        title: "Invalid folder",
        message: validation.message ?? "Selected folder is not writable.",
      });
      return;
    }

    const resolvedDir = validation.normalizedPath ?? selected;
    setDownloadDir(resolvedDir);
    const updated: AppSettings = {
      ...settings,
      defaultDownloadDir: resolvedDir,
    };
    const saved = await updateAppSettings(updated).catch(() => null);
    if (saved?.ok) {
      setSettings(saved.settings);
    } else {
      setSettings(updated);
    }
  }, [downloadDir, isDesktopRuntime, pushToast, settings]);

  // Settings modal handlers
  const handleSaveSettings = useCallback(
    async (next: AppSettings) => {
      if (next.theme) {
        applyThemePreference(next.theme);
      }

      if (!isDesktopRuntime) {
        writePreviewAppSettings(next);
        setSettings(next);
        pushToast({
          tone: "success",
          title: "Settings saved",
        });
        return;
      }

      const res = await updateAppSettings(next);
      if (!res.ok) {
        pushToast({
          tone: "error",
          title: "Failed to save settings",
          message: res.errorMessage ?? "Invalid setting value.",
        });
        return;
      }

      setSettings(res.settings);
      if (res.settings.defaultDownloadDir) {
        setDownloadDir(res.settings.defaultDownloadDir);
      }
      await setQueueConcurrency(res.settings.maxConcurrentDownloads).catch(
        () => null,
      );
      pushToast({ tone: "success", title: "Settings saved" });
    },
    [applyThemePreference, isDesktopRuntime, pushToast],
  );

  const handleResetSettings = useCallback(async () => {
    applyThemePreference("dark");
    if (!isDesktopRuntime) {
      writePreviewAppSettings(DEFAULT_APP_SETTINGS);
      setSettings(DEFAULT_APP_SETTINGS);
      return;
    }
    const res = await resetAppSettings();
    if (res.ok) {
      setSettings(res.settings);
      const defaultDir = await getDefaultDownloadDir().catch(() => "");
      if (defaultDir) setDownloadDir(defaultDir);
    }
  }, [applyThemePreference, isDesktopRuntime]);

  const handleRemoveSpeedLimit = useCallback(async () => {
    await handleSaveSettings({
      ...settings,
      downloadRateLimit: null,
    });
  }, [handleSaveSettings, settings]);

  const handleUpdateYtDlp = useCallback(async () => {
    if (!isDesktopRuntime || isUpdatingYtDlp) return;
    setIsUpdatingYtDlp(true);
    try {
      const res = await runYtDlpUpdate();
      pushToast({
        tone: res.ok ? "success" : "warning",
        title: res.ok ? "yt-dlp updated" : "Update notice",
        message: res.message,
      });
      await refreshDependencies();
    } finally {
      setIsUpdatingYtDlp(false);
    }
  }, [isDesktopRuntime, isUpdatingYtDlp, pushToast, refreshDependencies]);

  // Auto-fill and inspect URLs shared into Simpan from other Android apps
  useEffect(() => {
    return listenAndroidShareUrl((sharedUrl) => {
      setUrlText(sharedUrl);
      setUrlError(null);
      void inspectUrlAndOpenOptions(sharedUrl);
    });
  }, [inspectUrlAndOpenOptions]);

  const handleFormSubmit = (event: FormEvent) => {
    event.preventDefault();
    void inspectUrlAndOpenOptions(urlText);
  };

  const handleUrlPaste = (event: ClipboardEvent<HTMLInputElement>) => {
    const pasted = event.clipboardData.getData("text");
    if (hasMultipleUrlLines(pasted)) {
      event.preventDefault();
      setBatchInitialText(pasted);
      setBatchOpen(true);
    }
  };

  const finishedCount = tasks.filter((t) => isTerminalStatus(t.status)).length;
  const missingDeps = dependencies?.missing ?? [];
  const hasMissingDeps = isDesktopRuntime && missingDeps.length > 0;

  return (
    <div className="simpan-window">
      {/* Top Floating Toolbar Card */}
      <form className="toolbar-card" onSubmit={handleFormSubmit} noValidate>
        <div className="url-input-wrap">
          <input
            ref={urlInputRef}
            type="text"
            className={`url-input${urlError ? " is-error" : ""}`}
            placeholder="Paste a video link here"
            aria-label="Paste a video link here"
            value={urlText}
            onChange={(e) => {
              setUrlText(e.target.value);
              if (urlError) setUrlError(null);
            }}
            onPaste={handleUrlPaste}
            autoComplete="off"
            spellCheck={false}
          />
          {urlText ? (
            <button
              type="button"
              className="url-clear-btn"
              onClick={() => {
                setUrlText("");
                setUrlError(null);
                urlInputRef.current?.focus();
              }}
              aria-label="Clear link"
              title="Clear"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          ) : null}
        </div>

        <button
          type="submit"
          className="primary-download-btn"
          disabled={isInspecting}
        >
          {isInspecting ? (
            <>
              <RefreshIcon className="primary-download-icon is-spinning" />
              <span>Checking...</span>
            </>
          ) : (
            <>
              <DownloadTrayIcon className="primary-download-icon" />
              <span>Download</span>
            </>
          )}
        </button>

        <span className="toolbar-divider" aria-hidden="true" />

        <div className="toolbar-icon-group">
          <button
            type="button"
            className={`toolbar-icon-btn${historyOpen ? " is-active" : ""}`}
            title="History"
            aria-label="History"
            aria-expanded={historyOpen}
            onClick={toggleHistoryPopover}
          >
            <HistoryIcon className="toolbar-icon-svg" />
          </button>

          <button
            type="button"
            className="toolbar-icon-btn"
            title="Clear downloads"
            aria-label="Clear downloads"
            disabled={finishedCount === 0}
            onClick={() => void handleClearFinished()}
          >
            <TrashIcon className="toolbar-icon-svg" />
          </button>

          <button
            type="button"
            className="toolbar-icon-btn"
            title="Batch download (multiple links)"
            aria-label="Batch download"
            onClick={() => {
              setBatchInitialText("");
              setBatchOpen(true);
            }}
          >
            <ListPlusIcon className="toolbar-icon-svg" />
          </button>

          <button
            type="button"
            className="toolbar-icon-btn"
            title="Supported platforms"
            aria-label="Supported platforms"
            onClick={() => setPlatformsOpen(true)}
          >
            <GlobeIcon className="toolbar-icon-svg" />
          </button>

          <button
            type="button"
            className="toolbar-icon-btn"
            title="Settings"
            aria-label="Settings"
            onClick={() => {
              setSettingsExpandAdvanced(false);
              setSettingsOpen(true);
            }}
          >
            <SettingsIcon className="toolbar-icon-svg" />
            {hasMissingDeps ? (
              <span className="toolbar-badge-dot" aria-hidden="true" />
            ) : null}
          </button>
        </div>
      </form>

      {/* Full-width error banner (never overlaps toolbar icons on mobile or desktop) */}
      {urlError ? (
        <div className="url-error-tip" role="alert">
          <AlertTriangleIcon className="url-error-tip-icon" />
          <div className="url-error-tip-body">
            <span className="url-error-tip-text">{urlError}</span>
            {(() => {
              const lower = urlError.toLowerCase();
              const showUpdateBtn =
                isDesktopRuntime &&
                (lower.includes("yt-dlp") ||
                  lower.includes("extract") ||
                  lower.includes("latest version") ||
                  lower.includes("cannot parse") ||
                  lower.includes("tiktok"));
              const showCookiesBtn =
                isDesktopRuntime &&
                (lower.includes("cookie") ||
                  lower.includes("login") ||
                  lower.includes("rate-limit") ||
                  lower.includes("rate limit") ||
                  lower.includes("429") ||
                  lower.includes("privat"));
              if (!showUpdateBtn && !showCookiesBtn) return null;
              return (
                <div className="url-error-actions">
                  {showUpdateBtn ? (
                    <button
                      type="button"
                      className="url-error-action-btn"
                      disabled={isUpdatingYtDlp}
                      onClick={() => void handleUpdateYtDlp()}
                    >
                      <RefreshIcon
                        className={`btn-icon-sm${isUpdatingYtDlp ? " is-spinning" : ""}`}
                      />
                      <span>
                        {isUpdatingYtDlp ? "Updating yt-dlp..." : "Update yt-dlp"}
                      </span>
                    </button>
                  ) : null}
                  {showCookiesBtn ? (
                    <button
                      type="button"
                      className="url-error-action-btn"
                      onClick={() => {
                        setSettingsExpandAdvanced(true);
                        setSettingsOpen(true);
                      }}
                    >
                      <span>Cookies Settings</span>
                    </button>
                  ) : null}
                </div>
              );
            })()}
          </div>
          <button
            type="button"
            className="pill-dismiss-btn"
            onClick={() => setUrlError(null)}
            aria-label="Dismiss error"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>
      ) : null}

      {/* Compact Status Pill Row */}
      <div className="status-pills-row">
        {livePlatformMeta && liveDetected ? (
          <div className="status-pill" role="status">
            <span
              className="platform-dot"
              style={{ backgroundColor: livePlatformMeta.color }}
              aria-hidden="true"
            />
            <strong>{livePlatformMeta.name}</strong>
            <span>
              &middot;{" "}
              {liveDetected.kindHint === "playlist"
                ? "Playlist"
                : liveDetected.kindHint === "carousel"
                  ? "Carousel"
                  : liveDetected.isShortLink
                    ? "Short link"
                    : "Public video"}
            </span>
          </div>
        ) : (
          <div className="status-pill">
            <DownloadTrayIcon className="status-pill-icon" />
            <span>Free &amp; local:</span>
            <strong>7 platforms</strong>
            <button
              type="button"
              className="status-pill-link"
              onClick={() => setPlatformsOpen(true)}
            >
              View supported
            </button>
          </div>
        )}

        {settings.downloadRateLimit ? (
          <div className="status-pill">
            <span>
              Limit <strong>{settings.downloadRateLimit}/s</strong>
            </span>
            <button
              type="button"
              className="status-pill-link"
              onClick={() => void handleRemoveSpeedLimit()}
            >
              Remove speed limit
            </button>
          </div>
        ) : null}

        {hasMissingDeps ? (
          <div className="status-pill is-warning" role="alert">
            <AlertTriangleIcon className="status-pill-icon" />
            <span>Missing {missingDeps.join(" & ")}</span>
            <button
              type="button"
              className="status-pill-link"
              onClick={() => setInstallGuideOpen(true)}
            >
              Install guide
            </button>
          </div>
        ) : null}

        {clipboardSuggestion ? (
          <div className="status-pill" role="status">
            <span>Copied link detected</span>
            <button
              type="button"
              className="status-pill-link"
              onClick={() => {
                const accepted = acceptClipboardSuggestion();
                if (accepted) {
                  setUrlText(accepted.parsed.normalizedUrl);
                  void inspectUrlAndOpenOptions(accepted.parsed.normalizedUrl);
                }
              }}
            >
              Download
            </button>
            <button
              type="button"
              className="pill-dismiss-btn"
              onClick={dismissClipboardSuggestion}
              aria-label="Dismiss clipboard suggestion"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          </div>
        ) : null}
      </div>

      {/* Main Center Stage: Empty State OR Downloads List */}
      <main className="downloads-stage" aria-label="Downloads">
        {tasks.length === 0 ? (
          <div className="empty-state">
            <div className="empty-state-circle" aria-hidden="true">
              <DownloadTrayIcon className="empty-state-icon" />
            </div>
            <h1 className="empty-state-title">No downloads yet</h1>
            <p className="empty-state-subtitle">
              Paste a video link above and press Download to choose the quality.
            </p>
          </div>
        ) : (
          <div className="downloads-list">
            {tasks.map((task) => (
              <DownloadRowCard
                key={task.id}
                task={task}
                postprocessor={postprocessors[task.id] ?? null}
                isActionPending={Boolean(pendingTaskMap[task.id])}
                onCancel={handleCancelTask}
                onRetry={handleRetryTask}
                onOpenFile={(t) => void handleOpenFile(t)}
                onRevealInFolder={(t) =>
                  void handleRevealInFolder(t.outputPath, t.request.outputDir)
                }
                onRemove={handleRemoveTask}
              />
            ))}
          </div>
        )}
      </main>

      {/* Bottom Floating "Save to" Bar */}
      <footer className="save-bar-card" aria-label="Download folder">
        <div className="save-bar-left">
          <FolderOutlineIcon className="save-bar-folder-icon" />
          <span className="save-bar-label">Save to</span>
          <span
            className="save-bar-path"
            title={downloadDir || "Default Downloads"}
          >
            {downloadDir || "Default Downloads"}
          </span>
        </div>

        <div className="save-bar-actions">
          <button
            type="button"
            className="save-bar-icon-btn"
            title="Open download folder"
            aria-label="Open download folder"
            onClick={() => void handleRevealInFolder(null, downloadDir)}
          >
            <FolderSolidIcon className="save-bar-icon-svg" />
          </button>

          <button
            type="button"
            className="save-bar-icon-btn"
            title="Change download folder"
            aria-label="Change download folder"
            onClick={() => void handleChangeDownloadDir()}
          >
            <PencilIcon className="save-bar-icon-svg" />
          </button>
        </div>
      </footer>

      {/* Popovers & Modals */}
      <HistoryPopover
        open={historyOpen}
        entries={historyEntries}
        isLoading={isLoadingHistory}
        onClose={() => setHistoryOpen(false)}
        onSelectUrl={(url) => {
          setUrlText(url);
          void inspectUrlAndOpenOptions(url);
        }}
        onRevealEntry={(entry) =>
          void handleRevealInFolder(entry.outputPath, entry.outputDir)
        }
        onDeleteEntry={(entryId) => {
          if (!isDesktopRuntime) {
            setHistoryEntries((prev) => prev.filter((e) => e.id !== entryId));
            return;
          }
          void deleteHistoryEntry(entryId).then(() => loadHistory());
        }}
        onClearAll={() => {
          if (!isDesktopRuntime) {
            setHistoryEntries([]);
            return;
          }
          void clearDownloadHistory().then(() => setHistoryEntries([]));
        }}
      />

      <DownloadOptionsModal
        open={optionsOpen}
        media={inspectedMedia}
        presets={inspectedPresets}
        carouselItems={inspectedCarousel}
        playlist={inspectedPlaylist}
        defaultSubtitleMode={settings.defaultSubtitleMode}
        defaultSubtitleLang={settings.defaultSubtitleLang}
        canLoadPlaylist={Boolean(
          inspectedParsedUrl &&
            inspectedParsedUrl.platform === "youtube" &&
            inspectedParsedUrl.hasPlaylist,
        )}
        isLoadingPlaylist={isLoadingPlaylist}
        onLoadPlaylist={() => void handleLoadPlaylistFromModal()}
        onClose={() => setOptionsOpen(false)}
        onSelectSingle={(choice) => void handleSelectSingleFormat(choice)}
        onSelectCarousel={(items, preset) =>
          void handleSelectCarouselItems(items, preset)
        }
        onSelectPlaylist={(entries, preset) =>
          void handleSelectPlaylistEntries(entries, preset)
        }
      />

      <SettingsModal
        open={settingsOpen}
        settings={settings}
        activeTheme={theme}
        isDesktopRuntime={isDesktopRuntime}
        isAndroid={isAndroid}
        defaultExpandAdvanced={settingsExpandAdvanced}
        dependencies={dependencies}
        ytDlpStatus={ytDlpStatus}
        isUpdatingYtDlp={isUpdatingYtDlp}
        onClose={() => {
          setSettingsOpen(false);
          setSettingsExpandAdvanced(false);
        }}
        onSave={handleSaveSettings}
        onReset={handleResetSettings}
        onUpdateYtDlp={handleUpdateYtDlp}
        onOpenInstallGuide={() => {
          setSettingsOpen(false);
          setInstallGuideOpen(true);
        }}
        onCopiedDiagnostics={() =>
          pushToast({
            tone: "success",
            title: "Diagnostics copied",
            message: "Privacy-safe system summary copied to clipboard.",
          })
        }
      />

      <BatchModal
        open={batchOpen}
        initialText={batchInitialText}
        isSubmitting={isSubmittingBatch}
        onClose={() => setBatchOpen(false)}
        onSubmit={(raw, preset) => void handleSubmitBatch(raw, preset)}
      />

      <PlatformsModal
        open={platformsOpen}
        onClose={() => setPlatformsOpen(false)}
        onTryExample={(url) => {
          setUrlText(url);
          setUrlError(null);
          urlInputRef.current?.focus();
        }}
      />

      <DependencyInstallModal
        open={installGuideOpen}
        missing={missingDeps.length > 0 ? missingDeps : ["yt-dlp", "ffmpeg"]}
        platformOs={dependencies?.platformOs ?? "windows"}
        onClose={() => setInstallGuideOpen(false)}
        onRecheck={() => {
          void refreshDependencies();
          setInstallGuideOpen(false);
        }}
      />
    </div>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <AppContent />
    </ToastProvider>
  );
}
