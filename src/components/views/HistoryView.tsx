import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useDownloadEvents, useToast } from "../../hooks";
import {
  formatBytes,
  formatFullTimestamp,
  formatPresetLabel,
  formatRelativeTimestamp,
} from "../../lib/formatters";
import {
  clearDownloadHistory,
  deleteHistoryEntry,
  getDownloadHistory,
  isTauriRuntime,
  openDownloadedFile,
  revealInFolder,
} from "../../lib/tauri";
import {
  PLATFORM_LIST,
  type DownloadQualityPreset,
  type DownloadStatusEvent,
  type HistoryEntry,
  type HistoryQueryResult,
  type Platform,
  type PlatformMeta,
} from "../../types";
import {
  AlertTriangleIcon,
  ClockIcon,
  CloseIcon,
  CopyIcon,
  DownloadIcon,
  ExternalLinkIcon,
  FilmIcon,
  FolderIcon,
  HistoryIcon,
  MusicIcon,
  RefreshIcon,
  SearchIcon,
  TrashIcon,
  UserIcon,
} from "../Icons";

export type HistoryPlatformFilter = "all" | Platform;

export interface HistoryViewProps {
  /** Callback saat pengguna menekan "Unduh Ulang" pada entri riwayat. */
  onRedownloadUrl: (url: string, title?: string) => void;
  /** Callback saat pengguna ingin langsung menuju tab Download dari empty state. */
  onNavigateToDownload: () => void;
  /** Penanda urutan untuk memfokuskan kolom pencarian melalui pintasan keyboard (`Ctrl+K` / `/`). */
  focusSearchSeq?: number;
}

const SEARCH_DEBOUNCE_MS = 180;

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

function createEmptyPlatformCounts(): Record<Platform, number> {
  return {
    tiktok: 0,
    youtube: 0,
    instagram: 0,
    facebook: 0,
    x: 0,
    pinterest: 0,
    threads: 0,
  };
}

function isAudioPreset(preset: DownloadQualityPreset): boolean {
  return preset.type === "audio_mp3" || preset.type === "audio_m4a";
}

