import { useEffect, useState } from "react";
import type {
  DependencyHealthReport,
  DependencyStatus,
  YtDlpFreshness,
  YtDlpUpdateActionResult,
  YtDlpUpdateStatus,
} from "../types";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  CloseIcon,
  CopyIcon,
  RefreshIcon,
  TerminalIcon,
} from "./Icons";

type TargetOs = "windows" | "macos" | "linux";

interface InstallCommand {
  id: string;
  title: string;
  command: string;
  note: string;
}

const INSTALL_GUIDES: Record<
  TargetOs,
  { label: string; steps: InstallCommand[] }
> = {
  windows: {
    label: "Windows",
    steps: [
      {
        id: "win-ytdlp",
        title: "Pasang yt-dlp (via winget)",
        command: "winget install yt-dlp.yt-dlp",
        note: "Engine utama untuk membaca metadata dan mengunduh video publik 7 platform.",
      },
      {
        id: "win-ffmpeg",
        title: "Pasang FFmpeg (via winget)",
        command: "winget install Gyan.FFmpeg",
        note: "Digunakan untuk menggabungkan video+audio HD (muxing) dan ekstraksi MP3/M4A.",
      },
    ],
  },
  macos: {
    label: "macOS",
    steps: [
      {
        id: "mac-all",
        title: "Pasang yt-dlp & FFmpeg (via Homebrew)",
        command: "brew install yt-dlp ffmpeg",
        note: "Pastikan Homebrew sudah terpasang, lalu jalankan perintah ini di Terminal.",
      },
    ],
  },
  linux: {
    label: "Linux",
    steps: [
      {
        id: "linux-ffmpeg",
        title: "Pasang FFmpeg (Debian / Ubuntu)",
        command: "sudo apt update && sudo apt install -y ffmpeg",
        note: "Untuk Fedora/Arch, gunakan dnf atau pacman sesuai distro Anda.",
      },
      {
        id: "linux-ytdlp",
        title: "Pasang yt-dlp terbaru (via pipx)",
        command: "pipx install yt-dlp",
        note: "Disarankan memakai pipx atau binary rilis resmi agar versi yt-dlp selalu mutakhir.",
      },
    ],
  },
};

function resolveInitialOs(platformOs?: string): TargetOs {
  const normalized = platformOs?.toLowerCase();
  if (normalized === "windows") return "windows";
  if (normalized === "macos") return "macos";
  if (normalized === "linux") return "linux";

  if (typeof navigator !== "undefined") {
    const ua = navigator.userAgent.toLowerCase();
    if (ua.includes("win")) return "windows";
    if (ua.includes("mac")) return "macos";
  }
  return "linux";
}

function getFreshnessBadgeMeta(freshness: YtDlpFreshness): {
  label: string;
  className: string;
} {
  switch (freshness) {
    case "current":
      return { label: "Terbaru", className: "is-ready" };
    case "aging":
      return { label: "Cukup Lama", className: "is-aging" };
    case "outdated":
      return { label: "Usang", className: "is-missing" };
    case "not_installed":
      return { label: "Belum Terpasang", className: "is-missing" };
    case "unknown":
      return { label: "Versi Kustom", className: "is-neutral" };
  }
}

export interface DependencyInstallModalProps {
  open: boolean;
  report: DependencyHealthReport | null;
  updateStatus?: YtDlpUpdateStatus | null;
  updatingYtDlp?: boolean;
  updateResult?: YtDlpUpdateActionResult | null;
  checking: boolean;
  isDesktopRuntime: boolean;
  onClose: () => void;
  onRecheck: () => void;
  onRunYtDlpUpdate?: () => void;
}

