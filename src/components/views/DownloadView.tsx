import { useState } from "react";
import { pingBackend } from "../../lib/tauri";
import { PLATFORM_LIST } from "../../types";

type IpcTone = "idle" | "success" | "warning";

export function DownloadView() {
  const [ipcStatus, setIpcStatus] = useState<string>("Belum diuji");
  const [ipcTone, setIpcTone] = useState<IpcTone>("idle");
  const [loading, setLoading] = useState(false);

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

  return (
    <div className="view-stack">
      <section className="card hero-card">
        <div className="hero-card-header">
          <span className="eyebrow">Tauri v2 • Rust + React • yt-dlp + FFmpeg</span>
          <h2>Mulai Unduhan Baru</h2>
          <p className="muted">
            Tempel tautan video atau audio publik (non-DRM) dari platform favoritmu.
            Kolom input pintar dengan deteksi platform otomatis akan hadir pada Fase 2
            (PR #12).
          </p>
        </div>
        <div className="input-preview-shell" aria-label="Pratinjau area input tautan">
          <span className="input-preview-placeholder">
            https://youtube.com/watch?v=... • tiktok.com • instagram.com • x.com
          </span>
          <span className="input-preview-tag">Segera di PR #12</span>
        </div>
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
          {PLATFORM_LIST.map((platform) => (
            <span key={platform.id} className="platform-pill">
              <span
                className="dot"
                style={{ backgroundColor: platform.color }}
                aria-hidden="true"
              />
              {platform.name}
            </span>
          ))}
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
