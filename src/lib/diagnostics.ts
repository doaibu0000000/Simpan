import type {
  AppSettings,
  DependencyHealthReport,
  YtDlpUpdateStatus,
} from "../types";
import { formatPresetLabel } from "./formatters";

export const APP_DIAGNOSTIC_VERSION = "1.1.1";

export interface DiagnosticsReportInput {
  appVersion?: string;
  isDesktopRuntime: boolean;
  platformOs?: string | null;
  settings: AppSettings;
  dependencies?: DependencyHealthReport | null;
  ytDlpStatus?: YtDlpUpdateStatus | null;
  activeTheme: "dark" | "light";
  generatedAt?: Date;
}

/**
 * Redacts credentials (`username:password@`) from a proxy URL before including
 * it in a diagnostics report so user secrets are never leaked.
 */
export function redactProxyUrl(rawProxy: string | null | undefined): string {
  const trimmed = rawProxy?.trim();
  if (!trimmed) {
    return "Langsung (tanpa proxy)";
  }

  try {
    const parsed = new URL(trimmed);
    const hasCredentials = Boolean(parsed.username || parsed.password);
    const hostPort = parsed.port
      ? `${parsed.hostname}:${parsed.port}`
      : parsed.hostname;
    const protocol = parsed.protocol.replace(/:$/, "");
    if (!hostPort) {
      return `${protocol}://[host-tidak-valid]`;
    }
    return hasCredentials
      ? `${protocol}://***@${hostPort}`
      : `${protocol}://${hostPort}`;
  } catch {
    return "[URL proxy kustom]";
  }
}

/**
 * Builds a privacy-safe Markdown diagnostics summary suitable for bug reports
 * (redacts proxy credentials and omits personal filesystem paths and history).
 */
export function buildDiagnosticsReport(input: DiagnosticsReportInput): string {
  const version = input.appVersion?.trim() || APP_DIAGNOSTIC_VERSION;
  const runtimeLabel = input.isDesktopRuntime
    ? "Desktop Tauri v2"
    : "Preview Browser (Vite)";
  const osLabel =
    input.platformOs?.trim() ||
    input.dependencies?.platformOs ||
    input.ytDlpStatus?.platformOs ||
    "tidak diketahui";

  const ytDep = input.dependencies?.dependencies.find(
    (d) => d.name === "yt-dlp",
  );
  const ffmpegDep = input.dependencies?.dependencies.find(
    (d) => d.name === "ffmpeg",
  );

  const ytVersion =
    input.ytDlpStatus?.currentVersion ?? ytDep?.version ?? null;
  const ytLine = input.ytDlpStatus
    ? input.ytDlpStatus.installed
      ? `Terpasang (v${ytVersion ?? "?"}, status: ${input.ytDlpStatus.freshness}${input.ytDlpStatus.ageDays != null ? `, ~${input.ytDlpStatus.ageDays} hari` : ""}, metode: ${input.ytDlpStatus.installMethod})`
      : "Belum terpasang"
    : ytDep
      ? ytDep.installed
        ? `Terpasang (v${ytDep.version ?? "?"})`
        : "Belum terpasang"
      : input.isDesktopRuntime
        ? "Belum diperiksa"
        : "Mode Preview Browser";

  const ffmpegLine = ffmpegDep
    ? ffmpegDep.installed
      ? `Terpasang (v${ffmpegDep.version ?? "?"})`
      : "Belum terpasang"
    : input.isDesktopRuntime
      ? "Belum diperiksa"
      : "Mode Preview Browser";

  const themePref = input.settings.theme ?? "system";
  const rateLimit = input.settings.downloadRateLimit?.trim() || "Tanpa batas";
  const proxySummary = redactProxyUrl(input.settings.proxyUrl);
  const cookiesSummary = input.settings.cookiesFile?.trim()
    ? "cookies.txt (kustom)"
    : input.settings.cookiesFromBrowser?.trim()
      ? `Browser (${input.settings.cookiesFromBrowser.trim()})`
      : "Tidak aktif (publik)";
  const folderMode = input.settings.defaultDownloadDir?.trim()
    ? "Folder kustom"
    : "Default OS";
  const timestamp = (input.generatedAt ?? new Date()).toISOString();

  return [
    `### Diagnostik Simpan v${version}`,
    `- **Waktu:** ${timestamp}`,
    `- **Runtime:** ${runtimeLabel}`,
    `- **Sistem Operasi:** ${osLabel}`,
    `- **yt-dlp:** ${ytLine}`,
    `- **FFmpeg:** ${ffmpegLine}`,
    `- **Preset Kualitas Default:** ${formatPresetLabel(input.settings.defaultQualityPreset)} (Audio: ${input.settings.defaultAudioQuality})`,
    `- **Batas Paralel Antrean:** ${input.settings.maxConcurrentDownloads}`,
    `- **Batas Kecepatan:** ${rateLimit}`,
    `- **Proxy:** ${proxySummary}`,
    `- **Session Cookies:** ${cookiesSummary}`,
    `- **Folder Tujuan:** ${folderMode}`,
    `- **Subtitle Default:** ${input.settings.defaultSubtitleMode} (${input.settings.defaultSubtitleLang})`,
    `- **Clipboard Watcher (Opt-In):** ${input.settings.clipboardWatcherEnabled ? "Aktif" : "Mati"}`,
    `- **Tema:** ${input.activeTheme} (preferensi: ${themePref})`,
  ].join("\n");
}
