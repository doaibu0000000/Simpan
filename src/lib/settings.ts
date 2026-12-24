import type { AppSettings, DownloadQualityPreset } from "../types";

export const DEFAULT_OUTPUT_TEMPLATE = "%(title).120B [%(id)s].%(ext)s";
export const DEFAULT_SUBTITLE_LANG = "id,en";
export const PREVIEW_SETTINGS_STORAGE_KEY = "simpan-preview-settings-v1";

export const MAX_FILENAME_TEMPLATE_CHARS = 200;
const MAX_RATE_LIMIT_CHARS = 24;
const MAX_PROXY_URL_CHARS = 512;
const ALLOWED_PROXY_SCHEMES = new Set([
  "http",
  "https",
  "socks4",
  "socks5",
  "socks5h",
]);

/** Default application settings mirrored with the Rust `AppSettings::default()` struct. */
export const DEFAULT_APP_SETTINGS: AppSettings = {
  defaultDownloadDir: null,
  defaultQualityPreset: { type: "best" },
  defaultAudioQuality: "best",
  maxConcurrentDownloads: 2,
  filenameTemplate: DEFAULT_OUTPUT_TEMPLATE,
  defaultSubtitleMode: "none",
  defaultSubtitleLang: DEFAULT_SUBTITLE_LANG,
  embedMetadata: true,
  embedThumbnail: true,
  clipboardWatcherEnabled: false,
  theme: null,
  downloadRateLimit: null,
  proxyUrl: null,
  cookiesFromBrowser: null,
  cookiesFile: null,
};

/** Loads preview-mode settings from `localStorage` when running outside Tauri. */
export function readPreviewAppSettings(): AppSettings {
  if (typeof window === "undefined") {
    return DEFAULT_APP_SETTINGS;
  }
  try {
    const raw = window.localStorage.getItem(PREVIEW_SETTINGS_STORAGE_KEY);
    if (!raw) return DEFAULT_APP_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return {
      ...DEFAULT_APP_SETTINGS,
      ...parsed,
      maxConcurrentDownloads: Math.min(
        6,
        Math.max(1, Number(parsed.maxConcurrentDownloads ?? 2)),
      ),
    };
  } catch {
    return DEFAULT_APP_SETTINGS;
  }
}

/** Saves preview-mode settings to `localStorage` when running outside Tauri. */
export function writePreviewAppSettings(settings: AppSettings): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      PREVIEW_SETTINGS_STORAGE_KEY,
      JSON.stringify(settings),
    );
  } catch {
    // Ignore storage quota or sandbox restrictions in browser preview mode.
  }
}

export function describeConcurrency(value: number): string {
  if (value <= 1) {
    return "1 unduhan sekaligus — paling hemat bandwidth & CPU.";
  }
  if (value <= 3) {
    return `${value} unduhan paralel — seimbang untuk pemakaian harian (rekomendasi: 2).`;
  }
  return `${value} unduhan paralel — cepat untuk koneksi internet berkecepatan tinggi.`;
}

/** Validates a `yt-dlp` output filename template against path traversal and flag injection. */
export function validateFilenameTemplateClient(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    return "Template nama file tidak boleh kosong.";
  }
  if (Array.from(trimmed).length > MAX_FILENAME_TEMPLATE_CHARS) {
    return `Template nama file terlalu panjang (maksimal ${MAX_FILENAME_TEMPLATE_CHARS} karakter).`;
  }
  if (trimmed.startsWith("-")) {
    return "Template nama file tidak boleh diawali tanda '-'.";
  }
  if (
    trimmed.includes("..") ||
    trimmed.includes("/") ||
    trimmed.includes("\\")
  ) {
    return "Template nama file tidak boleh memuat pemisah folder ('/', '\\') atau path traversal ('..').";
  }
  for (let i = 0; i < trimmed.length; i += 1) {
    const code = trimmed.charCodeAt(i);
    if (code < 32 || code === 127) {
      return "Template nama file mengandung karakter kontrol yang tidak valid.";
    }
  }
  return null;
}

/** Validates a comma-separated subtitle language priority list (e.g. `id,en`). */
export function validateSubtitleLangClient(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    return null;
  }
  if (trimmed.startsWith("-")) {
    return "Kode bahasa subtitle tidak boleh diawali tanda '-'.";
  }
  if (!/^[A-Za-z0-9,_-]+$/.test(trimmed)) {
    return "Gunakan kode bahasa yang dipisahkan koma tanpa spasi, misalnya: id,en";
  }
  return null;
}

/** Normalizes a `yt-dlp` `--limit-rate` string (e.g. `2m` -> `2M`). */
export function normalizeRateLimitClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return null;
  const match = trimmed.match(/^(\d+(?:\.\d+)?)([bkmgBKMG])?$/);
  if (!match) return trimmed;
  return `${match[1]}${match[2] ? match[2].toUpperCase() : ""}`;
}