export function DependencyInstallModal({
  open,
  report,
  updateStatus = null,
  updatingYtDlp = false,
  updateResult = null,
  checking,
  isDesktopRuntime,
  onClose,
  onRecheck,
  onRunYtDlpUpdate,
}: DependencyInstallModalProps) {
  const [selectedOs, setSelectedOs] = useState<TargetOs>(() =>
    resolveInitialOs(report?.platformOs ?? updateStatus?.platformOs),
  );
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    const osSource = report?.platformOs ?? updateStatus?.platformOs;
    if (osSource) {
      setSelectedOs(resolveInitialOs(osSource));
    }
  }, [report?.platformOs, updateStatus?.platformOs]);

  useEffect(() => {
    if (!open) return;

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onClose();
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const activeGuide = INSTALL_GUIDES[selectedOs];
  const dependencies: DependencyStatus[] = report?.dependencies ?? [
    { name: "yt-dlp", installed: false, version: null, path: null },
    { name: "ffmpeg", installed: false, version: null, path: null },
  ];

  async function handleCopyText(id: string, command: string) {
    try {
      await navigator.clipboard.writeText(command);
      setCopiedId(id);
      window.setTimeout(() => {
        setCopiedId((prev) => (prev === id ? null : prev));
      }, 1800);
    } catch {
      setCopiedId(null);
    }
  }

  const freshnessBadge = updateStatus
    ? getFreshnessBadgeMeta(updateStatus.freshness)
    : null;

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
        className="modal-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="dep-modal-title"
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <span className="modal-icon-badge" aria-hidden="true">
              <TerminalIcon className="modal-icon" />
            </span>
            <div>
              <h2 id="dep-modal-title" className="modal-title">
                Dependency Doctor &amp; Pembaruan yt-dlp
              </h2>
              <p className="muted">
                Simpan membutuhkan <code>yt-dlp</code> terbaru dan{" "}
                <code>ffmpeg</code> di PATH sistem untuk mengunduh konten publik
                (non-DRM) dari 7 platform.
              </p>
            </div>
          </div>

          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Tutup modal panduan"
          >
            <CloseIcon className="btn-icon" />
          </button>
        </div>

        <div className="modal-body">
          <div className="dep-status-list">
            {dependencies.map((dep) => (
              <div key={dep.name} className="dep-status-row">
                <div className="dep-status-main">
                  <span
                    className={`dep-pill ${dep.installed ? "is-ready" : "is-missing"}`}
                  >
                    {dep.name}
                  </span>
                  <span className="dep-status-text">
                    {dep.installed
                      ? `Terpasang${dep.version ? ` (v${dep.version})` : ""}`
                      : isDesktopRuntime
                        ? "Belum ditemukan di PATH"
                        : "Dicek otomatis di aplikasi desktop"}
                  </span>
                </div>
                {dep.path ? (
                  <span className="dep-path-text" title={dep.path}>
                    {dep.path}
                  </span>
                ) : null}
              </div>
            ))}
          </div>

          {updateStatus ? (
            <section
              className={`ytdlp-update-card${updateStatus.isOutdated ? " is-outdated" : ""}`}
              aria-label="Status kesegaran dan pembaruan yt-dlp"
            >
              <div className="ytdlp-update-head">
                <div className="ytdlp-update-title-row">
                  <strong>Kesegaran Engine yt-dlp</strong>
                  {freshnessBadge ? (
                    <span className={`dep-pill ${freshnessBadge.className}`}>
                      {freshnessBadge.label}
                      {updateStatus.ageDays != null
                        ? ` (~${updateStatus.ageDays} hari)`
                        : ""}
                    </span>
                  ) : null}
                  {!isDesktopRuntime ? (
                    <span className="preview-mode-badge">Preview</span>
                  ) : null}
                </div>
                {onRunYtDlpUpdate && updateStatus.installed ? (
                  <button
                    type="button"
                    className="primary-btn dep-action-btn inline-btn"
                    onClick={onRunYtDlpUpdate}
                    disabled={updatingYtDlp || checking}
                  >
                    <RefreshIcon
                      className={`btn-icon-sm${updatingYtDlp ? " is-spinning" : ""}`}
                    />
                    <span>
                      {updatingYtDlp
                        ? "Memperbarui..."
                        : "Jalankan Pembaruan (yt-dlp -U)"}
                    </span>
                  </button>
                ) : null}
              </div>

              <p className="ytdlp-update-summary">
                {updateStatus.summaryMessage}
              </p>

              <div className="ytdlp-update-cmd-row">
                <div className="ytdlp-update-cmd-label">
                  <span>Perintah pembaruan rekomendasi:</span>
                  <button
                    type="button"
                    className="copy-cmd-btn"
                    onClick={() =>
                      void handleCopyText(
                        "ytdlp-recommended-update",
                        updateStatus.recommendedCommand,
                      )
                    }
                  >
                    {copiedId === "ytdlp-recommended-update" ? (
                      <>
                        <CheckCircleIcon className="btn-icon-sm" />
                        Tersalin
                      </>
                    ) : (
                      <>
                        <CopyIcon className="btn-icon-sm" />
                        Salin
                      </>
                    )}
                  </button>
                </div>
                <pre className="install-cmd-block">
                  <code>{updateStatus.recommendedCommand}</code>
                </pre>
              </div>

              {updateResult ? (
                <div
                  className={`ytdlp-update-result ${updateResult.ok ? "is-success" : "is-warning"}`}
                  role={updateResult.ok ? "status" : "alert"}
                >
                  <div className="ytdlp-update-result-head">
                    {updateResult.ok ? (
                      <CheckCircleIcon className="btn-icon-sm" />
                    ) : (
                      <AlertTriangleIcon className="btn-icon-sm" />
                    )}
                    <span>{updateResult.message}</span>
                  </div>
                  {updateResult.rawOutput ? (
                    <pre className="ytdlp-update-log">
                      <code>{updateResult.rawOutput}</code>
                    </pre>
                  ) : null}
                </div>
              ) : null}
            </section>
          ) : null}

          <div
            className="os-tabs"
            role="tablist"
            aria-label="Pilih sistem operasi"
          >
            {(Object.keys(INSTALL_GUIDES) as TargetOs[]).map((osKey) => (
              <button
                key={osKey}
                type="button"
                role="tab"
                aria-selected={selectedOs === osKey}
                className={`os-tab-btn${selectedOs === osKey ? " is-active" : ""}`}
                onClick={() => setSelectedOs(osKey)}
              >
                {INSTALL_GUIDES[osKey].label}
              </button>
            ))}
          </div>

          <div className="install-step-list">
            {activeGuide.steps.map((step) => {
              const isCopied = copiedId === step.id;
              return (
                <div key={step.id} className="install-step-card">
                  <div className="install-step-head">
                    <strong>{step.title}</strong>
                    <button
                      type="button"
                      className="copy-cmd-btn"
                      onClick={() => void handleCopyText(step.id, step.command)}
                    >
                      {isCopied ? (
                        <>
                          <CheckCircleIcon className="btn-icon-sm" />
                          Tersalin
                        </>
                      ) : (
                        <>
                          <CopyIcon className="btn-icon-sm" />
                          Salin
                        </>
                      )}
                    </button>
                  </div>
                  <pre className="install-cmd-block">
                    <code>{step.command}</code>
                  </pre>
                  <p className="install-step-note">{step.note}</p>
                </div>
              );
            })}
          </div>

          <p className="modal-tip">
            Setelah selesai memasang atau memperbarui lewat terminal, restart
            aplikasi (jika PATH baru ditambahkan) atau klik{" "}
            <strong>Periksa Ulang</strong> di bawah ini.
          </p>
        </div>

        <div className="modal-footer">
          {isDesktopRuntime ? (
            <button
              type="button"
              className="secondary-btn inline-btn"
              onClick={onRecheck}
              disabled={checking || updatingYtDlp}
            >
              <RefreshIcon
                className={`btn-icon-sm${checking ? " is-spinning" : ""}`}
              />
              {checking ? "Memeriksa..." : "Periksa Ulang"}
            </button>
          ) : null}
          <button type="button" className="primary-btn" onClick={onClose}>
            Tutup
          </button>
        </div>
      </div>
    </div>
  );
}
