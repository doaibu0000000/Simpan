import { useEffect, useMemo, useRef, useState } from "react";
import { useToast } from "../hooks";
import { PLATFORM_LIST, type Platform, type PlatformMeta } from "../types";
import {
  CheckCircleIcon,
  CloseIcon,
  CopyIcon,
  FolderIcon,
  HelpCircleIcon,
  LinkIcon,
  ListPlusIcon,
  ShieldCheckIcon,
} from "./Icons";

interface PlatformUrlExample {
  id: string;
  label: string;
  url: string;
}

interface PlatformCapability {
  label: string;
  accent?: boolean;
}

interface PlatformMatrixEntry {
  id: Platform;
  summary: string;
  capabilities: PlatformCapability[];
  examples: PlatformUrlExample[];
}

interface UsageTipItem {
  id: string;
  title: string;
  description: string;
  icon: "link" | "queue" | "folder" | "open";
}

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

const PLATFORM_MATRIX_ENTRIES: readonly PlatformMatrixEntry[] = [
  {
    id: "tiktok",
    summary:
      "Dioptimalkan untuk video vertikal 9:16 publik, short link vm/vt, serta ekstraksi sound MP3/M4A.",
    capabilities: [
      { label: "Vertikal 9:16", accent: true },
      { label: "Video HD Publik" },
      { label: "Sound MP3 / M4A", accent: true },
      { label: "Short Link (vm/vt)" },
    ],
    examples: [
      {
        id: "tiktok-video",
        label: "Video",
        url: "https://www.tiktok.com/@kreator.id/video/7345678901234567890",
      },
      {
        id: "tiktok-short",
        label: "Short Link",
        url: "https://vm.tiktok.com/ZM6abc123",
      },
    ],
  },
  {
    id: "youtube",
    summary:
      "Mendukung video hingga 4K (muxing FFmpeg), pemilihan subtitle manual/otomatis, dan pemilih item playlist.",
    capabilities: [
      { label: "Video HD / 4K", accent: true },
      { label: "Audio MP3 / M4A" },
      { label: "Subtitle SRT / Embed", accent: true },
      { label: "Playlist Picker", accent: true },
    ],
    examples: [
      {
        id: "youtube-watch",
        label: "Video / Subtitle",
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      },
      {
        id: "youtube-playlist",
        label: "Playlist",
        url: "https://www.youtube.com/playlist?list=PLSimpanDemo2026",
      },
    ],
  },
  {
    id: "instagram",
    summary:
      "Mendukung Reels publik, tautan share, serta postingan Carousel multi-klip dengan pilihan item satuan.",
    capabilities: [
      { label: "Reels HD Publik" },
      { label: "Carousel Multi-Klip", accent: true },
      { label: "Audio MP3 / M4A" },
      { label: "Tautan /share/" },
    ],
    examples: [
      {
        id: "instagram-reel",
        label: "Reels",
        url: "https://www.instagram.com/reel/Cx9AbC12345/",
      },
      {
        id: "instagram-carousel",
        label: "Carousel",
        url: "https://www.instagram.com/p/Cx9AbC12345/",
      },
    ],
  },
  {
    id: "facebook",
    summary:
      "Menangani tautan Watch, Reels, video halaman publik, serta short link fb.watch dan share/r.",
    capabilities: [
      { label: "Watch & Reels HD" },
      { label: "GIF / Video Pendek", accent: true },
      { label: "Audio MP3 / M4A" },
      { label: "fb.watch & share" },
    ],
    examples: [
      {
        id: "facebook-reel",
        label: "Reels",
        url: "https://www.facebook.com/reel/987654321098765",
      },
      {
        id: "facebook-short",
        label: "Short Link",
        url: "https://fb.watch/ab12CD34ef",
      },
    ],
  },
  {
    id: "x",
    summary:
      "Mengunduh video & GIF animasi publik dari x.com maupun twitter.com dengan pembersihan judul otomatis.",
    capabilities: [
      { label: "Video & GIF Publik", accent: true },
      { label: "Fallback Judul Rapi" },
      { label: "Audio MP3 / M4A" },
      { label: "x.com & twitter.com" },
    ],
    examples: [
      {
        id: "x-status",
        label: "Video / GIF",
        url: "https://x.com/rustlang/status/1890123456789012345",
      },
      {
        id: "x-twitter",
        label: "twitter.com",
        url: "https://twitter.com/rustlang/status/1890123456789012345",
      },
    ],
  },
  {
    id: "pinterest",
    summary:
      "Mendukung Video Pin, GIF publik, dan short link pin.it dengan fallback metadata otomatis.",
    capabilities: [
      { label: "Video Pin & GIF", accent: true },
      { label: "Klip Pendek Publik" },
      { label: "Audio MP3 / M4A" },
      { label: "Short Link pin.it" },
    ],
    examples: [
      {
        id: "pinterest-pin",
        label: "Video Pin",
        url: "https://www.pinterest.com/pin/1234567890123456/",
      },
      {
        id: "pinterest-short",
        label: "Short Link",
        url: "https://pin.it/4aBcDeF",
      },
    ],
  },
  {
    id: "threads",
    summary:
      "Mendukung postingan video tunggal maupun multi-media di threads.com dan threads.net.",
    capabilities: [
      { label: "Multi-Media Picker", accent: true },
      { label: "Video Publik" },
      { label: "Audio MP3 / M4A" },
      { label: "threads.com & .net" },
    ],
    examples: [
      {
        id: "threads-com",
        label: "Multi-Media",
        url: "https://www.threads.com/@simpan/post/CuX_uyAB012",
      },
      {
        id: "threads-net",
        label: "threads.net",
        url: "https://www.threads.net/@simpan/post/CuX_uyAB012",
      },
    ],
  },
];

