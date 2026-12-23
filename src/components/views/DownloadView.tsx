import { useCallback, useState } from "react";
import { pingBackend } from "../../lib/tauri";
import {
  PLATFORM_LIST,
  type ParsedPlatformUrl,
  type Platform,
} from "../../types";
import { SmartUrlInput } from "../SmartUrlInput";

type IpcTone = "idle" | "success" | "warning";

export function DownloadView() {
  const [ipcStatus, setIpcStatus] = useState<string>("Belum diuji");
  const [ipcTone, setIpcTone] = useState<IpcTone>("idle");
  const [loading, setLoading] = useState(false);
  const [detectedPlatform, setDetectedPlatform] = useState<Platform | null>(null);
  const [pendingInspect, setPendingInspect] = useState<ParsedPlatformUrl | null>(null);

  const handleDetectedPlatformChange = useCallback((platform: Platform | null) => {
    setDetectedPlatform(platform);
    if (!platform) {
      setPendingInspect(null);
    }
  }, []);

  const handleInspectMedia = useCallback((parsed: ParsedPlatformUrl) => {
    setPendingInspect(parsed);
  }, []);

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

  const pendingPlatformName = pendingInspect
    ? PLATFORM_LIST.find((item) => item.id === pendingInspect.platform)?.name ??
      pendingInspect.platform
    : null;

  return (
    <div className="view-stack">
      <section className="card hero-card">
        <div className="hero-card-header">
          <span className="eyebrow">Tauri v2 • Rust + React • yt-dlp + FFmpeg</span>
          <h2>Mulai Unduhan Baru</h2>
          <p className="muted">
            Tempel tautan video atau audio publik (non-DRM) dari salah satu dari 7
            platform yang didukung. Simpan otomatis mengenali platform dan
            menormalisasi tautan secara real-time.
          </p>
        </div>

        <SmartUrlInput
          onDetectedPlatformChange={handleDetectedPlatformChange}
          onInspectMedia={handleInspectMedia}
        />

        {pendingInspect && pendingPlatformName ? (
          <div className="inspect-ready-note" role="status">
            <strong>Siap memeriksa metadata {pendingPlatformName}:</strong>{" "}
            <code>{pendingInspect.normalizedUrl}</code> — inspeksi metadata via{" "}
            <code>yt-dlp --dump-json</code> akan terhubung pada Fase 3 (PR #13–#15).
          </div>
        ) : null}
      </section>

      <section className="card">
        <div className="card-header-row">
          <div>
            <h2>7 Platform Publik Didukung</h2>
            <p className="muted">
              Simpan hanya memproses konten publik tanpa pembobolan DRM, paywall, atau
              anti-bot.
            </p>
          </div>
          <span className="count-chip">{PLATFORM_LIST.length} Platform</span>
        </div>

        <div className="platform-grid">
          {PLATFORM_LIST.map((platform) => {
            const isHighlighted = detectedPlatform === platform.id;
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
