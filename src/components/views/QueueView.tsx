import {
  type KeyboardEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useDownloadEvents, useToast } from "../../hooks";
import {
  cancelDownloadTask,
  clearFinishedTasks,
  getDownloadQueue,
  isTauriRuntime,
  listenQueueUpdated,
  openDownloadedFile,
  removeDownloadTask,
  retryDownloadTask,
  revealInFolder,
  setQueueConcurrency,
} from "../../lib/tauri";
import type {
  DownloadProgress,
  DownloadQualityPreset,
  DownloadStatus,
  DownloadStatusEvent,
  DownloadTask,
  QueueSnapshot,
} from "../../types";
import {
  ActiveDownloadCard,
  type ActiveDownloadItem,
} from "../ActiveDownloadCard";
import {
  AlertTriangleIcon,
  CloseIcon,
  DownloadIcon,
  FolderIcon,
  QueueIcon,
  RefreshIcon,
  SlidersIcon,
  TrashIcon,
} from "../Icons";

export type QueueFilterId =
  | "all"
  | "active"
  | "queued"
  | "completed"
  | "failed";

export interface QueueViewProps {
  onNavigateToDownload?: () => void;
}

const CONCURRENCY_OPTIONS = [1, 2, 3, 4, 5, 6] as const;

const EMPTY_SNAPSHOT: QueueSnapshot = {
  tasks: [],
  maxConcurrency: 2,
  activeCount: 0,
  queuedCount: 0,
  completedCount: 0,
  failedCount: 0,
  cancelledCount: 0,
};

function isActiveStatus(status: DownloadStatus): boolean {
  return (
    status === "inspecting" ||
    status === "downloading" ||
    status === "muxing"
  );
}

function isTerminalStatus(status: DownloadStatus): boolean {
  return (
    status === "completed" || status === "failed" || status === "cancelled"
  );
}

function isFailedOrCancelledStatus(status: DownloadStatus): boolean {
  return status === "failed" || status === "cancelled";
}

function recalculateSnapshot(
  tasks: DownloadTask[],
  maxConcurrency: number,
): QueueSnapshot {
  let activeCount = 0;
  let queuedCount = 0;
  let completedCount = 0;
  let failedCount = 0;
  let cancelledCount = 0;

  for (const task of tasks) {
    if (task.status === "queued") {
      queuedCount += 1;
    } else if (isActiveStatus(task.status)) {
      activeCount += 1;
    } else if (task.status === "completed") {
      completedCount += 1;
    } else if (task.status === "failed") {
      failedCount += 1;
    } else if (task.status === "cancelled") {
      cancelledCount += 1;
    }
  }

  return {
    tasks,
    maxConcurrency,
    activeCount,
    queuedCount,
    completedCount,
    failedCount,
    cancelledCount,
  };
}

function describePreset(preset: DownloadQualityPreset): {
  label: string;
  extension: string;
} {
  switch (preset.type) {
    case "best":
      return { label: "Kualitas Terbaik", extension: "mp4" };
    case "p1080":
      return { label: "1080p Full HD", extension: "mp4" };
    case "p720":
      return { label: "720p HD", extension: "mp4" };
    case "p480":
      return { label: "480p SD", extension: "mp4" };
    case "audio_mp3":
      return { label: "Audio MP3", extension: "mp3" };
    case "audio_m4a":
      return { label: "Audio M4A", extension: "m4a" };
    case "custom":
      return { label: `Format #${preset.formatId}`, extension: "media" };
  }
}

function mapDownloadTaskToCardItem(
  task: DownloadTask,
  postprocessor: string | null,
  isSimulatedPreview: boolean,
): ActiveDownloadItem {
  const presetInfo = describePreset(task.request.preset);
  return {
    taskId: task.id,
    title: task.title?.trim() || task.request.url,
    platform: task.request.platform,
    presetLabel: presetInfo.label,
    extension: presetInfo.extension,
    outputDir: task.request.outputDir,
    outputPath: task.outputPath,
    status: task.status,
    progress: task.progress,
    postprocessor,
    errorMessage: task.errorMessage,
    isSimulatedPreview,
  };
}