/** Validates a `yt-dlp` `--limit-rate` value (positive number with optional B/K/M/G unit). */
export function validateRateLimitClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) {
    return null;
  }
  if (trimmed.length > MAX_RATE_LIMIT_CHARS) {
    return `Format batas kecepatan terlalu panjang (maksimal ${MAX_RATE_LIMIT_CHARS} karakter).`;
  }
  if (trimmed.startsWith("-")) {
    return "Batas kecepatan tidak boleh diawali tanda '-'.";
  }
  if (
    /[\s\u0000-\u001F\u007F]/.test(trimmed) ||
    !/^[\x20-\x7E]+$/.test(trimmed)
  ) {
    return "Batas kecepatan tidak boleh mengandung spasi atau karakter ilegal. Contoh: 500K, 2M, 5.5M.";
  }
  const match = trimmed.match(/^(\d+(?:\.\d+)?)([BKMG])?$/i);
  if (!match) {
    return "Format batas kecepatan tidak valid. Gunakan angka positif dengan satuan B/K/M/G (contoh: 500K, 2M, 5.5M).";
  }
  const value = Number(match[1]);
  if (!Number.isFinite(value) || value <= 0) {
    return "Batas kecepatan harus lebih besar dari 0 (kosongkan untuk tanpa batas).";
  }
  return null;
}

/** Normalizes the scheme of a proxy URL to lowercase. */
export function normalizeProxyUrlClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return null;
  const match = trimmed.match(/^([a-zA-Z][a-zA-Z0-9+.-]*):\/\/(.*)$/);
  if (!match) return trimmed;
  return `${match[1].toLowerCase()}://${match[2]}`;
}

/** Validates an optional proxy URL against the allowlisted HTTP/HTTPS/SOCKS schemes. */
export function validateProxyUrlClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) {
    return null;
  }
  if (trimmed.length > MAX_PROXY_URL_CHARS) {
    return `URL proxy terlalu panjang (maksimal ${MAX_PROXY_URL_CHARS} karakter).`;
  }
  if (trimmed.startsWith("-")) {
    return "URL proxy tidak boleh diawali tanda '-'.";
  }
  if (/[\s\u0000-\u001F\u007F]/.test(trimmed)) {
    return "URL proxy tidak boleh mengandung spasi atau baris baru.";
  }
  const match = trimmed.match(/^([a-zA-Z][a-zA-Z0-9+.-]*):\/\/(.*)$/);
  if (!match) {
    return "Format URL proxy tidak valid. Contoh: http://127.0.0.1:8080 atau socks5://127.0.0.1:1080.";
  }
  const scheme = match[1].toLowerCase();
  if (!ALLOWED_PROXY_SCHEMES.has(scheme)) {
    return `Skema proxy '${scheme}://' tidak didukung. Gunakan http://, https://, socks4://, socks5://, atau socks5h://.`;
  }
  const rest = match[2];
  if (!rest) {
    return "URL proxy harus menyertakan alamat host yang valid.";
  }
  try {
    const parsed = new URL(`http://${rest}`);
    if (!parsed.hostname) {
      return "URL proxy harus menyertakan alamat host yang valid.";
    }
  } catch {
    return "Format URL proxy tidak valid. Contoh: http://127.0.0.1:8080 atau socks5://127.0.0.1:1080.";
  }
  return null;
}

function presetsEqual(
  a: DownloadQualityPreset,
  b: DownloadQualityPreset,
): boolean {
  if (a.type !== b.type) return false;
  if (a.type === "custom" && b.type === "custom") {
    return a.formatId === b.formatId;
  }
  return true;
}

/** Compares two normalized `AppSettings` objects to detect unsaved form changes. */
export function areSettingsEqual(a: AppSettings, b: AppSettings): boolean {
  return (
    (a.defaultDownloadDir ?? null) === (b.defaultDownloadDir ?? null) &&
    presetsEqual(a.defaultQualityPreset, b.defaultQualityPreset) &&
    a.defaultAudioQuality === b.defaultAudioQuality &&
    a.maxConcurrentDownloads === b.maxConcurrentDownloads &&
    a.filenameTemplate.trim() === b.filenameTemplate.trim() &&
    a.defaultSubtitleMode === b.defaultSubtitleMode &&
    (a.defaultSubtitleLang.trim() || DEFAULT_SUBTITLE_LANG) ===
      (b.defaultSubtitleLang.trim() || DEFAULT_SUBTITLE_LANG) &&
    a.embedMetadata === b.embedMetadata &&
    a.embedThumbnail === b.embedThumbnail &&
    a.clipboardWatcherEnabled === b.clipboardWatcherEnabled &&
    (a.theme ?? null) === (b.theme ?? null) &&
    normalizeRateLimitClient(a.downloadRateLimit) ===
      normalizeRateLimitClient(b.downloadRateLimit) &&
    normalizeProxyUrlClient(a.proxyUrl) === normalizeProxyUrlClient(b.proxyUrl)
  );
}
