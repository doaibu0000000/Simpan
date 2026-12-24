import { useCallback, useEffect, useRef, useState } from "react";
import {
  AppShell,
  ClipboardSuggestionBanner,
  ClipboardWatcherToggle,
  DependencyDoctorBanner,
  DownloadView,
  HistoryView,
  KeyboardShortcutsModal,
  PlatformMatrixModal,
  QueueView,
  SettingsView,
  ThemeToggle,
  ToastProvider,
  type AppTabId,
} from "./components";
import { HelpCircleIcon } from "./components/Icons";
import {
  extractCandidateClipboardUrl,
  getPrimaryModifierLabel,
  useClipboardWatcher,
  useDownloadEvents,
  useKeyboardShortcuts,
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
  updateAppSettings,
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

const PREVIEW_SETTINGS_STORAGE_KEY = "simpan-preview-settings-v1";

const DEFAULT_FALLBACK_SETTINGS: AppSettings = {
  defaultDownloadDir: null,
  defaultQualityPreset: { type: "best" },
  defaultAudioQuality: "best",
  maxConcurrentDownloads: 2,
  filenameTemplate: "%(title).120B [%(id)s].%(ext)s",
  defaultSubtitleMode: "none",
  defaultSubtitleLang: "id,en",
  embedMetadata: true,
  embedThumbnail: true,
  clipboardWatcherEnabled: false,
  theme: null,
  downloadRateLimit: null,
  proxyUrl: null,
};

function readPreviewAppSettings(): AppSettings {
  if (typeof window === "undefined") {
    return DEFAULT_FALLBACK_SETTINGS;
  }
  try {
    const raw = window.localStorage.getItem(PREVIEW_SETTINGS_STORAGE_KEY);
    if (!raw) return DEFAULT_FALLBACK_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return {
      ...DEFAULT_FALLBACK_SETTINGS,
      ...parsed,
    };
  } catch {
    return DEFAULT_FALLBACK_SETTINGS;
  }
}

function writePreviewAppSettings(settings: AppSettings): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      PREVIEW_SETTINGS_STORAGE_KEY,
      JSON.stringify(settings),
    );
  } catch {
    // Abaikan jika penyimpanan lokal dibatasi browser.
  }
}

function extractFilenameFromPath(path: string | null | undefined): string | null {
  if (!path) return null;
  const trimmed = path.trim();
  if (!trimmed) return null;
  const segments = trimmed.split(/[\\/]/).filter(Boolean);
  return segments[segments.length - 1] ?? null;
}

function hasMultipleClipboardLines(rawText: string): boolean {
  const lines = rawText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  return lines.length >= 2;
}

