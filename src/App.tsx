import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PLATFORM_LIST, type PingResponse } from "./types";

export default function App() {
  const [ipcStatus, setIpcStatus] = useState<string>("Belum diuji");
  const [loading, setLoading] = useState(false);

  async function handlePing() {
    setLoading(true);
    try {
      const response = await invoke<PingResponse>("ping");
      setIpcStatus(
        `${response.message} (${response.app} v${response.version} — ${response.supported_platforms.length} platform siap)`,
      );
    } catch (err) {
      setIpcStatus(
        `Mode browser preview / IPC belum aktif: ${err instanceof Error ? err.message : String(err)}`,
      );
    } finally {
      setLoading(false);
    }
  }

  return (
    <main className="container">
      <header className="hero">
        <span className="eyebrow">Tauri v2 • Rust + React • yt-dlp + FFmpeg</span>
        <h1>Simpan</h1>
        <p className="subtitle">
          Aplikasi desktop ringan untuk menyimpan video &amp; audio publik (non-DRM)
          dari 7 platform media sosial favoritmu.
        </p>
      </header>

      <section className="card">
        <h2>Target 7 Platform</h2>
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
          <div>
            <h2>Status Koneksi Rust IPC</h2>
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

      <footer className="footer-note">
        Domain models (PR #01) sudah disiapkan. Lanjutkan kolaborasi mengikuti{" "}
        <code>docs/ROADMAP_48_PR.md</code> menuju <strong>Pair Extraordinaire x4</strong>.
      </footer>
    </main>
  );
}
