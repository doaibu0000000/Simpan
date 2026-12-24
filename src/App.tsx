import { useCallback, useEffect, useRef, useState } from "react";
import {
  AppShell,
  DependencyDoctorBanner,
  DownloadView,
  HistoryView,
  PlatformMatrixModal,
  QueueView,
  SettingsView,
  ThemeToggle,
  ToastProvider,
  type AppTabId,
} from "./components";
import { HelpCircleIcon } from "./components/Icons";
import {
  useDownloadEvents,
  useTheme,
  useToast,
  type ToastAction,
} from "./hooks";
import {
  getAppSettings,
  getDownloadQueue,
  isTauriRuntime,
  listenQueueUpdated,
  openDownloadedFile,
  revealInFolder,
} from "./lib/tauri";
import type {
  AppSettings,
  DownloadStatus,
  DownloadStatusEvent,
  QueueSnapshot,
} from "./types";

interface CachedTaskMeta {
  title: string;
  outputDir: string;
  outputPath: string | null;
}

function extractFilenameFromPath(path: string | null | undefined): string | null {
  if (!path) return null;
  const trimmed = path.trim();
  if (!trimmed) return null;
  const segments = trimmed.split(/[\\/]/).filter(Boolean);
  return segments[segments.length - 1] ?? null;
}