function buildBrowserPreviewSnapshot(): {
  snapshot: QueueSnapshot;
  postprocessors: Record<string, string>;
} {
  const now = Date.now();
  const tasks: DownloadTask[] = [
    {
      id: "preview-q-completed",
      request: {
        url: "https://x.com/rustlang/status/1800000000000000000",
        platform: "x",
        outputDir: "~/Downloads/Simpan",
        preset: { type: "best" },
        embedSubtitles: false,
        subtitleLang: null,
      },
      title: "Highlight Rilis Rust & Tauri v2 (Publik)",
      thumbnailUrl: null,
      status: "completed",
      progress: {
        taskId: "preview-q-completed",
        percent: 100,
        downloadedBytes: 12_400_000,
        totalBytes: 12_400_000,
        speedBytesPerSec: null,
        etaSeconds: 0,
      },
      outputPath: "~/Downloads/Simpan/Highlight Rilis Rust & Tauri v2.mp4",
      errorMessage: null,
      createdAtEpochMs: now - 180_000,
      updatedAtEpochMs: now - 90_000,
    },
    {
      id: "preview-q-failed",
      request: {
        url: "https://www.threads.com/@simpan/post/CuX_uyAB012",
        platform: "threads",
        outputDir: "~/Downloads/Simpan",
        preset: { type: "p720" },
        embedSubtitles: false,
        subtitleLang: null,
      },
      title: "Klip Publik Threads — Koneksi Terputus Sementara",
      thumbnailUrl: null,
      status: "failed",
      progress: {
        taskId: "preview-q-failed",
        percent: 34.2,
        downloadedBytes: 4_850_000,
        totalBytes: 14_200_000,
        speedBytesPerSec: null,
        etaSeconds: null,
      },
      outputPath: null,
      errorMessage:
        "Permintaan melebihi batas waktu (timeout). Klik Coba Lagi untuk menjadwalkan ulang ke antrean.",
      createdAtEpochMs: now - 120_000,
      updatedAtEpochMs: now - 60_000,
    },
    {
      id: "preview-q-queued",
      request: {
        url: "https://www.instagram.com/reel/C8xYz12AbCd/",
        platform: "instagram",
        outputDir: "~/Downloads/Simpan",
        preset: { type: "p720" },
        embedSubtitles: false,
        subtitleLang: null,
      },
      title: "Reel Kuliner Nusantara — Menunggu Slot Antrean",
      thumbnailUrl: null,
      status: "queued",
      progress: null,
      outputPath: null,
      errorMessage: null,
      createdAtEpochMs: now - 45_000,
      updatedAtEpochMs: now - 45_000,
    },
    {
      id: "preview-q-muxing",
      request: {
        url: "https://www.tiktok.com/@simpan/video/7345678901234567890",
        platform: "tiktok",
        outputDir: "~/Downloads/Simpan",
        preset: { type: "audio_mp3" },
        embedSubtitles: false,
        subtitleLang: null,
      },
      title: "Sound Akustik Publik TikTok (Ekstraksi MP3)",
      thumbnailUrl: null,
      status: "muxing",
      progress: {
        taskId: "preview-q-muxing",
        percent: 100,
        downloadedBytes: 3_600_000,
        totalBytes: 3_600_000,
        speedBytesPerSec: null,
        etaSeconds: 0,
      },
      outputPath: null,
      errorMessage: null,
      createdAtEpochMs: now - 25_000,
      updatedAtEpochMs: now - 4_000,
    },
    {
      id: "preview-q-downloading",
      request: {
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        platform: "youtube",
        outputDir: "~/Downloads/Simpan",
        preset: { type: "p1080" },
        embedSubtitles: false,
        subtitleLang: null,
      },
      title: "Dokumenter Alam Indonesia 1080p (Preview Interaktif)",
      thumbnailUrl: null,
      status: "downloading",
      progress: {
        taskId: "preview-q-downloading",
        percent: 58.4,
        downloadedBytes: 15_900_000,
        totalBytes: 27_200_000,
        speedBytesPerSec: 3_420_000,
        etaSeconds: 4,
      },
      outputPath: null,
      errorMessage: null,
      createdAtEpochMs: now - 10_000,
      updatedAtEpochMs: now - 1_000,
    },
  ];

  return {
    snapshot: recalculateSnapshot(tasks, 2),
    postprocessors: {
      "preview-q-muxing": "ExtractAudio",
    },
  };
}

function matchesFilter(task: DownloadTask, filter: QueueFilterId): boolean {
  switch (filter) {
    case "all":
      return true;
    case "active":
      return isActiveStatus(task.status);
    case "queued":
      return task.status === "queued";
    case "completed":
      return task.status === "completed";
    case "failed":
      return isFailedOrCancelledStatus(task.status);
  }
}

