import { useEffect, useState } from "react";
import { CheckCircleIcon, CloseIcon, CopyIcon, RefreshIcon } from "./Icons";

type TargetOs = "windows" | "macos" | "linux";

const GUIDES: Record<
  TargetOs,
  {
    label: string;
    steps: ReadonlyArray<{
      id: string;
      title: string;
      command: string;
      note: string;
    }>;
  }
> = {
  windows: {
    label: "Windows",
    steps: [
      {
        id: "win-ytdlp",
        title: "Install yt-dlp (winget)",
        command: "winget install yt-dlp.yt-dlp",
        note: "Reads public metadata and downloads video/audio across 7 platforms.",
      },
      {
        id: "win-ffmpeg",
        title: "Install FFmpeg (winget)",
        command: "winget install Gyan.FFmpeg",
        note: "Merges HD video+audio streams and extracts MP3/M4A with cover art.",
      },
    ],
  },
  macos: {
    label: "macOS",
    steps: [
      {
        id: "mac-all",
        title: "Install yt-dlp & FFmpeg (Homebrew)",
        command: "brew install yt-dlp ffmpeg",
        note: "Run in Terminal after installing Homebrew.",
      },
    ],
  },
  linux: {
    label: "Linux",
    steps: [
      {
        id: "linux-ffmpeg",
        title: "Install FFmpeg (Debian / Ubuntu)",
        command: "sudo apt update && sudo apt install -y ffmpeg",
        note: "Use dnf or pacman on Fedora/Arch.",
      },
      {
        id: "linux-ytdlp",
        title: "Install yt-dlp (pipx)",
        command: "pipx install yt-dlp",
        note: "Keeps yt-dlp up to date for all 7 supported platforms.",
      },
    ],
  },
};

function resolveInitialOs(platformOs?: string): TargetOs {
  const norm = platformOs?.toLowerCase();
  if (norm === "windows" || norm === "macos" || norm === "linux") return norm;
  if (typeof navigator !== "undefined") {
    const ua = navigator.userAgent.toLowerCase();
    if (ua.includes("win")) return "windows";
    if (ua.includes("mac")) return "macos";
  }
  return "linux";
}

export interface DependencyInstallModalProps {
  open: boolean;
  missing: string[];
  platformOs?: string;
  onClose: () => void;
  onRecheck: () => void;
}

export function DependencyInstallModal({
  open,
  missing,
  platformOs,
  onClose,
  onRecheck,
}: DependencyInstallModalProps) {
  const [selectedOs, setSelectedOs] = useState<TargetOs>(() =>
    resolveInitialOs(platformOs),
  );
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    if (platformOs) setSelectedOs(resolveInitialOs(platformOs));
  }, [platformOs]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const activeGuide = GUIDES[selectedOs];

  async function handleCopy(id: string, command: string) {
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

  return (
    <div
      className="dep-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Install dependencies"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="dep-modal">
        <div className="dep-modal-header">
          <div>
            <span className="eyebrow">Dependency Doctor</span>
            <h2>Install yt-dlp &amp; FFmpeg</h2>
            <p className="muted">
              Missing: <strong>{missing.join(", ")}</strong>. Install via
              terminal, then restart Simpan or click Recheck.
            </p>
          </div>
          <button
            type="button"
            className="modal-close-btn"
            onClick={onClose}
            aria-label="Close install guide"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>

        <div className="dep-os-tabs" role="tablist">
          {(Object.keys(GUIDES) as TargetOs[]).map((osKey) => (
            <button
              key={osKey}
              type="button"
              role="tab"
              aria-selected={selectedOs === osKey}
              className={`dep-os-tab${selectedOs === osKey ? " is-active" : ""}`}
              onClick={() => setSelectedOs(osKey)}
            >
              {GUIDES[osKey].label}
            </button>
          ))}
        </div>

        <div className="dep-steps">
          {activeGuide.steps.map((step) => (
            <div key={step.id} className="dep-step-card">
              <div className="dep-step-header">
                <strong style={{ fontSize: 13 }}>{step.title}</strong>
                <button
                  type="button"
                  className="btn-ghost-sm"
                  onClick={() => void handleCopy(step.id, step.command)}
                >
                  {copiedId === step.id ? (
                    <>
                      <CheckCircleIcon className="btn-icon-sm" />
                      <span>Copied</span>
                    </>
                  ) : (
                    <>
                      <CopyIcon className="btn-icon-sm" />
                      <span>Copy</span>
                    </>
                  )}
                </button>
              </div>
              <pre className="dep-command">
                <code>{step.command}</code>
              </pre>
              <p className="dep-step-note">{step.note}</p>
            </div>
          ))}
        </div>

        <div className="dep-modal-footer">
          <button type="button" className="btn-secondary" onClick={onRecheck}>
            <RefreshIcon className="btn-icon-sm" />
            <span>Recheck</span>
          </button>
          <button type="button" className="btn-primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </div>
  );
}