function AppContent() {
  const [activeTab, setActiveTab] = useState<AppTabId>("download");
  const [queueBadgeCount, setQueueBadgeCount] = useState<number>(0);
  const [isPlatformGuideOpen, setIsPlatformGuideOpen] = useState(false);
  const [isShortcutsModalOpen, setIsShortcutsModalOpen] = useState(false);
  const [exampleUrlRequest, setExampleUrlRequest] = useState<{
    url: string;
    seq: number;
  } | null>(null);
  const [batchPasteRequest, setBatchPasteRequest] = useState<{
    rawText: string;
    seq: number;
  } | null>(null);
  const [downloadFocusSeq, setDownloadFocusSeq] = useState(0);
  const [historyFocusSeq, setHistoryFocusSeq] = useState(0);
  const [appSettings, setAppSettings] = useState<AppSettings | null>(() =>
    isTauriRuntime() ? null : readPreviewAppSettings(),
  );
  const [isTogglingClipboard, setIsTogglingClipboard] = useState(false);
  const [clipboardNoticeDismissed, setClipboardNoticeDismissed] =
    useState(false);
  const { theme, applyThemePreference, toggleTheme } = useTheme();
  const { pushToast } = useToast();
  const isDesktopRuntime = isTauriRuntime();

  const clipboardWatcherEnabled = Boolean(appSettings?.clipboardWatcherEnabled);
  const {
    suggestion: clipboardSuggestion,
    permissionState: clipboardPermissionState,
    isChecking: isCheckingClipboard,
    dismissSuggestion: dismissClipboardSuggestion,
    acceptSuggestion: acceptClipboardSuggestion,
    checkNow: checkClipboardNow,
  } = useClipboardWatcher({
    enabled: clipboardWatcherEnabled,
    ignoreUrl: exampleUrlRequest?.url ?? null,
  });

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

  const handleToggleClipboardWatcher = useCallback(
    async (explicitNext?: boolean) => {
      if (isTogglingClipboard) return;

      const currentSettings =
        appSettings ??
        (isDesktopRuntime ? DEFAULT_FALLBACK_SETTINGS : readPreviewAppSettings());
      const nextEnabled =
        typeof explicitNext === "boolean"
          ? explicitNext
          : !currentSettings.clipboardWatcherEnabled;

      if (nextEnabled === currentSettings.clipboardWatcherEnabled) {
        return;
      }

      setClipboardNoticeDismissed(false);

      if (!isDesktopRuntime) {
        const updated: AppSettings = {
          ...currentSettings,
          clipboardWatcherEnabled: nextEnabled,
        };
        writePreviewAppSettings(updated);
        setAppSettings(updated);
        pushToast({
          tone: "info",
          title: nextEnabled
            ? "Detektor Clipboard Aktif"
            : "Detektor Clipboard Dimatikan",
          message: nextEnabled
            ? "Salin tautan dari 7 platform publik saat jendela aktif untuk mendapatkan saran auto-fill cepat."
            : "Simpan tidak lagi memantau clipboard Anda.",
          durationMs: 3600,
        });
        return;
      }

      setIsTogglingClipboard(true);
      try {
        let baseSettings = appSettings;
        if (!baseSettings) {
          const loaded = await getAppSettings().catch(() => null);
          baseSettings = loaded?.settings ?? DEFAULT_FALLBACK_SETTINGS;
        }

        const resp = await updateAppSettings({
          ...baseSettings,
          clipboardWatcherEnabled: nextEnabled,
        });

        if (!resp.ok) {
          pushToast({
            tone: "error",
            title: "Gagal Mengubah Detektor Clipboard",
            message:
              resp.errorMessage ??
              "Pengaturan detektor clipboard gagal disimpan.",
          });
          return;
        }

        setAppSettings(resp.settings);
        pushToast({
          tone: nextEnabled ? "success" : "info",
          title: nextEnabled
            ? "Detektor Clipboard Aktif"
            : "Detektor Clipboard Dimatikan",
          message: nextEnabled
            ? "Simpan akan menawarkan auto-fill saat Anda menyalin tautan publik dari 7 platform yang didukung."
            : "Simpan berhenti membaca clipboard Anda (pengaturan tersimpan di settings.json).",
          durationMs: 3800,
        });
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Gagal Mengubah Detektor Clipboard",
          message:
            err instanceof Error
              ? err.message
              : "Terjadi kesalahan saat menyimpan preferensi clipboard.",
        });
      } finally {
        setIsTogglingClipboard(false);
      }
    },
    [appSettings, isDesktopRuntime, isTogglingClipboard, pushToast],
  );

  const handleUseClipboardSuggestion = useCallback(() => {
    const accepted = acceptClipboardSuggestion();
    if (!accepted) return;

    setActiveTab("download");
    setExampleUrlRequest((prev) => ({
      url: accepted.parsed.normalizedUrl,
      seq: (prev?.seq ?? 0) + 1,
    }));
    pushToast({
      tone: "info",
      title: "Tautan Clipboard Dimuat",
      message:
        "URL dimasukkan ke kolom Download. Klik Periksa Media untuk melihat format & kualitas.",
      durationMs: 3600,
    });
  }, [acceptClipboardSuggestion, pushToast]);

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

  const handleGlobalPasteShortcut = useCallback(async () => {
    setActiveTab("download");

    if (
      typeof navigator === "undefined" ||
      !navigator.clipboard ||
      typeof navigator.clipboard.readText !== "function"
    ) {
      setDownloadFocusSeq((prev) => prev + 1);
      pushToast({
        tone: "info",
        title: "Kolom URL Difokuskan",
        message: `Akses baca clipboard otomatis dibatasi. Tekan ${getPrimaryModifierLabel()}+V sekali lagi untuk menempel langsung.`,
        durationMs: 3600,
      });
      return;
    }

    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) {
        setDownloadFocusSeq((prev) => prev + 1);
        pushToast({
          tone: "info",
          title: "Clipboard Masih Kosong",
          message:
            "Salin tautan video publik terlebih dahulu, lalu tekan tempel kembali.",
          durationMs: 3200,
        });
        return;
      }

      if (hasMultipleClipboardLines(text)) {
        setBatchPasteRequest((prev) => ({
          rawText: text,
          seq: (prev?.seq ?? 0) + 1,
        }));
        pushToast({
          tone: "info",
          title: "Daftar Tautan Batch Ditempel",
          message:
            "Beberapa tautan dari clipboard otomatis dimuat ke mode Batch (Multi-URL).",
          durationMs: 3600,
        });
        return;
      }

      const candidate = extractCandidateClipboardUrl(text) ?? text;
      setExampleUrlRequest((prev) => ({
        url: candidate,
        seq: (prev?.seq ?? 0) + 1,
      }));
      pushToast({
        tone: "info",
        title: "Tautan Ditempel dari Clipboard",
        message: "Tekan Enter untuk memeriksa metadata & pilihan kualitas.",
        durationMs: 3200,
      });
    } catch {
      setDownloadFocusSeq((prev) => prev + 1);
      pushToast({
        tone: "info",
        title: "Kolom URL Difokuskan",
        message: `Izin baca clipboard otomatis ditolak. Tekan ${getPrimaryModifierLabel()}+V sekali lagi untuk menempel langsung ke kolom URL.`,
        durationMs: 3800,
      });
    }
  }, [pushToast]);

  const handleFocusPrimaryInputShortcut = useCallback(() => {
    if (activeTab === "history") {
      setHistoryFocusSeq((prev) => prev + 1);
      return;
    }

    if (activeTab !== "download") {
      setActiveTab("download");
    }
    setDownloadFocusSeq((prev) => prev + 1);
  }, [activeTab]);

  const handleToggleShortcutsModal = useCallback(() => {
    setIsPlatformGuideOpen(false);
    setIsShortcutsModalOpen((prev) => !prev);
  }, []);

  const handleGlobalEscape = useCallback(() => {
    if (clipboardSuggestion) {
      dismissClipboardSuggestion();
    }
  }, [clipboardSuggestion, dismissClipboardSuggestion]);

  useKeyboardShortcuts({
    isModalOpen: isPlatformGuideOpen || isShortcutsModalOpen,
    onSelectTab: setActiveTab,
    onGlobalPaste: () => {
      void handleGlobalPasteShortcut();
    },
    onFocusPrimaryInput: handleFocusPrimaryInputShortcut,
    onToggleShortcutsModal: handleToggleShortcutsModal,
    onEscape: handleGlobalEscape,
  });

  function renderActiveView() {
    switch (activeTab) {
      case "download":
        return (
          <DownloadView
            onOpenPlatformGuide={() => setIsPlatformGuideOpen(true)}
            exampleUrlRequest={exampleUrlRequest}
            batchPasteRequest={batchPasteRequest}
            focusInputSeq={downloadFocusSeq}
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
            focusSearchSeq={historyFocusSeq}
          />
        );
      case "settings":
        return (
          <SettingsView
            activeTheme={theme}
            onApplyThemePreference={applyThemePreference}
            onSettingsChanged={setAppSettings}
            externalClipboardWatcherEnabled={clipboardWatcherEnabled}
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
        onOpenShortcutsModal={() => setIsShortcutsModalOpen(true)}
        headerActions={
          <div className="header-actions-group">
            <ClipboardWatcherToggle
              enabled={clipboardWatcherEnabled}
              permissionState={clipboardPermissionState}
              busy={isTogglingClipboard}
              onToggle={() => {
                void handleToggleClipboardWatcher();
              }}
            />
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
        bannerSlot={
          <>
            <DependencyDoctorBanner isDesktopRuntime={isDesktopRuntime} />
            <ClipboardSuggestionBanner
              enabled={clipboardWatcherEnabled}
              suggestion={clipboardSuggestion}
              permissionState={clipboardPermissionState}
              isChecking={isCheckingClipboard}
              permissionNoticeDismissed={clipboardNoticeDismissed}
              onUseSuggestion={handleUseClipboardSuggestion}
              onDismissSuggestion={dismissClipboardSuggestion}
              onRetryPermission={() => {
                setClipboardNoticeDismissed(false);
                void checkClipboardNow({ force: true, requireFocus: false });
              }}
              onDismissPermissionNotice={() =>
                setClipboardNoticeDismissed(true)
              }
              onDisableWatcher={() => {
                void handleToggleClipboardWatcher(false);
              }}
            />
          </>
        }
      >
        {renderActiveView()}
      </AppShell>

      <PlatformMatrixModal
        open={isPlatformGuideOpen}
        onClose={() => setIsPlatformGuideOpen(false)}
        onTryExampleUrl={handleTryExampleUrl}
      />

      <KeyboardShortcutsModal
        open={isShortcutsModalOpen}
        onClose={() => setIsShortcutsModalOpen(false)}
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
