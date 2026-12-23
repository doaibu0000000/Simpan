import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface PingResponse {
  app: string;
  version: string;
  message: string;
  supported_platforms: string[];
}

const TARGET_PLATFORMS = [
  { name: "TikTok", color: "#fe2c55" },
  { name: "YouTube", color: "#ff0033" },
  { name: "Instagram", color: "#e1306c" },
  { name: "Facebook", color: "#1877f2" },
  { name: "X (Twitter)", color: "#e7e9ea" },
  { name: "Pinterest", color: "#e60023" },
  { name: "Threads", color: "#a855f7" },
];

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
          {TARGET_PLATFORMS.map((platform) => (
            <span key={platform.name} className="platform-pill">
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
        Base scaffold siap. Mulai kolaborasi dari <code>PR #01</code> di{" "}
        <code>docs/ROADMAP_48_PR.md</code> untuk membangun fitur bertahap hingga
        <strong> Pair Extraordinaire x4</strong>.
      </footer>
    </main>
  );
}