const USAGE_TIPS: readonly UsageTipItem[] = [
  {
    id: "tip-modes",
    title: "Tautan Tunggal vs Batch Multi-URL",
    description:
      "Gunakan Tautan Tunggal untuk memilih resolusi, subtitle, playlist, atau klip carousel. Tempel 2+ baris tautan sekaligus agar otomatis beralih ke mode Batch.",
    icon: "link",
  },
  {
    id: "tip-queue",
    title: "Antrean Paralel (1–6 Tugas)",
    description:
      "Atur jumlah unduhan bersamaan di tab Antrean (default 2, maks 6). Anda dapat membatalkan, mengulang tugas gagal, atau membersihkan daftar selesai.",
    icon: "queue",
  },
  {
    id: "tip-folder",
    title: "Pemilih Folder & Anti-Timpa",
    description:
      "Pilih folder tujuan lewat dialog sistem sebelum mengunduh. Simpan otomatis menambahkan akhiran (1), (2), dst. agar file lama tidak tertimpa.",
    icon: "folder",
  },
  {
    id: "tip-reveal",
    title: "Buka File & Tampilkan di Folder",
    description:
      "Begitu unduhan selesai, langsung putar hasil video/audio atau sorot file di file manager dari kartu unduhan maupun notifikasi toast.",
    icon: "open",
  },
];

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

export interface PlatformMatrixModalProps {
  open: boolean;
  onClose: () => void;
  /** Callback opsional saat pengguna menekan "Coba" pada contoh URL untuk langsung mengisi input Download. */
  onTryExampleUrl?: (url: string) => void;
}