function buildInitialPreviewHistory(): HistoryEntry[] {
  const now = Date.now();
  const minute = 60_000;
  const hour = 60 * minute;
  const day = 24 * hour;

  return [
    {
      id: "preview-hist-yt-1",
      url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      platform: "youtube",
      title: "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
      uploader: "Simpan Academy",
      thumbnailUrl: null,
      preset: { type: "p1080" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Membangun Aplikasi Desktop Modern [dQw4w9WgXcQ].mp4",
      filesizeBytes: 48_720_000,
      downloadedAtEpochMs: now - 14 * minute,
    },
    {
      id: "preview-hist-tt-1",
      url: "https://www.tiktok.com/@kreator.id/video/7345678901234567890",
      platform: "tiktok",
      title: "Tips Cepat Editing Audio FFmpeg untuk Konten Vertikal",
      uploader: "@kreator.id",
      thumbnailUrl: null,
      preset: { type: "audio_mp3" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Tips Cepat Editing Audio FFmpeg.mp3",
      filesizeBytes: 3_420_000,
      downloadedAtEpochMs: now - 2 * hour,
    },
    {
      id: "preview-hist-ig-1",
      url: "https://www.instagram.com/reel/Cx9AbC12345/",
      platform: "instagram",
      title: "Reels Eksplorasi Alam Nusantara — Klip 60fps",
      uploader: "@nusantara.visual",
      thumbnailUrl: null,
      preset: { type: "best" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Reels Eksplorasi Alam Nusantara.mp4",
      filesizeBytes: 19_850_000,
      downloadedAtEpochMs: now - 6 * hour,
    },
    {
      id: "preview-hist-x-1",
      url: "https://x.com/rustlang/status/1890123456789012345",
      platform: "x",
      title: "Demo Kompilasi Paralel & Animasi GIF Ringan Rust",
      uploader: "@rustlang",
      thumbnailUrl: null,
      preset: { type: "p720" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Demo Kompilasi Paralel Rust.mp4",
      filesizeBytes: 4_120_000,
      downloadedAtEpochMs: now - day - 2 * hour,
    },
    {
      id: "preview-hist-fb-1",
      url: "https://www.facebook.com/reel/987654321098765",
      platform: "facebook",
      title: "Cuplikan Dokumentasi Komunitas Developer Lokal",
      uploader: "Komunitas Dev ID",
      thumbnailUrl: null,
      preset: { type: "p720" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Cuplikan Dokumentasi Komunitas Dev.mp4",
      filesizeBytes: 14_500_000,
      downloadedAtEpochMs: now - 2 * day,
    },
    {
      id: "preview-hist-pin-1",
      url: "https://www.pinterest.com/pin/1234567890123456/",
      platform: "pinterest",
      title: "Inspirasi Micro-Interaction UI Desktop Minimalis",
      uploader: "Design Studio",
      thumbnailUrl: null,
      preset: { type: "best" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Inspirasi Micro-Interaction UI.mp4",
      filesizeBytes: 6_340_000,
      downloadedAtEpochMs: now - 3 * day,
    },
    {
      id: "preview-hist-th-1",
      url: "https://www.threads.com/@simpan/post/CuX_uyAB012",
      platform: "threads",
      title: "Ringkasan Fitur Antrean & Riwayat Lokal Simpan",
      uploader: "@simpan",
      thumbnailUrl: null,
      preset: { type: "audio_m4a" },
      outputDir: "~/Downloads/Simpan",
      outputPath:
        "~/Downloads/Simpan/Ringkasan Fitur Antrean Simpan.m4a",
      filesizeBytes: 2_890_000,
      downloadedAtEpochMs: now - 4 * day,
    },
  ];
}

function queryPreviewHistory(
  entries: readonly HistoryEntry[],
  query: string,
  platform: HistoryPlatformFilter,
): HistoryQueryResult {
  const counts = createEmptyPlatformCounts();
  for (const entry of entries) {
    counts[entry.platform] = (counts[entry.platform] ?? 0) + 1;
  }

  const needle = query.trim().toLowerCase();
  const filtered = entries.filter((entry) => {
    if (platform !== "all" && entry.platform !== platform) {
      return false;
    }
    if (!needle) {
      return true;
    }
    const platformName = PLATFORM_META_MAP.get(entry.platform)?.name ?? "";
    return (
      entry.title.toLowerCase().includes(needle) ||
      entry.url.toLowerCase().includes(needle) ||
      (entry.uploader?.toLowerCase().includes(needle) ?? false) ||
      (entry.outputPath?.toLowerCase().includes(needle) ?? false) ||
      platformName.toLowerCase().includes(needle)
    );
  });

  return {
    entries: filtered,
    totalCount: entries.length,
    filteredCount: filtered.length,
    platformCounts: counts,
  };
}

interface HistoryThumbnailProps {
  entry: HistoryEntry;
  platformColor: string;
}

function HistoryThumbnail({ entry, platformColor }: HistoryThumbnailProps) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [entry.thumbnailUrl]);

  const audioMode = isAudioPreset(entry.preset);
  const showImage = Boolean(entry.thumbnailUrl) && !imgFailed;

  return (
    <div className="history-thumb-wrap" aria-hidden="true">
      {showImage && entry.thumbnailUrl ? (
        <img
          src={entry.thumbnailUrl}
          alt=""
          className="history-thumb-img"
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setImgFailed(true)}
        />
      ) : (
        <div
          className="history-thumb-fallback"
          style={{ borderTopColor: platformColor }}
        >
          {audioMode ? (
            <MusicIcon className="history-thumb-icon" />
          ) : (
            <FilmIcon className="history-thumb-icon" />
          )}
          <span>{audioMode ? "Audio" : "Video"}</span>
        </div>
      )}
    </div>
  );
}

export function HistoryView({
  onRedownloadUrl,
  onNavigateToDownload,
  focusSearchSeq = 0,
}: HistoryViewProps) {
  const isDesktopRuntime = isTauriRuntime();
  const { pushToast } = useToast();

  const [searchInput, setSearchInput] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [selectedPlatform, setSelectedPlatform] =
    useState<HistoryPlatformFilter>("all");

  const [previewEntries, setPreviewEntries] = useState<HistoryEntry[]>(() =>
    buildInitialPreviewHistory(),
  );
  const [desktopResult, setDesktopResult] = useState<HistoryQueryResult>(() => ({
    entries: [],
    totalCount: 0,
    filteredCount: 0,
    platformCounts: createEmptyPlatformCounts(),
  }));

  const [isLoading, setIsLoading] = useState<boolean>(isDesktopRuntime);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pendingDeleteMap, setPendingDeleteMap] = useState<
    Record<string, boolean>
  >({});
  const [confirmClearOpen, setConfirmClearOpen] = useState<boolean>(false);
  const [isClearingAll, setIsClearingAll] = useState<boolean>(false);

  const searchInputRef = useRef<HTMLInputElement>(null);
  const fetchSeqRef = useRef(0);
  const lastFocusSearchSeqRef = useRef(focusSearchSeq);

  useEffect(() => {
    if (
      focusSearchSeq <= 0 ||
      focusSearchSeq === lastFocusSearchSeqRef.current
    ) {
      return;
    }
    lastFocusSearchSeqRef.current = focusSearchSeq;
    searchInputRef.current?.focus();
    searchInputRef.current?.select();
  }, [focusSearchSeq]);

  // Debounce pencarian teks agar query IPC maupun filter tetap responsif.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedQuery(searchInput.trim());
    }, SEARCH_DEBOUNCE_MS);

    return () => window.clearTimeout(timer);
  }, [searchInput]);

  const fetchDesktopHistory = useCallback(
    async (queryText: string, platformFilter: HistoryPlatformFilter) => {
      if (!isDesktopRuntime) return;
      const reqSeq = ++fetchSeqRef.current;
      setIsLoading(true);
      setLoadError(null);

      try {
        const result = await getDownloadHistory({
          query: queryText || null,
          platform: platformFilter === "all" ? null : platformFilter,
        });
        if (reqSeq !== fetchSeqRef.current) return;
        setDesktopResult(result);
      } catch (err) {
        if (reqSeq !== fetchSeqRef.current) return;
        setLoadError(
          err instanceof Error
            ? err.message
            : "Gagal memuat daftar riwayat unduhan dari penyimpanan lokal.",
        );
      } finally {
        if (reqSeq === fetchSeqRef.current) {
          setIsLoading(false);
        }
      }
    },
    [isDesktopRuntime],
  );

  useEffect(() => {
    if (!isDesktopRuntime) {
      setIsLoading(false);
      return;
    }
    void fetchDesktopHistory(debouncedQuery, selectedPlatform);
  }, [debouncedQuery, fetchDesktopHistory, isDesktopRuntime, selectedPlatform]);

  // Otomatis segarkan daftar riwayat saat ada unduhan selesai di latar belakang.
  const handleBackgroundStatus = useCallback(
    (event: DownloadStatusEvent) => {
      if (event.status === "completed") {
        void fetchDesktopHistory(debouncedQuery, selectedPlatform);
      }
    },
    [debouncedQuery, fetchDesktopHistory, selectedPlatform],
  );

  useDownloadEvents({
    onStatus: handleBackgroundStatus,
    enabled: isDesktopRuntime,
  });

  const activeResult = useMemo<HistoryQueryResult>(() => {
    if (isDesktopRuntime) {
      return desktopResult;
    }
    return queryPreviewHistory(previewEntries, debouncedQuery, selectedPlatform);
  }, [
    debouncedQuery,
    desktopResult,
    isDesktopRuntime,
    previewEntries,
    selectedPlatform,
  ]);

  const hasActiveFilters =
    searchInput.trim().length > 0 || selectedPlatform !== "all";

  useEffect(() => {
    if (activeResult.totalCount === 0 && confirmClearOpen) {
      setConfirmClearOpen(false);
    }
  }, [activeResult.totalCount, confirmClearOpen]);

  const handleCopyEntryUrl = useCallback(
    async (entry: HistoryEntry) => {
      try {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(entry.url);
          pushToast({
            tone: "info",
            title: "URL Sumber Disalin",
            message: entry.url,
            durationMs: 2800,
          });
          return;
        }
      } catch {
        // Fallback pesan di bawah bila izin clipboard ditolak.
      }
      pushToast({
        tone: "warning",
        title: "Clipboard Tidak Tersedia",
        message: "Gagal menyalin URL otomatis. Gunakan Unduh Ulang untuk memuat URL.",
        durationMs: 3200,
      });
    },
    [pushToast],
  );

  const handleResetFilters = useCallback(() => {
    setSearchInput("");
    setDebouncedQuery("");
    setSelectedPlatform("all");
    searchInputRef.current?.focus();
  }, []);

  const handleOpenFile = useCallback(
    async (entry: HistoryEntry) => {
      if (!entry.outputPath) {
        pushToast({
          tone: "warning",
          title: "Path File Tidak Tersedia",
          message:
            "Entri ini tidak memiliki path berkas akhir. Coba buka foldernya atau unduh ulang.",
        });
        return;
      }

      if (!isDesktopRuntime) {
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Buka File aktif di aplikasi desktop Tauri. Target simulasi: ${entry.outputPath}`,
          durationMs: 3600,
        });
        return;
      }

      try {
        const resp = await openDownloadedFile(entry.outputPath);
        if (!resp.ok) {
          pushToast({
            tone: "error",
            title: "Gagal Membuka File",
            message:
              resp.message ??
              "File mungkin sudah dipindahkan atau dihapus dari penyimpanan.",
          });
        }
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Gagal Membuka File",
          message:
            err instanceof Error
              ? err.message
              : "Terjadi kesalahan saat membuka berkas hasil unduhan.",
        });
      }
    },
    [isDesktopRuntime, pushToast],
  );

  const handleRevealInFolder = useCallback(
    async (entry: HistoryEntry) => {
      if (!isDesktopRuntime) {
        pushToast({
          tone: "info",
          title: "Mode Preview Browser",
          message: `Tampilkan di Folder aktif di aplikasi desktop Tauri. Folder target: ${entry.outputDir}`,
          durationMs: 3600,
        });
        return;
      }

      try {
        const resp = await revealInFolder(entry.outputPath, entry.outputDir);
        if (!resp.ok) {
          pushToast({
            tone: "error",
            title: "Gagal Membuka Folder",
            message:
              resp.message ?? "Folder hasil unduhan tidak dapat ditampilkan.",
          });
        }
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Gagal Membuka Folder",
          message:
            err instanceof Error
              ? err.message
              : "Terjadi kesalahan saat membuka file manager sistem.",
        });
      }
    },
    [isDesktopRuntime, pushToast],
  );

  const handleDeleteEntry = useCallback(
    async (entry: HistoryEntry) => {
      if (pendingDeleteMap[entry.id]) return;

      if (!isDesktopRuntime) {
        setPreviewEntries((prev) => prev.filter((item) => item.id !== entry.id));
        pushToast({
          tone: "info",
          title: "Entri Riwayat Dihapus (Preview)",
          message: entry.title,
          durationMs: 3000,
        });
        return;
      }

      setPendingDeleteMap((prev) => ({ ...prev, [entry.id]: true }));
      try {
        const resp = await deleteHistoryEntry(entry.id);
        if (!resp.ok) {
          pushToast({
            tone: "error",
            title: "Gagal Menghapus Riwayat",
            message: resp.errorMessage ?? "Entri riwayat gagal dihapus.",
          });
          return;
        }

        pushToast({
          tone: "info",
          title: "Entri Riwayat Dihapus",
          message: entry.title,
          durationMs: 3200,
        });
        await fetchDesktopHistory(debouncedQuery, selectedPlatform);
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Gagal Menghapus Riwayat",
          message:
            err instanceof Error
              ? err.message
              : "Terjadi kesalahan saat menghapus entri riwayat.",
        });
      } finally {
        setPendingDeleteMap((prev) => {
          const next = { ...prev };
          delete next[entry.id];
          return next;
        });
      }
    },
    [
      debouncedQuery,
      fetchDesktopHistory,
      isDesktopRuntime,
      pendingDeleteMap,
      pushToast,
      selectedPlatform,
    ],
  );

  const handleConfirmClearAll = useCallback(async () => {
    if (isClearingAll) return;

    if (!isDesktopRuntime) {
      const removed = previewEntries.length;
      setPreviewEntries([]);
      setConfirmClearOpen(false);
      pushToast({
        tone: "info",
        title: "Riwayat Dibersihkan (Preview)",
        message: `${removed} entri contoh dihapus dari pratinjau.`,
        durationMs: 3400,
      });
      return;
    }

    setIsClearingAll(true);
    try {
      const resp = await clearDownloadHistory();
      if (!resp.ok) {
        pushToast({
          tone: "error",
          title: "Gagal Membersihkan Riwayat",
          message:
            resp.errorMessage ??
            "Seluruh riwayat tidak dapat dibersihkan saat ini.",
        });
        return;
      }

      setConfirmClearOpen(false);
      pushToast({
        tone: "success",
        title: "Riwayat Unduhan Dibersihkan",
        message: `${resp.removedCount} catatan riwayat telah dihapus dari history.json (berkas di komputer tetap aman).`,
        durationMs: 4200,
      });
      await fetchDesktopHistory(debouncedQuery, selectedPlatform);
    } catch (err) {
      pushToast({
        tone: "error",
        title: "Gagal Membersihkan Riwayat",
        message:
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat membersihkan riwayat.",
      });
    } finally {
      setIsClearingAll(false);
    }
  }, [
    debouncedQuery,
    fetchDesktopHistory,
    isClearingAll,
    isDesktopRuntime,
    previewEntries.length,
    pushToast,
    selectedPlatform,
  ]);

  const handleRestorePreviewSamples = useCallback(() => {
    setPreviewEntries(buildInitialPreviewHistory());
    setSearchInput("");
    setDebouncedQuery("");
    setSelectedPlatform("all");
    pushToast({
      tone: "info",
      title: "Contoh Riwayat Dipulihkan",
      message: "7 contoh riwayat lintas platform kembali dimuat untuk pratinjau.",
      durationMs: 3000,
    });
  }, [pushToast]);

  return (
    <div className="history-view">
      {/* Header & Aksi Massal */}
      <section className="card history-hero-card">
        <div className="history-hero-top">
          <div className="history-hero-copy">
            <div className="history-hero-title-row">
              <span className="settings-section-icon" aria-hidden="true">
                <HistoryIcon />
              </span>
              <h2>Riwayat Unduhan Lokal</h2>
              <span className="count-chip">
                {activeResult.totalCount} tersimpan
              </span>
              {!isDesktopRuntime ? (
                <span className="preview-mode-badge">Preview Browser</span>
              ) : null}
            </div>
            <p className="muted">
              Catatan unduhan selesai disimpan lokal di perangkat Anda (
              <code>history.json</code>) tanpa cloud atau pelacakan. Buka file,
              cek lokasi folder, atau unduh ulang kapan saja.
            </p>
          </div>

          <div className="history-hero-actions">
            {isDesktopRuntime ? (
              <button
                type="button"
                className="secondary-btn inline-btn history-action-btn"
                onClick={() => {
                  void fetchDesktopHistory(debouncedQuery, selectedPlatform);
                }}
                disabled={isLoading || isClearingAll}
              >
                <RefreshIcon className="btn-icon-sm" />
                <span>Muat Ulang</span>
              </button>
            ) : null}

            {activeResult.totalCount > 0 && !confirmClearOpen ? (
              <button
                type="button"
                className="secondary-btn inline-btn history-clear-trigger"
                onClick={() => setConfirmClearOpen(true)}
                disabled={isLoading || isClearingAll}
              >
                <TrashIcon className="btn-icon-sm" />
                <span>Bersihkan Semua Riwayat</span>
              </button>
            ) : null}
          </div>
        </div>

        {confirmClearOpen ? (
          <div className="history-clear-confirm" role="alert">
            <div className="history-clear-confirm-copy">
              <AlertTriangleIcon className="btn-icon-sm history-clear-icon" />
              <div>
                <strong>
                  Hapus seluruh {activeResult.totalCount} catatan riwayat lokal?
                </strong>
                <p>
                  Tindakan ini hanya menghapus daftar riwayat di Simpan. File
                  video dan audio yang sudah tersimpan di komputer Anda tidak
                  akan dihapus.
                </p>
              </div>
            </div>
            <div className="history-clear-confirm-actions">
              <button
                type="button"
                className="secondary-btn history-compact-btn"
                onClick={() => setConfirmClearOpen(false)}
                disabled={isClearingAll}
              >
                Batal
              </button>
              <button
                type="button"
                className="settings-danger-btn history-compact-btn"
                onClick={() => {
                  void handleConfirmClearAll();
                }}
                disabled={isClearingAll}
              >
                {isClearingAll ? "Membersihkan..." : "Ya, Bersihkan Semua"}
              </button>
            </div>
          </div>
        ) : null}

        {loadError ? (
          <div className="settings-alert is-error" role="alert">
            <AlertTriangleIcon className="settings-alert-icon" />
            <span>{loadError}</span>
          </div>
        ) : null}
      </section>

      {/* Kolom Pencarian & Filter Chip 7 Platform */}
      <section
        className="card history-toolbar-card"
        aria-label="Pencarian dan filter riwayat"
      >
        <div className="history-search-row">
          <div className="history-search-wrap">
            <SearchIcon className="history-search-icon" />
            <input
              ref={searchInputRef}
              type="search"
              className="history-search-input"
              value={searchInput}
              onChange={(event) => setSearchInput(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape" && searchInput) {
                  event.preventDefault();
                  setSearchInput("");
                  setDebouncedQuery("");
                }
              }}
              placeholder="Cari berdasarkan judul, kreator, URL, atau nama file..."
              aria-label="Cari riwayat unduhan"
              aria-keyshortcuts="Control+K /"
            />
            {searchInput ? (
              <button
                type="button"
                className="smart-url-clear-btn"
                onClick={() => {
                  setSearchInput("");
                  setDebouncedQuery("");
                  searchInputRef.current?.focus();
                }}
                aria-label="Bersihkan kata kunci pencarian"
                title="Bersihkan pencarian"
              >
                <CloseIcon className="btn-icon-sm" />
              </button>
            ) : null}
          </div>

          <div className="history-result-summary" role="status">
            <span>
              Menampilkan <strong>{activeResult.entries.length}</strong> dari{" "}
              <strong>{activeResult.totalCount}</strong> riwayat
            </span>
            {hasActiveFilters ? (
              <button
                type="button"
                className="history-reset-filter-btn"
                onClick={handleResetFilters}
              >
                Reset Filter
              </button>
            ) : null}
          </div>
        </div>

        <div
          className="history-platform-chips"
          role="group"
          aria-label="Filter riwayat berdasarkan platform"
        >
          <button
            type="button"
            className={`history-platform-chip${selectedPlatform === "all" ? " is-active" : ""}`}
            aria-pressed={selectedPlatform === "all"}
            onClick={() => setSelectedPlatform("all")}
          >
            <span>Semua</span>
            <span className="history-chip-count">
              {activeResult.totalCount}
            </span>
          </button>

          {PLATFORM_LIST.map((platform) => {
            const count = activeResult.platformCounts[platform.id] ?? 0;
            const isSelected = selectedPlatform === platform.id;
            return (
              <button
                key={platform.id}
                type="button"
                className={`history-platform-chip${isSelected ? " is-active" : ""}`}
                aria-pressed={isSelected}
                onClick={() => setSelectedPlatform(platform.id)}
              >
                <span
                  className="dot"
                  style={{ backgroundColor: platform.color }}
                  aria-hidden="true"
                />
                <span>{platform.name}</span>
                <span className="history-chip-count">{count}</span>
              </button>
            );
          })}
        </div>
      </section>

      {/* Daftar Riwayat / Loading / Empty State */}
      {isLoading && activeResult.entries.length === 0 ? (
        <section className="card settings-loading-card" aria-busy="true">
          <RefreshIcon className="settings-loading-spinner" />
          <span>Memuat riwayat unduhan lokal...</span>
        </section>
      ) : activeResult.totalCount === 0 ? (
        <section className="card history-empty-card">
          <span className="placeholder-icon-wrap" aria-hidden="true">
            <HistoryIcon className="placeholder-icon" />
          </span>
          <h3>Belum ada riwayat unduhan</h3>
          <p className="muted history-empty-desc">
            Setiap video atau audio publik yang selesai diunduh akan otomatis
            tercatat secara lokal di sini lengkap dengan ukuran file, waktu
            unduh, dan tombol buka cepat.
          </p>
          <div className="history-empty-actions">
            <button
              type="button"
              className="primary-btn inline-btn"
              onClick={onNavigateToDownload}
            >
              <DownloadIcon className="btn-icon-sm" />
              <span>Mulai Unduhan Pertama</span>
            </button>
            {!isDesktopRuntime ? (
              <button
                type="button"
                className="secondary-btn inline-btn"
                onClick={handleRestorePreviewSamples}
              >
                <RefreshIcon className="btn-icon-sm" />
                <span>Muat Ulang Contoh Preview</span>
              </button>
            ) : null}
          </div>
        </section>
      ) : activeResult.entries.length === 0 ? (
        <section className="card history-empty-card">
          <span className="placeholder-icon-wrap" aria-hidden="true">
            <SearchIcon className="placeholder-icon" />
          </span>
          <h3>Tidak ada riwayat yang cocok</h3>
          <p className="muted history-empty-desc">
            Coba ubah kata kunci pencarian atau pilih filter{" "}
            <strong>Semua</strong> untuk melihat kembali seluruh{" "}
            {activeResult.totalCount} catatan riwayat Anda.
          </p>
          <button
            type="button"
            className="secondary-btn inline-btn"
            onClick={handleResetFilters}
          >
            <RefreshIcon className="btn-icon-sm" />
            <span>Reset Pencarian &amp; Filter</span>
          </button>
        </section>
      ) : (
        <section
          className="history-list"
          aria-label="Daftar entri riwayat unduhan"
        >
          {activeResult.entries.map((entry) => {
            const meta = PLATFORM_META_MAP.get(entry.platform);
            const platformName = meta?.name ?? entry.platform;
            const platformColor = meta?.color ?? "var(--accent)";
            const formattedSize = formatBytes(entry.filesizeBytes);
            const presetLabel = formatPresetLabel(entry.preset);
            const relativeTime = formatRelativeTimestamp(
              entry.downloadedAtEpochMs,
            );
            const fullTime = formatFullTimestamp(entry.downloadedAtEpochMs);
            const displayPath = entry.outputPath ?? entry.outputDir;
            const isDeleting = Boolean(pendingDeleteMap[entry.id]);

            return (
              <article key={entry.id} className="card history-item-card">
                <HistoryThumbnail entry={entry} platformColor={platformColor} />

                <div className="history-item-body">
                  <div className="history-item-badges">
                    <span className="history-platform-pill">
                      <span
                        className="dot"
                        style={{ backgroundColor: platformColor }}
                        aria-hidden="true"
                      />
                      <span>{platformName}</span>
                    </span>
                    <span className="history-meta-pill is-preset">
                      {presetLabel}
                    </span>
                    {formattedSize ? (
                      <span className="history-meta-pill">{formattedSize}</span>
                    ) : null}
                  </div>

                  <h3 className="history-item-title" title={entry.title}>
                    {entry.title}
                  </h3>

                  <div className="history-item-meta-row">
                    {entry.uploader ? (
                      <span className="history-meta-item">
                        <UserIcon className="history-meta-icon" />
                        <span>{entry.uploader}</span>
                      </span>
                    ) : null}
                    <span className="history-meta-item" title={fullTime}>
                      <ClockIcon className="history-meta-icon" />
                      <span>{relativeTime}</span>
                    </span>
                  </div>

                  <div className="history-item-path" title={displayPath}>
                    <FolderIcon className="history-path-icon" />
                    <code>{displayPath}</code>
                  </div>

                  <div className="history-item-actions">
                    <button
                      type="button"
                      className="secondary-btn inline-btn history-item-btn"
                      onClick={() => {
                        void handleOpenFile(entry);
                      }}
                      disabled={!entry.outputPath || isDeleting}
                      title={
                        entry.outputPath
                          ? "Putar atau buka file hasil unduhan"
                          : "Path file akhir tidak tersedia"
                      }
                    >
                      <ExternalLinkIcon className="btn-icon-sm" />
                      <span>Buka File</span>
                    </button>

                    <button
                      type="button"
                      className="secondary-btn inline-btn history-item-btn"
                      onClick={() => {
                        void handleRevealInFolder(entry);
                      }}
                      disabled={isDeleting}
                      title="Tampilkan lokasi file di file manager"
                    >
                      <FolderIcon className="btn-icon-sm" />
                      <span>Tampilkan di Folder</span>
                    </button>

                    <button
                      type="button"
                      className="secondary-btn inline-btn history-item-btn is-redownload"
                      onClick={() => onRedownloadUrl(entry.url, entry.title)}
                      disabled={isDeleting}
                      title="Isi URL ini kembali ke tab Download"
                    >
                      <DownloadIcon className="btn-icon-sm" />
                      <span>Unduh Ulang</span>
                    </button>

                    <button
                      type="button"
                      className="icon-btn history-copy-btn"
                      onClick={() => {
                        void handleCopyEntryUrl(entry);
                      }}
                      disabled={isDeleting}
                      aria-label={`Salin URL sumber ${entry.title}`}
                      title="Salin URL sumber"
                    >
                      <CopyIcon className="btn-icon-sm" />
                    </button>

                    <button
                      type="button"
                      className="icon-btn history-delete-btn"
                      onClick={() => {
                        void handleDeleteEntry(entry);
                      }}
                      disabled={isDeleting}
                      aria-label={`Hapus riwayat ${entry.title}`}
                      title="Hapus dari daftar riwayat"
                    >
                      <TrashIcon className="btn-icon-sm" />
                    </button>
                  </div>
                </div>
              </article>
            );
          })}
        </section>
      )}
    </div>
  );
}