function AppContent() {
  const [activeTab, setActiveTab] = useState<AppTabId>("download");
  const [queueBadgeCount, setQueueBadgeCount] = useState<number>(0);
  const [isPlatformGuideOpen, setIsPlatformGuideOpen] = useState(false);
  const [exampleUrlRequest, setExampleUrlRequest] = useState<{
    url: string;
    seq: number;
  } | null>(null);
  const [appSettings, setAppSettings] = useState<AppSettings | null>(null);
  const { theme, applyThemePreference, toggleTheme } = useTheme();
  const { pushToast } = useToast();
  const isDesktopRuntime = isTauriRuntime();

  const taskMetaRef = useRef<Map<string, CachedTaskMeta>>(new Map());
  const lastNotifiedStatusRef = useRef<Map<string, DownloadStatus>>(new Map());

  const syncTaskMetaFromSnapshot = useCallback((snapshot: QueueSnapshot) => {
    const map = taskMetaRef.current;
    for (const task of snapshot.tasks) {
      map.set(task.id, {
        title: task.title?.trim() || task.request.url,
        outputDir: task.request.outputDir,
        outputPath: task.outputPath,
      });
    }
  }, []);

  useEffect(() => {
    if (!isDesktopRuntime) return;

    let disposed = false;
    let unlistenQueue: (() => void) | null = null;

    async function initQueueBadge() {
      try {
        const snapshot = await getDownloadQueue();
        if (!disposed) {
          syncTaskMetaFromSnapshot(snapshot);
          setQueueBadgeCount(snapshot.activeCount + snapshot.queuedCount);
        }
      } catch {
        // Abaikan jika backend belum merespons saat startup.
      }

      try {
        const unlisten = await listenQueueUpdated((snapshot) => {
          if (!disposed) {
            syncTaskMetaFromSnapshot(snapshot);
            setQueueBadgeCount(snapshot.activeCount + snapshot.queuedCount);
          }
        });
        if (disposed) {
          unlisten();
          return;
        }
        unlistenQueue = unlisten;
      } catch {
        // Abaikan bila runtime event tidak tersedia.
      }
    }

    void initQueueBadge();

    return () => {
      disposed = true;
      if (unlistenQueue) {
        unlistenQueue();
      }
    };
  }, [isDesktopRuntime, syncTaskMetaFromSnapshot]);

  useEffect(() => {
    if (!isDesktopRuntime) return;

    let disposed = false;
    async function hydrateSavedSettings() {
      try {
        const resp = await getAppSettings();
        if (!disposed) {
          setAppSettings(resp.settings);
          if (resp.settings.theme) {
            applyThemePreference(resp.settings.theme);
          }
        }
      } catch {
        // Abaikan bila backend belum siap saat startup awal.
      }
    }

    void hydrateSavedSettings();

    return () => {
      disposed = true;
    };
  }, [applyThemePreference, isDesktopRuntime]);

  const handleGlobalDownloadStatus = useCallback(
    (event: DownloadStatusEvent) => {
      // Saat tugas dimulai/diulang kembali, bersihkan penanda terminal sebelumnya
      // agar hasil percobaan baru dapat memunculkan toast kembali.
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

      const meta = taskMetaRef.current.get(event.taskId);
      const displayName =
        meta?.title ??
        extractFilenameFromPath(event.outputPath) ??
        "Media publik";

      if (event.status === "completed") {
        const outputPath = event.outputPath ?? meta?.outputPath ?? null;
        const outputDir = meta?.outputDir ?? null;
        const actions: ToastAction[] = [];

        if (outputPath) {
          actions.push({
            label: "Buka File",
            onClick: async () => {
              try {
                const resp = await openDownloadedFile(outputPath);
                if (!resp.ok) {
                  pushToast({
                    tone: "error",
                    title: "Gagal Membuka File",
                    message:
                      resp.message ?? "File hasil unduhan tidak dapat dibuka.",
                  });
                }
              } catch (err) {
                pushToast({
                  tone: "error",
                  title: "Gagal Membuka File",
                  message:
                    err instanceof Error
                      ? err.message
                      : "Terjadi kesalahan saat membuka file.",
                });
              }
            },
          });
        }

        if (outputPath || outputDir) {
          actions.push({
            label: "Lihat Folder",
            onClick: async () => {
              try {
                const resp = await revealInFolder(outputPath, outputDir);
                if (!resp.ok) {
                  pushToast({
                    tone: "error",
                    title: "Gagal Membuka Folder",
                    message:
                      resp.message ??
                      "Folder hasil unduhan tidak dapat ditampilkan.",
                  });
                }
              } catch (err) {
                pushToast({
                  tone: "error",
                  title: "Gagal Membuka Folder",
                  message:
                    err instanceof Error
                      ? err.message
                      : "Terjadi kesalahan saat menampilkan folder.",
                });
              }
            },
          });
        }

        pushToast({
          tone: "success",
          title: "Unduhan Selesai",
          message: displayName,
          dedupeKey: `dl-status:${event.taskId}:completed`,
          durationMs: 6500,
          actions,
        });
        return;
      }

      if (event.status === "failed") {
        pushToast({
          tone: "error",
          title: "Unduhan Gagal",
          message: event.errorMessage
            ? `${displayName} — ${event.errorMessage}`
            : displayName,
          dedupeKey: `dl-status:${event.taskId}:failed`,
          durationMs: 7000,
        });
        return;
      }

      pushToast({
        tone: "warning",
        title: "Unduhan Dibatalkan",
        message: displayName,
        dedupeKey: `dl-status:${event.taskId}:cancelled`,
        durationMs: 4200,
      });
    },
    [pushToast],
  );

  useDownloadEvents({
    onStatus: handleGlobalDownloadStatus,
    enabled: isDesktopRuntime,
  });

  const handleTryExampleUrl = useCallback(
    (url: string) => {
      setActiveTab("download");
      setIsPlatformGuideOpen(false);
      setExampleUrlRequest((prev) => ({
        url,
        seq: (prev?.seq ?? 0) + 1,
      }));
      pushToast({
        tone: "info",
        title: "Contoh URL Dimuat",
        message:
          "Tautan contoh dimasukkan ke kolom URL. Klik Periksa Media untuk menguji pratinjau.",
        durationMs: 3800,
      });
    },
    [pushToast],
  );

  const handleRedownloadFromHistory = useCallback(
    (url: string, title?: string) => {
      setActiveTab("download");
      setExampleUrlRequest((prev) => ({
        url,
        seq: (prev?.seq ?? 0) + 1,
      }));
      pushToast({
        tone: "info",
        title: "Siap Diunduh Ulang",
        message: title
          ? `"${title}" dimasukkan ke kolom Download. Klik Periksa Media untuk memilih format.`
          : "URL dari riwayat dimasukkan ke kolom Download. Klik Periksa Media untuk memulai.",
        durationMs: 4000,
      });
    },
    [pushToast],
  );

  function renderActiveView() {
    switch (activeTab) {
      case "download":
        return (
          <DownloadView
            onOpenPlatformGuide={() => setIsPlatformGuideOpen(true)}
            exampleUrlRequest={exampleUrlRequest}
            preferredDownloadDir={appSettings?.defaultDownloadDir ?? null}
          />
        );
      case "queue":
        return (
          <QueueView onNavigateToDownload={() => setActiveTab("download")} />
        );
      case "history":
        return (
          <HistoryView
            onRedownloadUrl={handleRedownloadFromHistory}
            onNavigateToDownload={() => setActiveTab("download")}
          />
        );
      case "settings":
        return (
          <SettingsView
            activeTheme={theme}
            onApplyThemePreference={applyThemePreference}
            onSettingsChanged={setAppSettings}
          />
        );
    }
  }

  return (
    <>
      <AppShell
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        isDesktopRuntime={isDesktopRuntime}
        queueCount={queueBadgeCount}
        headerActions={
          <div className="header-actions-group">
            <button
              type="button"
              className="header-help-btn"
              onClick={() => setIsPlatformGuideOpen(true)}
              aria-label="Buka panduan 7 platform, contoh URL, dan tips penggunaan"
              aria-haspopup="dialog"
              title="Panduan 7 Platform & Tips"
            >
              <span className="header-help-icon-wrap" aria-hidden="true">
                <HelpCircleIcon className="theme-toggle-icon" />
              </span>
              <span className="header-help-label">Panduan Platform</span>
            </button>
            <ThemeToggle theme={theme} onToggle={toggleTheme} />
          </div>
        }
        bannerSlot={<DependencyDoctorBanner isDesktopRuntime={isDesktopRuntime} />}
      >
        {renderActiveView()}
      </AppShell>

      <PlatformMatrixModal
        open={isPlatformGuideOpen}
        onClose={() => setIsPlatformGuideOpen(false)}
        onTryExampleUrl={handleTryExampleUrl}
      />
    </>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <AppContent />
    </ToastProvider>
  );
}