export function QueueView({ onNavigateToDownload }: QueueViewProps) {
  const isDesktopRuntime = isTauriRuntime();
  const { pushToast } = useToast();

  const initialPreview = useMemo(
    () => (isDesktopRuntime ? null : buildBrowserPreviewSnapshot()),
    [isDesktopRuntime],
  );

  const [snapshot, setSnapshot] = useState<QueueSnapshot>(() =>
    initialPreview ? initialPreview.snapshot : EMPTY_SNAPSHOT,
  );
  const [postprocessorMap, setPostprocessorMap] = useState<
    Record<string, string>
  >(() => (initialPreview ? initialPreview.postprocessors : {}));
  const [activeFilter, setActiveFilter] = useState<QueueFilterId>("all");
  const [isLoading, setIsLoading] = useState<boolean>(isDesktopRuntime);
  const [isUpdatingConcurrency, setIsUpdatingConcurrency] =
    useState<boolean>(false);
  const [isClearingFinished, setIsClearingFinished] = useState<boolean>(false);
  const [pendingActionMap, setPendingActionMap] = useState<
    Record<string, boolean>
  >({});
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionInfo, setActionInfo] = useState<string | null>(null);

  const simTimersRef = useRef<Map<string, number>>(new Map());
  const concurrencyBtnRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const clearAllSimTimers = useCallback(() => {
    for (const timerId of simTimersRef.current.values()) {
      window.clearInterval(timerId);
    }
    simTimersRef.current.clear();
  }, []);

  useEffect(() => {
    return () => {
      clearAllSimTimers();
    };
  }, [clearAllSimTimers]);

  const refreshDesktopQueue = useCallback(async () => {
    if (!isDesktopRuntime) return;
    setIsLoading(true);
    try {
      const next = await getDownloadQueue();
      setSnapshot(next);
      setActionError(null);
    } catch (err) {
      setActionError(
        err instanceof Error
          ? err.message
          : "Gagal memuat daftar antrean unduhan dari backend.",
      );
    } finally {
      setIsLoading(false);
    }
  }, [isDesktopRuntime]);

  useEffect(() => {
    if (!isDesktopRuntime) return;

    let disposed = false;
    let unlistenQueue: (() => void) | null = null;

    void refreshDesktopQueue();

    async function subscribeQueue() {
      try {
        const unlisten = await listenQueueUpdated((nextSnapshot) => {
          if (!disposed) {
            setSnapshot(nextSnapshot);
          }
        });
        if (disposed) {
          unlisten();
          return;
        }
        unlistenQueue = unlisten;
      } catch {
        // Abaikan bila runtime event ditutup saat unmount.
      }
    }

    void subscribeQueue();

    return () => {
      disposed = true;
      if (unlistenQueue) {
        unlistenQueue();
      }
    };
  }, [isDesktopRuntime, refreshDesktopQueue]);

  const handleLiveProgress = useCallback((progress: DownloadProgress) => {
    setSnapshot((prev) => {
      const idx = prev.tasks.findIndex((task) => task.id === progress.taskId);
      if (idx === -1) return prev;

      const current = prev.tasks[idx];
      if (isTerminalStatus(current.status)) {
        return prev;
      }

      const nextStatus: DownloadStatus =
        current.status === "queued" ? "downloading" : current.status;
      const nextTasks = [...prev.tasks];
      nextTasks[idx] = {
        ...current,
        status: nextStatus,
        progress,
        updatedAtEpochMs: Date.now(),
      };

      if (nextStatus !== current.status) {
        return recalculateSnapshot(nextTasks, prev.maxConcurrency);
      }

      return {
        ...prev,
        tasks: nextTasks,
      };
    });
  }, []);

  const handleLiveStatus = useCallback((event: DownloadStatusEvent) => {
    if (event.postprocessor) {
      setPostprocessorMap((prev) => ({
        ...prev,
        [event.taskId]: event.postprocessor as string,
      }));
    } else if (event.status === "queued") {
      setPostprocessorMap((prev) => {
        if (!(event.taskId in prev)) return prev;
        const { [event.taskId]: _removed, ...rest } = prev;
        return rest;
      });
    }

    setSnapshot((prev) => {
      const idx = prev.tasks.findIndex((task) => task.id === event.taskId);
      if (idx === -1) return prev;

      const current = prev.tasks[idx];
      const nextProgress: DownloadProgress | null =
        event.status === "queued"
          ? null
          : event.status === "completed"
            ? {
                taskId: event.taskId,
                percent: 100,
                downloadedBytes:
                  current.progress?.totalBytes ??
                  current.progress?.downloadedBytes ??
                  0,
                totalBytes:
                  current.progress?.totalBytes ??
                  current.progress?.downloadedBytes ??
                  null,
                speedBytesPerSec: null,
                etaSeconds: 0,
              }
            : event.status === "muxing" && current.progress
              ? {
                  ...current.progress,
                  percent: Math.max(current.progress.percent, 100),
                  speedBytesPerSec: null,
                  etaSeconds: 0,
                }
              : event.status === "cancelled" && current.progress
                ? {
                    ...current.progress,
                    speedBytesPerSec: null,
                    etaSeconds: null,
                  }
                : current.progress;

      const nextTasks = [...prev.tasks];
      nextTasks[idx] = {
        ...current,
        status: event.status,
        outputPath:
          event.status === "queued"
            ? null
            : (event.outputPath ?? current.outputPath),
        errorMessage:
          event.status === "failed"
            ? (event.errorMessage ?? current.errorMessage)
            : event.status === "queued" ||
                event.status === "cancelled" ||
                event.status === "completed"
              ? null
              : event.errorMessage,
        progress: nextProgress,
        updatedAtEpochMs: Date.now(),
      };

      return recalculateSnapshot(nextTasks, prev.maxConcurrency);
    });
  }, []);

  useDownloadEvents({
    onProgress: handleLiveProgress,
    onStatus: handleLiveStatus,
    enabled: isDesktopRuntime,
  });

  const setTaskPending = useCallback((taskId: string, pending: boolean) => {
    setPendingActionMap((prev) => {
      if (pending) {
        return { ...prev, [taskId]: true };
      }
      const { [taskId]: _removed, ...rest } = prev;
      return rest;
    });
  }, []);

  const startPreviewRetrySimulation = useCallback((task: DownloadTask) => {
    const existing = simTimersRef.current.get(task.id);
    if (existing != null) {
      window.clearInterval(existing);
      simTimersRef.current.delete(task.id);
    }

    const presetInfo = describePreset(task.request.preset);
    const isAudio =
      task.request.preset.type === "audio_mp3" ||
      task.request.preset.type === "audio_m4a";
    const totalBytes =
      task.progress?.totalBytes ?? (isAudio ? 3_600_000 : 14_200_000);
    const postprocessor = isAudio ? "ExtractAudio" : "Merger";
    const safeName = (task.title?.trim() || task.id)
      .replace(/[<>:"/\\|?*]+/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 60);
    const simulatedOutputPath = `${task.request.outputDir.replace(/[\\/]+$/, "")}/${safeName}.${presetInfo.extension}`;

    let step = 0;
    const downloadSteps = 8;
    const muxSteps = 2;

    const timerId = window.setInterval(() => {
      step += 1;

      if (step <= downloadSteps) {
        const percent = Math.min(100, (step / downloadSteps) * 100);
        const downloadedBytes = Math.round((totalBytes * percent) / 100);
        const speedBytesPerSec = isAudio
          ? 1_240_000 + (step % 3) * 150_000
          : 2_850_000 + (step % 3) * 380_000;
        const remaining = Math.max(0, totalBytes - downloadedBytes);
        const etaSeconds =
          remaining === 0
            ? 0
            : Math.max(1, Math.ceil(remaining / speedBytesPerSec));

        setSnapshot((prev) => {
          const nextTasks = prev.tasks.map((item) =>
            item.id === task.id && !isTerminalStatus(item.status)
              ? {
                  ...item,
                  status: "downloading" as DownloadStatus,
                  progress: {
                    taskId: task.id,
                    percent,
                    downloadedBytes,
                    totalBytes,
                    speedBytesPerSec,
                    etaSeconds,
                  },
                  updatedAtEpochMs: Date.now(),
                }
              : item,
          );
          return recalculateSnapshot(nextTasks, prev.maxConcurrency);
        });
        return;
      }

      if (step <= downloadSteps + muxSteps) {
        setPostprocessorMap((prev) => ({
          ...prev,
          [task.id]: postprocessor,
        }));
        setSnapshot((prev) => {
          const nextTasks = prev.tasks.map((item) =>
            item.id === task.id && !isTerminalStatus(item.status)
              ? {
                  ...item,
                  status: "muxing" as DownloadStatus,
                  progress: {
                    taskId: task.id,
                    percent: 100,
                    downloadedBytes: totalBytes,
                    totalBytes,
                    speedBytesPerSec: null,
                    etaSeconds: 0,
                  },
                  updatedAtEpochMs: Date.now(),
                }
              : item,
          );
          return recalculateSnapshot(nextTasks, prev.maxConcurrency);
        });
        return;
      }

      window.clearInterval(timerId);
      simTimersRef.current.delete(task.id);

      setSnapshot((prev) => {
        const nextTasks = prev.tasks.map((item) =>
          item.id === task.id && !isTerminalStatus(item.status)
            ? {
                ...item,
                status: "completed" as DownloadStatus,
                outputPath: simulatedOutputPath,
                errorMessage: null,
                progress: {
                  taskId: task.id,
                  percent: 100,
                  downloadedBytes: totalBytes,
                  totalBytes,
                  speedBytesPerSec: null,
                  etaSeconds: 0,
                },
                updatedAtEpochMs: Date.now(),
              }
            : item,
        );
        return recalculateSnapshot(nextTasks, prev.maxConcurrency);
      });

      pushToast({
        tone: "success",
        title: "Unduhan Selesai (Preview)",
        message: task.title?.trim() || task.request.url,
        dedupeKey: `dl-status:${task.id}:completed`,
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
                message: `Tampilkan di Folder aktif di aplikasi desktop Tauri. Target simulasi: ${task.request.outputDir}`,
              });
            },
          },
        ],
      });
    }, 340);

    simTimersRef.current.set(task.id, timerId);
  }, [pushToast]);

  const handleChangeConcurrency = useCallback(
    async (nextLimit: number) => {
      if (nextLimit === snapshot.maxConcurrency) return;
      setActionError(null);

      if (!isDesktopRuntime) {
        setSnapshot((prev) => ({
          ...prev,
          maxConcurrency: nextLimit,
        }));
        pushToast({
          tone: "info",
          title: "Batas Paralel Diperbarui",
          message: `Maksimum ${nextLimit} unduhan berjalan bersamaan.`,
          dedupeKey: "queue-concurrency",
          durationMs: 3000,
        });
        return;
      }

      setIsUpdatingConcurrency(true);
      try {
        const updated = await setQueueConcurrency(nextLimit);
        setSnapshot(updated);
        pushToast({
          tone: "info",
          title: "Batas Paralel Diperbarui",
          message: `Maksimum ${updated.maxConcurrency} unduhan berjalan bersamaan.`,
          dedupeKey: "queue-concurrency",
          durationMs: 3000,
        });
      } catch (err) {
        const errMessage =
          err instanceof Error
            ? err.message
            : "Gagal memperbarui batas paralelisme antrean.";
        setActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Mengubah Paralelisme",
          message: errMessage,
        });
      } finally {
        setIsUpdatingConcurrency(false);
      }
    },
    [isDesktopRuntime, pushToast, snapshot.maxConcurrency],
  );

  const handleCancelTask = useCallback(
    async (taskId: string) => {
      setActionError(null);

      if (!isDesktopRuntime) {
        const target = snapshot.tasks.find((task) => task.id === taskId);
        const timerId = simTimersRef.current.get(taskId);
        if (timerId != null) {
          window.clearInterval(timerId);
          simTimersRef.current.delete(taskId);
        }
        setSnapshot((prev) => {
          const nextTasks = prev.tasks.map((task) =>
            task.id === taskId
              ? {
                  ...task,
                  status: "cancelled" as DownloadStatus,
                  errorMessage: null,
                  progress: task.progress
                    ? {
                        ...task.progress,
                        speedBytesPerSec: null,
                        etaSeconds: null,
                      }
                    : null,
                  updatedAtEpochMs: Date.now(),
                }
              : task,
          );
          return recalculateSnapshot(nextTasks, prev.maxConcurrency);
        });
        pushToast({
          tone: "warning",
          title: "Unduhan Dibatalkan",
          message: target?.title?.trim() || target?.request.url || "Tugas dihentikan.",
          dedupeKey: `dl-status:${taskId}:cancelled`,
        });
        return;
      }

      setTaskPending(taskId, true);
      try {
        const response = await cancelDownloadTask(taskId);
        setSnapshot(response.queue);
        if (!response.ok) {
          const errMessage =
            response.errorMessage ?? "Gagal membatalkan tugas unduhan.";
          setActionError(errMessage);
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
            : "Terjadi kesalahan saat membatalkan tugas.";
        setActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membatalkan",
          message: errMessage,
        });
      } finally {
        setTaskPending(taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskPending, snapshot.tasks],
  );

  const handleRetryTask = useCallback(
    async (taskId: string) => {
      setActionError(null);

      if (!isDesktopRuntime) {
        const target = snapshot.tasks.find((task) => task.id === taskId);
        if (!target) return;

        setPostprocessorMap((prev) => {
          if (!(taskId in prev)) return prev;
          const { [taskId]: _removed, ...rest } = prev;
          return rest;
        });

        setSnapshot((prev) => {
          const nextTasks = prev.tasks.map((task) =>
            task.id === taskId
              ? {
                  ...task,
                  status: "queued" as DownloadStatus,
                  outputPath: null,
                  errorMessage: null,
                  progress: {
                    taskId,
                    percent: 0,
                    downloadedBytes: 0,
                    totalBytes: task.progress?.totalBytes ?? 14_200_000,
                    speedBytesPerSec: null,
                    etaSeconds: null,
                  },
                  updatedAtEpochMs: Date.now(),
                }
              : task,
          );
          return recalculateSnapshot(nextTasks, prev.maxConcurrency);
        });

        startPreviewRetrySimulation(target);
        return;
      }

      setTaskPending(taskId, true);
      try {
        const response = await retryDownloadTask(taskId);
        setSnapshot(response.queue);
        if (!response.ok) {
          setActionError(
            response.errorMessage ?? "Gagal mengulang tugas unduhan.",
          );
        }
      } catch (err) {
        setActionError(
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat mengulang tugas.",
        );
      } finally {
        setTaskPending(taskId, false);
      }
    },
    [
      isDesktopRuntime,
      setTaskPending,
      snapshot.tasks,
      startPreviewRetrySimulation,
    ],
  );

  const handleOpenFile = useCallback(
    async (item: ActiveDownloadItem) => {
      setActionError(null);
      setActionInfo(null);

      if (!item.outputPath) {
        const errMessage = "Path file hasil belum tersedia untuk dibuka.";
        setActionError(errMessage);
        pushToast({
          tone: "error",
          title: "File Tidak Tersedia",
          message: errMessage,
        });
        return;
      }

      if (!isDesktopRuntime || item.isSimulatedPreview) {
        setActionInfo(
          `Aksi Buka File aktif di aplikasi desktop Tauri (\`npm run tauri dev\`). Target simulasi: ${item.outputPath}`,
        );
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Buka File aktif di desktop Tauri. Target: ${item.outputPath}`,
        });
        return;
      }

      setTaskPending(item.taskId, true);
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
          setActionError(errMessage);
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
        setActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membuka File",
          message: errMessage,
        });
      } finally {
        setTaskPending(item.taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskPending],
  );

  const handleRevealInFolder = useCallback(
    async (item: ActiveDownloadItem) => {
      setActionError(null);
      setActionInfo(null);

      const targetLabel = item.outputPath ?? item.outputDir;
      if (!isDesktopRuntime || item.isSimulatedPreview) {
        setActionInfo(
          `Aksi Tampilkan di Folder aktif di aplikasi desktop Tauri (\`npm run tauri dev\`). Target simulasi: ${targetLabel}`,
        );
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Tampilkan di Folder aktif di desktop Tauri. Target: ${targetLabel}`,
        });
        return;
      }

      setTaskPending(item.taskId, true);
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
          setActionError(errMessage);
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
        setActionError(errMessage);
        pushToast({
          tone: "error",
          title: "Gagal Membuka Folder",
          message: errMessage,
        });
      } finally {
        setTaskPending(item.taskId, false);
      }
    },
    [isDesktopRuntime, pushToast, setTaskPending],
  );

  const handleRemoveTask = useCallback(
    async (taskId: string) => {
      setActionError(null);

      if (!isDesktopRuntime) {
        const timerId = simTimersRef.current.get(taskId);
        if (timerId != null) {
          window.clearInterval(timerId);
          simTimersRef.current.delete(taskId);
        }
      setSnapshot((prev) => {
        const nextTasks = prev.tasks.filter((task) => task.id !== taskId);
        return recalculateSnapshot(nextTasks, prev.maxConcurrency);
      });
      setPostprocessorMap((prev) => {
        if (!(taskId in prev)) return prev;
        const { [taskId]: _removed, ...rest } = prev;
        return rest;
      });
      return;
    }

    setTaskPending(taskId, true);
    try {
      const response = await removeDownloadTask(taskId);
      setSnapshot(response.queue);
      if (response.ok) {
        setPostprocessorMap((prev) => {
          if (!(taskId in prev)) return prev;
          const { [taskId]: _removed, ...rest } = prev;
          return rest;
        });
      } else {
        setActionError(
          response.errorMessage ?? "Gagal menghapus tugas dari antrean.",
        );
      }
      } catch (err) {
        setActionError(
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat menghapus tugas.",
        );
      } finally {
        setTaskPending(taskId, false);
      }
    },
    [isDesktopRuntime, setTaskPending],
  );

  const handleClearFinished = useCallback(async () => {
    setActionError(null);

    if (!isDesktopRuntime) {
      const removedIds = new Set<string>();
      for (const task of snapshot.tasks) {
        if (isTerminalStatus(task.status)) {
          removedIds.add(task.id);
        }
      }
      setSnapshot((prev) => {
        const remaining: DownloadTask[] = [];
        for (const task of prev.tasks) {
          if (isTerminalStatus(task.status)) {
            const timerId = simTimersRef.current.get(task.id);
            if (timerId != null) {
              window.clearInterval(timerId);
              simTimersRef.current.delete(task.id);
            }
          } else {
            remaining.push(task);
          }
        }
        return recalculateSnapshot(remaining, prev.maxConcurrency);
      });
      if (removedIds.size > 0) {
        setPostprocessorMap((prev) => {
          const next: Record<string, string> = {};
          for (const [key, value] of Object.entries(prev)) {
            if (!removedIds.has(key)) next[key] = value;
          }
          return next;
        });
        pushToast({
          tone: "info",
          title: "Antrean Dibersihkan",
          message: `${removedIds.size} tugas selesai dihapus dari antrean.`,
          dedupeKey: "queue-cleared",
        });
      }
      return;
    }

    setIsClearingFinished(true);
    try {
      const response = await clearFinishedTasks();
      setSnapshot(response.queue);
      const remainingIds = new Set(response.queue.tasks.map((task) => task.id));
      setPostprocessorMap((prev) => {
        const next: Record<string, string> = {};
        for (const [key, value] of Object.entries(prev)) {
          if (remainingIds.has(key)) next[key] = value;
        }
        return next;
      });
      if (response.removedCount > 0) {
        pushToast({
          tone: "info",
          title: "Antrean Dibersihkan",
          message: `${response.removedCount} tugas selesai dihapus dari antrean.`,
          dedupeKey: "queue-cleared",
        });
      }
    } catch (err) {
      const errMessage =
        err instanceof Error
          ? err.message
          : "Gagal membersihkan tugas selesai dari antrean.";
      setActionError(errMessage);
      pushToast({
        tone: "error",
        title: "Gagal Membersihkan Antrean",
        message: errMessage,
      });
    } finally {
      setIsClearingFinished(false);
    }
  }, [isDesktopRuntime, pushToast, snapshot.tasks]);

  const handleConcurrencyKeyDown = useCallback(
    (event: KeyboardEvent<HTMLButtonElement>, currentIndex: number) => {
      if (isUpdatingConcurrency) return;
      let nextIndex: number | null = null;

      if (event.key === "ArrowRight" || event.key === "ArrowDown") {
        nextIndex = (currentIndex + 1) % CONCURRENCY_OPTIONS.length;
      } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
        nextIndex =
          (currentIndex - 1 + CONCURRENCY_OPTIONS.length) %
          CONCURRENCY_OPTIONS.length;
      } else if (event.key === "Home") {
        nextIndex = 0;
      } else if (event.key === "End") {
        nextIndex = CONCURRENCY_OPTIONS.length - 1;
      }

      if (nextIndex !== null) {
        event.preventDefault();
        const nextLimit = CONCURRENCY_OPTIONS[nextIndex];
        concurrencyBtnRefs.current[nextIndex]?.focus();
        void handleChangeConcurrency(nextLimit);
      }
    },
    [handleChangeConcurrency, isUpdatingConcurrency],
  );

  const handleResetBrowserPreview = useCallback(() => {
    clearAllSimTimers();
    const demo = buildBrowserPreviewSnapshot();
    setSnapshot(demo.snapshot);
    setPostprocessorMap(demo.postprocessors);
    setActiveFilter("all");
    setActionError(null);
  }, [clearAllSimTimers]);

  const failedAndCancelledCount =
    snapshot.failedCount + snapshot.cancelledCount;
  const finishedCount =
    snapshot.completedCount + snapshot.failedCount + snapshot.cancelledCount;

  const filterTabs = useMemo(
    () =>
      [
        { id: "all" as const, label: "Semua", count: snapshot.tasks.length },
        { id: "active" as const, label: "Aktif", count: snapshot.activeCount },
        {
          id: "queued" as const,
          label: "Menunggu",
          count: snapshot.queuedCount,
        },
        {
          id: "completed" as const,
          label: "Selesai",
          count: snapshot.completedCount,
        },
        {
          id: "failed" as const,
          label: "Gagal / Dibatalkan",
          count: failedAndCancelledCount,
        },
      ] as const,
    [
      snapshot.tasks.length,
      snapshot.activeCount,
      snapshot.queuedCount,
      snapshot.completedCount,
      failedAndCancelledCount,
    ],
  );

  const visibleTasks = useMemo(() => {
    const filtered = snapshot.tasks.filter((task) =>
      matchesFilter(task, activeFilter),
    );
    return [...filtered].reverse();
  }, [snapshot.tasks, activeFilter]);

  const activeFilterLabel =
    filterTabs.find((tab) => tab.id === activeFilter)?.label ?? "Semua";

  return (
    <div className="view-stack">
      <section className="card queue-summary-card" aria-label="Ringkasan dan pengaturan antrean">
        <div className="queue-summary-top">
          <div className="queue-summary-heading">
            <div className="queue-summary-title-row">
              <h2>Ringkasan Antrean</h2>
              {!isDesktopRuntime ? (
                <span className="result-chip is-warning-chip">
                  Preview Browser
                </span>
              ) : null}
            </div>
            <p className="muted">
              Kelola unduhan paralel berbasis Tokio Semaphore, pantau status
              real-time, dan kendalikan pembatalan atau percobaan ulang tugas.
            </p>
          </div>

          <div className="queue-summary-actions">
            {isDesktopRuntime ? (
              <button
                type="button"
                className="secondary-btn inline-btn queue-refresh-btn"
                onClick={() => void refreshDesktopQueue()}
                disabled={isLoading}
              >
                <RefreshIcon
                  className={`btn-icon-sm${isLoading ? " is-spinning" : ""}`}
                />
                <span>{isLoading ? "Menyegarkan..." : "Segarkan"}</span>
              </button>
            ) : (
              <button
                type="button"
                className="secondary-btn inline-btn queue-refresh-btn"
                onClick={handleResetBrowserPreview}
              >
                <RefreshIcon className="btn-icon-sm" />
                <span>Reset Contoh</span>
              </button>
            )}
          </div>
        </div>

        <div className="queue-stats-grid" aria-label="Statistik status antrean">
          <div className="queue-stat-tile">
            <span className="queue-stat-label">Total Tugas</span>
            <strong className="queue-stat-value">{snapshot.tasks.length}</strong>
          </div>
          <div className="queue-stat-tile is-accent">
            <span className="queue-stat-label">Aktif</span>
            <strong className="queue-stat-value">{snapshot.activeCount}</strong>
          </div>
          <div className="queue-stat-tile">
            <span className="queue-stat-label">Menunggu</span>
            <strong className="queue-stat-value">{snapshot.queuedCount}</strong>
          </div>
          <div className="queue-stat-tile is-success">
            <span className="queue-stat-label">Selesai</span>
            <strong className="queue-stat-value">
              {snapshot.completedCount}
            </strong>
          </div>
          <div className="queue-stat-tile is-danger">
            <span className="queue-stat-label">Gagal / Batal</span>
            <strong className="queue-stat-value">
              {failedAndCancelledCount}
            </strong>
          </div>
        </div>

        <div className="queue-concurrency-bar">
          <div className="queue-concurrency-copy">
            <div className="queue-concurrency-label-row">
              <SlidersIcon className="btn-icon-sm queue-concurrency-icon" />
              <span className="queue-concurrency-label">
                Batas Unduhan Paralel
              </span>
              <span className="count-chip">
                {snapshot.maxConcurrency} bersamaan
              </span>
            </div>
            <p className="queue-concurrency-hint">
              Atur berapa banyak proses <code>yt-dlp</code> berjalan serentak
              (default 2, rentang aman 1–6).
            </p>
          </div>

          <div
            className="queue-concurrency-pills"
            role="radiogroup"
            aria-label="Pilih jumlah unduhan paralel maksimum"
          >
            {CONCURRENCY_OPTIONS.map((limit, index) => {
              const isSelected = snapshot.maxConcurrency === limit;
              return (
                <button
                  key={limit}
                  ref={(el) => {
                    concurrencyBtnRefs.current[index] = el;
                  }}
                  type="button"
                  role="radio"
                  aria-checked={isSelected}
                  tabIndex={isSelected ? 0 : -1}
                  className={`queue-concurrency-pill${isSelected ? " is-selected" : ""}`}
                  onClick={() => void handleChangeConcurrency(limit)}
                  onKeyDown={(event) => handleConcurrencyKeyDown(event, index)}
                  disabled={isUpdatingConcurrency}
                >
                  {limit}
                </button>
              );
            })}
          </div>
        </div>
      </section>

      <section className="card queue-toolbar-card" aria-label="Filter dan aksi massal antrean">
        <div
          className="queue-filter-tabs"
          role="tablist"
          aria-label="Filter status tugas antrean"
        >
          {filterTabs.map((tab) => {
            const isSelected = activeFilter === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={isSelected}
                className={`queue-filter-tab${isSelected ? " is-active" : ""}`}
                onClick={() => setActiveFilter(tab.id)}
              >
                <span>{tab.label}</span>
                <span className="queue-filter-count">{tab.count}</span>
              </button>
            );
          })}
        </div>

        <button
          type="button"
          className="secondary-btn inline-btn queue-bulk-clear-btn"
          onClick={() => void handleClearFinished()}
          disabled={finishedCount === 0 || isClearingFinished}
        >
          <TrashIcon className="btn-icon-sm" />
          <span>
            {isClearingFinished
              ? "Membersihkan..."
              : `Bersihkan Selesai (${finishedCount})`}
          </span>
        </button>
      </section>

      {actionError ? (
        <div className="active-downloads-error" role="alert">
          <div className="active-downloads-error-copy">
            <AlertTriangleIcon className="btn-icon-sm" />
            <span>{actionError}</span>
          </div>
          <button
            type="button"
            className="icon-btn active-dl-dismiss-btn"
            onClick={() => setActionError(null)}
            aria-label="Tutup pesan kesalahan antrean"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>
      ) : null}

      {actionInfo ? (
        <div className="active-downloads-info" role="status">
          <div className="active-downloads-error-copy">
            <FolderIcon className="btn-icon-sm" />
            <span>{actionInfo}</span>
          </div>
          <button
            type="button"
            className="icon-btn active-dl-dismiss-btn"
            onClick={() => setActionInfo(null)}
            aria-label="Tutup informasi buka file"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>
      ) : null}

      {isLoading && snapshot.tasks.length === 0 ? (
        <section className="card queue-empty-card" aria-live="polite">
          <div className="placeholder-icon-wrap">
            <RefreshIcon className="placeholder-icon is-spinning" />
          </div>
          <h3>Memuat antrean unduhan...</h3>
          <p className="muted">
            Mengambil status tugas terbaru dari manajer antrean Rust.
          </p>
        </section>
      ) : snapshot.tasks.length === 0 ? (
        <section className="card queue-empty-card">
          <div className="placeholder-icon-wrap">
            <QueueIcon className="placeholder-icon" />
          </div>
          <h3>Belum ada tugas di antrean</h3>
          <p className="muted queue-empty-summary">
            Tambahkan tautan tunggal atau beberapa tautan sekaligus (batch
            multi-baris) dari tab Download. Semua tugas akan tampil dan bisa
            dikendalikan secara real-time di halaman ini.
          </p>
          <div className="queue-empty-actions">
            {onNavigateToDownload ? (
              <button
                type="button"
                className="primary-btn inline-btn"
                onClick={onNavigateToDownload}
              >
                <DownloadIcon className="btn-icon-sm" />
                <span>Mulai Unduhan Baru</span>
              </button>
            ) : null}
            {!isDesktopRuntime ? (
              <button
                type="button"
                className="secondary-btn inline-btn"
                onClick={handleResetBrowserPreview}
              >
                <RefreshIcon className="btn-icon-sm" />
                <span>Muat Contoh Preview</span>
              </button>
            ) : null}
          </div>
        </section>
      ) : visibleTasks.length === 0 ? (
        <section className="card queue-empty-card is-filtered">
          <h3>Tidak ada tugas di filter &ldquo;{activeFilterLabel}&rdquo;</h3>
          <p className="muted">
            Saat ini terdapat {snapshot.tasks.length} tugas di kategori status
            lainnya.
          </p>
          <button
            type="button"
            className="secondary-btn"
            onClick={() => setActiveFilter("all")}
          >
            Tampilkan Semua Tugas ({snapshot.tasks.length})
          </button>
        </section>
      ) : (
        <section
          className="active-downloads-list"
          aria-label={`Daftar tugas antrean (${activeFilterLabel})`}
        >
          {visibleTasks.map((task) => (
            <ActiveDownloadCard
              key={task.id}
              item={mapDownloadTaskToCardItem(
                task,
                postprocessorMap[task.id] ?? null,
                !isDesktopRuntime,
              )}
              isActionPending={Boolean(pendingActionMap[task.id])}
              onCancel={(id) => {
                void handleCancelTask(id);
              }}
              onRetry={(id) => {
                void handleRetryTask(id);
              }}
              onOpenFile={(target) => {
                void handleOpenFile(target);
              }}
              onRevealInFolder={(target) => {
                void handleRevealInFolder(target);
              }}
              onDismiss={(id) => {
                void handleRemoveTask(id);
              }}
            />
          ))}
        </section>
      )}
    </div>
  );
}