export function PlatformMatrixModal({
  open,
  onClose,
  onTryExampleUrl,
}: PlatformMatrixModalProps) {
  const { pushToast } = useToast();
  const [activeFilter, setActiveFilter] = useState<Platform | "all">("all");
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const dialogRef = useRef<HTMLDivElement>(null);
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const copyTimerRef = useRef<number | null>(null);
  const skipFocusRestoreRef = useRef<boolean>(false);

  const visibleEntries = useMemo(() => {
    if (activeFilter === "all") return PLATFORM_MATRIX_ENTRIES;
    return PLATFORM_MATRIX_ENTRIES.filter((entry) => entry.id === activeFilter);
  }, [activeFilter]);

  useEffect(() => {
    if (!open) {
      setActiveFilter("all");
      setCopiedId(null);
      return;
    }

    skipFocusRestoreRef.current = false;
    const previouslyFocused =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";

    // Arahkan fokus keyboard ke dalam dialog saat dibuka.
    const focusTimer = window.setTimeout(() => {
      closeButtonRef.current?.focus();
    }, 0);

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }

      if (event.key === "Tab" && dialogRef.current) {
        const focusables = Array.from(
          dialogRef.current.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
        ).filter((el) => el.offsetParent !== null);

        if (focusables.length === 0) return;

        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        const active = document.activeElement;

        if (event.shiftKey) {
          if (active === first || !dialogRef.current.contains(active)) {
            event.preventDefault();
            last.focus();
          }
        } else if (active === last) {
          event.preventDefault();
          first.focus();
        }
      }
    }

    window.addEventListener("keydown", handleKeyDown);

    return () => {
      window.clearTimeout(focusTimer);
      window.removeEventListener("keydown", handleKeyDown);
      document.body.style.overflow = previousOverflow;
      if (!skipFocusRestoreRef.current) {
        previouslyFocused?.focus();
      }
    };
  }, [open, onClose]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  if (!open) return null;

  async function handleCopyExample(
    platformName: string,
    example: PlatformUrlExample,
  ) {
    try {
      if (
        typeof navigator === "undefined" ||
        !navigator.clipboard ||
        typeof navigator.clipboard.writeText !== "function"
      ) {
        throw new Error("Clipboard tidak tersedia");
      }

      await navigator.clipboard.writeText(example.url);
      setCopiedId(example.id);

      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedId((prev) => (prev === example.id ? null : prev));
      }, 1800);

      pushToast({
        tone: "success",
        title: `Contoh URL ${platformName} Disalin`,
        message: example.url,
        dedupeKey: `copy-example:${example.id}`,
        durationMs: 3200,
      });
    } catch {
      pushToast({
        tone: "warning",
        title: "Gagal Menyalin Contoh URL",
        message:
          "Izin clipboard ditolak. Anda bisa memilih teks contoh URL secara manual atau menekan tombol Coba.",
        durationMs: 4200,
      });
    }
  }

  function handleTryExample(example: PlatformUrlExample) {
    if (!onTryExampleUrl) return;
    skipFocusRestoreRef.current = true;
    onTryExampleUrl(example.url);
  }

  function renderTipIcon(icon: UsageTipItem["icon"]) {
    switch (icon) {
      case "link":
        return <LinkIcon className="platform-tip-icon" />;
      case "queue":
        return <ListPlusIcon className="platform-tip-icon" />;
      case "folder":
        return <FolderIcon className="platform-tip-icon" />;
      case "open":
        return <CheckCircleIcon className="platform-tip-icon" />;
    }
  }

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="modal-dialog platform-matrix-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="platform-matrix-modal-title"
        aria-describedby="platform-matrix-modal-desc"
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <span className="modal-icon-badge" aria-hidden="true">
              <HelpCircleIcon className="modal-icon" />
            </span>
            <div>
              <h2 id="platform-matrix-modal-title" className="modal-title">
                Matriks 7 Platform &amp; Panduan Penggunaan
              </h2>
              <p id="platform-matrix-modal-desc" className="muted">
                Daftar lengkap platform publik yang didukung Simpan, contoh
                format tautan valid, dan tips cepat alur unduhan.
              </p>
            </div>
          </div>

          <button
            ref={closeButtonRef}
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Tutup modal panduan platform"
          >
            <CloseIcon className="btn-icon" />
          </button>
        </div>

        <div className="modal-body platform-matrix-body">
          {/* Kotak Kebijakan Konten Publik / Non-DRM */}
          <section
            className="policy-callout"
            aria-label="Catatan batasan konten publik dan non-DRM"
          >
            <span className="policy-callout-icon-wrap" aria-hidden="true">
              <ShieldCheckIcon className="policy-callout-icon" />
            </span>
            <div className="policy-callout-copy">
              <strong>
                Khusus Konten Publik &amp; Non-DRM (Tanpa Bypass Keamanan)
              </strong>
              <p>
                Simpan dirancang hanya untuk media yang dapat diakses secara
                publik. Aplikasi ini <strong>tidak</strong> melakukan pembobolan
                DRM/enkripsi, paywall atau konten berlangganan, akun privat yang
                memerlukan login, maupun bypass CAPTCHA/anti-bot. Gunakan secara
                bijak dan hormati hak cipta kreator.
              </p>
            </div>
          </section>

          {/* Filter cepat platform */}
          <section className="platform-matrix-section" aria-label="Matriks dukungan 7 platform">
            <div className="platform-matrix-section-head">
              <div>
                <h3>Matriks Dukungan 7 Platform Publik</h3>
                <p className="muted">
                  Salin contoh URL valid atau tekan <strong>Coba</strong> untuk
                  langsung menguji deteksi platform di tab Download.
                </p>
              </div>
              <span className="count-chip">
                {visibleEntries.length} / {PLATFORM_LIST.length} Platform
              </span>
            </div>

            <div
              className="platform-filter-bar"
              role="group"
              aria-label="Filter platform"
            >
              <button
                type="button"
                className={`platform-filter-chip${activeFilter === "all" ? " is-active" : ""}`}
                aria-pressed={activeFilter === "all"}
                onClick={() => setActiveFilter("all")}
              >
                Semua ({PLATFORM_LIST.length})
              </button>
              {PLATFORM_LIST.map((platform) => {
                const isSelected = activeFilter === platform.id;
                return (
                  <button
                    key={platform.id}
                    type="button"
                    className={`platform-filter-chip${isSelected ? " is-active" : ""}`}
                    aria-pressed={isSelected}
                    onClick={() => setActiveFilter(platform.id)}
                  >
                    <span
                      className="dot"
                      style={{ backgroundColor: platform.color }}
                      aria-hidden="true"
                    />
                    <span>{platform.name}</span>
                  </button>
                );
              })}
            </div>

            <div
              className={`platform-matrix-grid${visibleEntries.length === 1 ? " is-single" : ""}`}
            >
              {visibleEntries.map((entry) => {
                const meta = PLATFORM_META_MAP.get(entry.id);
                const platformName = meta?.name ?? entry.id;
                const platformColor = meta?.color ?? "var(--accent)";

                return (
                  <article key={entry.id} className="platform-matrix-card">
                    <div className="platform-matrix-card-head">
                      <span className="platform-matrix-badge">
                        <span
                          className="dot"
                          style={{ backgroundColor: platformColor }}
                          aria-hidden="true"
                        />
                        <strong>{platformName}</strong>
                      </span>
                      <span className="platform-matrix-scope">Publik</span>
                    </div>

                    <p className="platform-matrix-summary">{entry.summary}</p>

                    <div
                      className="platform-cap-list"
                      aria-label={`Kapabilitas ${platformName}`}
                    >
                      {entry.capabilities.map((cap) => (
                        <span
                          key={cap.label}
                          className={`platform-cap-chip${cap.accent ? " is-accent" : ""}`}
                        >
                          {cap.label}
                        </span>
                      ))}
                    </div>

                    <div className="platform-example-list">
                      {entry.examples.map((example) => {
                        const isCopied = copiedId === example.id;
                        return (
                          <div key={example.id} className="platform-example-row">
                            <div className="platform-example-url-wrap">
                              <span className="platform-example-label">
                                {example.label}
                              </span>
                              <code
                                className="platform-example-code"
                                title={example.url}
                              >
                                {example.url}
                              </code>
                            </div>

                            <div className="platform-example-actions">
                              <button
                                type="button"
                                className="platform-example-btn"
                                onClick={() =>
                                  void handleCopyExample(platformName, example)
                                }
                                aria-label={`Salin contoh URL ${platformName} (${example.label})`}
                              >
                                {isCopied ? (
                                  <>
                                    <CheckCircleIcon className="btn-icon-sm" />
                                    <span>Tersalin</span>
                                  </>
                                ) : (
                                  <>
                                    <CopyIcon className="btn-icon-sm" />
                                    <span>Salin</span>
                                  </>
                                )}
                              </button>

                              {onTryExampleUrl ? (
                                <button
                                  type="button"
                                  className="platform-example-btn is-try"
                                  onClick={() => handleTryExample(example)}
                                  aria-label={`Coba contoh URL ${platformName} (${example.label}) di input Download`}
                                >
                                  <span>Coba</span>
                                </button>
                              ) : null}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </article>
                );
              })}
            </div>
          </section>

          {/* Tips Penggunaan Cepat */}
          <section className="platform-tips-section" aria-label="Tips penggunaan cepat">
            <div className="platform-matrix-section-head">
              <div>
                <h3>Tips Penggunaan Cepat</h3>
                <p className="muted">
                  Maksimalkan kecepatan dan kerapian unduhan harian Anda di
                  Simpan.
                </p>
              </div>
            </div>

            <div className="platform-tips-grid">
              {USAGE_TIPS.map((tip) => (
                <div key={tip.id} className="platform-tip-card">
                  <span className="platform-tip-icon-wrap" aria-hidden="true">
                    {renderTipIcon(tip.icon)}
                  </span>
                  <div className="platform-tip-copy">
                    <strong>{tip.title}</strong>
                    <p>{tip.description}</p>
                  </div>
                </div>
              ))}
            </div>
          </section>
        </div>

        <div className="modal-footer platform-matrix-footer">
          <p className="modal-tip">
            Tekan <kbd>Esc</kbd> atau klik di luar jendela untuk menutup
            panduan.
          </p>
          <button type="button" className="primary-btn" onClick={onClose}>
            Mengerti
          </button>
        </div>
      </div>
    </div>
  );
}
