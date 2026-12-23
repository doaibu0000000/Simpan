import { useEffect, useState } from "react";
import type { DependencyHealthReport, DependencyStatus } from "../types";
import {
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

const INSTALL_GUIDES: Record<TargetOs, { label: string; steps: InstallCommand[] }> = {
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

export interface DependencyInstallModalProps {
  open: boolean;
  report: DependencyHealthReport | null;
  checking: boolean;
  isDesktopRuntime: boolean;
  onClose: () => void;
  onRecheck: () => void;
}

export function DependencyInstallModal({
  open,
  report,
  checking,
  isDesktopRuntime,
  onClose,
  onRecheck,
}: DependencyInstallModalProps) {
  const [selectedOs, setSelectedOs] = useState<TargetOs>(() =>
    resolveInitialOs(report?.platformOs),
  );
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    if (report?.platformOs) {
      setSelectedOs(resolveInitialOs(report.platformOs));
    }
  }, [report?.platformOs]);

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

  async function handleCopy(step: InstallCommand) {
    try {
      await navigator.clipboard.writeText(step.command);
      setCopiedId(step.id);
      window.setTimeout(() => {
        setCopiedId((prev) => (prev === step.id ? null : prev));
      }, 1800);
    } catch {
      setCopiedId(null);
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
                Panduan Instalasi Dependensi
              </h2>
              <p className="muted">
                Simpan membutuhkan <code>yt-dlp</code> dan <code>ffmpeg</code> di PATH
                sistem untuk mengunduh konten publik (non-DRM).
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

          <div className="os-tabs" role="tablist" aria-label="Pilih sistem operasi">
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
                      onClick={() => void handleCopy(step)}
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
            Setelah selesai memasang, restart aplikasi (jika PATH baru ditambahkan) atau
            klik <strong>Periksa Ulang</strong> di bawah ini.
          </p>
        </div>

        <div className="modal-footer">
          {isDesktopRuntime ? (
            <button
              type="button"
              className="secondary-btn inline-btn"
              onClick={onRecheck}
              disabled={checking}
            >
              <RefreshIcon className={`btn-icon-sm${checking ? " is-spinning" : ""}`} />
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
