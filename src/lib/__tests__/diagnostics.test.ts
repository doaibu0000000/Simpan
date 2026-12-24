import { describe, expect, it } from "vitest";
import type {
  AppSettings,
  DependencyHealthReport,
  YtDlpUpdateStatus,
} from "../../types";
import { buildDiagnosticsReport, redactProxyUrl } from "../diagnostics";

const BASE_SETTINGS: AppSettings = {
  defaultDownloadDir: null,
  defaultQualityPreset: { type: "p1080" },
  defaultAudioQuality: "kbps320",
  maxConcurrentDownloads: 3,
  filenameTemplate: "%(title).120B [%(id)s].%(ext)s",
  defaultSubtitleMode: "srt_file",
  defaultSubtitleLang: "id,en",
  embedMetadata: true,
  embedThumbnail: true,
  clipboardWatcherEnabled: false,
  theme: null,
  downloadRateLimit: "2M",
  proxyUrl: null,
};

describe("redactProxyUrl", () => {
  it("mengembalikan label koneksi langsung saat proxy kosong", () => {
    expect(redactProxyUrl(null)).toBe("Langsung (tanpa proxy)");
    expect(redactProxyUrl(undefined)).toBe("Langsung (tanpa proxy)");
    expect(redactProxyUrl("   ")).toBe("Langsung (tanpa proxy)");
  });

  it("menyamarkan username dan password sambil mempertahankan skema, host, dan port", () => {
    expect(redactProxyUrl("socks5://alice:s3cr3t@127.0.0.1:1080")).toBe(
      "socks5://***@127.0.0.1:1080",
    );
    expect(redactProxyUrl("https://token-only@proxy.example.com:8443")).toBe(
      "https://***@proxy.example.com:8443",
    );
    expect(redactProxyUrl("http://127.0.0.1:8080")).toBe(
      "http://127.0.0.1:8080",
    );
  });

  it("menangani string proxy tidak valid secara aman tanpa membocorkan nilai mentah", () => {
    expect(redactProxyUrl("bukan-url-rahasia")).toBe("[URL proxy kustom]");
  });
});

describe("buildDiagnosticsReport", () => {
  it("menyusun ringkasan diagnostik desktop lengkap tanpa membocorkan path pribadi maupun password proxy", () => {
    const dependencies: DependencyHealthReport = {
      allReady: true,
      missing: [],
      platformOs: "windows",
      dependencies: [
        {
          name: "yt-dlp",
          installed: true,
          version: "2026.12.20",
          path: "C:\\Users\\Rahasia\\Tools\\yt-dlp.exe",
        },
        {
          name: "ffmpeg",
          installed: true,
          version: "7.1",
          path: "C:\\Users\\Rahasia\\Tools\\ffmpeg.exe",
        },
      ],
    };

    const ytDlpStatus: YtDlpUpdateStatus = {
      installed: true,
      currentVersion: "2026.12.20",
      binaryPath: "C:\\Users\\Rahasia\\Tools\\yt-dlp.exe",
      freshness: "current",
      ageDays: 4,
      isOutdated: false,
      needsAttention: false,
      installMethod: "winget",
      canSelfUpdate: false,
      recommendedCommand: "winget upgrade yt-dlp.yt-dlp",
      summaryMessage: "yt-dlp terbaru",
      platformOs: "windows",
    };

    const report = buildDiagnosticsReport({
      appVersion: "1.0.0",
      isDesktopRuntime: true,
      settings: {
        ...BASE_SETTINGS,
        defaultDownloadDir: "D:\\FolderPribadi\\Video",
        proxyUrl: "socks5h://admin:supersecret@127.0.0.1:9050",
      },
      dependencies,
      ytDlpStatus,
      activeTheme: "dark",
      generatedAt: new Date("2026-12-24T04:00:00.000Z"),
    });

    expect(report).toContain("### Diagnostik Simpan v1.0.0");
    expect(report).toContain("Desktop Tauri v2");
    expect(report).toContain("windows");
    expect(report).toContain("v2026.12.20, status: current, ~4 hari, metode: winget");
    expect(report).toContain("Terpasang (v7.1)");
    expect(report).toContain("1080p HD (Audio: kbps320)");
    expect(report).toContain("Batas Kecepatan:** 2M");
    expect(report).toContain("socks5h://***@127.0.0.1:9050");
    expect(report).toContain("Folder Tujuan:** Folder kustom");
    // Pastikan kredensial dan path lokal pribadi TIDAK bocor ke laporan
    expect(report).not.toContain("supersecret");
    expect(report).not.toContain("FolderPribadi");
    expect(report).not.toContain("C:\\Users\\Rahasia");
  });

  it("mendukung mode Preview Browser tanpa dependensi backend", () => {
    const report = buildDiagnosticsReport({
      isDesktopRuntime: false,
      settings: {
        ...BASE_SETTINGS,
        downloadRateLimit: null,
        clipboardWatcherEnabled: true,
        theme: "light",
      },
      activeTheme: "light",
      generatedAt: new Date("2026-12-24T04:00:00.000Z"),
    });

    expect(report).toContain("Preview Browser (Vite)");
    expect(report).toContain("Batas Kecepatan:** Tanpa batas");
    expect(report).toContain("Langsung (tanpa proxy)");
    expect(report).toContain("Clipboard Watcher (Opt-In):** Aktif");
    expect(report).toContain("Tema:** light (preferensi: light)");
  });

  it("melaporkan status yt-dlp dan FFmpeg belum terpasang serta fallback desktop belum diperiksa", () => {
    const missingDeps: DependencyHealthReport = {
      allReady: false,
      missing: ["yt-dlp", "ffmpeg"],
      platformOs: "linux",
      dependencies: [
        {
          name: "yt-dlp",
          installed: false,
          version: null,
          path: null,
        },
        {
          name: "ffmpeg",
          installed: false,
          version: null,
          path: null,
        },
      ],
    };

    const missingReport = buildDiagnosticsReport({
      isDesktopRuntime: true,
      settings: BASE_SETTINGS,
      dependencies: missingDeps,
      activeTheme: "dark",
      generatedAt: new Date("2026-12-24T04:00:00.000Z"),
    });

    expect(missingReport).toContain("- **Sistem Operasi:** linux");
    expect(missingReport).toContain("- **yt-dlp:** Belum terpasang");
    expect(missingReport).toContain("- **FFmpeg:** Belum terpasang");

    const uncheckedDesktopReport = buildDiagnosticsReport({
      isDesktopRuntime: true,
      settings: BASE_SETTINGS,
      activeTheme: "dark",
      generatedAt: new Date("2026-12-24T04:00:00.000Z"),
    });

    expect(uncheckedDesktopReport).toContain("- **yt-dlp:** Belum diperiksa");
    expect(uncheckedDesktopReport).toContain("- **FFmpeg:** Belum diperiksa");
  });
});
